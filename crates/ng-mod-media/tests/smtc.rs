// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Gerçek SMTC ile duman testi (masaüstü oturumu ister, CI'da çalışmaz):
//! `cargo test -p ng-mod-media -- --ignored --nocapture`.
//!
//! Gizlilik: başlık, sanatçı ve oynatıcı adı yazdırılmaz; yalnızca alanların dolu olup
//! olmadığı, oturum sayısı ve kapak boyutu.

use std::time::{Duration, Instant};

use ng_core::{Ctx, Event, EventBus, Module, Waker};
use ng_mod_media::MediaModule;

struct NoWake;
impl Waker for NoWake {
    fn wake(&self) {}
}

/// Oturum anahtarı, `GetSessions`'ın çağrılar arasında aynı nesneyi döndürmesine dayanır
/// (COM kimliği: `IUnknown` göstericisi). Oturum yoksa test bir şey denetlemeden geçer.
#[test]
#[ignore = "masaüstü oturumu ve SMTC ister"]
fn session_identity_is_stable_across_calls() {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    use windows::core::{IUnknown, Interface};
    let _mta = ng_platform::com::MtaGuard::enter();
    let mgr = Manager::RequestAsync().unwrap().join().unwrap();
    let id = |s: &windows::Media::Control::GlobalSystemMediaTransportControlsSession| {
        s.cast::<IUnknown>().unwrap().as_raw() as usize
    };
    let a: Vec<usize> = mgr
        .GetSessions()
        .unwrap()
        .into_iter()
        .map(|s| id(&s))
        .collect();
    let b: Vec<usize> = mgr
        .GetSessions()
        .unwrap()
        .into_iter()
        .map(|s| id(&s))
        .collect();
    eprintln!("oturum sayısı: {}", a.len());
    assert_eq!(a, b, "aynı oturum iki çağrıda farklı nesne");
    // `GetCurrentSession` aynı nesneyi döndürmüyor (2026-11-29); worker bu yüzden uygulama
    // kimliği ve başlıkla eşler (`model::match_current`). Bu satır o gözlemi kaydeder.
    if let Ok(cur) = mgr.GetCurrentSession() {
        eprintln!(
            "geçerli oturum nesne kimliğiyle eşleşiyor: {}",
            a.contains(&id(&cur))
        );
    }
}

#[test]
#[ignore = "masaüstü oturumu ve SMTC ister"]
fn reads_sessions_and_presents_or_withdraws() {
    let bus = EventBus::new(Box::new(NoWake));
    let tx = bus.sender();
    let mut m = MediaModule::new();
    m.start(&mut Ctx { events: &tx }).unwrap();
    let t0 = Instant::now();
    let mut seen = 0;
    while t0.elapsed() < Duration::from_secs(4) {
        bus.drain(|ev| match ev {
            Event::Present { view, .. } => {
                seen += 1;
                let d = view.media().expect("medya ayrıntısı");
                eprintln!(
                    "Present: başlık={} sanatçı={} oynatıcı={} durum={:?} oturum={} kapak={:?} vurgu={} ilerleme={} sarma={}",
                    !view.primary.is_empty(),
                    !view.secondary.is_empty(),
                    !d.player.is_empty(),
                    d.status,
                    d.sessions.len(),
                    view.image.as_ref().map(|i| (i.width, i.height)),
                    view.accent.is_some(),
                    view.progress.is_some(),
                    d.can_seek,
                );
            }
            Event::Withdraw { .. } => eprintln!("Withdraw (medya yok)"),
            _ => {}
        });
        std::thread::sleep(Duration::from_millis(100));
    }
    m.shutdown();
    eprintln!("Present sayısı: {seen}");
}
