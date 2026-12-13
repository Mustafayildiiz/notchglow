// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kullanıcı özelleştirmesi (V-06, S-02): temanın token'larının üzerine binen değerler.
//!
//! Her alan `None` ise sonuç token'ın kendisidir; böylece özelleştirilmemiş bir kurulumun
//! görünümü hiç değişmez. Değerler tamsayıdır: [`Look`] içinde taşınır ve `Eq`/`Hash` kalır.

use crate::{Color, Look, tokens};

/// Ayarlar penceresinin "Özelleştirme" sayfasındaki değerler. Yüzdeler 0–100 (boyut, yazı ve
/// hız için 100 = değişmez).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Custom {
    /// Vurgu rengi (RGB); `None`: temanın vurgusu.
    pub accent: Option<[u8; 3]>,
    pub surface: Option<u8>,
    /// Cam arka plan (bulanıklık) açık mı; yalnızca temada cam varsa anlamlı.
    pub blur: Option<bool>,
    pub shadow: Option<bool>,
    pub rim: Option<bool>,
    /// Gren yoğunluğu; 0 kapalı.
    pub grain: Option<u8>,
    /// Albüm tonunun yüzeye karışımı.
    pub tint: Option<u8>,
    pub size: Option<u8>,
    pub corner: Option<u8>,
    pub font: Option<u8>,
    pub speed: Option<u8>,
    pub reduce_motion: bool,
}

/// Aralıklar: ayarlar penceresi ve yapılandırma aynı sınırları kullanır.
pub mod range {
    pub const SIZE: (u8, u8) = (80, 130);
    pub const CORNER: (u8, u8) = (0, 150);
    pub const FONT: (u8, u8) = (90, 125);
    pub const SPEED: (u8, u8) = (50, 200);
}

fn k(v: Option<u8>, (lo, hi): (u8, u8)) -> f32 {
    f32::from(v.unwrap_or(100).clamp(lo, hi)) / 100.0
}

fn channel(c: u8) -> f32 {
    f32::from(c) / 255.0
}

/// Göreli parlaklık (WCAG).
pub fn luminance(c: Color) -> f32 {
    let lin = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// İki rengin karşıtlık oranı (WCAG).
pub fn contrast(a: Color, b: Color) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Açık tonda yüzey rengi çarpanı (saf beyaz 1,0 → %92).
pub const LIGHT_SOFTEN: f32 = 0.92;

/// Teması parıltısız (Liquid Glass, Yüksek Kontrast) olana açılan kenar ışığı yüzdesi.
const OPT_IN_LIGHT: f32 = 28.0;

impl Look {
    pub fn accent(self) -> Color {
        match self.custom.accent {
            Some([r, g, b]) => Color::rgba(channel(r), channel(g), channel(b), 1.0),
            None => tokens::color::ACCENT.at(self),
        }
    }

    /// Vurgu üstündeki yazı: özel vurguda beyaz ya da siyahtan karşıtlığı yüksek olan.
    pub fn on_accent(self) -> Color {
        if self.custom.accent.is_none() {
            return tokens::color::ON_ACCENT.at(self);
        }
        let (white, black) = (
            Color::rgba(1.0, 1.0, 1.0, 1.0),
            Color::rgba(0.0, 0.0, 0.0, 1.0),
        );
        let a = self.accent();
        if contrast(a, white) >= contrast(a, black) {
            white
        } else {
            black
        }
    }

    /// Yüzey rengi. Açık tonda saf beyaz göz alır: bileşenler [`LIGHT_SOFTEN`] ile kısılır
    /// (yumuşak açık gri); koyu ton ve opaklık (alfa) değişmez.
    pub fn surface(self) -> Color {
        let base = self.softened(tokens::color::SURFACE.at(self));
        match self.custom.surface {
            Some(p) => Color {
                a: f32::from(p.min(100)) / 100.0,
                ..base
            },
            None => base,
        }
    }

    /// Açık tonda rengin RGB bileşenlerini kısar; koyu tonda aynen döner.
    pub fn softened(self, c: Color) -> Color {
        if self.tone == crate::Tone::Acik {
            Color {
                r: c.r * LIGHT_SOFTEN,
                g: c.g * LIGHT_SOFTEN,
                b: c.b * LIGHT_SOFTEN,
                ..c
            }
        } else {
            c
        }
    }

    /// Cam bulanıklığı (token değeri ya da kapalı).
    pub fn blur(self) -> f32 {
        let v = tokens::effect::BLUR.at(self);
        if self.custom.blur == Some(false) {
            0.0
        } else {
            v
        }
    }

    pub fn shadow(self) -> bool {
        self.custom
            .shadow
            .unwrap_or_else(|| tokens::fx::SHADOW.at(self))
    }

    /// Kenar ışığı: müzik çalarken notch'un arkasındaki yumuşak parıltı (X-01).
    /// Varsayılanı temanın parıltısı olmasıdır.
    pub fn rim(self) -> bool {
        self.custom
            .rim
            .unwrap_or_else(|| tokens::fx::GLOW_STRENGTH.at(self) > 0.0)
    }

    /// Kenar ışığının opaklığı (0–1); 0: ışık yok. Parıltısı olmayan temada kullanıcı
    /// açarsa [`OPT_IN_LIGHT`] kullanılır.
    pub fn rim_strength(self) -> f32 {
        if !self.rim() {
            return 0.0;
        }
        let own = tokens::fx::GLOW_STRENGTH.at(self);
        (if own > 0.0 { own } else { OPT_IN_LIGHT }) / 100.0
    }

    /// Gren opaklığı yüzdesi; 0: gren yok.
    pub fn grain(self) -> f32 {
        match self.custom.grain {
            Some(p) => f32::from(p.min(100)),
            None if tokens::fx::GRAIN.at(self) => tokens::fx::GRAIN_OPACITY.at(self),
            None => 0.0,
        }
    }

    /// Albüm tonunun karışım yüzdesi.
    pub fn tint(self) -> f32 {
        self.custom.tint.map_or_else(
            || tokens::fx::ALBUM_TINT_STRENGTH.at(self),
            |p| f32::from(p.min(100)),
        )
    }

    pub fn size_scale(self) -> f32 {
        k(self.custom.size, range::SIZE)
    }

    pub fn corner_scale(self) -> f32 {
        k(self.custom.corner, range::CORNER)
    }

    pub fn font_scale(self) -> f32 {
        k(self.custom.font, range::FONT)
    }

    /// Animasyon hızı çarpanı; hareketi azalt açıkken 1 (yaylar zaten kapanır).
    pub fn speed_scale(self) -> f32 {
        k(self.custom.speed, range::SPEED)
    }
}
