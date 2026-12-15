// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uygulama bildirimleri paneli (`TAB_NOTIFY = 8`) ve kısa genişleme kartı (`U-01..U-04`,
//! Figma `248:21238`, `246:5374`, `246:5567`).

use std::time::{SystemTime, UNIX_EPOCH};

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{
    AppNotice, ImageHandle, ModuleId, NotifyAccess, NotifyCommand, NotifyDetail, NotifyItem,
};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, rounded, style};
use crate::panel::Hit;

pub(crate) const ID: ModuleId = "notify";

/// Kısa genişleme bildirimi ölçüsü (`AppNotice`, Figma `248:21238`: 380 × 76).
pub(crate) const TOAST_W: f32 = 380.0;
pub(crate) const TOAST_H: f32 = 76.0;
/// İzin yok / kimlik paketi yok görünüm yüksekliği (Figma `246:5567`: 400 × 212).
pub(crate) const DENIED_H: f32 = 212.0;
/// Açık panelde tek seferde görünen bildirim kartı sayısı.
pub(crate) const MAX_VISIBLE: usize = 4;

const MARGIN_X: f32 = 16.0;
const CONTENT_W: f32 = 368.0;
const HEADER_Y: f32 = 56.0;
const CARDS_Y: f32 = 82.0;
const CARD_H: f32 = 52.0;
const CARD_STEP: f32 = 58.0;
const BADGE_SIZE: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Clear,
    Action,
    Item(usize),
}

#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub header: String,
    pub clear: String,
    pub now: String,
    pub empty_title: String,
    pub empty_desc: String,
    pub no_id_title: String,
    pub no_id_desc: String,
    pub no_id_action: String,
    pub ask_title: String,
    pub ask_desc: String,
    pub ask_action: String,
    pub denied_title: String,
    pub denied_desc: String,
    pub denied_action: String,
    pub time_min_fmt: String,
    pub time_hour_fmt: String,
    pub time_day_fmt: String,
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        let fmt = |key: &str| {
            let mut a = FluentArgs::new();
            a.set("n", "{n}".to_owned());
            i.t_args(key, Some(&a))
        };
        Self {
            header: i.t("notify-header"),
            clear: i.t("notify-clear"),
            now: i.t("notify-now"),
            empty_title: i.t("notify-empty-title"),
            empty_desc: i.t("notify-empty-desc"),
            no_id_title: i.t("notify-no-id-title"),
            no_id_desc: i.t("notify-no-id-desc"),
            no_id_action: i.t("notify-no-id-action"),
            ask_title: i.t("notify-ask-title"),
            ask_desc: i.t("notify-ask-desc"),
            ask_action: i.t("notify-ask-action"),
            denied_title: i.t("notify-denied-title"),
            denied_desc: i.t("notify-denied-desc"),
            denied_action: i.t("notify-denied-action"),
            time_min_fmt: fmt("shelf-time-min"),
            time_hour_fmt: fmt("shelf-time-hour"),
            time_day_fmt: fmt("shelf-time-day"),
        }
    }

    fn format_age(&self, at_secs: u64, now_secs: u64) -> String {
        let diff = now_secs.saturating_sub(at_secs);
        if diff < 60 {
            self.now.clone()
        } else if diff < 3600 {
            self.time_min_fmt.replace("{n}", &(diff / 60).to_string())
        } else if diff < 86_400 {
            self.time_hour_fmt
                .replace("{n}", &(diff / 3600).to_string())
        } else {
            self.time_day_fmt
                .replace("{n}", &(diff / 86_400).to_string())
        }
    }
}

fn r(x: f32, y: f32, w: f32, h: f32) -> RectDip {
    RectDip::new(x, y, w, h)
}

fn clear_rect() -> RectDip {
    r(MARGIN_X + CONTENT_W - 72.0, HEADER_Y - 2.0, 72.0, 22.0)
}

fn action_rect() -> RectDip {
    r(100.0, 164.0, 200.0, 28.0)
}

fn card_rect(slot: usize) -> RectDip {
    r(
        MARGIN_X,
        CARDS_Y + slot as f32 * CARD_STEP,
        CONTENT_W,
        CARD_H,
    )
}

pub(crate) fn open_height(d: &NotifyDetail) -> f32 {
    if d.access != NotifyAccess::Allowed {
        return DENIED_H;
    }
    if d.items.is_empty() {
        return 176.0;
    }
    let n = d.items.len().min(MAX_VISIBLE);
    88.0 + n as f32 * CARD_STEP
}

pub(crate) fn max_scroll(d: &NotifyDetail) -> usize {
    if d.access != NotifyAccess::Allowed {
        return 0;
    }
    d.items.len().saturating_sub(MAX_VISIBLE)
}

pub(crate) fn hit(d: &NotifyDetail, scroll: usize, x: f32, y: f32) -> Option<Button> {
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if d.access != NotifyAccess::Allowed {
        return inside(action_rect()).then_some(Button::Action);
    }
    if d.items.is_empty() {
        return None;
    }
    if inside(clear_rect()) {
        return Some(Button::Clear);
    }
    let start = scroll.min(max_scroll(d));
    let count = d.items.len().saturating_sub(start).min(MAX_VISIBLE);
    for slot in 0..count {
        if inside(card_rect(slot)) {
            return Some(Button::Item(start + slot));
        }
    }
    None
}

pub(crate) fn press(b: Button, d: &NotifyDetail) -> Vec<NotifyCommand> {
    match b {
        Button::Clear => vec![NotifyCommand::Clear],
        Button::Item(idx) => d
            .items
            .get(idx)
            .map(|it| NotifyCommand::Dismiss(it.id))
            .into_iter()
            .collect(),
        Button::Action => match d.access {
            NotifyAccess::NoIdentity => vec![NotifyCommand::RegisterIdentity],
            NotifyAccess::Unspecified => vec![NotifyCommand::RequestAccess],
            NotifyAccess::Denied => vec![NotifyCommand::OpenWindowsSettings],
            NotifyAccess::Allowed => Vec::new(),
        },
    }
}

pub(crate) fn kbd_buttons(d: &NotifyDetail, scroll: usize) -> Vec<Hit> {
    if d.access != NotifyAccess::Allowed {
        return vec![Hit::Notify(Button::Action)];
    }
    if d.items.is_empty() {
        return Vec::new();
    }
    let mut out = vec![Hit::Notify(Button::Clear)];
    let start = scroll.min(max_scroll(d));
    let count = d.items.len().saturating_sub(start).min(MAX_VISIBLE);
    for slot in 0..count {
        out.push(Hit::Notify(Button::Item(start + slot)));
    }
    out
}

pub(crate) fn focus_rect(b: Button, d: &NotifyDetail, scroll: usize) -> Option<(RectDip, f32)> {
    match b {
        Button::Action => (d.access != NotifyAccess::Allowed).then(|| (action_rect(), 14.0)),
        Button::Clear => {
            (d.access == NotifyAccess::Allowed && !d.items.is_empty()).then(|| (clear_rect(), 11.0))
        }
        Button::Item(idx) => {
            if d.access != NotifyAccess::Allowed || idx >= d.items.len() {
                return None;
            }
            let start = scroll.min(max_scroll(d));
            let slot = idx.checked_sub(start)?;
            (slot < MAX_VISIBLE).then(|| (card_rect(slot), 14.0))
        }
    }
}

pub(crate) fn paint(p: &mut Painter<'_>, c: &Ctx<'_>, d: &NotifyDetail) {
    if d.access != NotifyAccess::Allowed {
        paint_gate(p, c, d);
        return;
    }
    let t = &c.texts.notify;
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    p.text(
        &t.header,
        c.at(r(MARGIN_X, HEADER_Y, 240.0, 18.0)),
        style(tokens::r#type::TYPE_12, 600, secondary, Align::Start),
    );
    if d.items.is_empty() {
        paint_empty(p, c);
        return;
    }

    let cr = clear_rect();
    let clear_hover = c.ui.hover == Hit::Notify(Button::Clear);
    p.fill_shape(
        rounded(c.at(cr), 11.0),
        if clear_hover {
            c.c(tokens::color::SURFACE_PRESSED)
        } else {
            c.c(tokens::color::SURFACE_RAISED)
        },
    );
    p.text(
        &t.clear,
        c.at(cr),
        style(
            tokens::r#type::TYPE_11,
            600,
            if clear_hover {
                c.c(tokens::color::TEXT_PRIMARY)
            } else {
                secondary
            },
            Align::Center,
        ),
    );

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs());
    let start = c.ui.notify_scroll.min(max_scroll(d));
    let count = d.items.len().saturating_sub(start).min(MAX_VISIBLE);
    for slot in 0..count {
        let idx = start + slot;
        paint_item(p, c, &d.items[idx], idx, card_rect(slot), now_secs);
    }
}

fn paint_gate(p: &mut Painter<'_>, c: &Ctx<'_>, d: &NotifyDetail) {
    let t = &c.texts.notify;
    let (title, desc, action) = match d.access {
        NotifyAccess::NoIdentity => (&t.no_id_title, &t.no_id_desc, &t.no_id_action),
        NotifyAccess::Unspecified => (&t.ask_title, &t.ask_desc, &t.ask_action),
        NotifyAccess::Denied | NotifyAccess::Allowed => {
            (&t.denied_title, &t.denied_desc, &t.denied_action)
        }
    };
    p.icon(
        Icon::ZilKapali,
        c.at(r(186.0, 56.0, 28.0, 28.0)),
        c.c(tokens::color::TEXT_SECONDARY),
    );
    p.text(
        title,
        c.at(r(24.0, 92.0, 352.0, 20.0)),
        style(
            tokens::r#type::TYPE_15,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text_wrapped(
        desc,
        c.at(r(24.0, 118.0, 352.0, 34.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
    let br = action_rect();
    let shape = rounded(c.at(br), 14.0);
    p.fill_shape(shape, c.look.accent());
    if c.ui.hover == Hit::Notify(Button::Action) {
        p.fill_shape(shape, hover_fill(c));
    }
    p.text(
        action,
        c.at(br),
        style(
            tokens::r#type::TYPE_12,
            600,
            c.c(tokens::color::ON_ACCENT),
            Align::Center,
        ),
    );
}

fn paint_empty(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let t = &c.texts.notify;
    p.icon(
        Icon::Zil,
        c.at(r(186.0, 84.0, 28.0, 28.0)),
        c.c(tokens::color::TEXT_SECONDARY),
    );
    p.text(
        &t.empty_title,
        c.at(r(24.0, 118.0, 352.0, 20.0)),
        style(
            tokens::r#type::TYPE_15,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text_wrapped(
        &t.empty_desc,
        c.at(r(24.0, 142.0, 352.0, 30.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}

fn paint_item(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    item: &NotifyItem,
    idx: usize,
    card: RectDip,
    now_secs: u64,
) {
    let shape = rounded(c.at(card), 14.0);
    p.fill_shape(shape, c.c(tokens::color::SURFACE_RAISED));
    if c.ui.hover == Hit::Notify(Button::Item(idx)) {
        p.fill_shape(shape, hover_fill(c));
    }

    let badge = r(card.x + 12.0, card.y + 10.0, BADGE_SIZE, BADGE_SIZE);
    let label_for_badge = if item.app_name.trim().is_empty() {
        &item.title
    } else {
        &item.app_name
    };
    paint_badge(p, c, badge, item.icon.as_ref(), label_for_badge);

    let age = c.texts.notify.format_age(item.at_secs, now_secs);
    p.text(
        &age,
        c.at(r(card.x + 296.0, card.y + 8.0, 60.0, 16.0)),
        style(
            tokens::r#type::TYPE_11,
            500,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::End,
        ),
    );

    let title = if item.title.trim().is_empty() {
        &item.app_name
    } else {
        &item.title
    };
    p.text(
        title,
        c.at(r(card.x + 54.0, card.y + 8.0, 238.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );

    let sub = if item.body.trim().is_empty() {
        &item.app_name
    } else {
        &item.body
    };
    p.text(
        sub,
        c.at(r(card.x + 54.0, card.y + 27.0, 302.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
}

pub(crate) fn paint_toast(p: &mut Painter<'_>, c: &Ctx<'_>, n: &AppNotice) {
    let badge = r(16.0, (TOAST_H - BADGE_SIZE) / 2.0, BADGE_SIZE, BADGE_SIZE);
    let label_for_badge = if n.app_name.trim().is_empty() {
        &n.title
    } else {
        &n.app_name
    };
    paint_badge(p, c, badge, n.icon.as_ref(), label_for_badge);

    p.text(
        &c.texts.notify.now,
        c.at(r(308.0, 10.0, 56.0, 16.0)),
        style(
            tokens::r#type::TYPE_11,
            500,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::End,
        ),
    );

    let title = if n.title.trim().is_empty() {
        &n.app_name
    } else {
        &n.title
    };
    p.text(
        title,
        c.at(r(58.0, 10.0, 246.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );

    let body = if n.body.trim().is_empty() {
        &n.app_name
    } else {
        &n.body
    };
    p.text_wrapped(
        body,
        c.at(r(58.0, 30.0, 306.0, 36.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
}

fn paint_badge(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    rect: RectDip,
    icon: Option<&ImageHandle>,
    app_label: &str,
) {
    let shape = rounded(c.at(rect), 8.0);
    if let Some(img) = c.image_of(icon) {
        p.image(img, shape);
        return;
    }
    p.fill_shape(shape, badge_color(app_label));
    let letter = app_label
        .trim()
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map_or_else(
            || "N".to_owned(),
            |ch| ch.to_uppercase().collect::<String>(),
        );
    p.text(
        &letter,
        c.at(rect),
        style(
            tokens::r#type::TYPE_15,
            600,
            Color::rgba(1.0, 1.0, 1.0, 1.0),
            Align::Center,
        ),
    );
}

fn badge_color(seed: &str) -> Color {
    const PALETTE: [Color; 8] = [
        Color::rgba(0.24, 0.52, 0.96, 1.0),
        Color::rgba(0.54, 0.36, 0.96, 1.0),
        Color::rgba(0.14, 0.68, 0.72, 1.0),
        Color::rgba(0.20, 0.70, 0.40, 1.0),
        Color::rgba(0.92, 0.52, 0.22, 1.0),
        Color::rgba(0.88, 0.32, 0.48, 1.0),
        Color::rgba(0.82, 0.64, 0.16, 1.0),
        Color::rgba(0.36, 0.44, 0.64, 1.0),
    ];
    let mut hash: u32 = 2_166_136_261;
    for b in seed.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16_777_619);
    }
    PALETTE[(hash as usize) % PALETTE.len()]
}

fn hover_fill(c: &Ctx<'_>) -> Color {
    let mut h = c.c(tokens::color::TEXT_PRIMARY);
    h.a *= 0.08;
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail(access: NotifyAccess, count: usize) -> NotifyDetail {
        NotifyDetail {
            access,
            identity_msix_ready: true,
            items: (0..count)
                .map(|i| NotifyItem {
                    id: i as u32 + 1,
                    app_id: format!("app.{i}"),
                    app_name: format!("App {i}"),
                    title: format!("Title {i}"),
                    body: format!("Body {i}"),
                    at_secs: 1000,
                    icon: None,
                })
                .collect(),
        }
    }

    #[test]
    fn heights_and_scroll_fit_panel_bounds() {
        assert_eq!(open_height(&detail(NotifyAccess::NoIdentity, 0)), DENIED_H);
        assert_eq!(open_height(&detail(NotifyAccess::Unspecified, 0)), DENIED_H);
        assert_eq!(open_height(&detail(NotifyAccess::Denied, 0)), DENIED_H);
        assert_eq!(open_height(&detail(NotifyAccess::Allowed, 0)), 176.0);
        assert_eq!(open_height(&detail(NotifyAccess::Allowed, 1)), 146.0);
        let max_h = open_height(&detail(NotifyAccess::Allowed, 6));
        assert_eq!(max_h, 320.0);
        assert!(max_h <= crate::panel::OPEN_MAX_H);
        assert_eq!(max_scroll(&detail(NotifyAccess::Denied, 6)), 0);
        assert_eq!(max_scroll(&detail(NotifyAccess::Allowed, 3)), 0);
        assert_eq!(max_scroll(&detail(NotifyAccess::Allowed, 6)), 2);
    }

    #[test]
    fn hit_and_press_cover_access_and_items() {
        let no_id = detail(NotifyAccess::NoIdentity, 0);
        let ar = action_rect();
        assert_eq!(
            hit(&no_id, 0, ar.x + 10.0, ar.y + 10.0),
            Some(Button::Action)
        );
        assert_eq!(
            press(Button::Action, &no_id),
            vec![NotifyCommand::RegisterIdentity]
        );
        assert_eq!(
            press(Button::Action, &detail(NotifyAccess::Unspecified, 0)),
            vec![NotifyCommand::RequestAccess]
        );
        assert_eq!(
            press(Button::Action, &detail(NotifyAccess::Denied, 0)),
            vec![NotifyCommand::OpenWindowsSettings]
        );

        let allowed = detail(NotifyAccess::Allowed, 6);
        let cr = clear_rect();
        assert_eq!(
            hit(&allowed, 1, cr.x + 5.0, cr.y + 5.0),
            Some(Button::Clear)
        );
        let first_card = card_rect(0);
        assert_eq!(
            hit(&allowed, 2, first_card.x + 12.0, first_card.y + 12.0),
            Some(Button::Item(2))
        );
        assert_eq!(press(Button::Clear, &allowed), vec![NotifyCommand::Clear]);
        assert_eq!(
            press(Button::Item(2), &allowed),
            vec![NotifyCommand::Dismiss(3)]
        );
    }
}
