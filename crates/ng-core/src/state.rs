// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uygulamanın hatırladıkları (`%LOCALAPPDATA%\NotchGlow\state.toml`): süzülen söz
//! penceresinin konumu ve boyutu, sözlerin son açıldığı yer (M-07, M-08).
//!
//! Yapılandırma değildir; kullanıcı düzenlemez. Dosya yoksa ya da bozuksa varsayılan
//! kullanılır, uygulama durmaz (NF-09).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Dosya adı.
pub const FILE_NAME: &str = "state.toml";

/// Sözlerin son açıldığı yer (`[lyrics] open_in = "last"` için).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsSpot {
    #[default]
    Notch,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    /// Sözlerin son açıldığı yer.
    pub lyrics_last: LyricsSpot,
    /// Süzülen pencerenin ekran dikdörtgeni (piksel: sol, üst, sağ, alt).
    pub lyrics_window: Option<[i32; 4]>,
}

/// Varsayılan dosya yolu.
pub fn path() -> Option<PathBuf> {
    crate::config::local_dir().map(|d| d.join(FILE_NAME))
}

/// Okur; dosya yoksa ya da bozuksa varsayılan.
pub fn load(path: &Path) -> AppState {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Yazar (dizini gerekirse oluşturur). Hata yalnızca türüyle döner; kullanıcı verisi
/// içermez.
pub fn save(path: &Path, state: &AppState) -> Result<(), &'static str> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|_| "state_dir")?;
    }
    let text = toml::to_string(state).map_err(|_| "state_encode")?;
    fs::write(path, text).map_err(|_| "state_write")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-state-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d.join(FILE_NAME)
    }

    #[test]
    fn roundtrip_and_defaults() {
        let p = temp("rt");
        assert_eq!(load(&p), AppState::default(), "dosya yok");
        let s = AppState {
            lyrics_last: LyricsSpot::Window,
            lyrics_window: Some([10, 20, 390, 316]),
        };
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
        fs::write(&p, "lyrics_last = 5\n[[[").unwrap();
        assert_eq!(load(&p), AppState::default(), "bozuk dosya");
    }
}
