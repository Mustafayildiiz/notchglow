// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Taskbar `^` tepsi taşma menüsü (`T-16`): arka plan/küçültülmüş uygulama ve pencere
//! öğeleri listesi, öne getirme ve taskbar adasına sabitleme/sabitlemeyi kaldırma.

use ng_core::i18n::I18n;
use ng_platform::window::Hwnd;
use ng_render::{Align, Icon, Image, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

const PAD: f32 = 12.0;
pub const PANEL_W: f32 = 304.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverflowTexts {
    pub title: String,
    pub empty: String,
    pub pin: String,
    pub unpin: String,
    pub open_win_tray: String,
}

impl Default for OverflowTexts {
    fn default() -> Self {
        Self {
            title: "Arka plan ve tepsi uygulamaları".into(),
            empty: "Gizli veya arka plan penceresi yok".into(),
            pin: "Sabitle".into(),
            unpin: "Kaldır".into(),
            open_win_tray: "Windows Tepsi Ayarları'nı aç".into(),
        }
    }
}

impl OverflowTexts {
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            title: i18n.t("taskbar-overflow-title"),
            empty: i18n.t("taskbar-overflow-empty"),
            pin: i18n.t("taskbar-pin"),
            unpin: i18n.t("taskbar-overflow-unpin"),
            open_win_tray: i18n.t("taskbar-overflow-open-win"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverflowEntry {
    pub hwnd: Hwnd,
    pub title: String,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverflowHit {
    Activate(usize),
    Pin(usize),
    OpenWinTray,
}

#[derive(Debug, Clone)]
pub struct OverflowLayout {
    pub win_w: f32,
    pub win_h: f32,
    pub card: ShapeDip,
    pub rows: Vec<(RectDip, RectDip)>,
    pub win_tray_btn: RectDip,
}

fn contains(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

pub fn compute_layout(entries: &[OverflowEntry]) -> OverflowLayout {
    let mut y = PAD + 26.0;
    let shown = entries.len().min(6);
    let mut rows = Vec::with_capacity(shown);
    if shown == 0 {
        y += 30.0;
    } else {
        for _ in 0..shown {
            let row = RectDip::new(PAD, y, PANEL_W - PAD * 2.0 - 70.0, 32.0);
            let pin = RectDip::new(PANEL_W - PAD - 64.0, y + 4.0, 64.0, 24.0);
            rows.push((row, pin));
            y += 36.0;
        }
    }
    y += 6.0;
    let win_tray_btn = RectDip::new(PAD, y, PANEL_W - PAD * 2.0, 28.0);
    y += 28.0 + PAD;

    OverflowLayout {
        win_w: PANEL_W,
        win_h: y,
        card: ShapeDip {
            rect: RectDip::new(0.0, 0.0, PANEL_W, y),
            radii: Radii::new(14.0, 14.0),
        },
        rows,
        win_tray_btn,
    }
}

pub fn hit_test(l: &OverflowLayout, x: f32, y: f32) -> Option<OverflowHit> {
    if contains(l.win_tray_btn, x, y) {
        return Some(OverflowHit::OpenWinTray);
    }
    for (i, (row, pin)) in l.rows.iter().enumerate() {
        if contains(*pin, x, y) {
            return Some(OverflowHit::Pin(i));
        }
        if contains(*row, x, y) {
            return Some(OverflowHit::Activate(i));
        }
    }
    None
}

pub struct OverflowPaintCtx<'a> {
    pub entries: &'a [OverflowEntry],
    pub icons: &'a [Option<Image>],
    pub layout: &'a OverflowLayout,
    pub look: Look,
    pub texts: &'a OverflowTexts,
    pub hovered: Option<OverflowHit>,
}

pub fn paint(p: &mut Painter<'_>, c: &OverflowPaintCtx<'_>) {
    let l = c.layout;
    let look = c.look;
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let accent = look.accent();

    p.fill_shape(l.card, look.surface());
    let grain = look.grain();
    if grain > 0.0 {
        p.grain(l.card, grain);
    }
    p.stroke_shape(
        l.card,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );

    p.text(
        &c.texts.title,
        RectDip::new(PAD, PAD, l.win_w - PAD * 2.0, 22.0),
        TextStyle {
            size: tokens::r#type::TYPE_12,
            weight: 600,
            color: primary,
            align: Align::Start,
        },
    );

    if c.entries.is_empty() {
        p.text(
            &c.texts.empty,
            RectDip::new(PAD, PAD + 26.0, l.win_w - PAD * 2.0, 24.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 400,
                color: secondary,
                align: Align::Start,
            },
        );
    } else {
        for (i, (row, pin)) in l.rows.iter().enumerate() {
            let Some(entry) = c.entries.get(i) else {
                continue;
            };
            let rh = c.hovered == Some(OverflowHit::Activate(i));
            p.fill_shape(
                ShapeDip {
                    rect: *row,
                    radii: Radii::new(8.0, 8.0),
                },
                if rh {
                    Color { a: 0.16, ..accent }
                } else {
                    tokens::color::SURFACE_RAISED.at(look)
                },
            );
            let ir = RectDip::new(row.x + 6.0, row.y + 6.0, 20.0, 20.0);
            if let Some(Some(img)) = c.icons.get(i) {
                p.image(
                    img,
                    ShapeDip {
                        rect: ir,
                        radii: Radii::default(),
                    },
                );
            } else {
                let ch = entry
                    .exe_name
                    .chars()
                    .next()
                    .unwrap_or('A')
                    .to_uppercase()
                    .to_string();
                p.text(
                    &ch,
                    ir,
                    TextStyle {
                        size: tokens::r#type::TYPE_11,
                        weight: 600,
                        color: secondary,
                        align: Align::Center,
                    },
                );
            }
            p.text(
                &entry.title,
                RectDip::new(ir.right() + 8.0, row.y, (row.w - 38.0).max(20.0), row.h),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 500,
                    color: primary,
                    align: Align::Start,
                },
            );

            let ph = c.hovered == Some(OverflowHit::Pin(i));
            let pshape = ShapeDip {
                rect: *pin,
                radii: Radii::new(6.0, 6.0),
            };
            p.fill_shape(
                pshape,
                if entry.pinned {
                    Color { a: 0.22, ..accent }
                } else if ph {
                    Color { a: 0.16, ..primary }
                } else {
                    tokens::color::SURFACE_RAISED.at(look)
                },
            );
            p.text(
                if entry.pinned {
                    &c.texts.unpin
                } else {
                    &c.texts.pin
                },
                *pin,
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 500,
                    color: primary,
                    align: Align::Center,
                },
            );
        }
    }

    let bh = c.hovered == Some(OverflowHit::OpenWinTray);
    let bshape = ShapeDip {
        rect: l.win_tray_btn,
        radii: Radii::new(8.0, 8.0),
    };
    p.fill_shape(
        bshape,
        if bh {
            Color { a: 0.16, ..primary }
        } else {
            tokens::color::SURFACE_RAISED.at(look)
        },
    );
    p.stroke_shape(
        bshape,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );
    p.icon(
        Icon::Genel,
        RectDip::new(l.win_tray_btn.x + 10.0, l.win_tray_btn.y + 7.0, 14.0, 14.0),
        secondary,
    );
    p.text(
        &c.texts.open_win_tray,
        RectDip::new(
            l.win_tray_btn.x + 30.0,
            l.win_tray_btn.y,
            l.win_tray_btn.w - 36.0,
            l.win_tray_btn.h,
        ),
        TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 500,
            color: primary,
            align: Align::Start,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_layout_hits_activate_pin_and_settings() {
        let entries = vec![OverflowEntry {
            hwnd: Hwnd::from_raw(5),
            title: "Müzik Çalar".into(),
            exe_name: "music.exe".into(),
            exe_path: Some(r"C:\music.exe".into()),
            pinned: false,
        }];
        let l = compute_layout(&entries);
        let (row, pin) = l.rows[0];
        assert_eq!(
            hit_test(&l, row.x + 6.0, row.y + 6.0),
            Some(OverflowHit::Activate(0))
        );
        assert_eq!(
            hit_test(&l, pin.x + 6.0, pin.y + 6.0),
            Some(OverflowHit::Pin(0))
        );
        assert_eq!(
            hit_test(&l, l.win_tray_btn.x + 10.0, l.win_tray_btn.y + 10.0),
            Some(OverflowHit::OpenWinTray)
        );
    }
}
