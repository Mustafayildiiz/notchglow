// SPDX-License-Identifier: MIT
//! Tepsi simgesi menüsünün yerleşimi ve çizimi (T-24; Figma v2 `250:132408`, ana bileşen
//! `149:27348`). Saf kod: test edilir.
//!
//! Figma'daki altı maddeden yalnızca çalışanlar gösterilir; Ayarlar, NotchGlow taskbar'ı,
//! Odak modu ve güncelleme özellikleri yazılınca [`ITEMS`]'a eklenir.

use ng_platform::geom::RectPx;
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::firefly;
use crate::paint::Texts;
use crate::view::Body;

pub(crate) const WIDTH: f32 = 260.0;
/// İç boşluk 6 ve kenar çizgisi 1.
const INSET: f32 = 7.0;
const GAP: f32 = 2.0;
const HEADER: f32 = 48.0;
const ROW: f32 = 34.0;
const ROW_PAD: f32 = 10.0;
const LOGO: f32 = 28.0;
const ICON: f32 = 16.0;
/// Menü ile simge noktası arası.
const OFFSET: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    /// Notch'u gizle ya da göster.
    Toggle,
    Exit,
}

enum Part {
    Divider,
    Item(Item),
}

const PARTS: [Part; 4] = [
    Part::Divider,
    Part::Item(Item::Toggle),
    Part::Divider,
    Part::Item(Item::Exit),
];
/// Klavyeyle gezme sırası.
pub(crate) const ITEMS: [Item; 2] = [Item::Toggle, Item::Exit];

fn parts() -> impl Iterator<Item = (&'static Part, RectDip)> {
    let mut y = INSET + HEADER + GAP;
    PARTS.iter().map(move |p| {
        let h = match p {
            Part::Divider => tokens::stroke::HAIRLINE,
            Part::Item(_) => ROW,
        };
        let r = RectDip::new(INSET, y, WIDTH - 2.0 * INSET, h);
        y += h + GAP;
        (p, r)
    })
}

pub(crate) fn height() -> f32 {
    parts().last().map_or(0.0, |(_, r)| r.bottom()) + INSET
}

pub(crate) fn hit(x: f32, y: f32) -> Option<Item> {
    parts().find_map(|(p, r)| match p {
        Part::Item(i) if x >= r.x && x < r.right() && y >= r.y && y < r.bottom() => Some(*i),
        _ => None,
    })
}

/// Klavyeyle komşu madde; uçta başa döner.
pub(crate) fn next(from: Option<Item>, forward: bool) -> Item {
    let n = ITEMS.len();
    let i = from.and_then(|f| ITEMS.iter().position(|i| *i == f));
    ITEMS[match (i, forward) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    }]
}

pub(crate) fn shape(look: Look) -> ShapeDip {
    let r = tokens::radius::CARD.at(look);
    ShapeDip {
        rect: RectDip::new(0.0, 0.0, WIDTH, height()),
        radii: Radii::new(r, r),
    }
}

/// Menünün yeri (piksel): simgenin üstünde ortalı; görev çubuğu hangi kenarda olursa olsun
/// çalışma alanından taşmaz. Üstte yer yoksa altta açılır.
pub(crate) fn place((x, y): (i32, i32), work: RectPx, scale: f32) -> RectPx {
    let px = |d: f32| (d * scale).round() as i32;
    let (w, h, gap) = (px(WIDTH), px(height()), px(OFFSET));
    let left = (x - w / 2).min(work.right - gap - w).max(work.left + gap);
    let above = y.min(work.bottom) - gap - h;
    let top = if above >= work.top + gap {
        above
    } else {
        y.max(work.top) + gap
    };
    let top = top.min(work.bottom - gap - h).max(work.top + gap);
    RectPx::new(left, top, left + w, top + h)
}

pub(crate) struct MenuCtx<'a> {
    pub look: Look,
    pub body: Body,
    /// Notch kullanıcı tarafından gizli: madde "göster" olur.
    pub dismissed: bool,
    pub hover: Option<Item>,
    pub texts: &'a Texts,
}

pub(crate) fn paint(p: &mut Painter<'_>, c: &MenuCtx<'_>) {
    let s = shape(c.look);
    let primary = tokens::color::TEXT_PRIMARY.at(c.look);
    c.body.paint(p, s);
    p.stroke_shape(
        s,
        tokens::color::STROKE.at(c.look),
        tokens::stroke::HAIRLINE,
    );

    let x = INSET + ROW_PAD;
    firefly::paint_logo(
        p,
        c.look,
        RectDip::new(x, INSET + (HEADER - LOGO) / 2.0, LOGO, LOGO),
    );
    let tx = x + LOGO + ROW_PAD;
    let tw = WIDTH - INSET - ROW_PAD - tx;
    let mut line = |text: &str, y: f32, h: f32, size: f32, weight: u16, color: Color| {
        p.text(
            text,
            RectDip::new(tx, INSET + y, tw, h),
            TextStyle {
                size,
                weight,
                color,
                align: Align::Start,
            },
        );
    };
    line(
        &c.texts.app_name,
        8.0,
        18.0,
        tokens::r#type::TYPE_13,
        600,
        primary,
    );
    line(
        &c.texts.tray_status,
        26.0,
        14.0,
        tokens::r#type::TYPE_11,
        500,
        tokens::color::TEXT_SECONDARY.at(c.look),
    );

    let r = tokens::radius::CONTROL.at(c.look);
    for (part, b) in parts() {
        let item = match part {
            Part::Divider => {
                p.fill_shape(
                    ShapeDip {
                        rect: b,
                        radii: Radii::default(),
                    },
                    tokens::color::DIVIDER.at(c.look),
                );
                continue;
            }
            Part::Item(i) => *i,
        };
        if c.hover == Some(item) {
            // Üstüne gelme bu menüde çizili değil: hızlı düğmenin kuralı (birincil %6).
            p.fill_shape(
                ShapeDip {
                    rect: b,
                    radii: Radii::new(r, r).clamp_to(&b),
                },
                Color { a: 0.06, ..primary },
            );
        }
        let (icon, text) = match item {
            Item::Toggle if c.dismissed => (Icon::Goz, &c.texts.tray_show),
            Item::Toggle => (Icon::GozKapali, &c.texts.tray_hide),
            Item::Exit => (Icon::Guc, &c.texts.tray_exit),
        };
        let ix = b.x + ROW_PAD;
        p.icon(
            icon,
            RectDip::new(ix, b.y + (b.h - ICON) / 2.0, ICON, ICON),
            primary,
        );
        let tx = ix + ICON + ROW_PAD;
        p.text(
            text,
            RectDip::new(tx, b.y + 8.0, b.right() - ROW_PAD - tx, 18.0),
            TextStyle {
                size: tokens::r#type::TYPE_13,
                weight: 400,
                color: primary,
                align: Align::Start,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_follows_figma() {
        let r: Vec<_> = parts().map(|(_, r)| (r.y, r.h)).collect();
        // Figma: başlık 7–55, ayırıcı 57, ilk satır 60.
        assert_eq!(r, [(57.0, 1.0), (60.0, 34.0), (96.0, 1.0), (99.0, 34.0)]);
        assert_eq!(height(), 140.0);
    }

    #[test]
    fn hits_and_keyboard() {
        assert_eq!(hit(100.0, 70.0), Some(Item::Toggle));
        assert_eq!(hit(100.0, 110.0), Some(Item::Exit));
        for (x, y) in [(100.0, 30.0), (100.0, 96.0), (3.0, 70.0), (100.0, 139.0)] {
            assert_eq!(hit(x, y), None);
        }
        assert_eq!(next(None, true), Item::Toggle);
        assert_eq!(next(None, false), Item::Exit);
        assert_eq!(next(Some(Item::Exit), true), Item::Toggle);
        assert_eq!(next(Some(Item::Toggle), false), Item::Exit);
    }

    #[test]
    fn stays_inside_the_work_area() {
        let screen = RectPx::new(0, 0, 1920, 1080);
        // Görev çubuğu altta, üstte, solda, sağda; simge noktası çubuğun içinde.
        for (work, at) in [
            (RectPx::new(0, 0, 1920, 1032), (1700, 1056)),
            (RectPx::new(0, 48, 1920, 1080), (1700, 24)),
            (RectPx::new(60, 0, 1920, 1080), (30, 1000)),
            (RectPx::new(0, 0, 1860, 1080), (1890, 1000)),
            (screen, (1919, 1079)),
        ] {
            for s in [1.0, 1.5, 2.0] {
                let r = place(at, work, s);
                assert!(
                    r.left >= work.left
                        && r.right <= work.right
                        && r.top >= work.top
                        && r.bottom <= work.bottom,
                    "{at:?} {s}: {r:?}"
                );
            }
        }
        // Altta: menü çubuğun 8 üstünde ve simgeye ortalı.
        let r = place((1700, 1056), RectPx::new(0, 0, 1920, 1032), 1.0);
        assert_eq!((r.left, r.bottom), (1570, 1024));
        // Üstte: çubuğun 8 altında.
        assert_eq!(
            place((1700, 24), RectPx::new(0, 48, 1920, 1080), 1.0).top,
            56
        );
    }
}
