// SPDX-License-Identifier: LicenseRef-NotchGlow
//! [`Scene`]'in çizimi. Renkler seçili temanın token'larıdır (V-03; Figma 12A): zemin
//! `color/surface`'in opak hali, kart ve denetimler `color/surface-raised`.

use ng_core::config::{ShapeChoice, ThemeChoice};
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Custom, Look, Shape, Theme, tokens};

use crate::pages::Ui;
use crate::scene::{Font, ID_CLOSE, Kind, Layer, Scene, Widget};

/// Köşeler (Figma v2 `319:35476`).
const WINDOW_R: f32 = 8.0;
const CONTROL_R: f32 = 4.0;
const CARD_R: f32 = 4.0;
const PREVIEW_R: f32 = 6.0;
const POPUP_R: f32 = 8.0;
const RING: f32 = 2.0;
const RING_GAP: f32 = 3.0;
const BAR: (f32, f32) = (3.0, 16.0);
const HOVER: f32 = 0.06;
const SCRIM: f32 = 0.5;
const POPUP_SHADOW: (f32, f32) = (24.0, 8.0);

/// Tema önizlemesinin duvar kağıdı (Figma "Bileşen/Duvar Kağıdı").
const WALLPAPER: [(f32, Color); 3] = [
    (0.0, Color::rgba(0.07, 0.08, 0.20, 1.0)),
    (0.5, Color::rgba(0.28, 0.12, 0.45, 1.0)),
    (1.0, Color::rgba(0.75, 0.25, 0.45, 1.0)),
];

fn theme_of(t: ThemeChoice) -> Theme {
    Theme::ALL[t as usize]
}

struct Palette {
    look: Look,
    bg: Color,
    raised: Color,
    card_stroke: Color,
    control_stroke: Color,
    text: Color,
    secondary: Color,
    disabled: Color,
    accent: Color,
    on_accent: Color,
    danger: Color,
}

impl Palette {
    fn new(look: Look) -> Self {
        let contrast = look.theme == Theme::YuksekKontrast;
        let strong = tokens::color::STROKE.at(look);
        Self {
            look,
            bg: Color {
                a: 1.0,
                ..look.softened(tokens::color::SURFACE.at(look))
            },
            raised: look.softened(tokens::color::SURFACE_RAISED.at(look)),
            card_stroke: if contrast {
                strong
            } else {
                tokens::win::CARD_STROKE.at(look)
            },
            control_stroke: if contrast {
                strong
            } else {
                tokens::win::CONTROL_STROKE.at(look)
            },
            text: tokens::color::TEXT_PRIMARY.at(look),
            secondary: tokens::color::TEXT_SECONDARY.at(look),
            disabled: tokens::color::TEXT_DISABLED.at(look),
            accent: look.accent(),
            on_accent: look.on_accent(),
            danger: tokens::color::DANGER.at(look),
        }
    }

    fn hover(&self) -> Color {
        Color {
            a: HOVER,
            ..self.text
        }
    }
}

fn rounded(rect: RectDip, r: f32) -> ShapeDip {
    ShapeDip {
        rect,
        radii: Radii::new(r, r).clamp_to(&rect),
    }
}

fn boxed(p: &mut Painter<'_>, rect: RectDip, r: f32, fill: Color, stroke: Color) {
    let s = rounded(rect, r);
    p.fill_shape(s, fill);
    p.stroke_shape(s, stroke, tokens::stroke::HAIRLINE);
}

fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle {
        size,
        weight,
        color,
        align,
    }
}

fn font(c: &Palette, f: Font) -> (f32, u16, Color) {
    match f {
        Font::Title => (28.0, 600, c.text),
        Font::Heading => (13.0, 600, c.text),
        Font::Large => (20.0, 600, c.text),
        Font::Strong => (15.0, 600, c.text),
        Font::Body => (13.0, 400, c.text),
        Font::Window => (12.0, 400, c.text),
        Font::Caption => (12.0, 400, c.secondary),
        Font::Warning => (12.0, 400, c.danger),
    }
}

fn square(center_x: f32, center_y: f32, side: f32) -> RectDip {
    RectDip::new(center_x - side / 2.0, center_y - side / 2.0, side, side)
}

fn centered(r: &RectDip, side: f32) -> RectDip {
    square(r.x + r.w / 2.0, r.y + r.h / 2.0, side)
}

fn bar(p: &mut Painter<'_>, c: &Palette, r: &RectDip) {
    let at = RectDip::new(r.x, r.y + (r.h - BAR.1) / 2.0, BAR.0, BAR.1);
    p.fill_shape(rounded(at, BAR.0 / 2.0), c.accent);
}

fn ring_radius(kind: &Kind) -> f32 {
    match kind {
        Kind::Switch { .. } => 8.0,
        Kind::Swatch { .. } | Kind::SwatchPlus => 14.0,
        Kind::Slider { .. } => 12.0,
        Kind::MyTheme { .. } | Kind::SaveTile => PREVIEW_R,
        Kind::ThemeCard { .. } | Kind::ShapeCard { .. } | Kind::OptionCard { .. } => PREVIEW_R,
        Kind::Chip { .. } => 12.0,
        _ => CONTROL_R,
    }
}

fn widget(p: &mut Painter<'_>, c: &Palette, ui: &Ui, w: &Widget, r: RectDip) {
    let hover = w.id != 0 && ui.hover == Some(w.id) && w.enabled;
    let focused = w.id != 0 && ui.focus == Some(w.id);
    let ink = if w.enabled { c.text } else { c.disabled };
    match &w.kind {
        Kind::Text { font: f, wrap, end } => {
            let (size, weight, color) = font(c, *f);
            let align = if *end { Align::End } else { Align::Start };
            let color = if *end { c.secondary } else { color };
            let s = style(size, weight, color, align);
            if *wrap {
                p.text_wrapped(&w.text, r, s);
            } else {
                p.text(&w.text, r, s);
            }
        }
        Kind::Card => boxed(p, r, CARD_R, c.raised, c.card_stroke),
        Kind::Icon { icon, accent } => {
            p.icon(*icon, r, if *accent { c.accent } else { c.text });
        }
        Kind::Logo => ng_notch::paint_logo(p, c.look, r),
        Kind::Switch { on } => {
            let pill = RectDip::new(r.right() - 40.0, r.y + (r.h - 20.0) / 2.0, 40.0, 20.0);
            p.text(
                &w.text,
                RectDip::new(r.x, r.y, pill.x - 12.0 - r.x, r.h),
                style(13.0, 400, ink, Align::End),
            );
            let cy = pill.y + pill.h / 2.0;
            let (thumb, color) = if *on {
                let fill = if w.enabled { c.accent } else { c.disabled };
                p.fill_shape(rounded(pill, 10.0), fill);
                (square(pill.right() - 10.0, cy, 12.0), c.on_accent)
            } else {
                let edge = if w.enabled { c.secondary } else { c.disabled };
                if hover {
                    p.fill_shape(rounded(pill, 10.0), c.hover());
                }
                p.stroke_shape(rounded(pill, 10.0), edge, tokens::stroke::HAIRLINE);
                (square(pill.x + 10.0, cy, 12.0), edge)
            };
            p.fill_shape(rounded(thumb, 6.0), color);
        }
        Kind::Combo { .. } => {
            boxed(p, r, CONTROL_R, c.raised, c.control_stroke);
            if hover {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.text(
                &w.text,
                RectDip::new(r.x + 12.0, r.y, r.w - 44.0, r.h),
                style(13.0, 400, ink, Align::Start),
            );
            p.icon(
                Icon::Asagi,
                square(r.right() - 17.0, r.y + r.h / 2.0, 14.0),
                c.secondary,
            );
        }
        Kind::Button { accent } => {
            if *accent {
                p.fill_shape(rounded(r, CONTROL_R), c.accent);
            } else {
                boxed(p, r, CONTROL_R, c.raised, c.control_stroke);
            }
            if hover {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            let color = if *accent { c.on_accent } else { ink };
            p.text(&w.text, r, style(13.0, 600, color, Align::Center));
        }
        Kind::IconButton { icon } => {
            boxed(p, r, CONTROL_R, c.raised, c.control_stroke);
            if hover {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.icon(*icon, centered(&r, 14.0), ink);
        }
        Kind::Nav { icon, selected } => {
            if *selected {
                p.fill_shape(rounded(r, CONTROL_R), c.raised);
                bar(p, c, &r);
            }
            if hover {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.icon(
                *icon,
                RectDip::new(r.x + 14.0, r.y + (r.h - 16.0) / 2.0, 16.0, 16.0),
                c.text,
            );
            p.text(
                &w.text,
                RectDip::new(r.x + 43.0, r.y, r.w - 51.0, r.h),
                style(13.0, 400, c.text, Align::Start),
            );
        }
        Kind::SystemButton { icon } => {
            let mut color = c.text;
            if hover {
                if w.id == ID_CLOSE {
                    p.fill_shape(rounded(r, 0.0), tokens::color::DANGER.at(c.look));
                    color = Color::rgba(1.0, 1.0, 1.0, 1.0);
                } else {
                    p.fill_shape(rounded(r, 0.0), c.hover());
                }
            }
            p.icon(
                *icon,
                RectDip::new(r.x + 16.0, r.y + 13.0, 14.0, 14.0),
                color,
            );
        }
        Kind::ThemeCard { theme, selected } => {
            p.fill_shape(rounded(r, PREVIEW_R), c.raised);
            let preview = RectDip::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, 70.0);
            p.fill_gradient(rounded(preview, CONTROL_R), &WALLPAPER);
            let its = Look {
                theme: theme_of(*theme),
                custom: Custom::default(),
                ..c.look
            };
            // Önizleme seçili şekli izler: notch üst kenara yapışık, yüzen ada boşluklu.
            let (top, gap) = match c.look.shape {
                Shape::Notch => (0.0, 0.0),
                Shape::YuzenAda => (10.0, 10.0),
            };
            let pill = ShapeDip {
                rect: RectDip::new(preview.x + 16.0, preview.y + gap, preview.w - 32.0, 22.0),
                radii: Radii::new(top, 10.0),
            };
            p.fill_shape(pill, tokens::color::SURFACE.at(its));
            p.stroke_shape(
                pill,
                tokens::color::STROKE.at(its),
                tokens::stroke::HAIRLINE,
            );
            let dot = RectDip::new(r.x + 6.0, r.y + 84.0, 12.0, 12.0);
            if *selected {
                p.fill_shape(rounded(dot, 6.0), c.accent);
                p.stroke_shape(rounded(r, PREVIEW_R), c.accent, RING);
            } else {
                p.stroke_shape(rounded(dot, 6.0), c.secondary, tokens::stroke::HAIRLINE);
            }
            p.text(
                &w.text,
                RectDip::new(r.x + 22.0, r.y + 81.0, r.w - 22.0, 18.0),
                style(12.0, 400, c.text, Align::Start),
            );
            if hover {
                p.fill_shape(rounded(r, PREVIEW_R), c.hover());
            }
        }
        Kind::ShapeCard { shape, selected } => {
            boxed(p, r, PREVIEW_R, c.raised, c.card_stroke);
            if *selected {
                p.stroke_shape(rounded(r, PREVIEW_R), c.accent, RING);
            }
            let screen = RectDip::new(r.x + 9.0, r.y + 10.0, 120.0, 46.0);
            p.fill_shape(rounded(screen, CONTROL_R), tokens::win::DIVIDER.at(c.look));
            let (y, top) = match shape {
                ShapeChoice::Notch => (0.0, 0.0),
                ShapeChoice::YuzenAda => (8.0, 9.0),
            };
            let its = Look {
                shape: match shape {
                    ShapeChoice::Notch => Shape::Notch,
                    ShapeChoice::YuzenAda => Shape::YuzenAda,
                },
                custom: Custom::default(),
                ..c.look
            };
            let pill = ShapeDip {
                rect: RectDip::new(screen.x + 5.0, screen.y + y, 110.0, 18.0),
                radii: Radii::new(top, 9.0),
            };
            p.fill_shape(pill, c.bg);
            p.fill_shape(pill, tokens::color::SURFACE.at(its));
            p.stroke_shape(
                pill,
                tokens::color::STROKE.at(its),
                tokens::stroke::HAIRLINE,
            );
            let (x, tw) = (r.x + 139.0, r.w - 143.0);
            let lone = w.help.is_empty();
            p.text(
                &w.text,
                RectDip::new(x, r.y + if lone { 24.0 } else { 16.0 }, tw, 18.0),
                style(13.0, 400, c.text, Align::Start),
            );
            if !lone {
                p.text(
                    &w.help,
                    RectDip::new(x, r.y + 34.0, tw, 16.0),
                    style(12.0, 400, c.secondary, Align::Start),
                );
            }
            if hover {
                p.fill_shape(rounded(r, PREVIEW_R), c.hover());
            }
        }
        Kind::Slider { value, min, max } => {
            let t = (value - min) as f32 / (max - min).max(1) as f32;
            let (x0, span, cy) = (r.x + 8.0, r.w - 16.0, r.y + r.h / 2.0);
            let fill = if w.enabled { c.accent } else { c.disabled };
            let rail = Color {
                a: 0.35,
                ..c.secondary
            };
            p.fill_shape(rounded(RectDip::new(x0, cy - 2.0, span, 4.0), 2.0), rail);
            p.fill_shape(
                rounded(RectDip::new(x0, cy - 2.0, span * t, 4.0), 2.0),
                fill,
            );
            let size = if hover || ui.pressed == Some(w.id) {
                18.0
            } else {
                16.0
            };
            let thumb = square(x0 + span * t, cy, size);
            p.fill_shape(rounded(thumb, size / 2.0), fill);
            p.stroke_shape(rounded(thumb, size / 2.0), c.bg, 2.0);
        }
        Kind::Swatch { color, selected } => {
            let [rr, gg, bb] = *color;
            let fill = Color::rgba(
                f32::from(rr) / 255.0,
                f32::from(gg) / 255.0,
                f32::from(bb) / 255.0,
                1.0,
            );
            p.fill_shape(rounded(r, r.w / 2.0), fill);
            if *selected {
                let ring = r.inflate(3.0);
                p.stroke_shape(rounded(ring, ring.w / 2.0), c.text, RING);
            } else if hover {
                p.fill_shape(rounded(r, r.w / 2.0), c.hover());
            }
        }
        Kind::SwatchPlus => {
            p.stroke_shape(rounded(r, r.w / 2.0), c.secondary, tokens::stroke::HAIRLINE);
            if hover {
                p.fill_shape(rounded(r, r.w / 2.0), c.hover());
            }
            p.icon(Icon::Arti, centered(&r, 14.0), c.text);
        }
        Kind::MyTheme {
            theme,
            shape,
            accent,
        } => {
            let selected = !w.help.is_empty();
            boxed(p, r, PREVIEW_R, c.raised, c.card_stroke);
            let preview = RectDip::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, 70.0);
            p.fill_gradient(rounded(preview, CONTROL_R), &WALLPAPER);
            let its = Look {
                theme: theme_of(*theme),
                shape: match shape {
                    ShapeChoice::Notch => Shape::Notch,
                    ShapeChoice::YuzenAda => Shape::YuzenAda,
                },
                custom: Custom::default(),
                ..c.look
            };
            let (top, gap) = match shape {
                ShapeChoice::Notch => (0.0, 0.0),
                ShapeChoice::YuzenAda => (10.0, 10.0),
            };
            let pill = ShapeDip {
                rect: RectDip::new(preview.x + 16.0, preview.y + gap, preview.w - 32.0, 22.0),
                radii: Radii::new(top, 10.0),
            };
            p.fill_shape(pill, tokens::color::SURFACE.at(its));
            p.stroke_shape(
                pill,
                tokens::color::STROKE.at(its),
                tokens::stroke::HAIRLINE,
            );
            if let Some([rr, gg, bb]) = accent {
                let dot = Color::rgba(
                    f32::from(*rr) / 255.0,
                    f32::from(*gg) / 255.0,
                    f32::from(*bb) / 255.0,
                    1.0,
                );
                let at = RectDip::new(pill.rect.right() - 20.0, pill.rect.y + 7.0, 8.0, 8.0);
                p.fill_shape(rounded(at, 4.0), dot);
            }
            p.text(
                &w.text,
                RectDip::new(r.x + 8.0, r.y + 82.0, r.w - 16.0, 18.0),
                style(12.0, 400, c.text, Align::Start),
            );
            if selected {
                p.stroke_shape(rounded(r, PREVIEW_R), c.accent, RING);
            }
            if hover {
                p.fill_shape(rounded(r, PREVIEW_R), c.hover());
            }
        }
        Kind::SaveTile => {
            let edge = if w.enabled { c.secondary } else { c.disabled };
            let s = rounded(r, PREVIEW_R);
            p.stroke_shape(s, edge, tokens::stroke::HAIRLINE);
            if hover {
                p.fill_shape(s, c.hover());
            }
            p.icon(
                Icon::Arti,
                square(r.x + r.w / 2.0, r.y + 45.0, 20.0),
                if w.enabled { c.text } else { c.disabled },
            );
            p.text(
                &w.text,
                RectDip::new(r.x, r.y + 62.0, r.w, 18.0),
                style(
                    12.0,
                    400,
                    if w.enabled { c.text } else { c.disabled },
                    Align::Center,
                ),
            );
        }
        Kind::Popup | Kind::Panel => {
            let s = rounded(r, POPUP_R);
            p.drop_shadow(
                s,
                tokens::color::SHADOW.at(c.look),
                POPUP_SHADOW.0,
                POPUP_SHADOW.1,
            );
            p.fill_shape(s, c.bg);
            p.stroke_shape(s, c.card_stroke, tokens::stroke::HAIRLINE);
        }
        Kind::Choice { selected } => {
            if *selected {
                p.fill_shape(rounded(r, CONTROL_R), c.raised);
                bar(p, c, &r);
            }
            if hover || focused {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.text(
                &w.text,
                RectDip::new(r.x + 12.0, r.y, r.w - 16.0, r.h),
                style(13.0, 400, c.text, Align::Start),
            );
        }
        Kind::Scrim => p.fill_shape(rounded(r, 0.0), Color::rgba(0.0, 0.0, 0.0, SCRIM)),
        Kind::PickRow => {
            p.fill_shape(rounded(r, CONTROL_R), c.raised);
            if hover || focused {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.icon(
                Icon::PencereyeAl,
                RectDip::new(r.x + 12.0, r.y + 11.0, 20.0, 20.0),
                c.text,
            );
            p.text(
                &w.text,
                RectDip::new(r.x + 44.0, r.y + 4.0, r.w - 56.0, 18.0),
                style(13.0, 400, c.text, Align::Start),
            );
            p.text(
                &w.help,
                RectDip::new(r.x + 44.0, r.y + 22.0, r.w - 56.0, 16.0),
                style(12.0, 400, c.secondary, Align::Start),
            );
        }
        Kind::Chip { selected } => {
            let pill = rounded(r, r.h / 2.0);
            if *selected {
                p.fill_shape(pill, c.accent);
            } else {
                p.fill_shape(pill, c.raised);
                p.stroke_shape(pill, c.control_stroke, tokens::stroke::HAIRLINE);
            }
            if hover {
                p.fill_shape(pill, c.hover());
            }
            let color = if *selected { c.on_accent } else { ink };
            p.text(&w.text, r, style(12.0, 400, color, Align::Center));
        }
        Kind::OptionCard { icon, selected } => {
            boxed(p, r, PREVIEW_R, c.raised, c.card_stroke);
            if *selected {
                p.stroke_shape(rounded(r, PREVIEW_R), c.accent, RING);
            }
            if hover {
                p.fill_shape(rounded(r, PREVIEW_R), c.hover());
            }
            p.icon(
                *icon,
                RectDip::new(r.x + 14.0, r.y + 14.0, 20.0, 20.0),
                c.text,
            );
            p.text(
                &w.text,
                RectDip::new(r.x + 14.0, r.y + 44.0, r.w - 28.0, 20.0),
                style(15.0, 600, c.text, Align::Start),
            );
            p.text_wrapped(
                &w.help,
                RectDip::new(r.x + 14.0, r.y + 70.0, r.w - 28.0, 44.0),
                style(12.0, 400, c.secondary, Align::Start),
            );
        }
        Kind::Ghost => {
            if hover {
                p.fill_shape(rounded(r, CONTROL_R), c.hover());
            }
            p.text(&w.text, r, style(13.0, 600, ink, Align::Center));
        }
        Kind::Dots { step } => {
            let mut x = r.x;
            for i in 0..crate::scene::WIZARD_STEPS {
                let (width, color) = if i == *step {
                    (20.0, c.accent)
                } else {
                    (
                        6.0,
                        Color {
                            a: 0.4,
                            ..c.secondary
                        },
                    )
                };
                p.fill_shape(rounded(RectDip::new(x, r.y, width, r.h), r.h / 2.0), color);
                x += width + 6.0;
            }
        }
        Kind::Badge { good } => {
            let fill = if *good {
                tokens::color::SUCCESS.at(c.look)
            } else {
                c.danger
            };
            p.fill_shape(rounded(r, r.h / 2.0), Color { a: 0.2, ..fill });
            p.text(&w.text, r, style(12.0, 500, fill, Align::Center));
        }
        Kind::KeyCap => {
            boxed(p, r, CONTROL_R, c.raised, c.control_stroke);
            p.text(&w.text, r, style(12.0, 400, c.text, Align::Center));
        }
        Kind::Centered { font: f, wrap } => {
            let (size, weight, color) = font(c, *f);
            let s = style(size, weight, color, Align::Center);
            if *wrap {
                p.text_wrapped(&w.text, r, s);
            } else {
                p.text(&w.text, r, s);
            }
        }
        Kind::Thumb => {
            let a = if hover || ui.pressed == Some(w.id) {
                0.8
            } else {
                0.45
            };
            p.fill_shape(
                rounded(RectDip::new(r.x + 4.0, r.y, 4.0, r.h), 2.0),
                Color { a, ..c.secondary },
            );
        }
    }
    if focused && ui.ring {
        // Pencere kenarına bitişik düğmelerde halka içeride kalır.
        let inside = matches!(w.kind, Kind::SystemButton { .. } | Kind::Choice { .. });
        let gap = if inside { 0.0 } else { RING_GAP };
        p.stroke_shape(
            rounded(r.inflate(gap), ring_radius(&w.kind) + gap),
            c.text,
            RING,
        );
    }
}

pub fn paint(p: &mut Painter<'_>, look: Look, ui: &Ui, scene: &Scene, size: (f32, f32)) {
    let c = Palette::new(look);
    let window = RectDip::new(0.0, 0.0, size.0, size.1);
    p.clear(c.bg);
    let draw = |p: &mut Painter<'_>, layer: Layer| {
        for w in scene.widgets.iter().filter(|w| w.layer == layer) {
            widget(p, &c, ui, w, w.rect);
        }
    };
    draw(p, Layer::Chrome);
    let view = scene.view;
    p.clipped(view, |p| {
        for w in scene.widgets.iter().filter(|w| w.layer == Layer::Content) {
            // Görünmeyen öğeler çizilmez.
            if w.rect.bottom() < view.y || w.rect.y > view.bottom() {
                continue;
            }
            let mut r = w.rect;
            r.x -= view.x;
            r.y -= view.y;
            widget(p, &c, ui, w, r);
        }
    });
    draw(p, Layer::Over);
    p.stroke_shape(
        rounded(window, WINDOW_R),
        c.card_stroke,
        tokens::stroke::HAIRLINE,
    );
}
