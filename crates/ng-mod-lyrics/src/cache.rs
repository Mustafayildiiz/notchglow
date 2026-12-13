// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Yerel söz önbelleği (ADR 0013): `%LOCALAPPDATA%\NotchGlow\cache\lyrics\<anahtar>.lrc`.
//!
//! Dosya biçimi: ilk satır `NGLYR1 <tür> <unix saniye>`, ardından içerik. Türler
//! `synced`, `plain`, `instrumental`, `missing` (eski `notfound` kayıtları aramadan önce
//! yazıldı, yok sayılır). "Bulunamadı" kaydı 24 saat geçerlidir
//! (LRCLIB eksik şarkıları sonradan ekleyebiliyor). Toplam boyut ve dosya sayısı
//! sınırlıdır; aşılınca en eski dosyalar silinir. Okunamayan dosya yok sayılır.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::api::Fetched;

const MAGIC: &str = "NGLYR1";
pub const NOT_FOUND_TTL: Duration = Duration::from_secs(24 * 3600);
pub const MAX_FILES: usize = 500;
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, key: u64) -> PathBuf {
        self.dir.join(format!("{key:016x}.lrc"))
    }

    /// Geçerli bir kayıt varsa döner (yalnızca kalıcı sonuçlar: söz, enstrümantal,
    /// süresi dolmamış "bulunamadı").
    pub fn get(&self, key: u64, now: SystemTime) -> Option<Fetched> {
        let text = fs::read_to_string(self.path(key)).ok()?;
        let (head, body) = text.split_once('\n').unwrap_or((text.as_str(), ""));
        let mut parts = head.split(' ');
        if parts.next()? != MAGIC {
            return None;
        }
        let kind = parts.next()?;
        let written: u64 = parts.next()?.parse().ok()?;
        match kind {
            "synced" => Some(Fetched::Synced(body.to_owned())),
            "plain" => Some(Fetched::Plain(body.to_owned())),
            "instrumental" => Some(Fetched::Instrumental),
            "missing" => {
                let age = unix(now).saturating_sub(written);
                (age < NOT_FOUND_TTL.as_secs()).then_some(Fetched::NotFound)
            }
            _ => None,
        }
    }

    /// Kalıcı sonucu yazar (meşgul ve hata sonuçları yazılmaz). Hata sessizdir: önbellek
    /// yalnızca hızlandırır.
    pub fn put(&self, key: u64, value: &Fetched, now: SystemTime) -> std::io::Result<()> {
        let (kind, body) = match value {
            Fetched::Synced(s) => ("synced", s.as_str()),
            Fetched::Plain(s) => ("plain", s.as_str()),
            Fetched::Instrumental => ("instrumental", ""),
            Fetched::NotFound => ("missing", ""),
            Fetched::Busy(_) | Fetched::Failed => return Ok(()),
        };
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{key:016x}.tmp"));
        fs::write(&tmp, format!("{MAGIC} {kind} {}\n{body}", unix(now)))?;
        fs::rename(&tmp, self.path(key))?;
        self.trim(&self.path(key))
    }

    /// Sınırları aşan en eski dosyaları siler; az önce yazılan dosya korunur.
    fn trim(&self, keep: &Path) -> std::io::Result<()> {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = fs::read_dir(&self.dir)?
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "lrc"))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((m.modified().ok()?, m.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if files.len() <= MAX_FILES && total <= MAX_BYTES {
            return Ok(());
        }
        files.sort_by_key(|f| f.0);
        let mut count = files.len();
        for (_, len, path) in files {
            if count <= MAX_FILES && total <= MAX_BYTES {
                break;
            }
            if path == keep {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                count -= 1;
                total = total.saturating_sub(len);
            }
        }
        Ok(())
    }
}

fn unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-lyrics-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn round_trips_results() {
        let c = Cache::new(temp_dir("roundtrip"));
        let now = SystemTime::now();
        assert_eq!(c.get(1, now), None);
        for (k, v) in [
            (1, Fetched::Synced("[00:01.00] a\nb".into())),
            (2, Fetched::Plain("a\n\nb".into())),
            (3, Fetched::Instrumental),
            (4, Fetched::NotFound),
        ] {
            c.put(k, &v, now).unwrap();
            assert_eq!(c.get(k, now), Some(v));
        }
        // Geçici sonuçlar yazılmaz.
        c.put(5, &Fetched::Busy(None), now).unwrap();
        c.put(6, &Fetched::Failed, now).unwrap();
        assert_eq!(c.get(5, now), None);
        assert_eq!(c.get(6, now), None);
    }

    #[test]
    fn not_found_expires() {
        let c = Cache::new(temp_dir("ttl"));
        let t0 = SystemTime::now();
        c.put(1, &Fetched::NotFound, t0).unwrap();
        assert_eq!(
            c.get(1, t0 + NOT_FOUND_TTL - Duration::from_secs(1)),
            Some(Fetched::NotFound)
        );
        assert_eq!(c.get(1, t0 + NOT_FOUND_TTL), None);
        // Söz kaydı süresizdir.
        c.put(2, &Fetched::Instrumental, t0).unwrap();
        assert_eq!(
            c.get(2, t0 + NOT_FOUND_TTL * 10),
            Some(Fetched::Instrumental)
        );
    }

    #[test]
    fn ignores_corrupt_files() {
        let d = temp_dir("corrupt");
        let c = Cache::new(d.clone());
        fs::create_dir_all(&d).unwrap();
        for (k, text) in [
            (1u64, "bozuk"),
            (2, "NGLYR1 synced"),
            (3, "NGLYR1 bilinmeyen 0\nx"),
            (4, "NGLYR9 synced 0\nx"),
        ] {
            fs::write(d.join(format!("{k:016x}.lrc")), text).unwrap();
            assert_eq!(c.get(k, SystemTime::now()), None, "{text}");
        }
    }

    #[test]
    fn trims_oldest_when_over_limit() {
        let d = temp_dir("trim");
        let c = Cache::new(d.clone());
        let now = SystemTime::now();
        // Sınırı aşan tek büyük kayıt + küçük kayıtlar: en eskiler silinir, yeni kalır.
        let big = "x".repeat((MAX_BYTES / 2) as usize);
        for k in 0..3u64 {
            c.put(k, &Fetched::Plain(big.clone()), now).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(c.get(0, now), None, "en eski silindi");
        assert!(c.get(2, now).is_some(), "son yazılan kalır");
        let total: u64 = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().metadata().unwrap().len())
            .sum();
        assert!(total <= MAX_BYTES, "{total}");
    }
}
