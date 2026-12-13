// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güncellemenin uygulama tarafı (S-09, ADR 0018): gömülü açık anahtar, açılışta uygulama
//! ve yeniden başlatma.

use std::process::Command;

use ng_core::logging;
use ng_mod_update::{Settings, Source, Store, Version, public_key};

/// Sürüm imzasını doğrulayan açık anahtar (`ng-sign keygen` yazar). Boşsa güncelleme
/// özelliği derlemede yoktur.
#[cfg(not(feature = "dev"))]
const PUBLIC_KEY: &str = include_str!("../update-key.pub");

/// Güncelleme ayarları; anahtar ya da kayıt klasörü yoksa `None`.
#[cfg(not(feature = "dev"))]
pub fn settings() -> Option<Settings> {
    build(
        public_key(PUBLIC_KEY)?,
        Source::default(),
        Store::default_dir()?,
    )
}

/// `dev` derlemesi yalnızca sınama anahtarı, sunucusu ve klasörü birlikte verilirse günceller.
#[cfg(feature = "dev")]
pub fn settings() -> Option<Settings> {
    let d = crate::dev::parse(std::env::args().skip(1)).update;
    let feed = d.feed?;
    let source = Source {
        list_url: format!("{feed}releases"),
        download_prefix: feed,
    };
    build(public_key(&d.key?)?, source, d.dir?)
}

fn build(public: [u8; 64], source: Source, dir: impl Into<std::path::PathBuf>) -> Option<Settings> {
    Some(Settings {
        source,
        public,
        store: Store::new(dir.into()),
        current: Version::parse(env!("CARGO_PKG_VERSION"))?,
        target: std::env::current_exe().ok()?,
        auto: true,
        beta: false,
    })
}

/// Bekleyen sürümü uygular; exe değiştiyse `true`.
pub fn apply(s: &Settings) -> bool {
    match s.apply_pending() {
        Ok(true) => {
            logging::info("update", "applied");
            true
        }
        Ok(false) => false,
        Err(kind) => {
            logging::warn("update", kind);
            false
        }
    }
}

/// Exe'yi aynı bağımsız değişkenlerle yeniden başlatır. Tek örnek kilidi bırakılmış olmalı.
pub fn relaunch(s: &Settings) {
    if Command::new(&s.target)
        .args(std::env::args_os().skip(1))
        .spawn()
        .is_err()
    {
        logging::error("update", "relaunch_failed");
    }
}
