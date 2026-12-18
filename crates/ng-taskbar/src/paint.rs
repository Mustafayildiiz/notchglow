// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar D2D çizimi (`V-01..V-05`, `V-09`, `T-07`, `T-08`, `T-13`).

use ng_render::{Align, Icon, Image, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::layout::{BarLayout, Hit, TaskItem};

pub struct PaintCtx<'a> {
    pub layout: &'a BarLayout,
    pub look: Look,
    pub items: &'a [TaskItem],
    pub icons: &'a [Option<Image>],
    pub hovered: Option<Hit>,
    pub pressed: Option<Hit>,
    pub dragging: Option<(usize, bool)>,
    pub drag_unpin: &'a str,
    pub clock_hm: &'a str,
    pub clock_dm: &'a str,
}

pub fn paint(p: &mut Painter<'_>, c: &PaintCtx<'_>) {
    let l = c.layout;
    let look = c.look;
    let bar = l.bar_shape;
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);

    // Yüzey dolgusu, gren (varsa) ve ince kenar çizgisi.
    p.fill_shape(bar, look.surface());
    let grain_op = look.grain();
    if grain_op > 0.0 {
        p.grain(bar, grain_op);
    }
    p.stroke_shape(
        bar,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );

    // Başlatıcı: temaya uyumlu ateş böceği simgesi (V-09).
    let l_hover = c.hovered == Some(Hit::Launcher);
    let l_press = c.pressed == Some(Hit::Launcher);
    if l_hover {
        p.fill_shape(
            ShapeDip {
                rect: l.launcher,
                radii: Radii::new(8.0, 8.0),
            },
            Color { a: 0.12, ..primary },
        );
    }
    let shrink = if l_press {
        0.88
    } else if l_hover {
        1.06
    } else {
        1.0
    };
    let logo_side = 24.0 * shrink;
    let logo_rect = RectDip::new(
        l.launcher.x + (l.launcher.w - logo_side) * 0.5,
        l.launcher.y + (l.launcher.h - logo_side) * 0.5,
        logo_side,
        logo_side,
    );
    ng_notch::paint_logo(p, look, logo_rect);

    // Ayırıcılar.
    let div_c = tokens::color::DIVIDER.at(look);
    p.fill_shape(
        ShapeDip {
            rect: l.divider_left,
            radii: Radii::default(),
        },
        div_c,
    );
    p.fill_shape(
        ShapeDip {
            rect: l.divider_right,
            radii: Radii::default(),
        },
        div_c,
    );

    // Uygulama simgeleri + etkin/çalışıyor alt çizgisi.
    for (i, slot) in l.app_slots.iter().enumerate() {
        let Some(item) = c.items.get(i) else { continue };
        let is_hover = c.hovered == Some(Hit::App(i));
        let is_press = c.pressed == Some(Hit::App(i));
        let drag_out = c.dragging.filter(|(di, _)| *di == i).map(|(_, out)| out);
        if let Some(outside) = drag_out {
            let ring_col = if outside && item.pinned {
                Color {
                    r: 0.90,
                    g: 0.25,
                    b: 0.25,
                    a: 0.85,
                }
            } else {
                look.accent()
            };
            p.stroke_shape(
                ShapeDip {
                    rect: slot.inflate(2.5),
                    radii: Radii::new(9.0, 9.0),
                },
                ring_col,
                2.0,
            );
            if outside && item.pinned && !c.drag_unpin.is_empty() {
                let badge_w =
                    (c.drag_unpin.chars().count() as f32 * 6.5 + 18.0).clamp(110.0, 220.0);
                let bx = (slot.x + (slot.w - badge_w) * 0.5)
                    .clamp(8.0, (l.win_w - badge_w - 8.0).max(8.0));
                let badge = RectDip::new(bx, (slot.y - 28.0).max(2.0), badge_w, 22.0);
                let bshape = ShapeDip {
                    rect: badge,
                    radii: Radii::new(7.0, 7.0),
                };
                p.fill_shape(bshape, tokens::color::SURFACE_RAISED.at(look));
                p.stroke_shape(bshape, ring_col, tokens::stroke::HAIRLINE);
                p.text(
                    c.drag_unpin,
                    badge,
                    TextStyle {
                        size: tokens::r#type::TYPE_11,
                        weight: 600,
                        color: primary,
                        align: Align::Center,
                    },
                );
            }
        }
        if is_hover || item.active {
            let alpha = if is_press {
                0.18
            } else if item.active {
                0.14
            } else {
                0.08
            };
            p.fill_shape(
                ShapeDip {
                    rect: slot.inflate(2.0),
                    radii: Radii::new(8.0, 8.0),
                },
                Color {
                    a: alpha,
                    ..primary
                },
            );
        }

        let icon_pad = if is_press { 3.5 } else { 2.0 };
        let icon_rect = RectDip::new(
            slot.x + icon_pad,
            slot.y + icon_pad,
            (slot.w - icon_pad * 2.0).max(12.0),
            (slot.h - icon_pad * 2.0).max(12.0),
        );
        if let Some(Some(img)) = c.icons.get(i) {
            p.image(
                img,
                ShapeDip {
                    rect: icon_rect,
                    radii: Radii::new(0.0, 0.0),
                },
            );
        } else {
            p.fill_shape(
                ShapeDip {
                    rect: icon_rect,
                    radii: Radii::new(6.0, 6.0),
                },
                tokens::color::SURFACE_RAISED.at(look),
            );
            let ch = item
                .exe_name
                .chars()
                .next()
                .or_else(|| item.title.chars().next())
                .unwrap_or('A')
                .to_uppercase()
                .to_string();
            p.text(
                &ch,
                icon_rect,
                TextStyle {
                    size: (icon_rect.h * 0.48).clamp(11.0, 18.0),
                    weight: 600,
                    color: primary,
                    align: Align::Center,
                },
            );
        }

        // Açık pencere göstergesi (T-02, T-03).
        if item.hwnd.is_some() {
            let dot_w = if item.active { 12.0 } else { 5.0 };
            let dot_h = 3.0;
            let dot_y = (l.bar_shape.rect.bottom() - 5.0).max(slot.bottom() + 1.0);
            let dot = RectDip::new(slot.x + (slot.w - dot_w) * 0.5, dot_y, dot_w, dot_h);
            let dot_c = if item.active {
                look.accent()
            } else {
                Color {
                    a: primary.a * 0.55,
                    ..primary
                }
            };
            p.fill_shape(
                ShapeDip {
                    rect: dot,
                    radii: Radii::new(1.5, 1.5),
                },
                dot_c,
            );
        }
    }

    // Taşma tepsisi düğmesi (^, T-16).
    if c.hovered == Some(Hit::Overflow) {
        p.fill_shape(
            ShapeDip {
                rect: l.overflow,
                radii: Radii::new(8.0, 8.0),
            },
            Color { a: 0.08, ..primary },
        );
    }
    p.icon(
        Icon::Asagi2,
        RectDip::new(
            l.overflow.x + (l.overflow.w - 12.0) * 0.5,
            l.overflow.y + (l.overflow.h - 12.0) * 0.5,
            12.0,
            12.0,
        ),
        primary,
    );

    // Sistem alanı (Wi-Fi / Ses / Pil).
    if c.hovered == Some(Hit::SystemArea) {
        p.fill_shape(
            ShapeDip {
                rect: l.system_area,
                radii: Radii::new(8.0, 8.0),
            },
            Color { a: 0.08, ..primary },
        );
    }
    let sx = l.system_area.x + 5.0;
    let sy = l.system_area.y + (l.system_area.h - 14.0) * 0.5;
    for (idx, ic) in [Icon::Wifi, Icon::Ses, Icon::Pil].into_iter().enumerate() {
        p.icon(
            ic,
            RectDip::new(sx + idx as f32 * 19.0, sy, 14.0, 14.0),
            primary,
        );
    }

    // Saat ve tarih.
    if c.hovered == Some(Hit::Clock) {
        p.fill_shape(
            ShapeDip {
                rect: l.clock,
                radii: Radii::new(8.0, 8.0),
            },
            Color { a: 0.08, ..primary },
        );
    }
    p.text(
        c.clock_hm,
        RectDip::new(l.clock.x, l.clock.y + 4.0, l.clock.w, 15.0),
        TextStyle {
            size: tokens::r#type::TYPE_12,
            weight: 600,
            color: primary,
            align: Align::Center,
        },
    );
    p.text(
        c.clock_dm,
        RectDip::new(l.clock.x, l.clock.y + 19.0, l.clock.w, 13.0),
        TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 400,
            color: secondary,
            align: Align::Center,
        },
    );

    // Sağ kenar "Masaüstünü göster" şeridi (T-13).
    let sd_alpha = if c.hovered == Some(Hit::ShowDesktop) {
        0.35
    } else {
        0.14
    };
    p.fill_shape(
        ShapeDip {
            rect: RectDip::new(
                l.show_desktop.x + (l.show_desktop.w - 3.0) * 0.5,
                l.show_desktop.y + 4.0,
                3.0,
                (l.show_desktop.h - 8.0).max(8.0),
            ),
            radii: Radii::new(1.5, 1.5),
        },
        Color {
            a: sd_alpha,
            ..primary
        },
    );

    // Hover edilen uygulama üzerinde araç ipucu kartı.
    if let Some((tip_rect, title)) = &l.tooltip {
        let shape = ShapeDip {
            rect: *tip_rect,
            radii: Radii::new(8.0, 8.0),
        };
        p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
        p.stroke_shape(
            shape,
            tokens::color::STROKE.at(look),
            tokens::stroke::HAIRLINE,
        );
        p.text(
            title,
            RectDip::new(tip_rect.x + 8.0, tip_rect.y + 3.0, tip_rect.w - 16.0, 16.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 500,
                color: primary,
                align: Align::Center,
            },
        );
    }
}
