// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Medya ses çubuğunun yerleşimi ve çizimi (M-02; Figma `268:32503`, kullanıcı tasarımı
//! 2026-12-04). Açık panelin ya da süzülen söz penceresinin altında ayrı bir parçadır:
//! 360×36, 9 aralıkla, tutamacın (93 geniş) altında ortalı. Gövdesi panelle aynıdır.
//!
//! Dikdörtgenler çubuğun sol üstüne göredir (DIP). Saf kod: test edilir.

use ng_core::Volume;
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::paint::Texts;
use crate::panel;
use crate::view::Body;

/// Çubuk (en geniş hali), panelle arası ve pencerenin yay aşımı payı.
pub(crate) const WIDTH: f32 = 360.0;
pub(crate) const HEIGHT: f32 = 36.0;
pub(crate) const GAP: f32 = 9.0;
pub(crate) const PAD: f32 = 8.0;
/// Çubuğun içinden büyüdüğü çizgi (ses düğmesi kadar geniş).
pub(crate) const HANDLE_W: f32 = 93.0;
pub(crate) const HANDLE_H: f32 = 5.0;
/// Bir tekerlek çentiği (yüzde).
const WHEEL_STEP: i32 = 5;

/// Çubukta fare neyin üstünde.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum VHit {
    #[default]
    None,
    Mute,
    /// Ses izi; yüzde.
    Level(u8),
}

impl VHit {
    pub fn same_target(self, o: VHit) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&o)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VolumeLayout {
    pub w: f32,
}

impl VolumeLayout {
    fn mute(&self) -> RectDip {
        RectDip::new(8.0, 2.0, 32.0, 32.0)
    }
    fn track(&self) -> RectDip {
        RectDip::new(50.0, 16.0, (self.w - 50.0 - 58.0).max(1.0), 4.0)
    }
    fn percent(&self) -> RectDip {
        RectDip::new(self.w - 50.0, 10.0, 34.0, 16.0)
    }

    /// Yatay konumdan yüzde (sürüklerken izin dışına taşabilir).
    pub fn level_at(&self, x: f32) -> u8 {
        let t = self.track();
        (((x - t.x) / t.w).clamp(0.0, 1.0) * 100.0).round() as u8
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= 0.0 && y >= 0.0 && x < self.w && y < HEIGHT
    }

    pub fn hit(&self, x: f32, y: f32) -> VHit {
        if !self.contains(x, y) {
            return VHit::None;
        }
        let (m, t) = (self.mute(), self.track());
        if x < m.x + m.w {
            VHit::Mute
        } else if x >= t.x - 8.0 && x < t.x + t.w + 8.0 {
            VHit::Level(self.level_at(x))
        } else {
            VHit::None
        }
    }
}

/// Tekerlekten yeni yüzde (dokunmatik yüzeyin küçük adımları en az 1).
pub(crate) fn wheel(percent: u8, delta: i16) -> u8 {
    let d = i32::from(delta) * WHEEL_STEP / 120;
    let d = if d == 0 { i32::from(delta.signum()) } else { d };
    (i32::from(percent) + d).clamp(0, 100) as u8
}

/// Açık çubuğun ve tutamaç boyundaki kapalı halinin şekli (`PAD` paylı pencerede).
pub(crate) fn shape(w: f32, open: bool) -> ShapeDip {
    let (sw, sh) = if open {
        (w, HEIGHT)
    } else {
        (HANDLE_W, HANDLE_H)
    };
    ShapeDip {
        rect: RectDip::new(PAD + (w - sw) / 2.0, PAD, sw, sh),
        radii: Radii::new(sh / 2.0, sh / 2.0),
    }
}

/// Ses düğmesi: hoparlör ve o anki düzey (kullanıcı 2026-12-04: düz çizginin sesle ilgili
/// olduğu anlaşılmıyordu). Açık panel ve süzülen pencere ortak kullanır.
pub(crate) fn paint_handle(
    p: &mut Painter<'_>,
    look: Look,
    b: RectDip,
    volume: Option<Volume>,
    active: bool,
) {
    let color = if active {
        tokens::color::TEXT_PRIMARY.at(look)
    } else {
        tokens::color::TEXT_SECONDARY.at(look)
    };
    let muted = volume.is_some_and(|v| v.muted || v.percent == 0);
    let side = b.h;
    let icon = if muted { Icon::SesKapali } else { Icon::Ses };
    p.icon(icon, RectDip::new(b.x, b.y, side, side), color);
    let h = if active { 5.0 } else { 4.0 };
    let x = b.x + side + 6.0;
    let track = RectDip::new(x, b.y + (b.h - h) / 2.0, b.x + b.w - x, h);
    let pill = |r: RectDip| ShapeDip {
        rect: r,
        radii: Radii::new(r.h / 2.0, r.h / 2.0),
    };
    p.fill_shape(pill(track), tokens::color::TRACK.at(look));
    let fill = volume.map_or(0.0, |v| track.w * f32::from(v.percent) / 100.0);
    if fill > 0.0 && !muted {
        p.fill_shape(pill(RectDip::new(track.x, track.y, fill.max(h), h)), color);
    }
}

pub(crate) struct VolumeCtx<'a> {
    pub look: Look,
    pub layout: VolumeLayout,
    pub body: Body,
    /// `None`: oynatıcının ses oturumu yok; çubuk soluk ve etkisiz.
    pub volume: Option<Volume>,
    pub hover: VHit,
    pub dragging: bool,
    pub texts: &'a Texts,
}

pub(crate) fn paint(p: &mut Painter<'_>, c: &VolumeCtx<'_>) {
    let s = shape(c.layout.w, true);
    c.body.paint(p, s);
    p.stroke_shape(
        s,
        tokens::color::STROKE.at(c.look),
        tokens::stroke::HAIRLINE,
    );
    let at = |b: RectDip| RectDip::new(b.x + PAD, b.y + PAD, b.w, b.h);
    let round = |b: RectDip| ShapeDip {
        rect: b,
        radii: Radii::new(b.h / 2.0, b.h / 2.0),
    };
    let primary = tokens::color::TEXT_PRIMARY.at(c.look);
    let secondary = tokens::color::TEXT_SECONDARY.at(c.look);
    let disabled = tokens::color::TEXT_DISABLED.at(c.look);
    let silent = c.volume.is_none_or(|v| v.muted || v.percent == 0);
    let on = c.volume.is_some();

    let m = at(c.layout.mute());
    if on && c.hover == VHit::Mute {
        p.fill_shape(round(m), Color { a: 0.08, ..primary });
    }
    p.icon(
        if silent { Icon::SesKapali } else { Icon::Ses },
        panel::icon_in(m),
        if on { primary } else { disabled },
    );

    let active = on && (c.dragging || matches!(c.hover, VHit::Level(_)));
    let t = at(c.layout.track());
    let h = if active { 6.0 } else { t.h };
    let bar = RectDip::new(t.x, t.y + (t.h - h) / 2.0, t.w, h);
    p.fill_shape(round(bar), tokens::color::TRACK.at(c.look));
    if let Some(v) = c.volume {
        let fill = bar.w * f32::from(v.percent) / 100.0;
        let color = if v.muted { disabled } else { primary };
        if fill > 0.0 {
            p.fill_shape(
                round(RectDip::new(bar.x, bar.y, fill.max(bar.h), bar.h)),
                color,
            );
        }
        if active {
            let k = 14.0;
            p.fill_shape(
                round(RectDip::new(
                    bar.x + fill - k / 2.0,
                    bar.y + (bar.h - k) / 2.0,
                    k,
                    k,
                )),
                primary,
            );
        }
    }
    let (a, b) = &c.texts.volume_percent;
    let text = match c.volume {
        Some(v) => format!("{a}{}{b}", v.percent),
        None => c.texts.volume_none.clone(),
    };
    p.text(
        &text,
        at(c.layout.percent()),
        TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 500,
            color: if silent { disabled } else { secondary },
            align: Align::End,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_follow_layout() {
        for w in [WIDTH, 300.0] {
            let l = VolumeLayout { w };
            assert_eq!(l.hit(20.0, 18.0), VHit::Mute);
            let t = l.track();
            assert_eq!(l.hit(t.x + t.w / 2.0, 18.0), VHit::Level(50));
            assert_eq!(l.hit(t.x - 4.0, 18.0), VHit::Level(0));
            assert_eq!(l.hit(t.x + t.w + 4.0, 18.0), VHit::Level(100));
            assert_eq!(l.hit(w - 10.0, 18.0), VHit::None);
            assert_eq!(l.hit(t.x, 40.0), VHit::None);
            assert_eq!(l.level_at(-500.0), 0);
            assert!(l.percent().x >= t.x + t.w, "yazı ize binmez");
        }
        assert!(VHit::Level(1).same_target(VHit::Level(90)));
        assert!(!VHit::Level(1).same_target(VHit::Mute));
    }

    #[test]
    fn wheel_steps_and_clamps() {
        assert_eq!(wheel(50, 120), 55);
        assert_eq!(wheel(50, -240), 40);
        assert_eq!(wheel(50, 8), 51, "dokunmatik yüzey");
        assert_eq!(wheel(98, 120), 100);
        assert_eq!(wheel(2, -120), 0);
    }

    #[test]
    fn bar_grows_out_of_the_handle() {
        let (o, c) = (shape(WIDTH, true).rect, shape(WIDTH, false).rect);
        assert_eq!((o.w, o.h, c.w), (360.0, 36.0, 93.0));
        assert_eq!(o.x + o.w / 2.0, c.x + c.w / 2.0);
        assert_eq!(o.y, c.y);
    }
}
