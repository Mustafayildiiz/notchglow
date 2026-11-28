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

use std::path::PathBuf;

use ng_notch::DevOptions;
use ng_notch::state::Phase;

pub fn parse(mut args: impl Iterator<Item = String>) -> (Option<PathBuf>, DevOptions) {
    let mut cfg = None;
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
    (cfg, o)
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
        let (cfg, o) = parse(args.iter().map(|s| (*s).to_owned()));
        assert_eq!(cfg, Some(PathBuf::from("c.toml")));
        assert_eq!(o.state, Some(Phase::Short));
        assert_eq!(o.toggles, 3);
        assert!(o.no_glass && !o.simulate_lost);
    }
}
