// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Takvim yenileme iş parçacığı (C-01, C-03, ADR 0029).
//!
//! Tek arka plan iş parçacığı. Açılışta önbellekten hemen yayın yapar (çevrimdışı da
//! etkinlikler görünür), sonra kaynakları indirir. Başarılı turdan `interval` sonra,
//! başarısız turdan `retry` sonra yeniden dener; uyandırma yalnızca bu tek zamanlayıcı ya da
//! "şimdi yenile" iletisidir, polling yoktur (NF-04).
//!
//! Gizlilik: adresler ve etkinlik başlıkları günlüğe yazılmaz.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

use ng_core::logging;
use ng_platform::http::{HttpClient, Url};

use crate::Calendar;
use crate::source::{self, Cache};

const LOG: &str = "calendar";

#[derive(Debug, Clone)]
pub struct Settings {
    /// Kullanıcının yazdığı adresler (`https://` ya da `webcal://`).
    pub sources: Vec<String>,
    /// Disk önbelleği; `None` ise yalnızca bellek.
    pub cache_dir: Option<PathBuf>,
    pub timeout: Duration,
    /// Başarılı yenilemeden sonraki bekleme.
    pub interval: Duration,
    /// Başarısız yenilemeden sonraki bekleme.
    pub retry: Duration,
    /// Yalnızca testler: düz `http://` adreslerine izin verir.
    pub allow_http: bool,
}

impl Settings {
    pub fn product(sources: Vec<String>) -> Self {
        Self {
            sources,
            cache_dir: ng_core::config::local_dir().map(|d| d.join("cache").join("calendar")),
            timeout: Duration::from_secs(15),
            interval: Duration::from_secs(30 * 60),
            retry: Duration::from_secs(5 * 60),
            allow_http: false,
        }
    }
}

/// Her yayında gelen durum: okunabilen takvimler ve son turda başarısız kaynak sayısı.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub calendars: Vec<Calendar>,
    /// Son turda çözülemeyen ya da indirilemeyen kaynak sayısı (önbellekteki eski veri yine de
    /// `calendars` içindedir).
    pub failed: usize,
    /// En az bir kaynak ağdan güncellendi.
    pub fresh: bool,
    /// Her kaynağın durumu (ayar sırasıyla).
    pub sources: Vec<SourceInfo>,
}

/// Bir kaynağın durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceInfo {
    /// Son yenileme başarılı (adres çözülmüş ve indirilmiş).
    pub ok: bool,
    /// Son başarılı indirmenin (ya da önbellek dosyasının) zamanı.
    pub updated: Option<SystemTime>,
}

enum Msg {
    Refresh,
    Stop,
}

/// Çalışan iş parçacığı; bırakılınca durur.
pub struct Feed {
    tx: Sender<Msg>,
}

impl Feed {
    /// `on_update` iş parçacığında çağrılır; çağıran kendi kuyruğuna aktarmalıdır.
    pub fn spawn(
        settings: Settings,
        on_update: impl Fn(Snapshot) + Send + 'static,
    ) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("ng-calendar".into())
            .stack_size(256 * 1024)
            .spawn(move || run(&rx, &settings, &on_update))
            .ok()?;
        Some(Self { tx })
    }

    /// Hemen yenile (ayarlarda "Şimdi yenile").
    pub fn refresh(&self) {
        let _ = self.tx.send(Msg::Refresh);
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

fn run(rx: &mpsc::Receiver<Msg>, s: &Settings, on_update: &dyn Fn(Snapshot)) {
    let urls: Vec<Option<Url>> = s
        .sources
        .iter()
        .map(|t| source::parse(t, s.allow_http))
        .collect();
    let cache = s.cache_dir.clone().map(Cache::new);
    let mut calendars: Vec<Option<Calendar>> = vec![None; urls.len()];
    // Son turda indirilemeyen ya da çözülemeyen kaynaklar.
    let mut bad: Vec<bool> = urls.iter().map(Option::is_none).collect();
    let mut updated: Vec<Option<SystemTime>> = vec![None; urls.len()];
    // Açılışta önbellek: ağ beklemeden etkinlikler görünsün.
    let mut any_cached = false;
    for (i, u) in urls.iter().enumerate() {
        if let (Some(u), Some(c)) = (u, &cache)
            && let Some((text, at)) = c.get(source::key(u))
        {
            calendars[i] = Some(Calendar::parse(&text));
            updated[i] = Some(at);
            any_cached = true;
        }
    }
    if any_cached {
        on_update(snapshot(&calendars, &bad, &updated, false));
    }
    if urls.iter().all(Option::is_none) {
        // Hiç geçerli adres yok: bir kez bildir, sonra yalnızca durdurulmayı bekle.
        on_update(snapshot(&calendars, &bad, &updated, false));
        while let Ok(m) = rx.recv() {
            if matches!(m, Msg::Stop) {
                return;
            }
        }
        return;
    }
    // İstemci bu iş parçacığına bağlıdır; ilk turda kurulur.
    let client = HttpClient::new(
        concat!("NotchGlow/", env!("CARGO_PKG_VERSION")),
        s.timeout,
        source::MAX_BODY,
    )
    .ok();
    let mut next = Instant::now();
    loop {
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Msg::Refresh) | Err(RecvTimeoutError::Timeout) => {}
        }
        // Aynı anda biriken yenileme istekleri tek turda karşılanır.
        while let Ok(m) = rx.try_recv() {
            if matches!(m, Msg::Stop) {
                return;
            }
        }
        let mut fresh = false;
        for (i, u) in urls.iter().enumerate() {
            let (Some(u), Some(client)) = (u, &client) else {
                bad[i] = true;
                continue;
            };
            match source::fetch(client, u) {
                Ok(text) => {
                    if let Some(c) = &cache {
                        let _ = c.put(source::key(u), &text);
                    }
                    calendars[i] = Some(Calendar::parse(&text));
                    bad[i] = false;
                    updated[i] = Some(SystemTime::now());
                    fresh = true;
                }
                Err(e) => {
                    logging::warn(LOG, e.kind());
                    bad[i] = true;
                }
            }
        }
        on_update(snapshot(&calendars, &bad, &updated, fresh));
        next = Instant::now()
            + if bad.iter().any(|b| *b) {
                s.retry
            } else {
                s.interval
            };
    }
}

fn snapshot(
    cals: &[Option<Calendar>],
    bad: &[bool],
    updated: &[Option<SystemTime>],
    fresh: bool,
) -> Snapshot {
    Snapshot {
        calendars: cals.iter().flatten().cloned().collect(),
        failed: bad.iter().filter(|b| **b).count(),
        fresh,
        sources: bad
            .iter()
            .zip(updated)
            .map(|(b, u)| SourceInfo {
                ok: !*b,
                updated: *u,
            })
            .collect(),
    }
}
