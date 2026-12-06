// SPDX-License-Identifier: MIT
//! Notch şekilleri ve pencere sınırları (N-01, N-02, N-06, N-08).
//!
//! Dört durumun şekli Figma Şekil koleksiyonundan gelir. Açık panelin yüksekliği içeriğe
//! göre değişir (medya 224, seçici 368; `panel`); pencere en büyük açık panele göre ölçülür; şekil penceresinin üst ortasına yerleşir. Kısa genişlemenin genişliği
//! içeriğe göre değişir ama `shape/short-min-width`'ten küçük, açık genişlikten büyük
//! olmaz.

use ng_anim::SpringParams;
use ng_platform::geom::RectPx;
use ng_platform::monitor::MonitorInfo;
use ng_render::{Radii, RectDip, ShapeDip};
use ng_theme::{ByShape, Look, Shape, Theme, Tone, tokens};

use crate::state::{Phase, SpringKind};

/// Açık şekil çevresindeki pay (DIP; spike 03: açık bölge +8).
pub const OPEN_MARGIN: f32 = 8.0;
/// Kapalı şeklin isabet payı (DIP; spike 03).
pub const CLOSED_MARGIN: f32 = 2.0;

/// Ayarlardaki seçimden görünüm.
pub fn look_of(n: &ng_core::config::Notch, c: &ng_core::config::Custom) -> Look {
    use ng_core::config::{ShapeChoice, ThemeChoice, ToneChoice};
    Look {
        theme: match n.theme {
            ThemeChoice::LiquidGlass => Theme::LiquidGlass,
            ThemeChoice::MaterialYou => Theme::MaterialYou,
            ThemeChoice::BuzluCam => Theme::BuzluCam,
            ThemeChoice::Duz => Theme::Duz,
            ThemeChoice::YuksekKontrast => Theme::YuksekKontrast,
        },
        tone: match n.tone {
            ToneChoice::Koyu => Tone::Koyu,
            ToneChoice::Acik => Tone::Acik,
        },
        shape: match n.shape {
            ShapeChoice::Notch => Shape::Notch,
            ShapeChoice::YuzenAda => Shape::YuzenAda,
        },
        custom: custom_of(c),
    }
}

/// Ayardaki özelleştirmeden tema katmanının değerleri.
pub fn custom_of(c: &ng_core::config::Custom) -> ng_theme::Custom {
    ng_theme::Custom {
        accent: c.accent,
        surface: c.surface,
        blur: c.blur,
        shadow: c.shadow,
        rim: c.rim,
        grain: c.grain,
        tint: c.tint,
        size: c.size,
        corner: c.corner,
        font: c.font,
        speed: c.speed,
        reduce_motion: c.reduce_motion,
    }
}

/// Geçişin yay parametreleri (Figma Hareket koleksiyonu).
pub fn spring(kind: SpringKind) -> SpringParams {
    use tokens::spring::*;
    let (k, c) = match kind {
        SpringKind::Open => (STIFFNESS, DAMPING),
        SpringKind::Close => (CLOSE_STIFFNESS, CLOSE_DAMPING),
        SpringKind::Short => (SHORT_STIFFNESS, SHORT_DAMPING),
        SpringKind::Reveal => (REVEAL_STIFFNESS, REVEAL_DAMPING),
    };
    SpringParams {
        stiffness: f64::from(k),
        damping: f64::from(c),
        mass: f64::from(MASS),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub look: Look,
    pub scale: f32,
    /// Pencerenin DIP boyutu.
    pub win_w: f32,
    pub win_h: f32,
    /// Pencerenin ekran dikdörtgeni (piksel).
    pub bounds: RectPx,
    closed: ShapeDip,
    hover: ShapeDip,
    open: ShapeDip,
    short_h: f32,
    short_min_w: f32,
    short_radii: Radii,
    top: f32,
    short_w: f32,
    /// Açık panelin en küçük yüksekliği (`shape/open-height`).
    open_min_h: f32,
}

impl Layout {
    /// Notch'u `mon` monitörünün üst ortasına yerleştirir.
    pub fn new(look: Look, mon: &MonitorInfo) -> Self {
        let sh = |v: ByShape<f32>| v.at(look);
        let top = sh(tokens::shape::MARGIN_TOP);
        let (open_w, open_h) = (
            sh(tokens::shape::OPEN_WIDTH),
            sh(tokens::shape::OPEN_HEIGHT),
        );
        let win_w = open_w + 2.0 * OPEN_MARGIN;
        let win_h = top + open_h.max(crate::panel::OPEN_MAX_H) + OPEN_MARGIN;
        let scale = mon.scale();
        let w_px = (win_w * scale).round() as i32;
        let h_px = (win_h * scale).round() as i32;
        let x = mon.rect.left + (mon.rect.width() - w_px) / 2;
        let bounds = RectPx::new(x, mon.rect.top, x + w_px, mon.rect.top + h_px);
        let centered = |w: f32, h: f32, rt: f32, rb: f32| ShapeDip {
            rect: RectDip::new((win_w - w) / 2.0, top, w, h),
            radii: Radii::new(rt, rb),
        };
        use tokens::shape::*;
        let short_min_w = sh(SHORT_MIN_WIDTH);
        Self {
            look,
            scale,
            win_w,
            win_h,
            bounds,
            closed: centered(
                sh(CLOSED_WIDTH),
                sh(CLOSED_HEIGHT),
                sh(CLOSED_RADIUS_TOP),
                sh(CLOSED_RADIUS_BOTTOM),
            ),
            hover: centered(
                sh(HOVER_WIDTH),
                sh(HOVER_HEIGHT),
                sh(HOVER_RADIUS_TOP),
                sh(HOVER_RADIUS_BOTTOM),
            ),
            open: centered(open_w, open_h, sh(OPEN_RADIUS_TOP), sh(OPEN_RADIUS_BOTTOM)),
            short_h: sh(SHORT_HEIGHT),
            short_min_w,
            short_radii: Radii::new(sh(SHORT_RADIUS_TOP), sh(SHORT_RADIUS_BOTTOM)),
            top,
            short_w: short_min_w,
            open_min_h: open_h,
        }
    }

    /// Kısa genişlemenin içerik genişliği (DIP, yatay iç boşluk dahil).
    pub fn set_short_content(&mut self, content_w: f32) {
        self.short_w = content_w.clamp(self.short_min_w, self.open.rect.w);
    }

    /// Açık panelin içerik yüksekliği (DIP); token'dan küçük, pencereden büyük olmaz.
    pub fn set_open_height(&mut self, h: f32) {
        let max = self.win_h - self.top - OPEN_MARGIN;
        self.open.rect.h = h.clamp(self.open_min_h, max);
    }

    pub fn shape(&self, phase: Phase) -> ShapeDip {
        match phase {
            Phase::Closed => self.closed,
            Phase::Hover => self.hover,
            Phase::Open => self.open,
            Phase::Short => ShapeDip {
                rect: RectDip::new(
                    (self.win_w - self.short_w) / 2.0,
                    self.top,
                    self.short_w,
                    self.short_h,
                ),
                radii: self.short_radii,
            },
        }
    }

    /// İsabet payı: kapalı şekilde dar, diğerlerinde geniş (spike 03).
    pub fn margin(phase: Phase) -> f32 {
        if phase == Phase::Closed {
            CLOSED_MARGIN
        } else {
            OPEN_MARGIN
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(left: i32, dpi: u32) -> MonitorInfo {
        let w = (1920.0 * dpi as f32 / 96.0) as i32;
        MonitorInfo {
            rect: RectPx::new(left, 0, left + w, 1080),
            work: RectPx::new(left, 0, left + w, 1040),
            dpi,
            ..Default::default()
        }
    }

    fn look(shape: Shape) -> Look {
        Look {
            shape,
            ..Look::default()
        }
    }

    #[test]
    fn window_is_centered_and_fits_open_shape() {
        let l = Layout::new(look(Shape::YuzenAda), &mon(0, 96));
        assert_eq!(l.bounds.width(), (400.0 + 16.0) as i32);
        assert_eq!(l.bounds.left, (1920 - 416) / 2);
        let open = l.shape(Phase::Open);
        assert!(open.rect.right() <= l.win_w && open.rect.bottom() <= l.win_h);
        // Yüzen ada üstten 8 DIP boşluklu (tasarım v2); notch üste yapışık.
        assert_eq!(open.rect.y, 8.0);
        assert_eq!(
            Layout::new(look(Shape::Notch), &mon(0, 96))
                .shape(Phase::Open)
                .rect
                .y,
            0.0
        );
    }

    #[test]
    fn shapes_follow_tokens() {
        let l = Layout::new(look(Shape::YuzenAda), &mon(0, 96));
        let s = |p| {
            let r = l.shape(p).rect;
            (r.w, r.h)
        };
        // Tasarım v2 (`231:2`, docs/tasarim/arayuz.md).
        assert_eq!(s(Phase::Closed), (220.0, 36.0));
        assert_eq!(s(Phase::Hover), (236.0, 40.0));
        assert_eq!(s(Phase::Short), (240.0, 40.0));
        assert_eq!(s(Phase::Open), (400.0, 168.0));
        // Hepsi yatayda ortalı.
        for p in [Phase::Closed, Phase::Hover, Phase::Short, Phase::Open] {
            let r = l.shape(p).rect;
            assert!((r.x + r.w / 2.0 - l.win_w / 2.0).abs() < 1e-3);
        }
    }

    #[test]
    fn short_width_is_clamped() {
        let mut l = Layout::new(look(Shape::YuzenAda), &mon(0, 96));
        l.set_short_content(320.0);
        assert_eq!(l.shape(Phase::Short).rect.w, 320.0);
        l.set_short_content(10.0);
        assert_eq!(l.shape(Phase::Short).rect.w, 240.0);
        l.set_short_content(9999.0);
        assert_eq!(l.shape(Phase::Short).rect.w, 400.0);
    }

    #[test]
    fn open_height_follows_content_and_window_fits_largest() {
        let mut l = Layout::new(look(Shape::YuzenAda), &mon(0, 96));
        assert_eq!(l.win_h, 8.0 + 374.0 + OPEN_MARGIN);
        l.set_open_height(230.0);
        assert_eq!(l.shape(Phase::Open).rect.h, 230.0);
        l.set_open_height(374.0);
        let open = l.shape(Phase::Open);
        assert!(open.rect.bottom() + OPEN_MARGIN <= l.win_h + 1e-3);
        l.set_open_height(10.0);
        assert_eq!(l.shape(Phase::Open).rect.h, 168.0, "token en küçük");
        l.set_open_height(9999.0);
        assert_eq!(l.shape(Phase::Open).rect.h, 374.0);
    }

    #[test]
    fn second_monitor_and_dpi() {
        let l = Layout::new(look(Shape::YuzenAda), &mon(1920, 144));
        assert_eq!(l.scale, 1.5);
        assert_eq!(l.bounds.width(), (416.0f32 * 1.5).round() as i32);
        let center = (l.bounds.left + l.bounds.right) / 2;
        assert!((center - (1920 + 2880 / 2)).abs() <= 1);
    }

    #[test]
    fn config_maps_to_look() {
        let mut n = ng_core::config::Notch::default();
        assert_eq!(
            look_of(&n, &ng_core::config::Custom::default()),
            Look::default()
        );
        n.theme = ng_core::config::ThemeChoice::YuksekKontrast;
        n.tone = ng_core::config::ToneChoice::Acik;
        n.shape = ng_core::config::ShapeChoice::Notch;
        assert_eq!(
            look_of(&n, &ng_core::config::Custom::default()),
            Look {
                theme: Theme::YuksekKontrast,
                tone: Tone::Acik,
                shape: Shape::Notch,
                ..Look::default()
            }
        );
    }

    #[test]
    fn springs_follow_figma() {
        assert_eq!(spring(SpringKind::Open), SpringParams::DEFAULT);
        let c = spring(SpringKind::Close);
        assert_eq!((c.stiffness, c.damping), (340.0, 34.0));
        let s = spring(SpringKind::Short);
        assert_eq!((s.stiffness, s.damping), (380.0, 34.0));
        let r = spring(SpringKind::Reveal);
        assert_eq!((r.stiffness, r.damping), (200.0, 24.0));
        // İniş açılıştan yavaş ama aşımsız (sönüm oranı ≥ 0,8).
        assert!(r.stiffness < SpringParams::DEFAULT.stiffness);
        assert!(r.damping / (2.0 * (r.stiffness * r.mass).sqrt()) >= 0.8);
    }
}
