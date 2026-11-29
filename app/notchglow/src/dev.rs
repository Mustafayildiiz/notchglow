// SPDX-License-Identifier: MIT
//! Geliştirici seçenekleri (`--features dev`; üründe derlenmez):
//! - `--config <yol>`: yapılandırmayı bu dosyadan oku (görsel karşılaştırma ve ölçüm
//!   betikleri geçici bir yapılandırma yazar)
//! - `--debug-toggles N`: 1,2 s arayla N kez aç/kapa
//! - `--simulate-device-lost`: ilk aç/kapada GPU cihaz kaybını taklit et
//! - `--debug-rebuilds N`: aktif monitörü değiştirip görünümleri N kez yeniden kur
//! - `--no-glass`: cam temasını ton + gren yedeğiyle başlat
//! - `--state closed|hover|short|open`: açılışta bu duruma geç; görünürlük kararı
//!   uygulanmaz (görsel karşılaştırma; ekranda tam ekran bir pencere olsa da notch görünür)
//! - `--fake-media`: SMTC yerine Figma'daki örnek medyayı göster (görsel karşılaştırmada
//!   kullanıcının çaldığı şey ekran görüntüsüne girmesin; ADR 0005)

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ng_core::{Detail, ImageHandle, MediaDetail, PlayStatus, Progress, SessionItem, ViewState};
use ng_notch::DevOptions;
use ng_notch::state::Phase;

/// Geliştirici seçenekleri.
#[derive(Debug, Default)]
pub struct Dev {
    pub config: Option<PathBuf>,
    pub notch: DevOptions,
    pub fake_media: bool,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Dev {
    let mut cfg = None;
    let mut fake_media = false;
    let mut o = DevOptions::default();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => cfg = args.next().map(PathBuf::from),
            "--debug-toggles" => {
                o.toggles = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--simulate-device-lost" => o.simulate_lost = true,
            "--debug-rebuilds" => {
                o.rebuilds = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--no-glass" => o.no_glass = true,
            "--fake-media" => fake_media = true,
            "--state" => {
                o.state = match args.next().as_deref() {
                    Some("closed") => Some(Phase::Closed),
                    Some("hover") => Some(Phase::Hover),
                    Some("short") => Some(Phase::Short),
                    Some("open") => Some(Phase::Open),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    Dev {
        config: cfg,
        notch: o,
        fake_media,
    }
}

/// Figma 04 "Medya — varsayılan" örneği: "Gece Treni / Ada Kıyı", 1:12 / 3:45, çalıyor;
/// üç oturum (seçici, 44:1138). Kapak Figma'daki gibi pembe → mor gradyan.
pub fn fake_media() -> ViewState {
    const SIDE: u32 = 128;
    let (a, b) = ([0.96f32, 0.36, 0.56], [0.45f32, 0.33, 0.95]);
    let mut px = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let t = (x + y) as f32 / (2 * (SIDE - 1)) as f32;
            let c = |i: usize| ((a[i] + (b[i] - a[i]) * t) * 255.0).round() as u8;
            px.extend_from_slice(&[c(2), c(1), c(0), 255]);
        }
    }
    let accent = ng_mod_media::color::dominant(&px, SIDE, SIDE);
    let session = |key: u64, app: &str, title: &str, playing: bool| SessionItem {
        key,
        app: app.into(),
        title: title.into(),
        playing,
        active: key == 1,
    };
    ViewState {
        icon: ng_mod_media::model::ICON,
        primary: "Gece Treni".into(),
        secondary: "Ada Kıyı".into(),
        progress: Some(Progress {
            position: Duration::from_secs(72),
            at: Instant::now(),
            duration: Duration::from_secs(225),
            rate: 1.0,
        }),
        accent,
        image: Some(ImageHandle {
            width: SIDE,
            height: SIDE,
            pixels: Arc::from(px),
        }),
        live: true,
        detail: Some(Box::new(Detail::Media(MediaDetail {
            player: "Müzik çalar".into(),
            artist: "Ada Kıyı".into(),
            album: String::new(),
            status: PlayStatus::Playing,
            can_prev: true,
            can_next: true,
            can_toggle: true,
            can_seek: true,
            sessions: vec![
                session(1, "Müzik çalar", "Gece Treni", true),
                session(2, "Tarayıcı", "Ders kaydı — Hafta 9", false),
                session(3, "Video oynatıcı", "Belgesel", false),
            ],
        }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags() {
        let args = [
            "--config",
            "c.toml",
            "--state",
            "short",
            "--debug-toggles",
            "3",
            "--no-glass",
        ];
        let d = parse(args.iter().map(|s| (*s).to_owned()));
        assert_eq!(d.config, Some(PathBuf::from("c.toml")));
        let o = d.notch;
        assert_eq!(o.state, Some(Phase::Short));
        assert_eq!(o.toggles, 3);
        assert!(o.no_glass && !o.simulate_lost && !d.fake_media);
        assert!(parse(["--fake-media".to_owned()].into_iter()).fake_media);
    }

    #[test]
    fn fake_media_is_complete() {
        let v = fake_media();
        let m = v.media().expect("medya ayrıntısı");
        assert_eq!(m.sessions.len(), 3);
        assert!(v.accent.is_some(), "gradyan kapaktan renk çıkmalı");
        let img = v.image.expect("kapak");
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
    }
}
