// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uçtan uca: iş parçacığı + WinHTTP, yerel sahte sunucuya karşı. Etkinlik metinleri özgündür.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use ng_mod_calendar::{Feed, Settings, Snapshot};

const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Deneme\r\nDTSTART:20261127T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

fn reply(status: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn server(replies: Vec<Vec<u8>>) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for r in replies {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut buf = [0u8; 2048];
            let mut req = Vec::new();
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => req.extend_from_slice(&buf[..n]),
                }
            }
            let _ = s.write_all(&r);
        }
    });
    port
}

fn settings(port: u16, cache: Option<std::path::PathBuf>, retry_ms: u64) -> Settings {
    Settings {
        sources: vec![format!("http://127.0.0.1:{port}/c.ics")],
        cache_dir: cache,
        timeout: Duration::from_secs(5),
        interval: Duration::from_secs(3600),
        retry: Duration::from_millis(retry_ms),
        allow_http: true,
    }
}

fn start(s: Settings) -> (Feed, mpsc::Receiver<Snapshot>) {
    let (tx, rx) = mpsc::channel();
    let f = Feed::spawn(s, move |snap| {
        let _ = tx.send(snap);
    })
    .unwrap();
    (f, rx)
}

fn next(rx: &mpsc::Receiver<Snapshot>) -> Snapshot {
    rx.recv_timeout(Duration::from_secs(10)).unwrap()
}

#[test]
fn fetches_publishes_and_caches() {
    let dir = std::env::temp_dir().join(format!("ng-cal-feed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let port = server(vec![reply("200 OK", ICS)]);
    let (_f, rx) = start(settings(port, Some(dir.clone()), 60_000));
    let s = next(&rx);
    assert!(s.fresh);
    assert_eq!(s.failed, 0);
    assert_eq!(s.calendars.len(), 1);
    assert!(!s.calendars[0].is_empty());
    // Sunucu yok artık: yeni iş parçacığı önbellekten hemen yayın yapar, sonra hata bildirir.
    let dead = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let (_g, rx2) = start(settings(dead, Some(dir.clone()), 60_000));
    let _ = rx2; // adres farklı: anahtar farklı, önbellek eşleşmez
    let (_h, rx3) = start(settings(port, Some(dir.clone()), 60_000));
    let first = next(&rx3);
    assert_eq!(first.calendars.len(), 1, "önbellekten, ağ beklemeden");
    assert!(!first.fresh);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failure_keeps_old_data_then_retries() {
    let port = server(vec![
        reply("200 OK", ICS),
        reply("500 Internal Server Error", "x"),
        reply("200 OK", "<html>giris</html>"),
        reply("200 OK", ICS),
    ]);
    let (f, rx) = start(settings(port, None, 100));
    assert_eq!(next(&rx).failed, 0);
    f.refresh();
    let bad = next(&rx);
    assert_eq!(bad.failed, 1);
    assert_eq!(bad.calendars.len(), 1, "eski veri korunur");
    assert!(!bad.fresh);
    let not_cal = next(&rx); // otomatik yeniden deneme: takvim olmayan yanıt
    assert_eq!(not_cal.failed, 1);
    let ok = next(&rx);
    assert_eq!(ok.failed, 0);
    assert!(ok.fresh);
}

#[test]
fn bad_address_is_reported_once_and_does_not_spin() {
    let (tx, rx) = mpsc::channel();
    let f = Feed::spawn(
        Settings {
            sources: vec!["ftp://x/y".into(), String::new()],
            cache_dir: None,
            timeout: Duration::from_secs(1),
            interval: Duration::from_millis(10),
            retry: Duration::from_millis(10),
            allow_http: false,
        },
        move |s| {
            let _ = tx.send(s);
        },
    )
    .unwrap();
    let s = next(&rx);
    assert_eq!(s.failed, 2);
    assert!(s.calendars.is_empty());
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    drop(f);
}
