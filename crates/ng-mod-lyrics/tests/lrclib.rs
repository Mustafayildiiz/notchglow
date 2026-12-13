// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uçtan uca: modül + iş parçacığı + WinHTTP, yerel sahte LRCLIB sunucusuna karşı
//! (yol haritası: "LRCLIB istemcisi (sahte sunucu)"). Söz metinleri özgündür (Figma
//! örnek satırları); gerçek şarkı sözü yoktur.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ng_core::{
    Command, Ctx, Detail, Event, EventBus, LyricsCommand, LyricsState, MediaDetail, Module,
    Progress, SessionItem, TrackKey, ViewState, Waker,
};
use ng_mod_lyrics::{LyricsModule, Settings};

struct NoWake;
impl Waker for NoWake {
    fn wake(&self) {}
}

/// Sıradaki yanıtları sırayla veren sahte sunucu; gelen istek satırlarını kaydeder.
struct FakeServer {
    port: u16,
    requests: Arc<Mutex<Vec<(Instant, String)>>>,
}

fn reply(status: &str, headers: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn json(body: &str) -> Vec<u8> {
    reply("200 OK", "Content-Type: application/json\r\n", body)
}

fn not_found() -> Vec<u8> {
    reply(
        "404 Not Found",
        "Content-Type: application/json\r\n",
        r#"{"message":"Failed to find specified track","name":"TrackNotFound","statusCode":404}"#,
    )
}

impl FakeServer {
    fn start(replies: Vec<Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        std::thread::spawn(move || {
            for r in replies {
                let Ok((mut s, _)) = listener.accept() else {
                    return;
                };
                let mut req = Vec::new();
                let mut buf = [0u8; 2048];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let line = String::from_utf8_lossy(&req)
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                log.lock().unwrap().push((Instant::now(), line));
                let _ = s.write_all(&r);
            }
        });
        Self { port, requests }
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

fn settings(server: &FakeServer, cache: Option<std::path::PathBuf>) -> Settings {
    Settings {
        base: format!("http://127.0.0.1:{}", server.port),
        cache_dir: cache,
        timeout: Duration::from_secs(5),
        auto_retry: Duration::from_millis(150),
        max_auto: 1,
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ng-lyrics-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn media_view(title: &str) -> ViewState {
    ViewState {
        primary: title.into(),
        progress: Some(Progress {
            position: Duration::ZERO,
            at: Instant::now(),
            duration: Duration::from_secs(225),
            rate: 1.0,
        }),
        detail: Some(Box::new(Detail::Media(MediaDetail {
            artist: "Ada Kıyı".into(),
            album: "Kıyı".into(),
            sessions: vec![SessionItem {
                key: 7,
                app: String::new(),
                title: String::new(),
                playing: true,
                active: true,
                icon: None,
            }],
            ..MediaDetail::default()
        }))),
        ..ViewState::default()
    }
}

struct Harness {
    bus: EventBus,
    module: LyricsModule,
    /// Bir boşaltmada birden çok sonuç gelebilir (yavaş CI); hiçbiri atılmaz.
    pending: RefCell<VecDeque<(TrackKey, LyricsState)>>,
}

impl Harness {
    fn new(settings: Settings) -> Self {
        let bus = EventBus::new(Box::new(NoWake));
        let mut module = LyricsModule::with_settings(settings);
        let sender = bus.sender();
        module.start(&mut Ctx { events: &sender }).unwrap();
        Self {
            bus,
            module,
            pending: RefCell::new(VecDeque::new()),
        }
    }

    fn send(&mut self, ev: Event) {
        let sender = self.bus.sender();
        self.module.on_event(&ev, &mut Ctx { events: &sender });
    }

    fn present(&mut self, title: &str) -> TrackKey {
        let view = media_view(title);
        let key = TrackKey::of_view(&view).unwrap();
        self.send(Event::Present {
            module: "media",
            class: ng_core::PriorityClass::Media,
            view: Box::new(view),
        });
        key
    }

    fn command(&mut self, c: LyricsCommand) {
        self.send(Event::Command {
            module: "lyrics",
            command: Command::Lyrics(c),
        });
    }

    /// `Loading` dışındaki ilk söz sonucunu bekler (test içi bekleme; ürün kodu değil).
    fn next_result(&self, within: Duration) -> Option<(TrackKey, LyricsState)> {
        let end = Instant::now() + within;
        loop {
            self.bus.drain(|ev| {
                if let Event::Lyrics { track, state } = ev
                    && *state != LyricsState::Loading
                {
                    self.pending.borrow_mut().push_back((track, *state));
                }
            });
            if let Some(r) = self.pending.borrow_mut().pop_front() {
                return Some(r);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

const SYNCED: &str = r#"{"id":1,"trackName":"Gece Treni","artistName":"Ada Kıyı","instrumental":false,"plainLyrics":"Son vagonda bir şarkı kaldı\nPencereden sabah düşer","syncedLyrics":"[00:12.00] Son vagonda bir şarkı kaldı\n[00:15.50] Pencereden sabah düşer"}"#;

#[test]
fn requests_only_while_wanted_and_once_per_song() {
    let server = FakeServer::start(vec![json(SYNCED)]);
    let cache = temp_dir("once");
    let mut h = Harness::new(settings(&server, Some(cache.clone())));
    let key = h.present("Gece Treni");
    assert_eq!(h.next_result(Duration::from_millis(300)), None);
    assert_eq!(server.count(), 0, "sözler ekranda değilken istek gitmez");

    h.command(LyricsCommand::Want(true));
    let (k, state) = h.next_result(Duration::from_secs(5)).expect("sonuç");
    assert_eq!(k, key);
    let LyricsState::Synced(lines) = state else {
        panic!("{state:?}")
    };
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].at, Duration::from_millis(15_500));
    {
        let reqs = server.requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert!(
            reqs[0].1.starts_with(
                "GET /api/get?track_name=Gece%20Treni&artist_name=Ada%20K%C4%B1y%C4%B1\
                 &album_name=K%C4%B1y%C4%B1&duration=225 HTTP/1.1"
            ),
            "{}",
            reqs[0].1
        );
    }

    // Kapatıp yeniden açınca aynı sonuç bellekten gelir.
    h.command(LyricsCommand::Want(false));
    h.command(LyricsCommand::Want(true));
    assert!(matches!(
        h.next_result(Duration::from_secs(2)),
        Some((_, LyricsState::Synced(_)))
    ));
    assert_eq!(server.count(), 1, "şarkı başına tek istek");

    // Yeni süreç (yeni modül) disk önbelleğinden okur.
    let mut h2 = Harness::new(settings(&server, Some(cache)));
    h2.present("Gece Treni");
    h2.command(LyricsCommand::Want(true));
    assert!(matches!(
        h2.next_result(Duration::from_secs(2)),
        Some((_, LyricsState::Synced(_)))
    ));
    assert_eq!(server.count(), 1, "disk önbelleği");
}

#[test]
fn not_found_is_final_for_the_song() {
    let server = FakeServer::start(vec![not_found(), json("[]")]);
    let mut h = Harness::new(settings(&server, None));
    h.present("Bilinmeyen");
    h.command(LyricsCommand::Want(true));
    assert_eq!(
        h.next_result(Duration::from_secs(5)).map(|r| r.1),
        Some(LyricsState::NotFound)
    );
    h.command(LyricsCommand::Retry);
    assert_eq!(
        h.next_result(Duration::from_secs(1)).map(|r| r.1),
        Some(LyricsState::NotFound)
    );
    assert_eq!(server.count(), 2, "bir /api/get, bir /api/search");
}

/// Tarayıcı: kanal adı ve video başlığı temizlenir, klip süresi yüzünden aramaya düşer.
#[test]
fn browser_titles_are_cleaned_and_searched() {
    let server = FakeServer::start(vec![not_found(), json(&format!("[{SYNCED}]"))]);
    let mut h = Harness::new(settings(&server, None));
    let mut view = media_view("Ada Kıyı - Gece Treni (Official Video)");
    if let Some(Detail::Media(m)) = view.detail.as_deref_mut() {
        m.artist = "Plak Şirketi".into();
        m.album = String::new();
    }
    view.progress = None;
    h.send(Event::Present {
        module: "media",
        class: ng_core::PriorityClass::Media,
        view: Box::new(view),
    });
    h.command(LyricsCommand::Want(true));
    assert!(matches!(
        h.next_result(Duration::from_secs(5)),
        Some((_, LyricsState::Synced(_)))
    ));
    let reqs = server.requests.lock().unwrap();
    let q = "?track_name=Gece%20Treni&artist_name=Ada%20K%C4%B1y%C4%B1 HTTP/1.1";
    assert_eq!(reqs[0].1, format!("GET /api/get{q}"));
    assert_eq!(reqs[1].1, format!("GET /api/search{q}"));
}

#[test]
fn honours_retry_after() {
    let server = FakeServer::start(vec![
        reply("429 Too Many Requests", "Retry-After: 1\r\n", "{}"),
        json(SYNCED),
    ]);
    let mut h = Harness::new(settings(&server, None));
    h.present("Gece Treni");
    h.command(LyricsCommand::Want(true));
    match h.next_result(Duration::from_secs(5)) {
        Some((_, LyricsState::Failed { retry_in: Some(d) })) => {
            assert!(
                d >= Duration::from_secs(1) && d <= Duration::from_millis(1300),
                "{d:?}"
            );
        }
        r => panic!("{r:?}"),
    }
    assert!(matches!(
        h.next_result(Duration::from_secs(5)),
        Some((_, LyricsState::Synced(_)))
    ));
    let reqs = server.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(
        reqs[1].0 - reqs[0].0 >= Duration::from_secs(1),
        "Retry-After'a uyuldu"
    );
}

#[test]
fn network_failures_retry_then_wait_for_user() {
    let server = FakeServer::start(vec![
        reply("500 Internal Server Error", "", ""),
        reply(
            "200 OK",
            "Content-Type: text/plain\r\n",
            "Failed to deserialize",
        ),
        json(SYNCED),
    ]);
    let mut h = Harness::new(settings(&server, None));
    h.present("Gece Treni");
    h.command(LyricsCommand::Want(true));
    assert!(matches!(
        h.next_result(Duration::from_secs(5)),
        Some((_, LyricsState::Failed { retry_in: Some(_) }))
    ));
    // max_auto = 1: ikinci hatadan sonra yalnızca "Tekrar dene".
    assert_eq!(
        h.next_result(Duration::from_secs(5)).map(|r| r.1),
        Some(LyricsState::Failed { retry_in: None })
    );
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(server.count(), 2, "kendiliğinden deneme bitti");
    h.command(LyricsCommand::Retry);
    assert!(matches!(
        h.next_result(Duration::from_secs(5)),
        Some((_, LyricsState::Synced(_)))
    ));
}

#[test]
fn hidden_lyrics_do_not_retry() {
    let server = FakeServer::start(vec![
        reply("500 Internal Server Error", "", ""),
        json(SYNCED),
    ]);
    let mut h = Harness::new(Settings {
        auto_retry: Duration::from_secs(2),
        ..settings(&server, None)
    });
    h.present("Gece Treni");
    h.command(LyricsCommand::Want(true));
    assert!(matches!(
        h.next_result(Duration::from_secs(5)),
        Some((_, LyricsState::Failed { .. }))
    ));
    h.command(LyricsCommand::Want(false));
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(server.count(), 1, "sözler gizliyken yeniden deneme yok");
}

#[test]
fn stale_song_changes_key() {
    let server = FakeServer::start(vec![json(SYNCED), json(SYNCED)]);
    let mut h = Harness::new(settings(&server, None));
    h.command(LyricsCommand::Want(true));
    let a = h.present("Gece Treni");
    let (k, _) = h.next_result(Duration::from_secs(5)).unwrap();
    assert_eq!(k, a);
    let b = h.present("Sabah Treni");
    let (k, _) = h.next_result(Duration::from_secs(5)).unwrap();
    assert_eq!(k, b);
    assert_ne!(a, b);
    h.send(Event::Withdraw { module: "media" });
    assert_eq!(h.next_result(Duration::from_millis(200)), None);
}

/// Gerçek LRCLIB'e karşı, elle: oynatıcıların verdiği biçimler aynı şarkıyı buluyor mu.
/// Söz metni yazdırılmaz.
#[test]
#[ignore = "gerçek LRCLIB'e istek atar"]
fn live_player_formats() {
    let cases = [
        ("Blinding Lights", "The Weeknd", "After Hours", 200),
        (
            "The Weeknd - Blinding Lights (Official Video)",
            "TheWeekndVEVO",
            "",
            263,
        ),
        (
            "The Weeknd - Blinding Lights (Lyrics)",
            "Some Lyrics Channel",
            "",
            202,
        ),
        ("Blinding Lights", "The Weeknd - Topic", "", 201),
        ("Tarkan - Kuzu Kuzu (Official Video)", "netd müzik", "", 236),
    ];
    for (title, artist, album, secs) in cases {
        let mut h = Harness::new(Settings {
            cache_dir: None,
            ..Settings::product()
        });
        let mut view = media_view(title);
        if let Some(Detail::Media(m)) = view.detail.as_deref_mut() {
            m.artist = artist.into();
            m.album = album.into();
        }
        if let Some(p) = view.progress.as_mut() {
            p.duration = Duration::from_secs(secs);
        }
        h.send(Event::Present {
            module: "media",
            class: ng_core::PriorityClass::Media,
            view: Box::new(view),
        });
        h.command(LyricsCommand::Want(true));
        let kind = match h.next_result(Duration::from_secs(25)).map(|r| r.1) {
            Some(LyricsState::Synced(l)) => format!("senkron, {} satır", l.len()),
            Some(LyricsState::Plain(l)) => format!("düz, {} satır", l.len()),
            other => format!("{other:?}"),
        };
        println!("{title} / {artist}: {kind}");
        assert!(kind.contains("satır"), "{title}");
    }
}
