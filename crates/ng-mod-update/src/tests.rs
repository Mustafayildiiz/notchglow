// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uçtan uca: yerel bir HTTP sunucusundan denetle, indir, doğrula, uygula.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use ng_core::{Event, EventBus, UpdateStatus, Waker};
use ng_platform::crypto;

use super::*;
use crate::manifest::{self, Manifest, exe_name};
use crate::worker::Worker;

struct NoWake;
impl Waker for NoWake {
    fn wake(&self) {}
}

type Files = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

fn serve() -> (String, Files) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!(
        "http://127.0.0.1:{}/",
        listener.local_addr().unwrap().port()
    );
    let files: Files = Arc::default();
    let shared = Arc::clone(&files);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let path = first.split(' ').nth(1).unwrap_or("/").to_owned();
            let body = shared
                .lock()
                .unwrap()
                .iter()
                .find(|(p, _)| path.ends_with(p.as_str()))
                .map(|(_, b)| b.clone());
            let (status, body) = match body {
                Some(b) => ("200 OK", b),
                None => ("404 Not Found", Vec::new()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (base, files)
}

struct Fixture {
    worker: Worker,
    bus: EventBus,
    settings: Settings,
    files: Files,
}

impl Fixture {
    fn seen(&self) -> Vec<UpdateStatus> {
        let mut out = Vec::new();
        self.bus.drain(|e| {
            if let Event::Update(s) = e {
                out.push(s);
            }
        });
        out
    }

    fn set(&self, path: &str, body: Vec<u8>) {
        let mut f = self.files.lock().unwrap();
        f.retain(|(p, _)| p != path);
        f.push((path.to_owned(), body));
    }
}

const NEW: &str = "0.1.0-alpha.2";

fn fixture(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("ng-update-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let target = root.join("NotchGlow.exe");
    fs::create_dir_all(&root).unwrap();
    fs::write(&target, b"eski").unwrap();
    let (base, files) = serve();
    let (public, private) = crypto::generate_p256().unwrap();
    let settings = Settings {
        source: Source {
            list_url: format!("{base}releases"),
            download_prefix: base.clone(),
        },
        public,
        store: Store::new(root.join("update")),
        current: Version::parse("0.1.0-alpha.1").unwrap(),
        target,
        auto: false,
        beta: false,
    };
    let bus = EventBus::new(Box::new(NoWake));
    let f = Fixture {
        worker: Worker::new(bus.sender(), settings.clone()),
        bus,
        settings,
        files,
    };
    let v = Version::parse(NEW).unwrap();
    let exe = vec![7u8; 200_000];
    let file = exe_name(&v);
    let list = format!(
        r#"[{{"tag_name":"v{NEW}","prerelease":true,"assets":[
          {{"name":"{file}","browser_download_url":"{base}dl/{file}"}},
          {{"name":"{file}.sig","browser_download_url":"{base}dl/{file}.sig"}}]}}]"#
    );
    let sig = Manifest::of(v, &exe).unwrap().sign(&private).unwrap();
    f.set("releases", list.into_bytes());
    f.set(&format!("dl/{file}.sig"), sig.into_bytes());
    f.set(&format!("dl/{file}"), exe);
    f
}

#[test]
fn checks_downloads_and_applies() {
    let mut f = fixture("ok");
    assert!(f.worker.check(false));
    let version = NEW.to_owned();
    assert_eq!(
        f.seen(),
        vec![
            UpdateStatus::Checking,
            UpdateStatus::Available {
                version: version.clone()
            }
        ]
    );
    f.worker.download();
    let seen = f.seen();
    assert_eq!(seen[0], UpdateStatus::Downloading { percent: 0 });
    assert!(seen.contains(&UpdateStatus::Downloading { percent: 100 }));
    assert!(seen.len() <= 103, "yüzde başına en fazla bir olay");
    assert_eq!(
        seen.last(),
        Some(&UpdateStatus::Ready {
            version: version.clone(),
            announce: true
        })
    );
    // Yeniden denetim indirmeden Hazır der ve bildirimi yinelemez.
    assert!(f.worker.check(true));
    assert_eq!(
        f.seen(),
        vec![
            UpdateStatus::Checking,
            UpdateStatus::Ready {
                version: version.clone(),
                announce: false
            }
        ]
    );
    // Hazırken sunucu hata verirse sürüm gizlenmez.
    f.files.lock().unwrap().clear();
    assert!(!f.worker.check(true));
    assert_eq!(
        f.seen().last(),
        Some(&UpdateStatus::Ready {
            version,
            announce: false
        })
    );
    assert_eq!(f.settings.apply_pending(), Ok(true));
    assert_eq!(fs::read(&f.settings.target).unwrap(), vec![7u8; 200_000]);
}

#[test]
fn tampered_downloads_are_refused() {
    let mut f = fixture("tamper");
    let file = exe_name(&Version::parse(NEW).unwrap());
    f.set(&format!("dl/{file}"), vec![8u8; 200_000]);
    assert!(f.worker.check(true));
    assert_eq!(f.seen().last(), Some(&UpdateStatus::Failed));
    assert!(f.settings.store.load().pending.is_none());
    assert!(!f.settings.store.exe_path(&file).exists());
    assert_eq!(f.settings.apply_pending(), Ok(false));
}

#[test]
fn foreign_signatures_are_refused() {
    let mut f = fixture("foreign");
    f.worker = {
        let mut other = f.settings.clone();
        other.public = crypto::generate_p256().unwrap().0;
        Worker::new(f.bus.sender(), other)
    };
    assert!(!f.worker.check(true));
    assert_eq!(f.seen(), vec![UpdateStatus::Checking, UpdateStatus::Failed]);
}

/// Elle uçtan uca deneme için sahte yayın üretir: `NG_FIXTURE_EXE` exe'sini `NG_FIXTURE_DIR`
/// altına `NG_FIXTURE_VERSION` sürümü olarak imzalar; sınama anahtarı bir kez üretilir ve
/// yalnızca açık yarısı yazılır. `NG_FIXTURE_URL` sunucunun taban adresidir.
#[test]
#[ignore = "elle uçtan uca deneme"]
fn make_fixture() {
    let var = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n} gerekli"));
    let dir = std::path::PathBuf::from(var("NG_FIXTURE_DIR"));
    let base = var("NG_FIXTURE_URL");
    let v = Version::parse(&var("NG_FIXTURE_VERSION")).unwrap();
    let exe = fs::read(var("NG_FIXTURE_EXE")).unwrap();
    let (public, private) = crypto::generate_p256().unwrap();
    let file = exe_name(&v);
    fs::create_dir_all(dir.join("dl")).unwrap();
    fs::write(dir.join("dl").join(&file), &exe).unwrap();
    let sig = Manifest::of(v.clone(), &exe)
        .unwrap()
        .sign(&private)
        .unwrap();
    fs::write(dir.join("dl").join(format!("{file}.sig")), sig).unwrap();
    fs::write(
        dir.join("releases"),
        format!(
            r#"[{{"tag_name":"v{v}","prerelease":true,"assets":[
              {{"name":"{file}","browser_download_url":"{base}dl/{file}"}},
              {{"name":"{file}.sig","browser_download_url":"{base}dl/{file}.sig"}}]}}]"#
        ),
    )
    .unwrap();
    fs::write(dir.join("test-key.pub"), manifest::to_hex(&public)).unwrap();
}

/// Gerçek GitHub'a salt okuma: liste biçimi, adres öneki, yönlendirmeli indirme ve boyut
/// denetimi. Yayımlanmış `v0.1.0-alpha.1` exe'si indirilir ve `.sha256` dosyasıyla
/// karşılaştırılır. CI'da çalışmaz.
#[test]
#[ignore = "gerçek ağ"]
fn live_github_release() {
    use ng_platform::http::{HttpClient, Url};
    use std::time::Duration;

    let client = HttpClient::new(
        crate::worker::USER_AGENT,
        Duration::from_secs(30),
        usize::try_from(crate::install::MAX_EXE).unwrap(),
    )
    .unwrap();
    let list = client
        .get(&Url::parse(feed::RELEASES_URL).unwrap())
        .unwrap();
    assert_eq!(list.status, 200);
    // İmzasız yayın yok sayılır; liste okunabilmeli.
    let old = Version::parse("0.0.1-alpha.1").unwrap();
    assert!(feed::newest(&list.body, &old, false, &Source::default()).is_ok());
    let json: serde_json::Value = serde_json::from_slice(&list.body).unwrap();
    let name = "NotchGlow-0.1.0-alpha.1-x64.exe";
    let url = |n: &str| {
        let u = json
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r["assets"].as_array().unwrap())
            .find(|a| a["name"] == n)
            .unwrap()["browser_download_url"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(u.starts_with(feed::DOWNLOAD_PREFIX), "{u}");
        Url::parse(&u).unwrap()
    };
    let mut exe = Vec::new();
    let mut total = None;
    let status = client
        .download(&url(name), &mut exe, &mut |_, t| total = t)
        .unwrap();
    assert_eq!(status, 200);
    assert_eq!(total, Some(exe.len() as u64), "Content-Length");
    let sums = client.get(&url(&format!("{name}.sha256"))).unwrap();
    let text = String::from_utf8(sums.body).unwrap();
    assert_eq!(
        text.split_whitespace().next().unwrap(),
        manifest::to_hex(&crypto::sha256(&exe).unwrap())
    );
}
