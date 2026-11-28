// SPDX-License-Identifier: MIT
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
