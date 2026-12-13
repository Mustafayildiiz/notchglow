// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Takvim kaynağı: adres çözümleme, indirme ve disk önbelleği (C-01, ADR 0029).
//!
//! Önbellek dosyası adresin özetiyle adlandırılır; adres ve içerik günlüğe yazılmaz.
//! Yazma atomiktir (geçici dosya + yeniden adlandırma), bozuk ya da yarım dosya okunmaz.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::SystemTime;

use ng_platform::http::{HttpClient, HttpError, Url};

/// Bir takvim yanıtının üst sınırı.
pub const MAX_BODY: usize = 8 * 1024 * 1024;
/// Önbellekte tutulan en çok kaynak dosyası.
const MAX_FILES: usize = 20;

/// Kullanıcının yazdığı adresi çözer. `webcal://` ve `webcals://` HTTPS'e çevrilir; düz
/// `http://` yalnızca `allow_http` iken (testler) kabul edilir.
pub fn parse(text: &str, allow_http: bool) -> Option<Url> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let norm = if lower.starts_with("webcals://") {
        format!("https://{}", &t["webcals://".len()..])
    } else if lower.starts_with("webcal://") {
        format!("https://{}", &t["webcal://".len()..])
    } else if lower.starts_with("https://") || (allow_http && lower.starts_with("http://")) {
        t.to_owned()
    } else {
        return None;
    };
    Url::parse(&norm).ok()
}

/// Adresin önbellek anahtarı (FNV-1a); adresin kendisi diske yazılmaz.
pub fn key(url: &Url) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let text = format!("{}{}:{}{}", url.secure, url.host, url.port, url.path);
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    Http(HttpError),
    /// 200 dışında durum.
    Status,
    /// Yanıt bir takvim değil (örneğin giriş sayfası).
    NotCalendar,
}

impl FetchError {
    pub fn kind(self) -> &'static str {
        match self {
            Self::Http(e) => e.kind(),
            Self::Status => "cal_status",
            Self::NotCalendar => "cal_not_calendar",
        }
    }
}

/// Adresi indirir ve metni döndürür.
pub fn fetch(client: &HttpClient, url: &Url) -> Result<String, FetchError> {
    let r = client.get(url).map_err(FetchError::Http)?;
    if r.status != 200 {
        return Err(FetchError::Status);
    }
    let text = String::from_utf8_lossy(&r.body).into_owned();
    if !looks_like_calendar(&text) {
        return Err(FetchError::NotCalendar);
    }
    Ok(text)
}

fn looks_like_calendar(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .get(..15)
        .is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
}

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, key: u64) -> PathBuf {
        self.dir.join(format!("{key:016x}.ics"))
    }

    /// Önbellekteki metin ve yazılma zamanı.
    pub fn get(&self, key: u64) -> Option<(String, SystemTime)> {
        let path = self.path(key);
        let text = fs::read_to_string(&path).ok()?;
        if !looks_like_calendar(&text) {
            return None;
        }
        let at = fs::metadata(&path).and_then(|m| m.modified()).ok()?;
        Some((text, at))
    }

    /// Sessizce başarısız olabilir: önbellek yalnızca çevrimdışı açılışı hızlandırır.
    pub fn put(&self, key: u64, text: &str) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{key:016x}.tmp"));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, self.path(key))?;
        self.prune();
        Ok(())
    }

    /// Dosya sayısı sınırı aşılınca en eskiler silinir.
    fn prune(&self) {
        let Ok(rd) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<_> = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "ics"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        if files.len() <= MAX_FILES {
            return;
        }
        files.sort();
        for (_, p) in files.iter().take(files.len() - MAX_FILES) {
            let _ = fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webcal_becomes_https_and_plain_http_is_refused() {
        let u = parse(" webcal://cal.example.org/a.ics?x=1 ", false).unwrap();
        assert!(u.secure);
        assert_eq!(u.host, "cal.example.org");
        assert_eq!(u.path, "/a.ics?x=1");
        assert!(parse("WEBCALS://h/x", false).unwrap().secure);
        assert!(parse("http://h/x", false).is_none());
        assert!(parse("http://h/x", true).is_some());
        assert!(parse("ftp://h/x", true).is_none());
        assert!(parse("", true).is_none());
        assert!(parse("https://user:pw@h/x", true).is_none());
    }

    #[test]
    fn keys_differ_per_address_and_are_stable() {
        let a = parse("https://h/a", false).unwrap();
        let b = parse("https://h/b", false).unwrap();
        assert_ne!(key(&a), key(&b));
        assert_eq!(key(&a), key(&parse("webcal://h/a", false).unwrap()));
    }

    #[test]
    fn calendar_sniffing() {
        assert!(looks_like_calendar("\u{feff}BEGIN:VCALENDAR\r\n"));
        assert!(looks_like_calendar("\n begin:vcalendar"));
        assert!(!looks_like_calendar("<html>login</html>"));
        assert!(!looks_like_calendar(""));
    }

    #[test]
    fn cache_roundtrip_and_prune() {
        let dir = std::env::temp_dir().join(format!("ng-cal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let c = Cache::new(dir.clone());
        assert!(c.get(1).is_none());
        c.put(1, "BEGIN:VCALENDAR\nEND:VCALENDAR\n").unwrap();
        assert!(c.get(1).unwrap().0.contains("VCALENDAR"));
        fs::write(c.path(2), "garbage").unwrap();
        assert!(c.get(2).is_none(), "takvim olmayan dosya okunmaz");
        for k in 10..40 {
            c.put(k, "BEGIN:VCALENDAR\nEND:VCALENDAR\n").unwrap();
        }
        let n = fs::read_dir(&dir).unwrap().count();
        assert!(n <= MAX_FILES + 1, "{n}");
        let _ = fs::remove_dir_all(&dir);
    }
}
