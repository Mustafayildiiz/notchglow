// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Boyut sınırlı, dönen log dosyası: `%APPDATA%\NotchGlow\logs\notchglow.log`.
//!
//! Gizlilik (NF-09, U-04, E-11): API yalnızca `&'static str` alır. Modül adı ve hata
//! türü derleme zamanında sabit metinlerdir; kullanıcı verisi (şarkı adı, dosya yolu,
//! bildirim içeriği, tuş vuruşu) log'a yazılamaz.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::time::utc_timestamp;

pub const MAX_BYTES: u64 = 1024 * 1024;
/// Toplam dosya sayısı: etkin dosya + iki eski.
pub const KEEP: usize = 3;
const FILE_STEM: &str = "notchglow";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

pub struct RotatingLog {
    dir: PathBuf,
    max_bytes: u64,
    keep: usize,
    file: Option<File>,
    size: u64,
}

impl RotatingLog {
    pub fn new(dir: &Path, max_bytes: u64, keep: usize) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut log = Self {
            dir: dir.to_path_buf(),
            max_bytes,
            keep: keep.max(1),
            file: None,
            size: 0,
        };
        log.open()?;
        Ok(log)
    }

    fn path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.dir.join(format!("{FILE_STEM}.log"))
        } else {
            self.dir.join(format!("{FILE_STEM}.{n}.log"))
        }
    }

    fn open(&mut self) -> io::Result<()> {
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(0))?;
        self.size = f.metadata()?.len();
        self.file = Some(f);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.file = None;
        let _ = fs::remove_file(self.path(self.keep - 1));
        for n in (0..self.keep - 1).rev() {
            let from = self.path(n);
            if from.exists() {
                fs::rename(&from, self.path(n + 1))?;
            }
        }
        self.open()
    }

    pub fn write(&mut self, level: Level, module: &'static str, kind: &'static str) {
        let line = format!("{} {} {module} {kind}\n", utc_timestamp(), level.as_str());
        let len = line.len() as u64;
        if self.size + len > self.max_bytes && self.size > 0 && self.rotate().is_err() {
            return;
        }
        if let Some(f) = self.file.as_mut()
            && f.write_all(line.as_bytes()).is_ok()
        {
            self.size += len;
        }
    }
}

static GLOBAL: OnceLock<Mutex<RotatingLog>> = OnceLock::new();

/// Küresel log'u başlatır. Başarısız olursa log sessizce devre dışı kalır.
pub fn init(dir: &Path) {
    if let Ok(log) = RotatingLog::new(dir, MAX_BYTES, KEEP) {
        let _ = GLOBAL.set(Mutex::new(log));
    }
}

pub fn write(level: Level, module: &'static str, kind: &'static str) {
    if let Some(m) = GLOBAL.get() {
        // Zehirlenmiş kilit: log'u kaybetmek uygulamayı durdurmaktan iyidir.
        let mut log = m.lock().unwrap_or_else(|e| e.into_inner());
        log.write(level, module, kind);
    }
}

pub fn info(module: &'static str, kind: &'static str) {
    write(Level::Info, module, kind);
}

pub fn warn(module: &'static str, kind: &'static str) {
    write(Level::Warn, module, kind);
}

pub fn error(module: &'static str, kind: &'static str) {
    write(Level::Error, module, kind);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_and_keeps_limit() {
        let dir = std::env::temp_dir().join(format!("ng-core-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut log = RotatingLog::new(&dir, 200, 3).unwrap();
        for _ in 0..50 {
            log.write(Level::Error, "media", "panic_in_event");
        }
        let files: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 3, "etkin dosya + 2 eski");
        for f in files {
            let len = f.unwrap().metadata().unwrap().len();
            assert!(len <= 200, "dosya sınırı aşıldı: {len}");
        }
        let text = fs::read_to_string(dir.join("notchglow.log")).unwrap();
        assert!(text.contains("ERROR media panic_in_event"));
    }
}
