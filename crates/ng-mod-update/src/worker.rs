// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güncelleme iş parçacığı: denetim, indirme, doğrulama.
//!
//! Kendiliğinden denetim günde birdir. İş parçacığı sıradaki denetime kadar tek bir
//! bekleme yapar (polling yok); `TimerRegistry` kullanılmaz, çünkü o yalnızca modül
//! ekrandayken çalışır (NF-04, ADR 0018). Uyku süresi beklemeye sayılmayabilir: denetim
//! o kadar gecikir.

use std::fs::{self, File};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_core::{Event, EventSender, UpdateStatus, logging};
use ng_platform::http::{HttpClient, Url};

use crate::feed::{self, Candidate};
use crate::install::{self, MAX_EXE};
use crate::manifest::{self, Manifest, exe_name};
use crate::store::{Pending, Record};
use crate::{ID, Settings};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Başarısız denetimden sonra yeniden deneme.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// Açılışta gecikmiş denetim bu kadar bekler: açılış yavaşlamasın, ağ hazır olsun.
const STARTUP_DELAY: Duration = Duration::from_secs(20);
const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_FEED: usize = 2 * 1024 * 1024;
pub(crate) const USER_AGENT: &str = concat!(
    "NotchGlow/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Mustafayildiiz/notchglow)"
);

/// İndirilebilecek, bildirimi doğrulanmış sürüm.
#[derive(Clone)]
struct Found {
    candidate: Candidate,
    manifest: Manifest,
    /// Bildirim dosyasının kendisi; indirilen exe'nin yanına yazılır.
    signature: Vec<u8>,
}

pub(crate) enum Msg {
    /// Kendiliğinden denetim açıldı ya da kapandı; açılınca gecikmiş denetim hemen yapılır.
    SetAuto(bool),
    /// Beta kanalı değişti; sıradaki denetimde geçerlidir.
    SetBeta(bool),
    Check,
    Download,
    Stop,
}

pub(crate) fn spawn(events: EventSender, settings: Settings) -> Option<Sender<Msg>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("ng-update".into())
        .spawn(move || run(&rx, &mut Worker::new(events, settings)))
        .ok()?;
    Some(tx)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Açılışta ilk kendiliğinden denetime kalan süre. Kayıt gelecekteyse (saat geri alınmış)
/// denetim gecikmiş sayılır.
fn first_wait(last_check: u64, now: u64) -> Duration {
    let left = match now.checked_sub(last_check) {
        Some(since) => DAY.saturating_sub(Duration::from_secs(since)),
        None => Duration::ZERO,
    };
    left.max(STARTUP_DELAY)
}

fn run(rx: &Receiver<Msg>, w: &mut Worker) {
    // Süre değil an tutulur: elle yapılan komutlar sıradaki denetimi ötelemesin.
    let mut due = Instant::now() + first_wait(w.settings.store.load().last_check, now());
    loop {
        let msg = if w.settings.auto {
            match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };
        match msg {
            // Zamanı gelen denetim yeni sürümü arka planda indirir.
            None => due = Instant::now() + if w.check(true) { DAY } else { RETRY },
            Some(Msg::Check) => {
                if w.check(false) {
                    due = Instant::now() + DAY;
                }
            }
            Some(Msg::Download) => w.download(),
            Some(Msg::SetAuto(on)) => w.settings.auto = on,
            Some(Msg::SetBeta(on)) => w.settings.beta = on,
            Some(Msg::Stop) => return,
        }
    }
}

pub(crate) struct Worker {
    events: EventSender,
    settings: Settings,
    /// Son denetimde bulunan, henüz indirilmemiş sürüm ve doğrulanmış bildirimi.
    found: Option<Found>,
    /// Bu oturumda indirilip doğrulanmış sürüm.
    ready: Option<String>,
}

impl Worker {
    pub(crate) fn new(events: EventSender, settings: Settings) -> Self {
        Self {
            events,
            settings,
            found: None,
            ready: None,
        }
    }

    fn report(&self, status: UpdateStatus) {
        // Alıcı kapanmışsa uygulama kapanıyordur.
        let _ = self.events.send(Event::Update(status));
    }

    /// Hata durumu. Hazır bir sürüm varken sonraki bir hata onu gizlemez.
    fn fail(&self, kind: &'static str) {
        logging::warn(ID, kind);
        self.report(match &self.ready {
            Some(v) => UpdateStatus::Ready {
                version: v.clone(),
                announce: false,
            },
            None => UpdateStatus::Failed,
        });
    }

    /// Denetler; `fetch` ise yeni sürümü indirir. Başarılıysa `true`.
    pub(crate) fn check(&mut self, fetch: bool) -> bool {
        self.report(UpdateStatus::Checking);
        match self.look() {
            Ok(found) => {
                let mut record = self.settings.store.load();
                record.last_check = now();
                self.save(&record);
                self.found = found;
                match &self.found {
                    None => {
                        logging::info(ID, "up_to_date");
                        match &self.ready {
                            Some(v) => self.report(UpdateStatus::Ready {
                                version: v.clone(),
                                announce: false,
                            }),
                            None => self.report(UpdateStatus::Current),
                        }
                    }
                    Some(f) => {
                        logging::info(ID, "new_version");
                        let version = f.candidate.version.to_string();
                        if self.ready.as_deref() == Some(version.as_str()) || self.downloaded() {
                            self.finish(version);
                        } else if fetch {
                            self.download();
                        } else {
                            self.report(UpdateStatus::Available { version });
                        }
                    }
                }
                true
            }
            Err(kind) => {
                self.fail(kind);
                false
            }
        }
    }

    fn look(&self) -> Result<Option<Found>, &'static str> {
        let source = &self.settings.source;
        let list = fetch(&source.list_url, MAX_FEED)?;
        let Some(c) = feed::newest(&list, &self.settings.current, self.settings.beta, source)?
        else {
            return Ok(None);
        };
        let sig = fetch_url(&c.signature, manifest::MAX_LEN)?;
        let m = Manifest::verify(&sig, &self.settings.public)?;
        // Etiket imzasızdır: imzalı sürüm etiketle aynı olmalı (eski exe yeni gibi sunulamaz).
        if m.version != c.version {
            return Err("version_mismatch");
        }
        if m.size > MAX_EXE {
            return Err("exe_too_large");
        }
        Ok(Some(Found {
            candidate: c,
            manifest: m,
            signature: sig,
        }))
    }

    /// Bulunan sürüm bu exe için daha önce indirilmiş ve hâlâ geçerli mi.
    fn downloaded(&self) -> bool {
        let Some(Found { candidate: c, .. }) = &self.found else {
            return false;
        };
        self.settings
            .store
            .load()
            .pending
            .is_some_and(|p| p.version == c.version.as_str() && p.target == self.settings.target)
            && install::verified(&self.settings.store, &c.version, &self.settings.public).is_ok()
    }

    pub(crate) fn download(&mut self) {
        let Some(Found {
            candidate: c,
            manifest: m,
            signature: sig,
        }) = self.found.clone()
        else {
            // İndirilecek sürüm yok: önce denetle.
            self.check(true);
            return;
        };
        self.report(UpdateStatus::Downloading { percent: 0 });
        match self.fetch_exe(&c, &m, &sig) {
            Ok(()) => {
                logging::info(ID, "downloaded");
                self.finish(c.version.to_string());
            }
            Err(kind) => self.fail(kind),
        }
    }

    fn fetch_exe(&self, c: &Candidate, m: &Manifest, sig: &[u8]) -> Result<(), &'static str> {
        let store = &self.settings.store;
        if !install::writable(&self.settings.target) {
            return Err("target_not_writable");
        }
        fs::create_dir_all(store.dir()).map_err(|_| "store_dir")?;
        let name = exe_name(&c.version);
        let part = store.exe_path(&format!("{name}.part"));
        let result = (|| {
            let mut file = File::create(&part).map_err(|_| "store_write")?;
            let client = client(usize::try_from(m.size).map_err(|_| "exe_too_large")?)?;
            let mut shown = 0u8;
            let status = client
                .download(&c.exe, &mut file, &mut |done, _| {
                    // Yalnızca tam yüzde değişince olay: arayüz boşuna uyanmasın.
                    let percent = (done.saturating_mul(100) / m.size.max(1)).min(100) as u8;
                    if percent != shown {
                        shown = percent;
                        self.report(UpdateStatus::Downloading { percent });
                    }
                })
                .map_err(|e| e.kind())?;
            if status != 200 {
                return Err("download_status");
            }
            file.sync_all().map_err(|_| "store_write")?;
            drop(file);
            let exe = fs::read(&part).map_err(|_| "exe_missing")?;
            m.matches(&exe)?;
            fs::rename(&part, store.exe_path(&name)).map_err(|_| "store_write")?;
            fs::write(store.signature_path(&name), sig).map_err(|_| "store_write")
        })();
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }

    /// Doğrulanmış sürümü uygulanacak diye kaydeder ve bildirir.
    fn finish(&mut self, version: String) {
        let mut record = self.settings.store.load();
        let announce = record.notified != version;
        record.notified.clone_from(&version);
        record.pending = Some(Pending {
            version: version.clone(),
            target: self.settings.target.clone(),
        });
        if !self.save(&record) {
            self.fail("store_write");
            return;
        }
        self.settings.store.clean();
        self.ready = Some(version.clone());
        self.report(UpdateStatus::Ready { version, announce });
    }

    fn save(&self, record: &Record) -> bool {
        match self.settings.store.save(record) {
            Ok(()) => true,
            Err(kind) => {
                logging::warn(ID, kind);
                false
            }
        }
    }
}

fn client(max_body: usize) -> Result<HttpClient, &'static str> {
    HttpClient::new(USER_AGENT, TIMEOUT, max_body).map_err(|e| e.kind())
}

fn fetch(url: &str, max: usize) -> Result<Vec<u8>, &'static str> {
    fetch_url(&Url::parse(url).map_err(|e| e.kind())?, max)
}

fn fetch_url(url: &Url, max: usize) -> Result<Vec<u8>, &'static str> {
    let r = client(max)?.get(url).map_err(|e| e.kind())?;
    if r.status != 200 {
        return Err("http_status");
    }
    Ok(r.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_check_waits_until_a_day_has_passed() {
        let day = DAY.as_secs();
        assert_eq!(first_wait(0, 10 * day), STARTUP_DELAY);
        assert_eq!(
            first_wait(10 * day, 10 * day + 60),
            DAY - Duration::from_secs(60)
        );
        assert_eq!(first_wait(10 * day, 11 * day), STARTUP_DELAY);
        assert_eq!(first_wait(11 * day, 10 * day), STARTUP_DELAY, "saat geri");
    }
}
