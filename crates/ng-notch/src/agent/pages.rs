// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Agent panelinin liste, ayrıntı ve "bağlı değil" sayfaları ile ortak sayfa başlığı
//! (ADR 0036; Figma `354:42188`). Oturum kartı üstüne gelince büyüyüp tek satır bilgi verir.

use std::time::{Instant, SystemTime};

use ng_core::{AgentDetail, AgentLight, AgentRow};
use ng_render::{Align, Painter, RectDip};
use ng_theme::{Color, Theme, tokens};

use super::{
    BUTTON_H, Button, FOOT, LIGHT, MAX_ROWS, Nav, button, card, inside, light, light_color,
    removable,
};
use crate::paint::{Ctx, hover_layer, rounded, style};
use crate::panel::Hit;

const ROWS_Y: f32 = 56.0;
const ROW_H: f32 = 54.0;
const GAP: f32 = 8.0;
/// Üstündeki kartın büyüdüğü yükseklik ve her yana genişlik.
const EXTRA: f32 = 32.0;
/// Düğme taşıyan (biten) kartın büyümesi.
const EXTRA_BUTTONS: f32 = 40.0;
const SMALL_H: f32 = 26.0;
/// Büyümenin bu oranından sonra düğmeler çizilir ve tıklanır.
pub(super) const BUTTONS_AT: f32 = 0.75;
const WIDER: f32 = 6.0;
pub(super) const BACK: RectDip = RectDip {
    x: 20.0,
    y: 52.0,
    w: 28.0,
    h: 28.0,
};
const NOW_Y: f32 = 96.0;
const PAST_Y: f32 = 162.0;
const STEP: f32 = 30.0;
/// Ayrıntıda en çok bu kadar eski iş.
const MAX_PAST: usize = 4;

/// Kartların yerleşimi; `factor` her kartın büyüme oranı.
fn extra(r: &AgentRow) -> f32 {
    if removable(r) { EXTRA_BUTTONS } else { EXTRA }
}

/// Büyümüş biten kartın düğmeleri; pencere kapalıysa yalnız "Kaldır".
pub(super) fn row_buttons(card: RectDip, r: &AgentRow, i: u8) -> Vec<(Button, RectDip)> {
    if !removable(r) {
        return Vec::new();
    }
    let (x, y, w) = (card.x + 18.0, card.y + ROW_H + 6.0, card.w - 36.0);
    if !r.can_go {
        return vec![(Button::RowRemove(i), RectDip::new(x, y, w, SMALL_H))];
    }
    let half = (w - 8.0) / 2.0;
    vec![
        (Button::RowGo(i), RectDip::new(x, y, half, SMALL_H)),
        (
            Button::RowRemove(i),
            RectDip::new(x + half + 8.0, y, half, SMALL_H),
        ),
    ]
}

pub(super) fn rows(
    d: &AgentDetail,
    factor: impl Fn(u8) -> f32,
) -> impl Iterator<Item = (usize, RectDip, f32)> {
    let mut y = ROWS_Y;
    (0..d.rows.len().min(MAX_ROWS)).map(move |i| {
        let f = factor(i as u8);
        let r = RectDip::new(
            20.0 - WIDER * f,
            y,
            360.0 + 2.0 * WIDER * f,
            ROW_H + extra(&d.rows[i]) * f,
        );
        y += r.h + GAP;
        (i, r, f)
    })
}

/// Bir kartın büyüme payı hep ayrılır: panel hover'da boy değiştirmez.
pub(super) fn list_height(d: &AgentDetail) -> f32 {
    let n = d.rows.len().clamp(1, MAX_ROWS) as f32;
    let grow = d
        .rows
        .iter()
        .take(MAX_ROWS)
        .map(extra)
        .fold(EXTRA, f32::max);
    ROWS_Y + n * ROW_H + (n - 1.0) * GAP + grow + FOOT
}

pub(super) fn hit_list(x: f32, y: f32, d: &AgentDetail, nav: Nav) -> Option<Button> {
    let (i, card, f) =
        rows(d, |i| f32::from(u8::from(nav.grow == Some(i)))).find(|(_, r, _)| inside(x, y, *r))?;
    // Düğmeler görünmeden tıklanmaz: hızlı tıklama karta gider.
    let button = (f > 0.0 && nav.factor(i as u8, Instant::now()) > BUTTONS_AT)
        .then(|| row_buttons(card, &d.rows[i], i as u8))
        .and_then(|b| b.into_iter().find(|(_, r)| inside(x, y, *r)));
    Some(button.map_or(Button::Row(i as u8), |(b, _)| b))
}

/// Tıklanabilir kartın çizgisi: ince, üstündeyken belirgin; bekleyen oturumda uyarı rengi.
pub(super) fn edge(p: &mut Painter<'_>, c: &Ctx<'_>, r: RectDip, hover: bool, tint: Option<Color>) {
    // Yüksek Kontrast'ta kart zaten çizgili (`card`); yalnız renkli çizgi eklenir.
    if tint.is_none() && c.look.theme == Theme::YuksekKontrast && !hover {
        return;
    }
    let (color, alpha) = match tint {
        Some(t) => (t, 0.8),
        None => (
            c.c(tokens::color::TEXT_SECONDARY),
            if hover { 0.6 } else { 0.22 },
        ),
    };
    let s = rounded(c.at(r), tokens::radius::CARD.at(c.look));
    p.stroke_shape(
        s,
        Color {
            a: color.a * alpha,
            ..color
        },
        1.0,
    );
}

fn text(p: &mut Painter<'_>, c: &Ctx<'_>, s: &str, r: RectDip, size: f32, weight: u16, k: Color) {
    p.text(s, c.at(r), style(size, weight, k, Align::Start));
}

fn text_end(p: &mut Painter<'_>, c: &Ctx<'_>, s: &str, r: RectDip, k: Color) {
    p.text(
        s,
        c.at(r),
        style(tokens::r#type::TYPE_12, 400, k, Align::End),
    );
}

/// Kartın büyüyünce gösterdiği tek satır.
fn info(c: &Ctx<'_>, d: &AgentDetail, r: &AgentRow) -> String {
    let t = &c.texts.agent;
    if let Some(a) = d.ask.as_ref().filter(|a| a.key == r.key) {
        return a.question.as_ref().map_or(&a.text, |q| &q.text).clone();
    }
    if let Some(o) = &r.reply {
        return o.said.clone();
    }
    if let Some(s) = &r.now {
        return if s.target.is_empty() {
            t.step(s, false)
        } else {
            s.target.clone()
        };
    }
    if !r.detail.is_empty() {
        return r.detail.clone();
    }
    r.past
        .first()
        .map_or_else(|| t.state(r.light).to_owned(), |s| t.step(s, true))
}

/// "Soru soruyor · Claude Code".
fn subtitle(c: &Ctx<'_>, d: &AgentDetail, r: &AgentRow) -> String {
    if let Some(o) = &r.reply {
        return super::reply::subtitle(c, o);
    }
    let t = &c.texts.agent;
    let what = match d.ask.as_ref().filter(|a| a.key == r.key) {
        Some(a) if a.question.is_some() => &t.asking,
        Some(_) => &t.asks,
        None => match &r.now {
            Some(s) if r.light == AgentLight::Running => &t.doing[super::verb_index(s.verb)],
            _ => t.state(r.light),
        },
    };
    if r.agent.is_empty() {
        what.to_owned()
    } else {
        format!("{what} \u{b7} {}", r.agent)
    }
}

pub(super) fn list(p: &mut Painter<'_>, c: &Ctx<'_>, d: &AgentDetail) {
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let now = SystemTime::now();
    let at = Instant::now();
    let nav = c.ui.agent;
    let factor = |i| {
        if c.look.custom.reduce_motion {
            f32::from(u8::from(nav.grow == Some(i)))
        } else {
            nav.factor(i, at)
        }
    };
    for (i, rect, f) in rows(d, factor) {
        let r = &d.rows[i];
        let waiting = r.light == AgentLight::Waiting;
        let hover = matches!(c.ui.hover, Hit::Agent(b) if b.row() == Some(i as u8));
        card(p, c, rect, c.c(tokens::color::SURFACE_RAISED));
        if hover {
            let s = rounded(c.at(rect), tokens::radius::CARD.at(c.look));
            p.fill_shape(s, hover_layer(primary));
        }
        let tint = match &r.reply {
            Some(_) => Some(light_color(c, AgentLight::Done)),
            None => waiting.then(|| light_color(c, AgentLight::Waiting)),
        };
        edge(p, c, rect, hover, tint);
        light(p, c, r.light, rect.x + 12.0, rect.y + 19.0);
        let x = rect.x + 38.0;
        let width = rect.right() - 96.0 - x;
        let name = RectDip::new(x, rect.y + 9.0, width, 18.0);
        text(
            p,
            c,
            &r.project,
            name,
            tokens::r#type::TYPE_13,
            600,
            primary,
        );
        let tone = tint.unwrap_or(secondary);
        let sub = RectDip::new(x, rect.y + 29.0, width + 20.0, 16.0);
        text(
            p,
            c,
            &subtitle(c, d, r),
            sub,
            tokens::r#type::TYPE_12,
            400,
            tone,
        );
        // Teklifte yaş yerine alt yazıdaki geri sayım var.
        if r.reply.is_none() {
            let age = RectDip::new(rect.right() - 92.0, rect.y + 19.0, 62.0, 16.0);
            text_end(p, c, &c.texts.agent.age(r.since, now), age, secondary);
        }
        let arrow = RectDip::new(rect.right() - 22.0, rect.y + 16.0, 12.0, 20.0);
        let strong = if hover { primary } else { secondary };
        text(p, c, "\u{203a}", arrow, 17.0, 600, strong);
        if f > 0.0 {
            // Bilgi satırı kart yarıyı geçince belirir: kartın dışına taşmaz.
            let alpha = (f * 2.0 - 1.0).max(0.0);
            let faded = |k: Color| Color {
                a: k.a * alpha,
                ..k
            };
            let line = RectDip::new(rect.x + 18.0, rect.y + ROW_H - 2.0, rect.w - 36.0, 1.0);
            p.fill_shape(
                rounded(c.at(line), 0.0),
                faded(Color {
                    a: secondary.a * 0.25,
                    ..secondary
                }),
            );
            if removable(r) {
                // Düğmeler kart yeterince büyüyünce belirir (dışına taşmaz).
                if f > BUTTONS_AT {
                    let t = &c.texts.agent;
                    for (b, at) in row_buttons(rect, r, i as u8) {
                        let label = match b {
                            Button::RowGo(_) => &t.go,
                            _ => &t.remove,
                        };
                        button(p, c, at, b, true, label);
                    }
                }
                continue;
            }
            let more = RectDip::new(x, rect.y + ROW_H + 6.0, rect.right() - 18.0 - x, 18.0);
            text(
                p,
                c,
                &info(c, d, r),
                more,
                tokens::r#type::TYPE_12,
                400,
                faded(primary),
            );
        }
    }
}

/// Ayrıntı, soru ve izin sayfalarının ortak başlığı: geri, proje, agent; sağda durum.
pub(super) fn head(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    project: &str,
    agent: &str,
    l: AgentLight,
    state: &str,
) {
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let s = rounded(c.at(BACK), tokens::radius::CONTROL.at(c.look).min(14.0));
    p.fill_shape(s, c.c(tokens::color::SURFACE_RAISED));
    if c.ui.hover == Hit::Agent(Button::Back) {
        p.fill_shape(s, hover_layer(primary));
    }
    p.stroke_shape(s, c.c(tokens::color::STROKE), 1.0);
    p.text(
        "\u{2039}",
        c.at(RectDip::new(BACK.x, BACK.y + 2.0, BACK.w, 22.0)),
        style(18.0, 600, primary, Align::Center),
    );
    let w = p.text_width(state, tokens::r#type::TYPE_12, 400).ceil() + 1.0;
    let state_x = 380.0 - w;
    text_end(
        p,
        c,
        state,
        RectDip::new(state_x, 58.0, w, 16.0),
        if l == AgentLight::Waiting {
            light_color(c, l)
        } else {
            secondary
        },
    );
    light(p, c, l, state_x - LIGHT - 6.0, 58.0);
    let width = state_x - LIGHT - 12.0 - 58.0;
    let (top, size) = if agent.is_empty() {
        (57.0, tokens::r#type::TYPE_13)
    } else {
        (50.0, tokens::r#type::TYPE_13)
    };
    text(
        p,
        c,
        project,
        RectDip::new(58.0, top, width, 18.0),
        size,
        600,
        primary,
    );
    let by = RectDip::new(58.0, 68.0, width, 16.0);
    text(p, c, agent, by, tokens::r#type::TYPE_12, 400, secondary);
}

fn past_height(r: &AgentRow) -> f32 {
    match r.past.len().min(MAX_PAST) {
        0 => 0.0,
        n => 40.0 + STEP * n as f32,
    }
}

/// Ayrıntının alt düğmeleri: pencere açıksa "Agent'a git", biten oturumda "Kaldır".
pub(super) fn foot_buttons(r: &AgentRow) -> Vec<(Button, RectDip)> {
    let y = foot_y(r);
    let at = |x: f32, w: f32| RectDip::new(x, y, w, BUTTON_H);
    match (r.can_go, removable(r)) {
        (true, true) => vec![
            (Button::Go, at(20.0, 232.0)),
            (Button::Remove, at(260.0, 120.0)),
        ],
        (true, false) => vec![(Button::Go, at(20.0, 360.0))],
        (false, true) => vec![(Button::Remove, at(20.0, 360.0))],
        (false, false) => Vec::new(),
    }
}

fn foot_y(r: &AgentRow) -> f32 {
    match past_height(r) {
        0.0 => PAST_Y + 4.0,
        h => PAST_Y + h + 12.0,
    }
}

pub(super) fn detail_height(r: &AgentRow) -> f32 {
    if foot_buttons(r).is_empty() {
        foot_y(r) - 12.0 + FOOT
    } else {
        foot_y(r) + BUTTON_H + FOOT
    }
}

pub(super) fn hit_detail(x: f32, y: f32, r: &AgentRow) -> Option<Button> {
    if inside(x, y, BACK) {
        return Some(Button::Back);
    }
    foot_buttons(r)
        .into_iter()
        .find(|(_, at)| inside(x, y, *at))
        .map(|(b, _)| b)
}

pub(super) fn detail(p: &mut Painter<'_>, c: &Ctx<'_>, r: &AgentRow) {
    let t = &c.texts.agent;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let now = SystemTime::now();
    let state = format!("{} \u{b7} {}", t.state(r.light), t.age(r.since, now));
    head(p, c, &r.project, &r.agent, r.light, &state);
    card(
        p,
        c,
        RectDip::new(20.0, NOW_Y, 360.0, 58.0),
        c.c(tokens::color::SURFACE_RAISED),
    );
    let label = RectDip::new(32.0, NOW_Y + 9.0, 336.0, 16.0);
    let sent = r.sent.as_ref().filter(|_| r.now.is_none());
    let title = if sent.is_some() {
        &t.reply_sent
    } else {
        &t.now
    };
    text(p, c, title, label, tokens::r#type::TYPE_12, 400, secondary);
    let value = match &r.now {
        _ if sent.is_some() => sent.map(|s| s.replace('\n', " ")).unwrap_or_default(),
        Some(s) => t.step(s, false),
        None if !r.detail.is_empty() => r.detail.clone(),
        None if r.light == AgentLight::Running => t.thinking.clone(),
        None => t.state(r.light).to_owned(),
    };
    let rect = RectDip::new(32.0, NOW_Y + 30.0, 336.0, 18.0);
    text(p, c, &value, rect, tokens::r#type::TYPE_13, 600, primary);
    let n = r.past.len().min(MAX_PAST);
    if n > 0 {
        card(
            p,
            c,
            RectDip::new(20.0, PAST_Y, 360.0, past_height(r)),
            c.c(tokens::color::SURFACE_RAISED),
        );
        let label = RectDip::new(32.0, PAST_Y + 9.0, 336.0, 16.0);
        text(
            p,
            c,
            &t.past,
            label,
            tokens::r#type::TYPE_12,
            400,
            secondary,
        );
    }
    let dim = |a: f32| Color {
        a: secondary.a * a,
        ..secondary
    };
    for (k, s) in r.past.iter().take(MAX_PAST).enumerate() {
        let y = PAST_Y + 34.0 + STEP * k as f32;
        let dot = RectDip::new(34.0, y + 5.0, 6.0, 6.0);
        p.fill_shape(rounded(c.at(dot), 3.0), dim(0.8));
        if k + 1 < n {
            let line = RectDip::new(36.5, y + 14.0, 1.0, STEP - 12.0);
            p.fill_shape(rounded(c.at(line), 0.0), dim(0.35));
        }
        let rect = RectDip::new(50.0, y, 250.0, 16.0);
        text(
            p,
            c,
            &t.step(s, true),
            rect,
            tokens::r#type::TYPE_12,
            400,
            primary,
        );
        text_end(
            p,
            c,
            &t.age(s.at, now),
            RectDip::new(306.0, y, 62.0, 16.0),
            secondary,
        );
    }
    for (b, at) in foot_buttons(r) {
        let label = if b == Button::Go { &t.go } else { &t.remove };
        button(p, c, at, b, true, label);
    }
}

pub(super) fn empty(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let t = &c.texts.agent;
    p.text(
        &t.disconnected,
        c.at(RectDip::new(20.0, 74.0, 360.0, 20.0)),
        style(15.0, 600, c.c(tokens::color::TEXT_PRIMARY), Align::Center),
    );
    p.text(
        &t.hint,
        c.at(RectDip::new(20.0, 102.0, 360.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}
