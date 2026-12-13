// SPDX-License-Identifier: LicenseRef-NotchGlow
//! SMTC iş parçacığı (M-01, M-02, M-05; spike 07).
//!
//! Tek bir arka plan iş parçacığı (MTA) yöneticiyi ve oturumları tutar. Uyandırma
//! kaynakları yalnızca olaylardır, polling yoktur:
//! - SMTC olayları (WinRT iş parçacıklarında gelir) kanala bir mesaj bırakır;
//! - UI'dan gelen komutlar aynı kanaldan gelir.
//!
//! Her uyanışta kuyruk boşaltılır ve tek bir okuma yapılır (birleştirme). Sonuç
//! `Event::Present` / `Event::Withdraw` ile UI'ya gider.
//!
//! Zaman çizelgesi olayları ucuz yoldan işlenir: tarayıcılar oynatırken bunu sık gönderir
//! (ölçüm 2026-11-29: tam okumayla ~2,5 M döngü/s). Yalnızca o oturumun çizelgesi okunur;
//! süre değiştiyse (parça değişti) tam okumaya geçilir.
//!
//! Spike 07 kuralları:
//! - `SessionsChanged`'de bütün oturumlara yeniden abone olunur;
//! - `MediaPropertiesChanged` güvenilmez olduğu için her olayda özellikler yeniden okunur;
//! - kapak bu iş parçacığında çözülür (~16 ms) ve yalnızca baytlar değişince.
//!
//! Gizlilik: başlık, sanatçı ve uygulama kimliği log'a yazılmaz.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_core::logging;
use ng_core::{
    Event, EventSender, ImageHandle, MediaCommand, PlayStatus, PriorityClass, ViewState, Volume,
};
use ng_platform::com::MtaGuard;
use windows::ApplicationModel::AppInfo;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::core::{HSTRING, IUnknown, Interface};

use crate::model::{self, Caps, SeekHold, Snapshot, Timeline, WithdrawGate};
use crate::{ID, color};

/// Kapağın uzun kenarı (piksel). Açık paneldeki 64 DIP kapak 2× ölçekte de keskin kalır.
const COVER_SIDE: u32 = 128;
/// Seçici satırı ikonunun kenarı (piksel; 20 DIP ikon 2× ölçekte keskin).
const ICON_SIDE: u32 = 40;
/// Okunacak en büyük kapak dosyası; daha büyüğü atlanır (bozuk ya da beklenmedik veri).
const MAX_COVER_BYTES: u32 = 4 * 1024 * 1024;
/// İlerleme bu kadar kaydıysa yeniden gönderilir; daha azı aynı sayılır (seyrek
/// `TimelinePropertiesChanged` gereksiz yeniden çizim yapmasın).
const PROGRESS_SLACK: Duration = Duration::from_millis(1500);
/// `DateTime` (1601'den 100 ns) ile Unix zamanı arasındaki fark.
const EPOCH_DIFF_100NS: i64 = 116_444_736_000_000_000;

pub(crate) enum Msg {
    /// Oturum listesi değişti: yeniden abone ol.
    Sessions,
    /// Bir oturumun durumu ya da özellikleri değişti: tam okuma.
    Changed,
    /// Yalnızca bu oturumun zaman çizelgesi değişti.
    Timeline(u64),
    Command(MediaCommand),
    Stop,
}

/// İş parçacığını başlatır; kanalın gönderen ucunu döner.
pub(crate) fn spawn(events: EventSender) -> Option<Sender<Msg>> {
    let (tx, rx) = mpsc::channel();
    let own = tx.clone();
    std::thread::Builder::new()
        .name("ng-media".into())
        .stack_size(256 * 1024)
        .spawn(move || run(&rx, own, events))
        .ok()?;
    Some(tx)
}

fn run(rx: &Receiver<Msg>, tx: Sender<Msg>, events: EventSender) {
    let _mta = MtaGuard::enter();
    let Ok(mgr) = Manager::RequestAsync().and_then(|op| op.join()) else {
        logging::warn(ID, "smtc_unavailable");
        return;
    };
    let mut w = Worker::new(mgr, tx, events);
    if w.subscribe_manager().is_err() {
        logging::warn(ID, "smtc_subscribe_failed");
    }
    w.resync();
    w.publish();
    loop {
        // Ertelenmiş geri çekme ya da süren sarma varsa en geç o ana kadar beklenir
        // (polling değil).
        let deadline = [w.gate.deadline(), w.hold.as_ref().map(SeekHold::until)]
            .into_iter()
            .flatten()
            .min();
        let first = match deadline {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break,
            },
        };
        let Some(first) = first else {
            w.release_hold_if_due();
            w.withdraw_if_due();
            continue;
        };
        let (mut resync, mut full, mut stop) = (false, false, false);
        let mut timelines: Vec<u64> = Vec::new();
        let (mut level, mut muted, mut volume) = (None, None, false);
        for m in std::iter::once(first).chain(rx.try_iter()) {
            match m {
                Msg::Sessions => resync = true,
                Msg::Changed => full = true,
                Msg::Timeline(k) => {
                    if !timelines.contains(&k) {
                        timelines.push(k);
                    }
                }
                // Sürüklerken art arda gelir: yalnızca sonuncusu uygulanır, oturumlar
                // yeniden okunmaz.
                Msg::Command(MediaCommand::SetVolume(v)) => level = Some(v),
                Msg::Command(MediaCommand::SetMuted(m)) => muted = Some(m),
                Msg::Command(MediaCommand::ReadVolume) => volume = true,
                Msg::Command(c) => {
                    w.command(c);
                    full = true;
                }
                Msg::Stop => stop = true,
            }
        }
        if stop {
            break;
        }
        if resync {
            w.resync();
        }
        if volume || level.is_some() || muted.is_some() {
            w.volume(level, muted);
        }
        if resync || full {
            w.publish();
        } else {
            w.publish_timelines(&timelines);
        }
    }
    w.unsubscribe_all();
}

struct Tracked {
    session: Session,
    ident: usize,
    key: u64,
    /// Uygulama kimliği (yalnızca eşleme için; log'a yazılmaz).
    aumid: String,
    app: String,
    tokens: [i64; 3],
}

#[derive(Default)]
struct Cover {
    hash: u64,
    image: Option<ImageHandle>,
    accent: Option<[f32; 4]>,
}

struct Worker {
    mgr: Manager,
    tx: Sender<Msg>,
    events: EventSender,
    mgr_tokens: [i64; 2],
    tracked: Vec<Tracked>,
    next_key: u64,
    /// Kullanıcının seçicide seçtiği oturum (M-05).
    pick: Option<u64>,
    cover: Cover,
    apps: HashMap<String, String>,
    last: Option<ViewState>,
    /// Son tam okumanın anlık görüntüleri ve geçerli oturum (ucuz yol bunları günceller).
    snaps: Vec<Snapshot>,
    current: Option<u64>,
    /// Geri çekme ertelemesi (bkz. [`WithdrawGate`]).
    gate: WithdrawGate,
    /// Son sarma (bkz. [`SeekHold`]).
    hold: Option<SeekHold>,
    /// Sıradaki görünüm aynı sayılsa da gönderilir: sarmada notch hedefi kendisi çizer,
    /// oynatıcı reddederse gerçek konum geri gelmelidir.
    force: bool,
    /// Uygulama ikonları (AUMID → ikon; bulunamadıysa `None`, yeniden denenmez).
    app_icons: HashMap<String, Option<ImageHandle>>,
    /// Tarayıcı oturumlarının küçük kapağı (oturum → başlık, ikon); başlık değişince yenilenir.
    thumbs: HashMap<u64, (String, Option<ImageHandle>)>,
}

/// Bir oturum nesnesinin kimliği: `IUnknown` göstericisi (COM kimlik kuralı). Nesneler
/// `tracked` içinde tutulduğu sürece gösterici yeniden kullanılmaz.
fn ident(s: &Session) -> usize {
    s.cast::<IUnknown>().map_or(0, |u| u.as_raw() as usize)
}

impl Worker {
    fn new(mgr: Manager, tx: Sender<Msg>, events: EventSender) -> Self {
        Self {
            mgr,
            tx,
            events,
            mgr_tokens: [0; 2],
            tracked: Vec::new(),
            next_key: 1,
            pick: None,
            cover: Cover::default(),
            apps: HashMap::new(),
            last: None,
            snaps: Vec::new(),
            current: None,
            gate: WithdrawGate::default(),
            hold: None,
            force: false,
            app_icons: HashMap::new(),
            thumbs: HashMap::new(),
        }
    }

    fn subscribe_manager(&mut self) -> windows::core::Result<()> {
        let tx = self.tx.clone();
        self.mgr_tokens[0] = self
            .mgr
            .SessionsChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Sessions);
                Ok(())
            }))?;
        let tx = self.tx.clone();
        self.mgr_tokens[1] =
            self.mgr
                .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = tx.send(Msg::Changed);
                    Ok(())
                }))?;
        Ok(())
    }

    fn subscribe(&self, s: &Session, key: u64) -> [i64; 3] {
        static PROPS_SEEN: AtomicBool = AtomicBool::new(false);
        let tx = self.tx.clone();
        let a = s
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                // Spike 07'nin açık maddesi: bu olay oynatıcıya göre gelmeyebiliyor.
                if !PROPS_SEEN.swap(true, Ordering::Relaxed) {
                    logging::info(ID, "smtc_media_properties_event_seen");
                }
                let _ = tx.send(Msg::Changed);
                Ok(())
            }))
            .unwrap_or(0);
        let tx = self.tx.clone();
        let b = s
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Changed);
                Ok(())
            }))
            .unwrap_or(0);
        let tx = self.tx.clone();
        let c = s
            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Timeline(key));
                Ok(())
            }))
            .unwrap_or(0);
        [a, b, c]
    }

    fn unsubscribe(t: &Tracked) {
        let [a, b, c] = t.tokens;
        let _ = t.session.RemoveMediaPropertiesChanged(a);
        let _ = t.session.RemovePlaybackInfoChanged(b);
        let _ = t.session.RemoveTimelinePropertiesChanged(c);
    }

    fn unsubscribe_all(&mut self) {
        for t in self.tracked.drain(..) {
            Self::unsubscribe(&t);
        }
        let _ = self.mgr.RemoveSessionsChanged(self.mgr_tokens[0]);
        let _ = self.mgr.RemoveCurrentSessionChanged(self.mgr_tokens[1]);
    }

    /// Oturum listesini yeniler: yeni oturumlara abone olur, kapananların aboneliğini
    /// kaldırır. Var olanların anahtarı korunur.
    fn resync(&mut self) {
        let Ok(list) = self.mgr.GetSessions() else {
            return;
        };
        let mut next: Vec<Tracked> = Vec::new();
        for s in &list {
            let id = ident(&s);
            if let Some(i) = self.tracked.iter().position(|t| t.ident == id) {
                next.push(self.tracked.swap_remove(i));
                continue;
            }
            let key = self.next_key;
            let tokens = self.subscribe(&s, key);
            let app = self.app_name(&s);
            let aumid = s
                .SourceAppUserModelId()
                .map(|h| h.to_string_lossy())
                .unwrap_or_default();
            next.push(Tracked {
                session: s,
                ident: id,
                key,
                aumid,
                app,
                tokens,
            });
            self.next_key += 1;
        }
        for gone in self.tracked.drain(..) {
            Self::unsubscribe(&gone);
        }
        self.tracked = next;
    }

    /// Oynatıcının görünen adı (`AppInfo`), olmazsa uygulama kimliğinden türetilir.
    fn app_name(&mut self, s: &Session) -> String {
        let aumid = s.SourceAppUserModelId().unwrap_or_default();
        let key = aumid.to_string_lossy();
        if let Some(n) = self.apps.get(&key) {
            return n.clone();
        }
        let name = AppInfo::GetFromAppUserModelId(&aumid)
            .and_then(|a| a.DisplayInfo())
            .and_then(|d| d.DisplayName())
            .map(|n| n.to_string_lossy())
            .ok()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| model::app_name_from_aumid(&key));
        self.apps.insert(key, name.clone());
        name
    }

    fn snapshot(t: &Tracked, now_100ns: i64) -> Snapshot {
        let s = &t.session;
        let mut snap = Snapshot {
            key: t.key,
            app: t.app.clone(),
            rate: 1.0,
            ..Snapshot::default()
        };
        if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()) {
            let text = |r: windows::core::Result<HSTRING>| {
                r.map(|h| h.to_string_lossy()).unwrap_or_default()
            };
            snap.title = text(p.Title());
            (snap.artist, snap.album) =
                model::split_artist_album(text(p.Artist()), text(p.AlbumTitle()));
        }
        if let Ok(info) = s.GetPlaybackInfo() {
            snap.status = match info.PlaybackStatus() {
                Ok(Status::Playing) => PlayStatus::Playing,
                Ok(Status::Paused) => PlayStatus::Paused,
                _ => PlayStatus::Stopped,
            };
            if let Ok(r) = info.PlaybackRate().and_then(|r| r.Value()) {
                snap.rate = r;
            }
            if let Ok(c) = info.Controls() {
                snap.caps = Caps {
                    prev: c.IsPreviousEnabled().unwrap_or(false),
                    next: c.IsNextEnabled().unwrap_or(false),
                    toggle: c.IsPlayPauseToggleEnabled().unwrap_or(false),
                    seek: c.IsPlaybackPositionEnabled().unwrap_or(false),
                };
            }
        }
        snap.timeline = read_timeline(s, now_100ns);
        snap
    }

    /// Tam okuma: bütün oturumlar ve kapak; gösterileni seçer, değiştiyse gönderir.
    fn publish(&mut self) {
        let now_100ns = now_100ns();
        self.snaps = self
            .tracked
            .iter()
            .map(|t| Self::snapshot(t, now_100ns))
            .collect();
        self.current = self
            .mgr
            .GetCurrentSession()
            .ok()
            .and_then(|cur| self.match_current(&cur));
        self.fill_icons();
        self.emit(true, None);
    }

    /// Seçici satırlarının ikonları: uygulama ikonu; tarayıcıda oturumun kapağı (site ikonu
    /// için siteye istek gerekirdi, NF-08), yoksa tarayıcının ikonu.
    fn fill_icons(&mut self) {
        for i in 0..self.snaps.len() {
            let key = self.snaps[i].key;
            let Some(t) = self.tracked.iter().find(|t| t.key == key) else {
                continue;
            };
            let mut icon = None;
            if model::is_browser(&t.aumid) {
                let title = &self.snaps[i].title;
                icon = match self.thumbs.get(&key) {
                    Some((cached, img)) if cached == title => img.clone(),
                    _ => {
                        let img = read_thumbnail(&t.session).and_then(|b| small(&b));
                        self.thumbs.insert(key, (title.clone(), img.clone()));
                        img
                    }
                };
            }
            if icon.is_none() {
                let aumid = t.aumid.clone();
                icon = self
                    .app_icons
                    .entry(aumid)
                    .or_insert_with_key(|a| {
                        ng_platform::app_icon::for_aumid(a, ICON_SIDE).map(|p| ImageHandle {
                            width: p.width,
                            height: p.height,
                            pixels: Arc::from(p.pixels),
                        })
                    })
                    .clone();
            }
            self.snaps[i].icon = icon;
        }
        let keys: Vec<u64> = self.tracked.iter().map(|t| t.key).collect();
        self.thumbs.retain(|k, _| keys.contains(k));
    }

    /// Geçerli oturumun anahtarı: önce nesne kimliği, sonra uygulama kimliği ve başlık
    /// (`model::match_current`).
    fn match_current(&self, cur: &Session) -> Option<u64> {
        let id = ident(cur);
        if let Some(t) = self.tracked.iter().find(|t| t.ident == id) {
            return Some(t.key);
        }
        let aumid = cur.SourceAppUserModelId().ok()?.to_string_lossy();
        let title = cur
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.join())
            .and_then(|p| p.Title())
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let candidates: Vec<(u64, &str, &str)> = self
            .tracked
            .iter()
            .map(|t| {
                let title = self
                    .snaps
                    .iter()
                    .find(|s| s.key == t.key)
                    .map_or("", |s| s.title.as_str());
                (t.key, t.aumid.as_str(), title)
            })
            .collect();
        model::match_current(&candidates, &aumid, &title)
    }

    /// Ucuz yol: yalnızca olayın geldiği oturumların zaman çizelgesi okunur. Gösterilen
    /// oturum aralarında değilse görünüm değişmez (seçici satırı çizelgeyi göstermez).
    /// Süre değiştiyse parça değişmiştir: tam okuma.
    fn publish_timelines(&mut self, keys: &[u64]) {
        let now_100ns = now_100ns();
        for &k in keys {
            let Some(t) = self.tracked.iter().find(|t| t.key == k) else {
                continue;
            };
            let tl = read_timeline(&t.session, now_100ns);
            let Some(s) = self.snaps.iter_mut().find(|s| s.key == k) else {
                return self.publish();
            };
            if tl.map(|x| x.duration) != s.timeline.map(|x| x.duration) {
                return self.publish();
            }
            s.timeline = tl;
        }
        self.emit(false, Some(keys));
    }

    /// Seçer, (tam okumada) kapağı yeniler, görünümü kurar ve değiştiyse gönderir.
    /// `only`: yalnızca bu oturumlardan biri gösteriliyorsa görünüm yeniden kurulur.
    /// Sarma süresi dolduysa oturumun gerçek konumu yeniden okunur.
    fn release_hold_if_due(&mut self) {
        let now = Instant::now();
        if self.hold.as_ref().is_some_and(|h| now >= h.until())
            && let Some(h) = self.hold.take()
        {
            self.publish_timelines(&[h.key]);
        }
    }

    /// Ertelenen geri çekmenin süresi dolduysa gönderir.
    fn withdraw_if_due(&mut self) {
        if self.gate.due(Instant::now()) && self.last.take().is_some() {
            logging::info(ID, "media_withdraw_sent");
            let _ = self.events.send(Event::Withdraw { module: ID });
            self.cover = Cover::default();
        }
    }

    fn emit(&mut self, read_cover: bool, only: Option<&[u64]>) {
        let now = Instant::now();
        if self
            .pick
            .is_some_and(|k| !self.snaps.iter().any(|s| s.key == k))
        {
            self.pick = None;
        }
        let Some(chosen) = model::choose(&self.snaps, self.current, self.pick) else {
            if self.last.is_some() {
                if self.gate.empty(now) {
                    logging::info(ID, "media_withdraw_deferred");
                }
            } else {
                self.cover = Cover::default();
            }
            return;
        };
        self.gate.present();
        if only.is_some_and(|keys| !keys.contains(&self.snaps[chosen].key)) {
            return;
        }
        if read_cover {
            let snaps = std::mem::take(&mut self.snaps);
            self.refresh_cover(chosen, &snaps);
            self.snaps = snaps;
        }
        let mut view = model::view(
            &self.snaps,
            chosen,
            self.cover.image.clone(),
            self.cover.accent,
            now,
        );
        if self.hold.as_ref().is_some_and(|h| now >= h.until()) {
            self.hold = None;
        }
        if let (Some(h), Some(p)) = (&self.hold, view.progress) {
            let s = &self.snaps[chosen];
            view.progress = Some(h.apply(s.key, &s.title, p, now));
        }
        let force = std::mem::take(&mut self.force);
        if !force && self.last.as_ref().is_some_and(|l| same(l, &view, now)) {
            return;
        }
        self.last = Some(view.clone());
        let _ = self.events.send(Event::Present {
            module: ID,
            class: PriorityClass::Media,
            view: Box::new(view),
        });
    }

    /// Kapağı okur; baytlar değişmediyse aynı `Arc` kalır (UI yeniden yüklemez).
    fn refresh_cover(&mut self, chosen: usize, snaps: &[Snapshot]) {
        let key = snaps[chosen].key;
        let Some(t) = self.tracked.iter().find(|t| t.key == key) else {
            return;
        };
        let Some(bytes) = read_thumbnail(&t.session) else {
            self.cover = Cover::default();
            return;
        };
        let hash = model::bytes_hash(&bytes);
        if hash == self.cover.hash && self.cover.image.is_some() {
            return;
        }
        match ng_render::image::decode(&bytes, COVER_SIDE) {
            Ok(d) => {
                let accent = color::dominant(&d.pixels, d.width, d.height);
                self.cover = Cover {
                    hash,
                    image: Some(ImageHandle {
                        width: d.width,
                        height: d.height,
                        pixels: Arc::from(d.pixels),
                    }),
                    accent,
                };
            }
            Err(_) => {
                logging::warn(ID, "cover_decode_failed");
                self.cover = Cover {
                    hash,
                    ..Cover::default()
                };
            }
        }
    }

    /// Notch'ta gösterilen oturum.
    fn shown(&self) -> Option<&Tracked> {
        let key = self
            .last
            .as_ref()?
            .media()?
            .sessions
            .iter()
            .find(|s| s.active)?
            .key;
        self.tracked.iter().find(|t| t.key == key)
    }

    /// Gösterilen oturum için sarma kaydı.
    fn hold_for(&self, target: Duration) -> Option<SeekHold> {
        let key = self.shown()?.key;
        let s = self.snaps.iter().find(|s| s.key == key)?;
        let duration = s.timeline?.duration;
        Some(SeekHold {
            key,
            title: s.title.clone(),
            duration,
            target: target.min(duration),
            at: Instant::now(),
        })
    }

    /// Gösterilen oynatıcının ses düzeyini ayarlar (verildiyse) ve sonucu bildirir.
    fn volume(&self, level: Option<u8>, muted: Option<bool>) {
        let s = self
            .shown()
            .map(|t| ng_platform::audio::AppSessions::find(&t.aumid));
        if let Some(s) = &s {
            if let Some(p) = level {
                s.set_level(f32::from(p.min(100)) / 100.0);
                s.set_muted(false);
            }
            if let Some(m) = muted {
                s.set_muted(m);
            }
        }
        let volume = s.and_then(|s| s.get()).map(|v| Volume {
            percent: (v.level.clamp(0.0, 1.0) * 100.0).round() as u8,
            muted: v.muted,
        });
        if volume.is_none() {
            logging::info(ID, "volume_session_missing");
        }
        let _ = self.events.send(Event::Volume { module: ID, volume });
    }

    fn command(&mut self, c: MediaCommand) {
        if let MediaCommand::Select(key) = c {
            self.pick = Some(key);
            return;
        }
        match c {
            MediaCommand::Seek(pos) => {
                self.hold = self.hold_for(pos);
                self.force = true;
            }
            // Başa sarıp atlayabilir: önceki sarmanın hedefi artık beklenmez.
            MediaCommand::Previous | MediaCommand::Next => self.hold = None,
            _ => {}
        }
        let Some(t) = self.shown() else {
            return;
        };
        let s = &t.session;
        let ok = match c {
            MediaCommand::TogglePlay => s.TryTogglePlayPauseAsync().and_then(|o| o.join()),
            MediaCommand::Next => s.TrySkipNextAsync().and_then(|o| o.join()),
            MediaCommand::Previous => {
                let view = self.last.as_ref();
                let position = view
                    .and_then(|v| v.progress)
                    .map(|p| p.position_at(Instant::now()));
                let can_seek = view.and_then(|v| v.media()).is_some_and(|m| m.can_seek);
                let start = s
                    .GetTimelineProperties()
                    .and_then(|t| t.StartTime())
                    .map_or(0, |t| t.Duration);
                let mut r = Ok(true);
                for step in model::previous_plan(position, can_seek) {
                    r = match step {
                        model::PrevStep::SeekStart => s
                            .TryChangePlaybackPositionAsync(start)
                            .and_then(|o| o.join()),
                        model::PrevStep::Skip => s.TrySkipPreviousAsync().and_then(|o| o.join()),
                    };
                    if !matches!(r, Ok(true)) {
                        break;
                    }
                }
                r
            }
            MediaCommand::Seek(pos) => {
                let start = s
                    .GetTimelineProperties()
                    .and_then(|t| t.StartTime())
                    .map_or(0, |t| t.Duration);
                let ticks = start + i64::try_from(pos.as_nanos() / 100).unwrap_or(i64::MAX);
                s.TryChangePlaybackPositionAsync(ticks)
                    .and_then(|o| o.join())
            }
            MediaCommand::Select(_)
            | MediaCommand::ReadVolume
            | MediaCommand::SetVolume(_)
            | MediaCommand::SetMuted(_) => Ok(true),
        };
        if !matches!(ok, Ok(true)) {
            logging::info(ID, "smtc_command_refused");
            if matches!(c, MediaCommand::Seek(_)) {
                self.hold = None;
            }
        }
    }
}

/// Oturumun zaman çizelgesi; süre bilinmiyorsa `None`.
fn read_timeline(s: &Session, now_100ns: i64) -> Option<Timeline> {
    let tl = s.GetTimelineProperties().ok()?;
    let ticks = |r: windows::core::Result<windows::Foundation::TimeSpan>| {
        r.map(|t| t.Duration).unwrap_or(0)
    };
    let (start, end, pos) = (
        ticks(tl.StartTime()),
        ticks(tl.EndTime()),
        ticks(tl.Position()),
    );
    let updated = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
    (end > start).then(|| Timeline {
        position: dur_100ns(pos - start),
        duration: dur_100ns(end - start),
        updated_ago: if updated > 0 {
            dur_100ns(now_100ns - updated)
        } else {
            Duration::ZERO
        },
    })
}

/// Kapak baytları (güvenli WinRT akışı; WIC çözme `ng_render::image::decode`'da).
/// Küçük kapak (seçici satırı ikonu).
fn small(bytes: &[u8]) -> Option<ImageHandle> {
    let d = ng_render::image::decode(bytes, ICON_SIDE).ok()?;
    Some(ImageHandle {
        width: d.width,
        height: d.height,
        pixels: Arc::from(d.pixels),
    })
}

fn read_thumbnail(s: &Session) -> Option<Vec<u8>> {
    let props = s
        .TryGetMediaPropertiesAsync()
        .and_then(|op| op.join())
        .ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok()?;
    if size == 0 || size > MAX_COVER_BYTES {
        return None;
    }
    let buf = Buffer::Create(size).ok()?;
    let read = stream
        .ReadAsync(&buf, size, InputStreamOptions::None)
        .ok()?
        .join()
        .ok()?;
    let n = read.Length().ok()? as usize;
    let reader = DataReader::FromBuffer(&read).ok()?;
    let mut bytes = vec![0u8; n];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// Aynı görünüm mü: ilerleme dışında eşit ve ilerleme `PROGRESS_SLACK` içinde.
fn same(a: &ViewState, b: &ViewState, now: Instant) -> bool {
    let strip = |v: &ViewState| ViewState {
        progress: None,
        ..v.clone()
    };
    let close = match (a.progress, b.progress) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            x.duration == y.duration
                && x.rate == y.rate
                && x.position_at(now).abs_diff(y.position_at(now)) < PROGRESS_SLACK
        }
        _ => false,
    };
    close && strip(a) == strip(b)
}

fn dur_100ns(t: i64) -> Duration {
    Duration::from_nanos(u64::try_from(t).unwrap_or(0).saturating_mul(100))
}

fn now_100ns() -> i64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(unix.as_nanos() / 100).unwrap_or(0) + EPOCH_DIFF_100NS
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::Progress;

    #[test]
    fn epoch_conversion() {
        // 1970-01-01 = 116444736000000000 (100 ns, 1601'den).
        assert!(now_100ns() > EPOCH_DIFF_100NS);
        assert_eq!(dur_100ns(10_000_000), Duration::from_secs(1));
        assert_eq!(dur_100ns(-5), Duration::ZERO);
    }

    #[test]
    fn small_progress_drift_is_not_a_change() {
        let now = Instant::now();
        let p = Progress {
            position: Duration::from_secs(10),
            at: now,
            duration: Duration::from_secs(100),
            rate: 1.0,
        };
        let a = ViewState {
            progress: Some(p),
            ..ViewState::default()
        };
        let b = ViewState {
            progress: Some(Progress {
                position: Duration::from_millis(10_500),
                ..p
            }),
            ..ViewState::default()
        };
        assert!(same(&a, &b, now));
        let seeked = ViewState {
            progress: Some(Progress {
                position: Duration::from_secs(40),
                ..p
            }),
            ..ViewState::default()
        };
        assert!(!same(&a, &seeked, now));
        let paused = ViewState {
            progress: Some(Progress { rate: 0.0, ..p }),
            ..ViewState::default()
        };
        assert!(!same(&a, &paused, now));
        let titled = ViewState {
            primary: "x".into(),
            ..a.clone()
        };
        assert!(!same(&a, &titled, now));
    }
}
