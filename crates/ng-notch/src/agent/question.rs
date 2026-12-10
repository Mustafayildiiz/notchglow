// SPDX-License-Identifier: MIT
//! Soru ekranı (ADR 0035): Claude'un çoktan seçmeli sorusu. Ölçüler Figma taslakları
//! "Agent — soru (tek seçim)" ve "Agent — soru (çoklu seçim)". Tek seçimde karta tıklamak
//! yanıttır; çoklu seçimde işaretlenip "Gönder" denir.

use std::time::SystemTime;

use ng_core::{AgentAsk, AgentCommand, AgentOption, AgentQuestion, agent_text_weight};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::tokens;

use super::{BUTTON_H, Button, FOOT, LINE_H, badge_ink, button, card, fitted, title};
use crate::paint::{Ctx, hover_layer, rounded, style};
use crate::panel::Hit;

const TEXT_Y: f32 = 86.0;
const GAP: f32 = 8.0;
const DESCRIPTION_H: f32 = 16.0;
const MARK: f32 = 16.0;

fn text_lines(text: &str) -> f32 {
    agent_text_weight(text).div_ceil(48).clamp(1, 5) as f32
}

fn options_top(text: &str) -> f32 {
    TEXT_Y + LINE_H * text_lines(text) + 12.0
}

/// Bir sorunun alt satırının en erken başlayabileceği yer.
fn natural_foot(text: &str, options: &[AgentOption]) -> f32 {
    let cards: f32 = options.iter().map(|o| option_height(o) + GAP).sum();
    options_top(text) + cards - GAP + 12.0
}

fn option_height(o: &AgentOption) -> f32 {
    match agent_text_weight(&o.description) {
        0 => 34.0,
        w if w <= 46 => 52.0,
        _ => 68.0,
    }
}

fn option_rect(q: &AgentQuestion, i: usize) -> RectDip {
    let above: f32 = q.options[..i].iter().map(|o| option_height(o) + GAP).sum();
    let top = options_top(&q.text);
    RectDip::new(20.0, top + above, 360.0, option_height(&q.options[i]))
}

/// Alt satır kümedeki en uzun soruya göre durur: sorular arasında panel boyu değişmez.
fn foot_y(q: &AgentQuestion) -> f32 {
    q.set
        .iter()
        .map(|(text, options)| natural_foot(text, options))
        .fold(natural_foot(&q.text, &q.options), f32::max)
}

fn button_rect(q: &AgentQuestion, b: Button) -> RectDip {
    let y = foot_y(q);
    match b {
        Button::Send => RectDip::new(20.0, y, 112.0, BUTTON_H),
        _ => RectDip::new(230.0, y, 150.0, BUTTON_H),
    }
}

pub(super) fn height(q: &AgentQuestion) -> f32 {
    foot_y(q) + BUTTON_H + FOOT
}

pub(super) fn command(b: Button, id: u64, q: &AgentQuestion) -> Option<AgentCommand> {
    match b {
        Button::Option(option) if usize::from(option) < q.options.len() => {
            Some(AgentCommand::Pick {
                id,
                step: q.step,
                option,
            })
        }
        Button::Send if q.multi && q.selected != 0 => Some(AgentCommand::Send { id, step: q.step }),
        Button::Terminal => Some(AgentCommand::Terminal(id)),
        _ => None,
    }
}

pub(super) fn hit(x: f32, y: f32, q: &AgentQuestion) -> Option<Button> {
    let inside = |r: RectDip| x >= r.x && x < r.right() && y >= r.y && y < r.bottom();
    if let Some(i) = (0..q.options.len()).find(|&i| inside(option_rect(q, i))) {
        return Some(Button::Option(i as u8));
    }
    if q.multi && q.selected != 0 && inside(button_rect(q, Button::Send)) {
        return Some(Button::Send);
    }
    inside(button_rect(q, Button::Terminal)).then_some(Button::Terminal)
}

fn option(p: &mut Painter<'_>, c: &Ctx<'_>, q: &AgentQuestion, i: usize) {
    let o = &q.options[i];
    let r = option_rect(q, i);
    let marked = q.multi && q.selected & (1 << i) != 0;
    let fill = if marked {
        tokens::color::SURFACE_PRESSED
    } else {
        tokens::color::SURFACE_RAISED
    };
    card(p, c, r, c.c(fill));
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    if c.ui.hover == Hit::Agent(Button::Option(i as u8)) {
        let s = rounded(c.at(r), tokens::radius::CARD.at(c.look));
        p.fill_shape(s, hover_layer(primary));
    }
    let mut x = r.x + 12.0;
    if q.multi {
        let b = c.at(RectDip::new(x, r.y + 9.0, MARK, MARK));
        let ring = rounded(b, MARK / 2.0);
        if marked {
            p.fill_shape(ring, c.c(tokens::color::SUCCESS));
            p.icon(
                Icon::Onay,
                RectDip::new(b.x + 3.0, b.y + 3.0, 10.0, 10.0),
                c.c(tokens::color::ON_ACCENT),
            );
        } else {
            p.stroke_shape(ring, c.c(tokens::color::TEXT_SECONDARY), 1.5);
        }
        x += MARK + 12.0;
    }
    let width = r.right() - 12.0 - x;
    let top = if o.description.is_empty() { 8.0 } else { 7.0 };
    // Ad kırpılmaz: sığmıyorsa küçülür.
    let mut size = tokens::r#type::TYPE_13;
    while p.text_width(&o.label, size, 600) > width && size > 5.0 {
        size -= 0.5;
    }
    p.text(
        &o.label,
        c.at(RectDip::new(x, r.y + top, width, LINE_H)),
        style(size, 600, primary, Align::Start),
    );
    if !o.description.is_empty() {
        let lines = if r.h > 52.0 { 2.0 } else { 1.0 };
        fitted(
            p,
            c,
            &o.description,
            RectDip::new(x, r.y + 28.0, width, DESCRIPTION_H * lines),
            style(
                tokens::r#type::TYPE_12,
                400,
                c.c(tokens::color::TEXT_SECONDARY),
                Align::Start,
            ),
        );
    }
}

pub(super) fn paint(p: &mut Painter<'_>, c: &Ctx<'_>, a: &AgentAsk, q: &AgentQuestion) {
    let t = &c.texts.agent;
    title(p, c, &a.name, 260.0);
    let label = if q.total > 1 {
        t.question_of
            .replace("{i}", &(q.step + 1).to_string())
            .replace("{n}", &q.total.to_string())
    } else {
        t.question.clone()
    };
    badge_ink(p, c, &label, c.look.accent(), c.look.on_accent());
    fitted(
        p,
        c,
        &q.text,
        RectDip::new(20.0, TEXT_Y, 360.0, LINE_H * text_lines(&q.text)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    for i in 0..q.options.len() {
        option(p, c, q, i);
    }
    // Kalan süre: dolunca soru terminalde sorulur.
    let left = a
        .deadline
        .duration_since(SystemTime::now())
        .map_or(0, |d| d.as_secs());
    let x = if q.multi { 144.0 } else { 20.0 };
    p.text(
        &t.seconds.replace("{n}", &left.to_string()),
        c.at(RectDip::new(x, foot_y(q) + 6.0, 70.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
    if q.multi {
        let n = q.selected.count_ones().to_string();
        button(
            p,
            c,
            button_rect(q, Button::Send),
            Button::Send,
            q.selected != 0,
            &t.send.replace("{n}", &n),
        );
    }
    button(
        p,
        c,
        button_rect(q, Button::Terminal),
        Button::Terminal,
        true,
        &t.terminal,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(multi: bool, descriptions: &[&str]) -> AgentQuestion {
        AgentQuestion {
            step: 1,
            total: 2,
            text: "Ayarlar hangi biçimde saklansın?".into(),
            options: descriptions
                .iter()
                .map(|d| AgentOption {
                    label: "TOML".into(),
                    description: (*d).into(),
                })
                .collect(),
            multi,
            selected: 0,
            set: Vec::new(),
        }
    }

    #[test]
    fn the_panel_keeps_one_height_across_a_set() {
        let long = "ş".repeat(45);
        let mut tall = question(false, &[&long, &long, &long, &long]);
        let mut short = question(false, &["", ""]);
        let set = vec![
            (tall.text.clone(), tall.options.clone()),
            (short.text.clone(), short.options.clone()),
        ];
        let alone = height(&short);
        tall.set = set.clone();
        short.set = set;
        assert_eq!(height(&tall), height(&short));
        assert!(height(&short) > alone);
    }

    #[test]
    fn options_are_hit_where_they_are_drawn() {
        let q = question(false, &["kısa", "", "kısa"]);
        for i in 0..3 {
            let r = option_rect(&q, i);
            assert_eq!(hit(r.x + 1.0, r.y + 1.0, &q), Some(Button::Option(i as u8)));
            assert_eq!(hit(r.x + 1.0, r.bottom() + 1.0, &q), None);
        }
        assert_eq!(
            command(Button::Option(2), 4, &q),
            Some(AgentCommand::Pick {
                id: 4,
                step: 1,
                option: 2
            })
        );
        assert_eq!(command(Button::Option(3), 4, &q), None);
        assert_eq!(command(Button::Allow, 4, &q), None, "soruda izin yok");
        assert_eq!(command(Button::Deny, 4, &q), None);
    }

    #[test]
    fn send_needs_a_mark() {
        let mut q = question(true, &["", ""]);
        let r = button_rect(&q, Button::Send);
        assert_eq!(hit(r.x + 1.0, r.y + 1.0, &q), None);
        assert_eq!(command(Button::Send, 4, &q), None);
        q.selected = 0b10;
        assert_eq!(hit(r.x + 1.0, r.y + 1.0, &q), Some(Button::Send));
        assert_eq!(
            command(Button::Send, 4, &q),
            Some(AgentCommand::Send { id: 4, step: 1 })
        );
    }

    #[test]
    fn the_tallest_question_fits_the_window() {
        let long = "ş".repeat(45);
        let mut q = question(true, &[&long, &long, &long, &long]);
        q.text = "ş".repeat(110);
        assert!(height(&q) <= super::super::OPEN_MAX_H, "{}", height(&q));
    }
}
