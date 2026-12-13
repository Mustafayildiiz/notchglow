// SPDX-License-Identifier: LicenseRef-NotchGlow
//! DIP geometrisi ve piksele dönüşüm (N-06).

use ng_platform::geom::{RectPx, RegionShape};

/// DIP cinsinden dikdörtgen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectDip {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectDip {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Her yöne `d` DIP büyütür.
    pub fn inflate(&self, d: f32) -> Self {
        Self::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    /// Kenarlar ayrı ayrı yuvarlanır; böylece bitişik dikdörtgenler piksel boşluğu
    /// bırakmaz.
    pub fn to_px(&self, scale: f32) -> RectPx {
        RectPx::new(
            px(self.x, scale),
            px(self.y, scale),
            px(self.right(), scale),
            px(self.bottom(), scale),
        )
    }
}

/// Üst ve alt köşe yarıçapı (DIP). Notch şeklinde üst 0'dır (V-02).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Radii {
    pub top: f32,
    pub bottom: f32,
}

impl Radii {
    pub const fn new(top: f32, bottom: f32) -> Self {
        Self { top, bottom }
    }

    /// Yarıçaplar dikdörtgenin yarı yüksekliğini ve genişliğini aşamaz.
    pub fn clamp_to(&self, r: &RectDip) -> Self {
        let max = (r.w.min(r.h) / 2.0).max(0.0);
        Self::new(self.top.clamp(0.0, max), self.bottom.clamp(0.0, max))
    }
}

/// Bir şekil: dikdörtgen + köşe yarıçapları (DIP).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShapeDip {
    pub rect: RectDip,
    pub radii: Radii,
}

impl ShapeDip {
    /// Fare isabet bölgesi: şekil `margin` DIP büyütülür (spike 03: kapalı +2, açık +8).
    pub fn region(&self, margin: f32, scale: f32) -> RegionShape {
        let r = self.rect.inflate(margin);
        RegionShape {
            rect: r.to_px(scale),
            radius_top: px(self.radii.top + margin, scale),
            radius_bottom: px(self.radii.bottom + margin, scale),
        }
    }
}

/// DIP → piksel (en yakın tamsayı).
pub fn px(dip: f32, scale: f32) -> i32 {
    (dip * scale).round() as i32
}

/// DPI → ölçek (96 DPI = 1,0).
pub fn scale_of(dpi: u32) -> f32 {
    dpi as f32 / 96.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_px_rounds_edges() {
        // %125: 190 DIP = 237,5 px. Kenarlar ayrı yuvarlanır.
        let r = RectDip::new(115.0, 14.0, 190.0, 34.0).to_px(1.25);
        assert_eq!(r, RectPx::new(144, 18, 381, 60));
        assert_eq!(scale_of(120), 1.25);
    }

    #[test]
    fn region_has_margin() {
        let s = ShapeDip {
            rect: RectDip::new(10.0, 0.0, 190.0, 34.0),
            radii: Radii::new(0.0, 14.0),
        };
        let g = s.region(2.0, 1.0);
        assert_eq!(g.rect, RectPx::new(8, -2, 202, 36));
        assert_eq!((g.radius_top, g.radius_bottom), (2, 16));
    }

    #[test]
    fn radii_are_clamped() {
        let r = RectDip::new(0.0, 0.0, 100.0, 20.0);
        assert_eq!(Radii::new(30.0, 5.0).clamp_to(&r), Radii::new(10.0, 5.0));
    }
}
