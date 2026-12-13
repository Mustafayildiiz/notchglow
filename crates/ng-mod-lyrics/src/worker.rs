// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Söz iş parçacığı (M-06, ADR 0013).
//!
//! Tek arka plan iş parçacığı (MTA: `Windows.Data.Json`) istekleri sırayla yapar.
//! Uyandırma kaynakları:
//! - modülden gelen mesajlar (çalan şarkı, sözler ekranda mı, "Tekrar dene");
//! - bekleyen bir yeniden deneme varsa onun zamanı (`recv_timeout`). Bu bekleme yalnızca
//!   sözler ekrandayken sürer; polling yoktur (NF-04).
//!
//! Kurallar:
//! - istek yalnızca sözler ekrandayken gider;
//! - şarkı başına en fazla iki istek (`/api/get`, bulunamazsa `/api/search`): kalıcı sonuçlar (söz, enstrümantal, bulunamadı) bellekte ve
//!   diskte tutulur, aynı şarkı yeniden istenmez;
//! - ağ hatasında `auto_retry` sonra kendiliğinden, en fazla `max_auto` kez; sonra
//!   yalnızca "Tekrar dene";
//! - 429/503'te `Retry-After` (+ %0–30 rastgele ek) beklenir; `auto_retry`'dan kısa
//!   olamaz.
//!
//! Gizlilik: başlık, sanatçı ve söz metni log'a yazılmaz.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_core::logging;
use ng_core::{Event, EventSender, LyricsState, TrackKey};
use ng_platform::com::MtaGuard;
use ng_platform::http::{HttpClient, Response, Url};

use crate::api::{self, Fetched, Track};
use crate::cache::Cache;
use crate::{lrc, query};

const LOG: &str = "lyrics";
/// LRCLIB yanıtının üst sınırı; uzun bir şarkının LRC + düz metni ~20 KB.
const MAX_BODY: usize = 1024 * 1024;
/// Bellekteki sonuç sayısı; aşılınca temizlenir (disk önbelleği kalır).
const MEMORY_LIMIT: usize = 64;
/// "Tekrar dene"ye arka arkaya basılınca istekler bu aralıktan sık gitmez.
const MIN_MANUAL_RETRY: Duration = Duration::from_secs(2);

/// İş parçacığının ayarları. Ürün değerleri [`Settings::product`].
#[derive(Debug, Clone)]
pub struct Settings {
    /// `https://lrclib.net`; testlerde yerel sahte sunucu.
    pub base: String,
    /// Disk önbelleği; `None` ise yalnızca bellek.
    pub cache_dir: Option<PathBuf>,
    pub timeout: Duration,
    /// Ağ hatasından sonra kendiliğinden yeniden deneme (Figma 08: 30 sn).
    pub auto_retry: Duration,
    pub max_auto: u32,
}

impl Settings {
    pub fn product() -> Self {
        Self {
            base: api::BASE_URL.to_owned(),
            cache_dir: ng_core::config::local_dir().map(|d| d.join("cache").join("lyrics")),
            timeout: Duration::from_secs(10),
            auto_retry: Duration::from_secs(30),
            max_auto: 3,
        }
    }
}

/// Çalan şarkı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Song {
    pub key: TrackKey,
    pub track: Track,
}

pub(crate) enum Msg {
    Track(Option<Song>),
    Want(bool),
    Retry,
    Stop,
}

pub(crate) fn spawn(events: EventSender, settings: Settings) -> Option<Sender<Msg>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("ng-lyrics".into())
        .stack_size(256 * 1024)
        .spawn(move || run(&rx, &events, settings))
        .ok()?;
    Some(tx)
}

fn run(rx: &Receiver<Msg>, events: &EventSender, settings: Settings) {
    let _mta = MtaGuard::enter();
    let mut w = Worker {
        cache: settings.cache_dir.clone().map(Cache::new),
        settings,
        client: None,
        song: None,
        want: false,
        memory: HashMap::new(),
        attempts: 0,
        next_try: None,
        gave_up: false,
        emitted: None,
        last_retry: None,
    };
    loop {
        let first = match w.deadline() {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            },
        };
        // Birleştirme: kuyruktaki her şey işlenir, sonra tek adım atılır.
        for m in first.into_iter().chain(rx.try_iter()) {
            match m {
                Msg::Stop => return,
                Msg::Track(s) => w.set_song(s),
                Msg::Want(v) => w.set_want(v),
                Msg::Retry => w.retry(),
            }
        }
        w.step(events);
    }
}

struct Worker {
    settings: Settings,
    cache: Option<Cache>,
    /// İlk istekte kurulur: sözler hiç açılmazsa WinHTTP oturumu açılmaz.
    client: Option<HttpClient>,
    song: Option<Song>,
    want: bool,
    /// Önbellek anahtarı → kalıcı sonuç.
    memory: HashMap<u64, LyricsState>,
    attempts: u32,
    next_try: Option<Instant>,
    gave_up: bool,
    emitted: Option<(TrackKey, LyricsState)>,
    last_retry: Option<Instant>,
}

impl Worker {
    fn deadline(&self) -> Option<Instant> {
        if self.want { self.next_try } else { None }
    }

    fn set_song(&mut self, song: Option<Song>) {
        let same = match (&self.song, &song) {
            (Some(a), Some(b)) => a.key == b.key,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.attempts = 0;
            self.next_try = None;
            self.gave_up = false;
        }
        // Aynı şarkıda da güncellenir: süre başlıktan sonra gelebilir.
        self.song = song;
    }

    fn set_want(&mut self, want: bool) {
        if want && !self.want {
            // Sözler yeniden açıldı: notch son durumu bir kez daha alsın.
            self.emitted = None;
        }
        self.want = want;
    }

    fn retry(&mut self) {
        if self
            .last_retry
            .is_some_and(|t| t.elapsed() < MIN_MANUAL_RETRY)
        {
            return;
        }
        self.last_retry = Some(Instant::now());
        self.attempts = 0;
        self.next_try = None;
        self.gave_up = false;
        self.emitted = None;
    }

    fn emit(&mut self, events: &EventSender, key: TrackKey, state: LyricsState) {
        if self.emitted.as_ref() == Some(&(key, state.clone())) {
            return;
        }
        let _ = events.send(Event::Lyrics {
            track: key,
            state: Box::new(state.clone()),
        });
        self.emitted = Some((key, state));
    }

    fn step(&mut self, events: &EventSender) {
        if !self.want {
            return;
        }
        let Some(song) = self.song.clone() else {
            return;
        };
        let track = query::clean(&song.track);
        if !track.requestable() {
            self.emit(events, song.key, LyricsState::NotFound);
            return;
        }
        let ck = track.cache_key();
        if let Some(s) = self.memory.get(&ck).cloned() {
            self.emit(events, song.key, s);
            return;
        }
        if let Some(f) = self
            .cache
            .as_ref()
            .and_then(|c| c.get(ck, SystemTime::now()))
        {
            let s = state_of(&f);
            self.remember(ck, s.clone());
            self.emit(events, song.key, s);
            return;
        }
        if self.gave_up {
            self.emit(events, song.key, LyricsState::Failed { retry_in: None });
            return;
        }
        if let Some(at) = self.next_try {
            let now = Instant::now();
            if now < at {
                self.emit(
                    events,
                    song.key,
                    LyricsState::Failed {
                        retry_in: Some(at - now),
                    },
                );
                return;
            }
        }
        self.emit(events, song.key, LyricsState::Loading);
        let fetched = self.fetch(&track);
        let now = Instant::now();
        match fetched {
            Fetched::Busy(after) => {
                logging::warn(LOG, "lyrics_rate_limited");
                let base = after.unwrap_or(self.settings.auto_retry);
                let delay = (base + jitter(base)).max(self.settings.auto_retry);
                self.next_try = Some(now + delay);
                self.emit(
                    events,
                    song.key,
                    LyricsState::Failed {
                        retry_in: Some(delay),
                    },
                );
            }
            Fetched::Failed => {
                self.attempts += 1;
                let retry_in = if self.attempts <= self.settings.max_auto {
                    self.next_try = Some(now + self.settings.auto_retry);
                    Some(self.settings.auto_retry)
                } else {
                    self.next_try = None;
                    self.gave_up = true;
                    None
                };
                self.emit(events, song.key, LyricsState::Failed { retry_in });
            }
            done => {
                self.attempts = 0;
                self.next_try = None;
                if let Some(c) = &self.cache
                    && c.put(ck, &done, SystemTime::now()).is_err()
                {
                    logging::warn(LOG, "lyrics_cache_io");
                }
                let s = state_of(&done);
                self.remember(ck, s.clone());
                self.emit(events, song.key, s);
            }
        }
    }

    fn remember(&mut self, key: u64, state: LyricsState) {
        if self.memory.len() >= MEMORY_LIMIT {
            self.memory.clear();
        }
        self.memory.insert(key, state);
    }

    fn fetch(&mut self, track: &Track) -> Fetched {
        logging::info(LOG, "lyrics_request");
        let f = self.request(&track.url(&self.settings.base), api::classify);
        if f != Fetched::NotFound {
            return f;
        }
        // Yazım ya da süre farkı (tarayıcı, klip): bir kez aranır.
        logging::info(LOG, "lyrics_search");
        self.request(&track.search_url(&self.settings.base), |r| {
            api::classify_search(r, track)
        })
    }

    fn request(&mut self, url: &str, read: impl Fn(&Response) -> Fetched) -> Fetched {
        let Ok(url) = Url::parse(url) else {
            return Fetched::Failed;
        };
        if self.client.is_none() {
            match HttpClient::new(&api::user_agent(), self.settings.timeout, MAX_BODY) {
                Ok(c) => self.client = Some(c),
                Err(e) => {
                    logging::warn(LOG, e.kind());
                    return Fetched::Failed;
                }
            }
        }
        let Some(client) = &self.client else {
            return Fetched::Failed;
        };
        match client.get(&url) {
            Ok(r) => {
                let f = read(&r);
                if f == Fetched::Failed {
                    logging::warn(LOG, "lyrics_http_failed");
                }
                f
            }
            Err(e) => {
                logging::warn(LOG, e.kind());
                Fetched::Failed
            }
        }
    }
}

fn state_of(f: &Fetched) -> LyricsState {
    match f {
        Fetched::Synced(s) => LyricsState::Synced(Arc::from(lrc::parse(s))),
        Fetched::Plain(s) => LyricsState::Plain(Arc::from(lrc::plain_lines(s))),
        Fetched::Instrumental => LyricsState::Instrumental,
        Fetched::NotFound => LyricsState::NotFound,
        Fetched::Busy(_) | Fetched::Failed => LyricsState::Failed { retry_in: None },
    }
}

/// `base`'in %0–30'u; saatin nanosaniyesinden (ayrı bir rastgele sayı crate'i yok).
fn jitter(base: Duration) -> Duration {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    base.mul_f64(f64::from(n % 301) / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_stays_within_thirty_percent() {
        for _ in 0..100 {
            let j = jitter(Duration::from_secs(10));
            assert!(j <= Duration::from_secs(3), "{j:?}");
        }
    }

    #[test]
    fn state_of_parses_payloads() {
        match state_of(&Fetched::Synced("[00:01.00] a".into())) {
            LyricsState::Synced(l) => assert_eq!(l.len(), 1),
            s => panic!("{s:?}"),
        }
        match state_of(&Fetched::Plain("\na\nb\n".into())) {
            LyricsState::Plain(l) => assert_eq!(&*l, &["a".to_owned(), "b".to_owned()]),
            s => panic!("{s:?}"),
        }
    }
}
