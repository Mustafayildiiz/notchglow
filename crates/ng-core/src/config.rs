// SPDX-License-Identifier: MIT
//! Yapılandırma dosyası: `%APPDATA%\NotchGlow\config.toml` (S-01, NF-09).
//!
//! - Sürümlüdür (`schema_version`); eksik alanlar varsayılanla doldurulur.
//! - Bozuk dosya `config.toml.bak` olarak saklanır ve güvenli varsayılanlar kullanılır.
//! - Yazma atomiktir: önce `config.toml.tmp`, sonra yeniden adlandırma.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;

pub const SCHEMA_VERSION: u32 = 1;
pub const APP_DIR: &str = "NotchGlow";
pub const FILE_NAME: &str = "config.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub general: General,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Arayüz dili (S-03).
    pub language: Language,
    /// Ekran görüntüsü ve kayıtta gizle (S-06, 8.1 #16). Varsayılan: kapalı.
    pub hide_from_capture: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: General::default(),
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Language::Tr,
            hide_from_capture: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded,
    /// Dosya yok; varsayılanlar kullanıldı.
    Missing,
    /// Dosya okunamadı veya çözümlenemedi; `.bak` olarak saklandı.
    Corrupt {
        backup: Option<PathBuf>,
    },
    /// Dosya daha yeni bir sürümden; anlaşılan alanlar okundu, dosyaya yazılmamalı.
    NewerSchema {
        found: u32,
    },
}

/// `%APPDATA%\NotchGlow`. APPDATA tanımsızsa `None`.
pub fn app_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(APP_DIR))
}

pub fn load(path: &Path) -> (Config, LoadOutcome) {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return (Config::default(), LoadOutcome::Missing);
        }
        Err(_) => return (Config::default(), quarantine(path)),
    };
    match toml::from_str::<Config>(&text) {
        Ok(cfg) if cfg.schema_version > SCHEMA_VERSION => {
            let found = cfg.schema_version;
            (cfg, LoadOutcome::NewerSchema { found })
        }
        Ok(mut cfg) => {
            cfg.schema_version = SCHEMA_VERSION;
            (cfg, LoadOutcome::Loaded)
        }
        Err(_) => (Config::default(), quarantine(path)),
    }
}

fn quarantine(path: &Path) -> LoadOutcome {
    let backup = path.with_extension("toml.bak");
    let backup = fs::rename(path, &backup).ok().map(|()| backup);
    LoadOutcome::Corrupt { backup }
}

pub fn save(path: &Path, cfg: &Config) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(cfg).map_err(io::Error::other)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    // Windows'ta std::fs::rename hedefin üzerine yazar (MOVEFILE_REPLACE_EXISTING).
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-core-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = temp_dir("missing");
        let (cfg, out) = load(&d.join(FILE_NAME));
        assert_eq!(cfg, Config::default());
        assert_eq!(out, LoadOutcome::Missing);
        assert!(!cfg.general.hide_from_capture, "S-06 varsayılanı kapalı");
    }

    #[test]
    fn roundtrip() {
        let d = temp_dir("roundtrip");
        let p = d.join(FILE_NAME);
        let mut cfg = Config::default();
        cfg.general.language = Language::En;
        cfg.general.hide_from_capture = true;
        save(&p, &cfg).unwrap();
        assert!(!p.with_extension("toml.tmp").exists());
        // İkinci kayıt var olan dosyanın üzerine yazmalı.
        save(&p, &cfg).unwrap();
        assert_eq!(load(&p), (cfg, LoadOutcome::Loaded));
    }

    #[test]
    fn corrupt_file_is_quarantined() {
        let d = temp_dir("corrupt");
        let p = d.join(FILE_NAME);
        fs::write(&p, "schema_version = [[[ bozuk").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(cfg, Config::default());
        let bak = p.with_extension("toml.bak");
        assert_eq!(
            out,
            LoadOutcome::Corrupt {
                backup: Some(bak.clone())
            }
        );
        assert!(bak.exists() && !p.exists());
    }

    #[test]
    fn partial_file_fills_defaults_and_ignores_unknown() {
        let d = temp_dir("partial");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[general]\nlanguage = \"en\"\nbilinmeyen = 1\n").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded);
        assert_eq!(cfg.general.language, Language::En);
        assert!(!cfg.general.hide_from_capture);
        assert_eq!(cfg.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn newer_schema_is_flagged() {
        let d = temp_dir("newer");
        let p = d.join(FILE_NAME);
        fs::write(&p, "schema_version = 99\n").unwrap();
        assert_eq!(load(&p).1, LoadOutcome::NewerSchema { found: 99 });
    }
}
