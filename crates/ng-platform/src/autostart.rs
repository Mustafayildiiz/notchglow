// SPDX-License-Identifier: LicenseRef-NotchGlow
//! "Windows ile başlat" (S-05): kullanıcının `Run` kayıt anahtarı. Belgelenmiş kayıt
//! defteri API'leri; yönetici hakkı gerekmez.
//!
//! Doğrunun kaynağı kayıt defteridir; `config.toml`'a yazılmaz. Görev Yöneticisi'nden
//! devre dışı bırakma ayrı ve belgelenmemiş bir yerde tutulur; okunmaz.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::PCWSTR;

use crate::wide::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Oturum açılışında başlatılacak girdi.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    key: &'static str,
    name: &'static str,
}

impl Entry {
    /// Kullanıcının `Run` anahtarındaki `name` değeri.
    pub const fn run(name: &'static str) -> Self {
        Self { key: RUN_KEY, name }
    }

    /// Kayıtlı komut; girdi yoksa ya da dize değilse `None`.
    pub fn command(&self) -> Option<String> {
        let (key, name) = (wide(self.key), wide(self.name));
        let mut buf = [0u16; 1024];
        let mut bytes = size_of_val(&buf) as u32;
        // SAFETY: Adlar NUL sonlu ve çağrı boyunca yaşar; tampon ve boyutu yereldir.
        // RRF_RT_REG_SZ sonucu NUL ile bitirir.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    pub fn enabled(&self) -> bool {
        self.command().is_some()
    }

    /// Girdiyi `exe` için yazar ya da siler.
    pub fn set(&self, exe: &Path, on: bool) -> Result<(), WIN32_ERROR> {
        let (key, name) = (wide(self.key), wide(self.name));
        let r = if on {
            let value = wide(&command_for(exe));
            // SAFETY: Adlar ve değer NUL sonlu, çağrı boyunca yaşar; bayt boyutu NUL'u
            // içerir.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(key.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    REG_SZ.0,
                    Some(value.as_ptr().cast()),
                    size_of_val(value.as_slice()) as u32,
                )
            }
        } else {
            // SAFETY: Adlar NUL sonlu ve çağrı boyunca yaşar.
            unsafe {
                RegDeleteKeyValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(key.as_ptr()),
                    PCWSTR(name.as_ptr()),
                )
            }
        };
        match r {
            ERROR_SUCCESS => Ok(()),
            ERROR_FILE_NOT_FOUND if !on => Ok(()),
            e => Err(e),
        }
    }

    /// Girdi varsa ve başka bir yolu gösteriyorsa `exe`'ye çevirir (taşınabilir exe yer
    /// değiştirmiş olabilir). Girdi yoksa oluşturmaz.
    pub fn refresh(&self, exe: &Path) {
        if self.command().is_some_and(|c| c != command_for(exe)) {
            // Yazılamazsa eski girdi kalır; ayarlar penceresinden yeniden açılabilir.
            let _ = self.set(exe, true);
        }
    }
}

fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    #[test]
    fn command_is_quoted() {
        assert_eq!(
            command_for(Path::new(r"C:\Program Files\NotchGlow\NotchGlow.exe")),
            r#""C:\Program Files\NotchGlow\NotchGlow.exe""#
        );
    }

    /// Gerçek `Run` anahtarına dokunmaz: kendi deneme anahtarını yazar ve siler.
    #[test]
    #[ignore = "kullanıcının kayıt defterine yazar (deneme anahtarı)"]
    fn set_refresh_and_remove() {
        const KEY: &str = r"Software\NotchGlowTest\Run";
        let e = Entry {
            key: KEY,
            name: "deneme",
        };
        e.set(Path::new(r"C:\a.exe"), false).expect("yokken silme");
        e.refresh(Path::new(r"C:\a.exe"));
        assert!(!e.enabled(), "yenileme oluşturmaz");
        e.set(Path::new(r"C:\a.exe"), true).expect("yazma");
        assert_eq!(e.command().as_deref(), Some(r#""C:\a.exe""#));
        e.refresh(Path::new(r"C:\ç b.exe"));
        assert_eq!(e.command().as_deref(), Some(r#""C:\ç b.exe""#));
        e.set(Path::new(r"C:\a.exe"), false).expect("silme");
        assert!(!e.enabled());
        let root = wide(r"Software\NotchGlowTest");
        // SAFETY: Yalnızca bu testin oluşturduğu anahtar silinir.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(root.as_ptr())) };
    }
}
