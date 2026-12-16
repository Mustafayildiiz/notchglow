// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Tepsi simgesi menüsünün yerleşimi ve çizimi (T-24; Figma v2 `250:132408`, ana bileşen
//! `149:27348`). Saf kod: test edilir.
//!
//! Figma'daki altı maddeden yalnızca çalışanlar gösterilir; Ayarlar ve NotchGlow taskbar'ı
//! yazılınca [`MAIN`]'e eklenir. Güncelleme satırı (S-09, Figma `293:31294`)
//! yalnızca güncelleme modülü varken görünür. Görünüm sayfası (tema, ton, şekil) Figma
//! `291:31209`.

use ng_core::UpdateStatus;
use ng_core::config::{ShapeChoice, ThemeChoice, ToneChoice};
use ng_platform::geom::RectPx;
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::paint::Texts;
use crate::view::Body;
use crate::{firefly, update};

pub(crate) const WIDTH: f32 = 260.0;
/// İç boşluk 6 ve kenar çizgisi 1.
const INSET: f32 = 7.0;
const GAP: f32 = 2.0;
const HEADER: f32 = 48.0;
const ROW: f32 = 34.0;
const ROW_PAD: f32 = 10.0;
const LOGO: f32 = 28.0;
/// "Görünüm" satırında yazıya ayrılan genişlik ("Appearance" sığar); kalanı sağa yaslı seçili
/// tema adınındır. Figma'da ölçü yazıya göredir; DirectWrite ölçüsü biraz büyük olabilir.
const VALUE_LABEL: f32 = 76.0;
const ICON: f32 = 16.0;
/// Menü ile simge noktası arası.
const OFFSET: f32 = 8.0;
/// Süren güncelleme satırının opaklığı.
const BUSY_ALPHA: f32 = 0.6;
/// "Hazır" noktasının çapı ve satırdaki üst boşluğu.
const DOT: f32 = 6.0;
const DOT_Y: f32 = 14.0;

pub(crate) const THEMES: [ThemeChoice; 5] = [
    ThemeChoice::LiquidGlass,
    ThemeChoice::MaterialYou,
    ThemeChoice::BuzluCam,
    ThemeChoice::Duz,
    ThemeChoice::YuksekKontrast,
];
pub(crate) const TONES: [ToneChoice; 2] = [ToneChoice::Koyu, ToneChoice::Acik];
/// Menü sırası: varsayılan olan yüzen ada üstte.
pub(crate) const SHAPES: [ShapeChoice; 2] = [ShapeChoice::YuzenAda, ShapeChoice::Notch];

/// Menünün sayfaları. Görünüm sayfası aynı pencerede açılır; yana açılan alt menü yoktur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    /// `update`: güncelleme satırı var.
    Main {
        update: bool,
    },
    Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    /// Notch'u gizle ya da göster.
    Toggle,
    /// Görünüm sayfasını açar (hızlı geçiş; tüm ayarlar pencerededir).
    Appearance,
    /// Ayarlar penceresini açar (S-01).
    Settings,
    /// Odak modunu açar ya da kapatır (F-06).
    Focus,
    /// NotchGlow taskbar'ını açar ya da kapatır (`T-14`, `T-24`).
    Taskbar,
    /// Güncelleme satırı: ne yaptığı duruma bağlı.
    Update,
    Exit,
    /// Görünüm sayfasından ana sayfaya.
    Back,
    Theme(ThemeChoice),
    Tone(ToneChoice),
    Shape(ShapeChoice),
}

#[derive(Clone, Copy)]
enum Part {
    /// 48'lik logo başlığı (yalnızca ana sayfa).
    Header,
    Divider,
    Item(Item),
}

const MAIN: &[Part] = &[
    Part::Header,
    Part::Divider,
    Part::Item(Item::Toggle),
    Part::Item(Item::Appearance),
    Part::Item(Item::Focus),
    Part::Item(Item::Taskbar),
    Part::Item(Item::Settings),
    Part::Divider,
    Part::Item(Item::Exit),
];

const MAIN_UPDATE: &[Part] = &[
    Part::Header,
    Part::Divider,
    Part::Item(Item::Toggle),
    Part::Item(Item::Appearance),
    Part::Item(Item::Focus),
    Part::Item(Item::Taskbar),
    Part::Item(Item::Update),
    Part::Item(Item::Settings),
    Part::Divider,
    Part::Item(Item::Exit),
];

const LOOK: &[Part] = &[
    Part::Item(Item::Back),
    Part::Divider,
    Part::Item(Item::Theme(THEMES[0])),
    Part::Item(Item::Theme(THEMES[1])),
    Part::Item(Item::Theme(THEMES[2])),
    Part::Item(Item::Theme(THEMES[3])),
    Part::Item(Item::Theme(THEMES[4])),
    Part::Divider,
    Part::Item(Item::Tone(TONES[0])),
    Part::Item(Item::Tone(TONES[1])),
    Part::Divider,
    Part::Item(Item::Shape(SHAPES[0])),
    Part::Item(Item::Shape(SHAPES[1])),
];

fn parts(page: Page) -> impl Iterator<Item = (Part, RectDip)> {
    let list = match page {
        Page::Main { update: false } => MAIN,
        Page::Main { update: true } => MAIN_UPDATE,
        Page::Look => LOOK,
    };
    let mut y = INSET;
    list.iter().map(move |p| {
        let h = match p {
            Part::Header => HEADER,
            Part::Divider => tokens::stroke::HAIRLINE,
            Part::Item(_) => ROW,
        };
        let r = RectDip::new(INSET, y, WIDTH - 2.0 * INSET, h);
        y += h + GAP;
        (*p, r)
    })
}

/// Sayfanın maddeleri, klavyeyle gezme sırasıyla.
fn items(page: Page) -> impl Iterator<Item = (Item, RectDip)> {
    parts(page).filter_map(|(p, r)| match p {
        Part::Item(i) => Some((i, r)),
        _ => None,
    })
}

pub(crate) fn height(page: Page) -> f32 {
    parts(page).last().map_or(0.0, |(_, r)| r.bottom()) + INSET
}

pub(crate) fn hit(page: Page, x: f32, y: f32) -> Option<Item> {
    items(page)
        .find(|(_, r)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
        .map(|(i, _)| i)
}

/// Klavyeyle komşu madde; uçta başa döner.
pub(crate) fn next(page: Page, from: Option<Item>, forward: bool) -> Option<Item> {
    let all: Vec<Item> = items(page).map(|(i, _)| i).collect();
    let n = all.len();
    let i = from.and_then(|f| all.iter().position(|i| *i == f));
    let at = match (i, forward) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n.checked_sub(1)?,
    };
    all.get(at).copied()
}

pub(crate) fn shape(page: Page, look: Look) -> ShapeDip {
    let r = tokens::radius::CARD.at(look);
    ShapeDip {
        rect: RectDip::new(0.0, 0.0, WIDTH, height(page)),
        radii: Radii::new(r, r),
    }
}

/// Menünün yeri (piksel): simgenin üstünde ortalı; görev çubuğu hangi kenarda olursa olsun
/// çalışma alanından taşmaz. Üstte yer yoksa altta açılır.
pub(crate) fn place(page: Page, (x, y): (i32, i32), work: RectPx, scale: f32) -> RectPx {
    let px = |d: f32| (d * scale).round() as i32;
    let (w, h, gap) = (px(WIDTH), px(height(page)), px(OFFSET));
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
    pub page: Page,
    pub look: Look,
    /// Seçili tema, ton ve şekil (işaretler ve ana sayfadaki değer).
    pub theme: ThemeChoice,
    pub tone: ToneChoice,
    pub shape: ShapeChoice,
    pub body: Body,
    /// Notch kullanıcı tarafından gizli: madde "göster" olur.
    pub dismissed: bool,
    /// Odak modu açık ve kayıtlı kısayolu (yoksa boş).
    pub focus_on: bool,
    pub focus_hotkey: &'a str,
    /// Alt taskbar etkin mi (`T-24`).
    pub taskbar_on: bool,
    /// Güncelleme satırının durumu.
    pub update: Option<&'a UpdateStatus>,
    pub hover: Option<Item>,
    pub texts: &'a Texts,
}

pub(crate) fn paint(p: &mut Painter<'_>, c: &MenuCtx<'_>) {
    let s = shape(c.page, c.look);
    c.body.paint(p, s);
    p.stroke_shape(
        s,
        tokens::color::STROKE.at(c.look),
        tokens::stroke::HAIRLINE,
    );
    for (part, b) in parts(c.page) {
        match part {
            Part::Header => paint_header(p, c, b),
            Part::Divider => p.fill_shape(
                ShapeDip {
                    rect: b,
                    radii: Radii::default(),
                },
                tokens::color::DIVIDER.at(c.look),
            ),
            Part::Item(i) => paint_row(p, c, i, b),
        }
    }
}

fn text(p: &mut Painter<'_>, s: &str, at: RectDip, size: f32, weight: u16, color: Color) {
    p.text(
        s,
        at,
        TextStyle {
            size,
            weight,
            color,
            align: Align::Start,
        },
    );
}

fn paint_header(p: &mut Painter<'_>, c: &MenuCtx<'_>, b: RectDip) {
    let x = b.x + ROW_PAD;
    firefly::paint_logo(
        p,
        c.look,
        RectDip::new(x, b.y + (b.h - LOGO) / 2.0, LOGO, LOGO),
    );
    let tx = x + LOGO + ROW_PAD;
    let tw = b.right() - ROW_PAD - tx;
    text(
        p,
        &c.texts.app_name,
        RectDip::new(tx, b.y + 8.0, tw, 18.0),
        tokens::r#type::TYPE_13,
        600,
        tokens::color::TEXT_PRIMARY.at(c.look),
    );
    text(
        p,
        &c.texts.tray_status,
        RectDip::new(tx, b.y + 26.0, tw, 14.0),
        tokens::r#type::TYPE_11,
        500,
        tokens::color::TEXT_SECONDARY.at(c.look),
    );
}

fn paint_row(p: &mut Painter<'_>, c: &MenuCtx<'_>, item: Item, b: RectDip) {
    let row = c
        .update
        .filter(|_| item == Item::Update)
        .map(|s| update::row(s, c.texts));
    let fade = |color: Color| match &row {
        Some(r) if r.busy => Color {
            a: color.a * BUSY_ALPHA,
            ..color
        },
        _ => color,
    };
    let primary = fade(tokens::color::TEXT_PRIMARY.at(c.look));
    if c.hover == Some(item) {
        // Üstüne gelme bu menüde çizili değil: hızlı düğmenin kuralı (birincil %6).
        let r = tokens::radius::CONTROL.at(c.look);
        p.fill_shape(
            ShapeDip {
                rect: b,
                radii: Radii::new(r, r).clamp_to(&b),
            },
            Color { a: 0.06, ..primary },
        );
    }
    let theme_name = |t: ThemeChoice| &c.texts.themes[t as usize];
    // İkonu olmayan satırlar (seçili olmayan tema ve ton) da metni aynı hizada başlatır.
    let (icon, label, weight) = match item {
        Item::Toggle if c.dismissed => (Some(Icon::Goz), &c.texts.tray_show, 400),
        Item::Toggle => (Some(Icon::GozKapali), &c.texts.tray_hide, 400),
        Item::Appearance => (Some(Icon::Palet), &c.texts.tray_appearance, 400),
        Item::Focus => (Some(Icon::Odak), &c.texts.focus.name, 400),
        Item::Taskbar if c.taskbar_on => (Some(Icon::Ekran), &c.texts.tray_taskbar_off, 400),
        Item::Taskbar => (Some(Icon::Ekran), &c.texts.tray_taskbar_on, 400),
        Item::Settings => (Some(Icon::Genel), &c.texts.tray_settings, 400),
        Item::Update => (
            Some(Icon::Yenile),
            row.as_ref().map_or(&c.texts.update.check, |r| &r.label),
            400,
        ),
        Item::Exit => (Some(Icon::Guc), &c.texts.tray_exit, 400),
        Item::Back => (Some(Icon::Sol), &c.texts.tray_appearance, 600),
        Item::Theme(t) => ((t == c.theme).then_some(Icon::Onay), theme_name(t), 400),
        Item::Tone(t) => (
            (t == c.tone).then_some(Icon::Onay),
            &c.texts.tones[t as usize],
            400,
        ),
        Item::Shape(s) => (
            (s == c.shape).then_some(Icon::Onay),
            &c.texts.shapes[s as usize],
            400,
        ),
    };
    let icon_at = |x: f32| RectDip::new(x, b.y + (b.h - ICON) / 2.0, ICON, ICON);
    let ix = b.x + ROW_PAD;
    let ready = row.as_ref().is_some_and(|r| r.ready);
    if let Some(icon) = icon {
        let color = if ready { c.look.accent() } else { primary };
        p.icon(icon, icon_at(ix), color);
    }
    let tx = ix + ICON + ROW_PAD;
    let mut end = b.right() - ROW_PAD;
    if item == Item::Appearance {
        // Sağda seçili temanın adı ve ileri oku.
        end -= ICON;
        p.icon(
            Icon::Sag,
            icon_at(end),
            Color {
                a: primary.a * 0.6,
                ..primary
            },
        );
        end -= ROW_PAD;
        let left = tx + VALUE_LABEL;
        p.text(
            theme_name(c.theme),
            RectDip::new(left, b.y + 10.0, end - left, 14.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 500,
                color: tokens::color::TEXT_SECONDARY.at(c.look),
                align: Align::End,
            },
        );
        end = left;
    }
    if ready {
        end -= DOT;
        let dot = RectDip::new(end, b.y + DOT_Y, DOT, DOT);
        p.fill_shape(
            ShapeDip {
                rect: dot,
                radii: Radii::new(DOT / 2.0, DOT / 2.0),
            },
            c.look.accent(),
        );
        end -= ROW_PAD;
    }
    let value = match item {
        Item::Focus if c.focus_on => Some(c.texts.focus.menu_on.as_str()),
        Item::Focus => Some(c.focus_hotkey).filter(|k| !k.is_empty()),
        _ => row.as_ref().and_then(|r| r.value.as_deref()),
    };
    if let Some(value) = value {
        let style = TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 500,
            color: fade(tokens::color::TEXT_SECONDARY.at(c.look)),
            align: Align::End,
        };
        let w = p.text_width(value, style.size, style.weight).ceil() + 1.0;
        p.text(value, RectDip::new(end - w, b.y + 10.0, w, 14.0), style);
        end -= w + ROW_PAD / 2.0;
    }
    text(
        p,
        label,
        RectDip::new(tx, b.y + 8.0, end - tx, 18.0),
        tokens::r#type::TYPE_13,
        weight,
        primary,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN_PAGE: Page = Page::Main { update: false };

    #[test]
    fn layout_follows_figma() {
        let ys = |page| items(page).map(|(_, r)| r.y).collect::<Vec<_>>();
        // Figma `286:31234` + Focus + Taskbar: başlık 7–55, satırlar 60..204, çıkış 243.
        assert_eq!(ys(MAIN_PAGE), [60.0, 96.0, 132.0, 168.0, 204.0, 243.0]);
        assert_eq!(height(MAIN_PAGE), 284.0);
        // Figma `291:31350`: geri 7, temalar 46..190, tonlar 229 ve 265, şekiller 304 ve 340.
        assert_eq!(
            ys(Page::Look),
            [
                7.0, 46.0, 82.0, 118.0, 154.0, 190.0, 229.0, 265.0, 304.0, 340.0
            ]
        );
        assert_eq!(height(Page::Look), 381.0);
    }

    #[test]
    fn update_row_sits_under_appearance() {
        // Figma `293:31294`: güncelleme satırı taskbar satırının altında.
        let page = Page::Main { update: true };
        let ys: Vec<f32> = items(page).map(|(_, r)| r.y).collect();
        assert_eq!(ys, [60.0, 96.0, 132.0, 168.0, 204.0, 240.0, 279.0]);
        assert_eq!(height(page), 320.0);
        assert_eq!(hit(page, 100.0, 150.0), Some(Item::Focus));
        assert_eq!(hit(page, 100.0, 185.0), Some(Item::Taskbar));
        assert_eq!(hit(page, 100.0, 220.0), Some(Item::Update));
        assert_eq!(next(page, Some(Item::Update), true), Some(Item::Settings));
        assert_eq!(next(page, Some(Item::Settings), true), Some(Item::Exit));
    }

    #[test]
    fn names_follow_declaration_order() {
        for (i, t) in THEMES.into_iter().enumerate() {
            assert_eq!(t as usize, i);
        }
        for (i, t) in TONES.into_iter().enumerate() {
            assert_eq!(t as usize, i);
        }
        // Şekil adları bildirim sırasıyla: notch, yüzen ada.
        assert_eq!(
            (ShapeChoice::Notch as usize, ShapeChoice::YuzenAda as usize),
            (0, 1)
        );
    }

    #[test]
    fn hits_and_keyboard() {
        let main = |y| hit(MAIN_PAGE, 100.0, y);
        assert_eq!(main(70.0), Some(Item::Toggle));
        assert_eq!(main(110.0), Some(Item::Appearance));
        assert_eq!(main(150.0), Some(Item::Focus));
        assert_eq!(main(185.0), Some(Item::Taskbar));
        assert_eq!(main(220.0), Some(Item::Settings));
        assert_eq!(main(260.0), Some(Item::Exit));
        for (x, y) in [(100.0, 30.0), (100.0, 240.0), (3.0, 70.0), (100.0, 290.0)] {
            assert_eq!(hit(MAIN_PAGE, x, y), None);
        }
        assert_eq!(hit(Page::Look, 100.0, 20.0), Some(Item::Back));
        assert_eq!(
            hit(Page::Look, 100.0, 345.0),
            Some(Item::Shape(ShapeChoice::Notch))
        );
        let step = |from, forward| next(MAIN_PAGE, from, forward);
        assert_eq!(step(None, true), Some(Item::Toggle));
        assert_eq!(step(None, false), Some(Item::Exit));
        assert_eq!(step(Some(Item::Exit), true), Some(Item::Toggle));
        assert_eq!(step(Some(Item::Toggle), false), Some(Item::Exit));
        assert_eq!(next(Page::Look, None, true), Some(Item::Back));
        assert_eq!(
            next(Page::Look, Some(Item::Back), false),
            Some(Item::Shape(ShapeChoice::Notch))
        );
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
            for (s, page) in [1.0, 1.5, 2.0]
                .into_iter()
                .flat_map(|s| [(s, MAIN_PAGE), (s, Page::Look)])
            {
                let r = place(page, at, work, s);
                assert!(
                    r.left >= work.left
                        && r.right <= work.right
                        && r.top >= work.top
                        && r.bottom <= work.bottom,
                    "{at:?} {s}: {r:?}"
                );
            }
        }
        // Altta: menü çubuğun 8 üstünde ve simgeye ortalı (height 284).
        let r = place(MAIN_PAGE, (1700, 1056), RectPx::new(0, 0, 1920, 1032), 1.0);
        assert_eq!((r.left, r.bottom), (1570, 1024));
        // Üstte: çubuğun 8 altında.
        assert_eq!(
            place(MAIN_PAGE, (1700, 24), RectPx::new(0, 48, 1920, 1080), 1.0).top,
            56
        );
    }
}
