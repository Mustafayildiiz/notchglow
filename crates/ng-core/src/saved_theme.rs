// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Temalarım (V-07): kullanıcının kaydettiği tema bileşimleri ve `.notchtheme` dosyası.
//! Dosya, yapılandırmayla aynı TOML biçimindedir; içe aktarırken her alan doğrulanır
//! (NF-09): geçersiz değer yok sayılır, ad zorunludur.

use serde::{Deserialize, Serialize};

use crate::config::{Custom, ShapeChoice, ThemeChoice, ToneChoice};

/// Kaydedilebilecek en çok tema.
pub const MAX_THEMES: usize = 12;
/// Adın en çok karakter sayısı.
pub const MAX_NAME: usize = 24;
/// İçe aktarılan dosyanın en büyük boyutu (bayt).
pub const MAX_FILE: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedTheme {
    pub name: String,
    pub theme: ThemeChoice,
    pub tone: ToneChoice,
    pub shape: ShapeChoice,
    pub custom: Custom,
}

/// Adı temizler: denetim karakterleri atılır, kenar boşlukları kırpılır, uzunluk sınırlanır.
pub fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect()
}

impl SavedTheme {
    /// Bir TOML tablosundan; adı yoksa ya da boşsa `None`.
    pub fn from_value(v: &toml::Value) -> Option<Self> {
        let name = clean_name(v.get("name")?.as_str()?);
        if name.is_empty() {
            return None;
        }
        let pick = |k: &str| v.get(k).cloned();
        Some(Self {
            name,
            theme: pick("theme")
                .and_then(|x| ThemeChoice::deserialize(x).ok())
                .unwrap_or_default(),
            tone: pick("tone")
                .and_then(|x| ToneChoice::deserialize(x).ok())
                .unwrap_or_default(),
            shape: pick("shape")
                .and_then(|x| ShapeChoice::deserialize(x).ok())
                .unwrap_or_default(),
            custom: pick("custom")
                .and_then(|x| Custom::deserialize(x).ok())
                .unwrap_or_default(),
        })
    }

    /// `.notchtheme` dosyasının metni.
    pub fn to_file(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// `.notchtheme` dosyasını çözer; büyük ya da bozuk dosya `None`.
    pub fn parse_file(text: &str) -> Option<Self> {
        if text.len() > MAX_FILE {
            return None;
        }
        Self::from_value(&toml::from_str::<toml::Value>(text).ok()?)
    }
}

/// Yapılandırmadaki `themes` dizisi: bozuk öğeler atılır, fazlası kesilir.
pub fn lenient_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SavedTheme>, D::Error> {
    let v = Option::<Vec<toml::Value>>::deserialize(d)?.unwrap_or_default();
    Ok(v.iter()
        .filter_map(SavedTheme::from_value)
        .take(MAX_THEMES)
        .collect())
}

/// Kullanılmayan en küçük numarayla `"{prefix} {n}"`.
pub fn next_name(prefix: &str, existing: &[SavedTheme]) -> String {
    (1..)
        .map(|n| format!("{prefix} {n}"))
        .find(|c| !existing.iter().any(|t| &t.name == c))
        .unwrap_or_default()
}

/// Aynı ad varsa sonuna sayı ekleyerek tekil yapar.
pub fn unique_name(name: &str, existing: &[SavedTheme]) -> String {
    let base = clean_name(name);
    if !existing.iter().any(|t| t.name == base) {
        return base;
    }
    (2..)
        .map(|n| {
            let suffix = format!(" {n}");
            let keep: String = base.chars().take(MAX_NAME - suffix.len()).collect();
            format!("{keep}{suffix}")
        })
        .find(|c| !existing.iter().any(|t| &t.name == c))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SavedTheme {
        SavedTheme {
            name: "Gece Mavisi".into(),
            theme: ThemeChoice::BuzluCam,
            tone: ToneChoice::Acik,
            shape: ShapeChoice::YuzenAda,
            custom: Custom {
                accent: Some([0x12, 0x34, 0x56]),
                size: Some(110),
                ..Custom::default()
            },
        }
    }

    #[test]
    fn file_round_trips() {
        let t = sample();
        assert_eq!(SavedTheme::parse_file(&t.to_file()), Some(t));
    }

    #[test]
    fn bad_files_are_rejected_or_defaulted() {
        assert_eq!(SavedTheme::parse_file("not toml ["), None);
        assert_eq!(SavedTheme::parse_file("theme = \"duz\""), None, "ad şart");
        assert_eq!(SavedTheme::parse_file("name = \"  \""), None);
        let big = format!("name = \"x\"\n# {}", "a".repeat(MAX_FILE));
        assert_eq!(SavedTheme::parse_file(&big), None);
        let t = SavedTheme::parse_file("name = \"A\"\ntheme = \"yok\"\n[custom]\nsize = 999")
            .expect("ad yeter");
        assert_eq!(t.theme, ThemeChoice::default());
        assert_eq!(t.custom.size, None, "aralık dışı değer atılır");
    }

    #[test]
    fn names_are_cleaned_and_unique() {
        assert_eq!(clean_name("  a\u{0}b\n "), "ab");
        assert_eq!(clean_name(&"x".repeat(100)).chars().count(), MAX_NAME);
        let list = vec![sample()];
        assert_eq!(next_name("Tema", &list), "Tema 1");
        let mut t2 = sample();
        t2.name = "Tema 1".into();
        assert_eq!(next_name("Tema", &[t2]), "Tema 2");
        assert_eq!(unique_name("Gece Mavisi", &list), "Gece Mavisi 2");
        assert_eq!(unique_name("Yeni", &list), "Yeni");
    }
}
