// SPDX-License-Identifier: LicenseRef-NotchGlow
//! İmzalı sürüm bildirimi (`NotchGlow-<sürüm>-x64.exe.sig`; ADR 0018).
//!
//! Dosya düz metindir. İmza, `signature=` satırından önceki bütün baytların SHA-256 özetine
//! atılır; sürüm, dosya adı, özet ve boyut birlikte imzalanır. Güncelleyici yalnızca bu
//! imzalı sürüme güvenir: etiket ve GitHub API yanıtı imzasızdır.
//!
//! ```text
//! notchglow-update-v1
//! version=0.1.0-alpha.2
//! file=NotchGlow-0.1.0-alpha.2-x64.exe
//! sha256=<64 onaltılık>
//! size=<bayt>
//! signature=<128 onaltılık>
//! ```

use ng_platform::crypto;

use crate::version::Version;

const HEADER: &str = "notchglow-update-v1";
/// Bildirim dosyasının üst sınırı.
pub const MAX_LEN: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: Version,
    pub sha256: [u8; 32],
    pub size: u64,
}

/// Sürümün exe dosyasının adı (ADR 0016).
pub fn exe_name(version: &Version) -> String {
    format!("NotchGlow-{version}-x64.exe")
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != 2 * N || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Manifest {
    pub fn of(version: Version, exe: &[u8]) -> Result<Self, &'static str> {
        Ok(Self {
            version,
            sha256: crypto::sha256(exe).map_err(|e| e.0)?,
            size: exe.len() as u64,
        })
    }

    fn body(&self) -> String {
        format!(
            "{HEADER}\nversion={}\nfile={}\nsha256={}\nsize={}\n",
            self.version,
            exe_name(&self.version),
            to_hex(&self.sha256),
            self.size
        )
    }

    /// İmzalar ve dosya metnini verir. Yalnızca imzalama aracı kullanır.
    pub fn sign(&self, private: &[u8; crypto::PRIVATE_LEN]) -> Result<String, &'static str> {
        let body = self.body();
        let digest = crypto::sha256(body.as_bytes()).map_err(|e| e.0)?;
        let sig = crypto::sign_p256(private, &digest).map_err(|e| e.0)?;
        Ok(format!("{body}signature={}\n", to_hex(&sig)))
    }

    /// İmzayı doğrular ve bildirimi okur. İmza tutmazsa ya da biçim farklıysa hata.
    pub fn verify(text: &[u8], public: &[u8; crypto::PUBLIC_LEN]) -> Result<Self, &'static str> {
        if text.len() > MAX_LEN {
            return Err("manifest_too_large");
        }
        let text = std::str::from_utf8(text).map_err(|_| "manifest_format")?;
        let at = text.rfind("signature=").ok_or("manifest_format")?;
        let (body, tail) = text.split_at(at);
        let sig = tail
            .strip_prefix("signature=")
            .map(str::trim_end)
            .and_then(from_hex::<{ crypto::SIGNATURE_LEN }>)
            .ok_or("manifest_format")?;
        let digest = crypto::sha256(body.as_bytes()).map_err(|e| e.0)?;
        if !crypto::verify_p256(public, &digest, &sig) {
            return Err("bad_signature");
        }
        let mut lines = body.lines();
        if lines.next() != Some(HEADER) {
            return Err("manifest_format");
        }
        let mut field = |key: &str| {
            lines
                .next()
                .and_then(|l| l.strip_prefix(key))
                .ok_or("manifest_format")
        };
        let version = Version::parse(field("version=")?).ok_or("manifest_format")?;
        let file = field("file=")?;
        let sha256 = from_hex::<32>(field("sha256=")?).ok_or("manifest_format")?;
        let size = field("size=")?.parse().map_err(|_| "manifest_format")?;
        let m = Self {
            version,
            sha256,
            size,
        };
        if file != exe_name(&m.version) || body != m.body() {
            return Err("manifest_format");
        }
        Ok(m)
    }

    /// İndirilen exe bildirimdeki boyut ve özetle aynı mı.
    pub fn matches(&self, exe: &[u8]) -> Result<(), &'static str> {
        if exe.len() as u64 != self.size {
            return Err("bad_size");
        }
        if crypto::sha256(exe).map_err(|e| e.0)? != self.sha256 {
            return Err("bad_hash");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_verifies_and_rejects_tampering() {
        let (public, private) = crypto::generate_p256().unwrap();
        let exe = b"MZ sahte exe".to_vec();
        let m = Manifest::of(Version::parse("0.1.0-alpha.2").unwrap(), &exe).unwrap();
        let text = m.sign(&private).unwrap();
        let read = Manifest::verify(text.as_bytes(), &public).unwrap();
        assert_eq!(read, m);
        read.matches(&exe).unwrap();
        assert_eq!(read.matches(b"MZ sahte exf"), Err("bad_hash"));
        assert_eq!(read.matches(b"MZ"), Err("bad_size"));
        // Sürüm değiştirilirse (eski exe'yi yeni gibi sunma) imza tutmaz.
        let forged = text.replace("version=0.1.0-alpha.2", "version=0.1.0-alpha.9");
        assert_eq!(
            Manifest::verify(forged.as_bytes(), &public),
            Err("bad_signature")
        );
        let (other, _) = crypto::generate_p256().unwrap();
        assert_eq!(
            Manifest::verify(text.as_bytes(), &other),
            Err("bad_signature")
        );
        let appended = format!("{text}size=1\n");
        assert!(Manifest::verify(appended.as_bytes(), &public).is_err());
        assert!(Manifest::verify(b"signature=00", &public).is_err());
    }
}
