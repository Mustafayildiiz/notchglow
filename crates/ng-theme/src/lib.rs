// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow tema token'ları (V-01..V-05, ADR 0009).
//!
//! [`tokens`] modülü Figma değişkenlerinden üretilir (`tools/ng-tokens`); adlar Figma ile
//! birebir aynıdır: `color/surface` → `tokens::color::SURFACE`. Moda bağlı değerler tablo
//! olarak tutulur ve [`Look`] (tema × ton × şekil) ile okunur:
//!
//! ```
//! use ng_theme::{Look, Theme, Tone, Shape, tokens};
//! let look = Look { theme: Theme::LiquidGlass, tone: Tone::Koyu, shape: Shape::YuzenAda, ..Look::default() };
//! let surface = tokens::color::SURFACE.at(look);
//! let width = tokens::shape::CLOSED_WIDTH.at(look);
//! assert_eq!(width, 220.0);
//! assert!(surface.a < 1.0);
//! ```
#![forbid(unsafe_code)]

/// Tema (Figma "Tema" koleksiyonu, V-01). Sıra Figma mod sırasıyla aynıdır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Theme {
    #[default]
    LiquidGlass,
    MaterialYou,
    BuzluCam,
    Duz,
    YuksekKontrast,
}

impl Theme {
    pub const ALL: [Theme; 5] = [
        Theme::LiquidGlass,
        Theme::MaterialYou,
        Theme::BuzluCam,
        Theme::Duz,
        Theme::YuksekKontrast,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Figma'daki mod adı.
    pub const fn figma_name(self) -> &'static str {
        match self {
            Theme::LiquidGlass => "Liquid Glass",
            Theme::MaterialYou => "Material You",
            Theme::BuzluCam => "Buzlu Cam",
            Theme::Duz => "Düz",
            Theme::YuksekKontrast => "Yüksek Kontrast",
        }
    }
}

/// Ton (Figma "Ton" koleksiyonu): koyu veya açık.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tone {
    #[default]
    Koyu,
    Acik,
}

impl Tone {
    pub const ALL: [Tone; 2] = [Tone::Koyu, Tone::Acik];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn figma_name(self) -> &'static str {
        match self {
            Tone::Koyu => "Koyu",
            Tone::Acik => "Açık",
        }
    }
}

/// Notch şekli (Figma "Şekil" koleksiyonu, V-02). Varsayılan yüzen adadır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Shape {
    Notch,
    #[default]
    YuzenAda,
}

impl Shape {
    pub const ALL: [Shape; 2] = [Shape::Notch, Shape::YuzenAda];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn figma_name(self) -> &'static str {
        match self {
            Shape::Notch => "Notch",
            Shape::YuzenAda => "Yüzen Ada",
        }
    }
}

/// Bir görünüm birleşimi: tema × ton × şekil (V-03: hepsi birlikte uygulanır).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Look {
    pub theme: Theme,
    pub tone: Tone,
    pub shape: Shape,
    /// Kullanıcı özelleştirmesi (V-06); varsayılanda token'lar değişmez.
    pub custom: Custom,
}

/// Doğrusal olmayan (sRGB) RGBA renk; bileşenler 0–1 aralığında, Figma ile aynı.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
}

/// Yalnızca temaya bağlı değer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByTheme<T>(pub [T; 5]);

impl<T: Copy> ByTheme<T> {
    pub const fn get(&self, theme: Theme) -> T {
        self.0[theme.index()]
    }

    pub const fn at(&self, look: Look) -> T {
        self.get(look.theme)
    }
}

/// Yalnızca tona bağlı değer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByTone<T>(pub [T; 2]);

impl<T: Copy> ByTone<T> {
    pub const fn get(&self, tone: Tone) -> T {
        self.0[tone.index()]
    }

    pub const fn at(&self, look: Look) -> T {
        self.get(look.tone)
    }
}

/// Tema ve tona bağlı değer (ör. renk rolleri).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByThemeTone<T>(pub [[T; 2]; 5]);

impl<T: Copy> ByThemeTone<T> {
    pub const fn get(&self, theme: Theme, tone: Tone) -> T {
        self.0[theme.index()][tone.index()]
    }

    pub const fn at(&self, look: Look) -> T {
        self.get(look.theme, look.tone)
    }
}

/// Yalnızca şekle bağlı değer (ölçüler, yarıçaplar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByShape<T>(pub [T; 2]);

impl<T: Copy> ByShape<T> {
    pub const fn get(&self, shape: Shape) -> T {
        self.0[shape.index()]
    }

    pub const fn at(&self, look: Look) -> T {
        self.get(look.shape)
    }
}

/// Figma değişkenlerinden üretilmiş token'lar. Elle düzenlenmez: `cargo run -p ng-tokens`.
#[rustfmt::skip]
#[path = "generated.rs"]
pub mod tokens;

mod custom;
pub use custom::{Custom, contrast, luminance, range};

#[cfg(test)]
mod tests;
