// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Biten oturuma yanıt sayfası (ADR 0037; Figma `356:42805`): agent'ın son sözü, "Yanıtla /
//! Gerek yok" teklifi ve yazma kutusu. Yükseklikler metinden tahmin edilir: tıklama ile çizim
//! aynı yerleşimi görür.

use std::time::SystemTime;

use ng_core::{AgentLight, AgentReply, AgentRow, agent_text_weight};
use ng_render::{Align, Painter, RectDip};
use ng_theme::{Color, tokens};

use super::{BUTTON_H, Button, CARD_Y, LINE_H, button, card, fitted, inside, pages};
use crate::paint::{Ctx, rounded, style};

/// Yazma kutusunun satır sayısı sınırları.
const MIN_LINES: usize = 3;
const MAX_LINES: usize = 6;
/// Bir satıra sığan karakter ağırlığı (bol tutulur).
const PER_LINE: usize = 40;
/// Uzun taslakta imleçten önce ve sonra gösterilen karakter ağırlığı.
const BEFORE: usize = 170;
const AFTER: usize = 50;

fn said_card(r: &AgentReply) -> RectDip {
    let lines = agent_text_weight(&r.said)
        .div_ceil(PER_LINE)
        .clamp(1, MAX_LINES);
    RectDip::new(20.0, CARD_Y, 360.0, 36.0 + LINE_H * lines as f32)
}

fn draft_lines(text: &str) -> usize {
    text.split('\n')
        .map(|l| agent_text_weight(l).div_ceil(PER_LINE).max(1))
        .sum::<usize>()
        .clamp(MIN_LINES, MAX_LINES)
}

pub(super) fn input_box(r: &AgentReply, text: &str) -> RectDip {
    let h = 14.0 + LINE_H * draft_lines(text) as f32;
    RectDip::new(20.0, said_card(r).bottom() + 8.0, 360.0, h)
}

pub(super) fn buttons(r: &AgentReply) -> [(Button, RectDip); 2] {
    let (first, y) = match &r.draft {
        Some((text, _)) => (Button::ReplySend, input_box(r, text).bottom() + 10.0),
        None => (Button::Write, said_card(r).bottom() + 12.0),
    };
    [
        (first, RectDip::new(20.0, y, 232.0, BUTTON_H)),
        (Button::Skip, RectDip::new(260.0, y, 120.0, BUTTON_H)),
    ]
}

pub(super) fn height(r: &AgentReply) -> f32 {
    buttons(r)[0].1.bottom() + 12.0 + 16.0 + 12.0
}

pub(super) fn hit(x: f32, y: f32, r: &AgentReply) -> Option<Button> {
    if inside(x, y, pages::BACK) {
        return Some(Button::Back);
    }
    if let Some((text, _)) = &r.draft
        && inside(x, y, input_box(r, text))
    {
        return Some(Button::ReplyBox);
    }
    buttons(r)
        .into_iter()
        .find(|(_, at)| inside(x, y, *at))
        .map(|(b, _)| b)
}

/// Kutuda görünen metin: uzun taslağın imleç çevresi, imleç yazılırken `|`.
fn visible(text: &str, at: usize, caret: bool) -> String {
    let (head, tail) = text.split_at(at.min(text.len()));
    let mut weight = 0;
    let start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| {
            weight += cost(*c);
            weight <= BEFORE
        })
        .last()
        .map_or(head.len(), |(i, _)| i);
    let mut weight = 0;
    let end = tail
        .char_indices()
        .take_while(|(_, c)| {
            weight += cost(*c);
            weight <= AFTER
        })
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8());
    let mut s = String::new();
    if start > 0 {
        s.push('\u{2026}');
    }
    s.push_str(&head[start..]);
    if caret {
        s.push('|');
    }
    s.push_str(&tail[..end]);
    if end < tail.len() {
        s.push('\u{2026}');
    }
    s
}

/// Satır sonu bir satırın tamamı sayılır: kutu dışına taşmasın.
fn cost(c: char) -> usize {
    match c {
        '\n' => PER_LINE,
        c => agent_text_weight(c.encode_utf8(&mut [0; 4])),
    }
}

fn left(r: &AgentReply) -> u64 {
    r.deadline
        .duration_since(SystemTime::now())
        .map_or(0, |d| d.as_secs())
}

/// Listedeki kartın alt yazısı: "Bitti · yanıt verebilirsin · 18 sn".
pub(super) fn subtitle(c: &Ctx<'_>, r: &AgentReply) -> String {
    let t = &c.texts.agent;
    match r.draft {
        Some(_) => t.reply_writing.clone(),
        None => t.reply_offer.replace("{n}", &left(r).to_string()),
    }
}

fn line(p: &mut Painter<'_>, c: &Ctx<'_>, text: &str, x: f32, y: f32, k: Color) {
    p.text(
        text,
        c.at(RectDip::new(x, y, 380.0 - x, 16.0)),
        style(tokens::r#type::TYPE_12, 400, k, Align::Start),
    );
}

pub(super) fn paint(p: &mut Painter<'_>, c: &Ctx<'_>, row: &AgentRow, r: &AgentReply) {
    let t = &c.texts.agent;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let state = format!(
        "{} \u{b7} {}",
        t.state(AgentLight::Done),
        t.age(row.since, SystemTime::now())
    );
    pages::head(p, c, &row.project, &row.agent, AgentLight::Done, &state);
    let said = said_card(r);
    card(p, c, said, c.c(tokens::color::SURFACE_RAISED));
    line(p, c, &t.reply_said, 32.0, said.y + 8.0, secondary);
    let room = RectDip::new(32.0, said.y + 28.0, 336.0, said.h - 36.0);
    let body = style(tokens::r#type::TYPE_13, 400, primary, Align::Start);
    fitted(p, c, &r.said, room, body);
    let typing = c.ui.typing;
    if let Some((text, at)) = &r.draft {
        let area = input_box(r, text);
        card(p, c, area, c.c(tokens::color::SURFACE_RAISED));
        let edge = if typing { primary } else { secondary };
        p.stroke_shape(
            rounded(c.at(area), tokens::radius::CARD.at(c.look)),
            Color {
                a: edge.a * 0.7,
                ..edge
            },
            1.5,
        );
        let room = RectDip::new(32.0, area.y + 7.0, 336.0, area.h - 12.0);
        let (shown, ink) = if text.is_empty() {
            let caret = if typing { "|" } else { "" };
            (format!("{caret}{}", t.reply_placeholder), secondary)
        } else {
            (visible(text, *at, typing), primary)
        };
        fitted(
            p,
            c,
            &shown,
            room,
            style(tokens::r#type::TYPE_13, 400, ink, Align::Start),
        );
    }
    let [(first, at), (skip, skip_at)] = buttons(r);
    let (label, other) = match &r.draft {
        Some((text, _)) => (&t.reply_send, (&t.reply_cancel, !text.trim().is_empty())),
        None => (&t.reply, (&t.reply_skip, true)),
    };
    button(p, c, at, first, other.1, label);
    button(p, c, skip_at, skip, true, other.0);
    let note = match &r.draft {
        Some(_) if typing => t.reply_hint.clone(),
        Some(_) => t.reply_click.clone(),
        None => t.reply_closes.replace("{n}", &left(r).to_string()),
    };
    line(p, c, &note, 20.0, at.bottom() + 12.0, secondary);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(draft: Option<&str>) -> AgentReply {
        AgentReply {
            id: 3,
            said: "Testler geçti.".into(),
            draft: draft.map(|d| (d.to_owned(), d.len())),
            deadline: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_box_grows_with_the_draft_and_fits_the_window() {
        assert_eq!(draft_lines(""), MIN_LINES);
        assert_eq!(draft_lines("a\nb\nc\nd"), 4);
        assert_eq!(draft_lines(&"a".repeat(2000)), MAX_LINES);
        let long = "x".repeat(2000);
        let mut r = offer(Some(&long));
        r.said = "y".repeat(200);
        assert!(height(&r) <= super::super::OPEN_MAX_H);
        assert_eq!(
            hit(30.0, said_card(&r).bottom() + 20.0, &r),
            Some(Button::ReplyBox)
        );
    }

    #[test]
    fn the_offer_has_two_buttons_and_the_editor_sends() {
        let r = offer(None);
        let y = buttons(&r)[0].1.y + 4.0;
        assert_eq!(hit(30.0, y, &r), Some(Button::Write));
        assert_eq!(hit(300.0, y, &r), Some(Button::Skip));
        let r = offer(Some("evet"));
        let y = buttons(&r)[0].1.y + 4.0;
        assert_eq!(hit(30.0, y, &r), Some(Button::ReplySend));
    }

    #[test]
    fn a_long_draft_shows_the_part_around_the_caret() {
        assert_eq!(visible("ab", 1, true), "a|b");
        assert_eq!(visible("ab", 2, false), "ab");
        let text = "ş".repeat(1000);
        let end = visible(&text, text.len(), true);
        assert!(end.starts_with('\u{2026}') && end.ends_with('|'));
        let start = visible(&text, 0, true);
        assert!(start.starts_with('|') && start.ends_with('\u{2026}'));
        assert!(end.chars().count() < 200 && start.chars().count() < 60);
    }
}
