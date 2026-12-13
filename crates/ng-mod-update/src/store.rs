// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güncelleme kayıtları (`%LOCALAPPDATA%\NotchGlow\update\`): son denetim anı, bildirilen
//! sürüm ve doğrulanmış, uygulanmayı bekleyen sürüm. `state.toml`'dan ayrıdır; onu notch
//! yazar.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "update.toml";

/// Uygulanmayı bekleyen sürüm. İndirilen dosya ve bildirimi aynı klasördedir; uygulamadan
/// hemen önce yeniden doğrulanır.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub version: String,
    /// Değiştirilecek exe. Aynı kayıt klasörünü paylaşan başka bir taşınabilir kopya bu
    /// kaydı uygulamaz.
    pub target: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// Son başarılı denetim (Unix saniyesi).
    pub last_check: u64,
    /// Notch bildirimi gösterilmiş sürüm (sürüm başına bir kez).
    pub notified: String,
    pub pending: Option<Pending>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Ürünün klasörü.
    pub fn default_dir() -> Option<PathBuf> {
        ng_core::config::local_dir().map(|d| d.join("update"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Dosya yoksa ya da bozuksa varsayılan.
    pub fn load(&self) -> Record {
        fs::read_to_string(self.dir.join(FILE_NAME))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, r: &Record) -> Result<(), &'static str> {
        fs::create_dir_all(&self.dir).map_err(|_| "store_dir")?;
        let text = toml::to_string(r).map_err(|_| "store_encode")?;
        let tmp = self.dir.join("update.toml.tmp");
        fs::write(&tmp, text).map_err(|_| "store_write")?;
        fs::rename(&tmp, self.dir.join(FILE_NAME)).map_err(|_| "store_write")
    }

    pub fn exe_path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn signature_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.sig"))
    }

    /// Kayıt dışındaki indirilmiş dosyaları siler (eski ve yarım indirmeler).
    pub fn clean(&self) {
        let keep = self
            .load()
            .pending
            .and_then(|p| crate::version::Version::parse(&p.version))
            .map(|v| crate::manifest::exe_name(&v));
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = name.starts_with("NotchGlow-");
            if ours && !keep.as_deref().is_some_and(|k| name.starts_with(k)) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}
