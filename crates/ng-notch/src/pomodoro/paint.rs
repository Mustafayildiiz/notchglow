// SPDX-License-Identifier: MIT
//! Pomodoro içeriğinin çizimi: kapalı hap, kısa genişleme ve açık panel (Figma
//! `303:32033`; ölçüler `docs/tasarim/arayuz.md`).

use ng_core::{PomodoroDetail, PomodoroField, PomodoroPhase, ViewState};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use super::{
    Button, LABEL_SIZE, LABEL_WEIGHT, PRESETS, Placed, ROWS, Texts, accept_label, after, buttons,
    clock, fill, left, value_rect,
};
use crate::paint::{Ctx, hover_layer, rounded, style};
use crate::panel::Hit;
use crate::state::Phase;

/// Figma "Düğme Devre dışı": bütün düğme bu opaklıkta.
const DISABLED_ALPHA: f32 = 0.4;
const BUTTON_RADIUS: f32 = 10.0;
const CARD_RADIUS: f32 = 14.0;

fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// Evrenin rengi: süren odak `focus`, mola başarı rengi, duraklatılmış ikincil yazı.
fn tone(c: &Ctx<'_>, phase: PomodoroPhase, paused: bool, focus: Color) -> Color {
    if paused {
        c.c(tokens::color::TEXT_SECONDARY)
    } else if phase == PomodoroPhase::Break {
        c.c(tokens::color::SUCCESS)
    } else {
        focus
    }
}

fn phase_icon(phase: PomodoroPhase) -> Icon {
    match phase {
        PomodoroPhase::Focus => Icon::Zamanlayici,
        PomodoroPhase::Break => Icon::Kahve,
    }
}

/// İçeriği çizer; sekmeleri çağıran çizer.
pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, d: PomodoroDetail) {
    match (c.phase, d) {
        (Phase::Closed | Phase::Hover, _) => pill(p, c, v, d),
        (Phase::Short, PomodoroDetail::Ended { .. }) => ended(p, c, d),
        (Phase::Short, _) => {}
        (Phase::Open, PomodoroDetail::Setup { .. }) => setup(p, c, d),
        (Phase::Open, PomodoroDetail::Session { .. }) => session(p, c, v, d),
        (Phase::Open, PomodoroDetail::Resume { .. }) => resume(p, c, v, d),
        (Phase::Open, PomodoroDetail::Ended { .. }) => {}
    }
}

/// Kapalı ve hover hap (P-02).
fn pill(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, d: PomodoroDetail) {
    let t = &c.texts.pomodoro;
    let (phase, paused) = match d {
        PomodoroDetail::Session { phase, paused, .. } => (phase, paused),
        PomodoroDetail::Resume { phase, .. } => (phase, true),
        _ => return,
    };
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    const INSET: f32 = 16.0;
    let icon = if paused {
        Icon::Duraklat
    } else {
        phase_icon(phase)
    };
    let time = clock(left(v.progress, c.now));
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let icon_box = c.at(RectDip::new(INSET, (h - 16.0) / 2.0, 16.0, 16.0));
    let line = |x: f32, width: f32| c.at(RectDip::new(x, (h - 18.0) / 2.0, width, 18.0));
    if c.others {
        // Başka bir öğe de var (N-09): ikon ve süre solda, nokta göstergesi sağda.
        let color = tone(c, phase, paused, c.c(tokens::color::ACCENT));
        p.icon(icon, icon_box, color);
        p.text(
            &time,
            line(INSET + 22.0, 64.0),
            style(LABEL_SIZE, 600, color, Align::Start),
        );
        for (k, dot) in [primary, c.c(tokens::color::TEXT_DISABLED)]
            .into_iter()
            .enumerate()
        {
            let x = w - INSET - 14.0 + 9.0 * k as f32;
            p.fill_shape(
                rounded(c.at(RectDip::new(x, (h - 5.0) / 2.0, 5.0, 5.0)), 2.5),
                dot,
            );
        }
        return;
    }
    let color = tone(c, phase, paused, primary);
    p.icon(icon, icon_box, color);
    let label = if paused {
        &t.pill_paused
    } else if phase == PomodoroPhase::Break {
        &t.pill_break
    } else {
        &t.pill_focus
    };
    p.text(
        label,
        line(INSET + 22.0, w - 2.0 * INSET - 22.0 - 56.0),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
    p.text(
        &time,
        line(w - INSET - 56.0, 56.0),
        style(LABEL_SIZE, 600, color, Align::End),
    );
}

/// Kısa genişleme: evre bitti (P-03).
fn ended(p: &mut Painter<'_>, c: &Ctx<'_>, d: PomodoroDetail) {
    let PomodoroDetail::Ended {
        phase,
        session,
        total,
        focus_min,
        break_min,
        done,
        done_min,
    } = d
    else {
        return;
    };
    let t = &c.texts.pomodoro;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let success = c.c(tokens::color::SUCCESS);
    let (icon, color, title, sub, count) = match after(phase, session, total) {
        None => (
            Icon::Onay,
            success,
            &t.all_done,
            fill(
                &t.all_done_body,
                &[("count", &done.to_string()), ("sum", &done_min.to_string())],
            ),
            total,
        ),
        Some(PomodoroPhase::Break) => (
            Icon::Kahve,
            success,
            &t.focus_done,
            fill(&t.break_started, &[("value", &break_min.to_string())]),
            session,
        ),
        Some(PomodoroPhase::Focus) => (
            Icon::Zamanlayici,
            primary,
            &t.break_done,
            fill(&t.focus_started, &[("value", &focus_min.to_string())]),
            session.saturating_add(1),
        ),
    };
    let w = c.shape.rect.w;
    p.icon(icon, c.at(RectDip::new(16.0, 10.0, 20.0, 20.0)), color);
    p.text(
        title,
        c.at(RectDip::new(46.0, 3.0, w - 46.0 - 56.0, 18.0)),
        style(LABEL_SIZE, 600, primary, Align::Start),
    );
    p.text(
        &sub,
        c.at(RectDip::new(46.0, 21.0, w - 46.0 - 56.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
    p.text(
        &format!("{count}/{total}"),
        c.at(RectDip::new(w - 56.0, 12.0, 40.0, 16.0)),
        style(LABEL_SIZE, 600, color, Align::End),
    );
}

/// Açık panelin başlık satırı: ikon ve açıklama.
fn header(p: &mut Painter<'_>, c: &Ctx<'_>, icon: Icon, color: Color, text: &str) {
    p.icon(icon, c.at(RectDip::new(20.0, 56.0, 16.0, 16.0)), color);
    p.text(
        text,
        c.at(RectDip::new(42.0, 56.0, 210.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
}

fn placed(p: &Painter<'_>, c: &Ctx<'_>, d: PomodoroDetail) -> Vec<Placed> {
    buttons(d, &c.texts.pomodoro, c.focus_on, &|s| {
        p.text_width(s, LABEL_SIZE, LABEL_WEIGHT)
    })
}

fn hovered(c: &Ctx<'_>, b: Button) -> bool {
    c.ui.hover == Hit::Pomodoro(b)
}

#[derive(Clone, Copy)]
enum Kind {
    Primary,
    Secondary,
    /// Zemini ve çizgisi olmayan düğme (Figma "Tür=Hayalet").
    Ghost,
}

/// Yazılı düğme (Figma "Bileşen/Düğme").
fn button(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    at: &Placed,
    kind: Kind,
    icon: Option<Icon>,
    label: &str,
) {
    let k = if at.enabled { 1.0 } else { DISABLED_ALPHA };
    let b = rounded(c.at(at.rect), BUTTON_RADIUS);
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let ink = match kind {
        Kind::Primary => {
            p.fill_shape(b, alpha(c.c(tokens::color::ACCENT), k));
            c.c(tokens::color::ON_ACCENT)
        }
        Kind::Secondary => {
            p.fill_shape(b, alpha(c.c(tokens::color::SURFACE_RAISED), k));
            p.stroke_shape(b, alpha(c.c(tokens::color::STROKE), k), 1.0);
            primary
        }
        Kind::Ghost => primary,
    };
    if at.enabled && hovered(c, at.button) {
        p.fill_shape(b, hover_layer(ink));
    }
    let ink = alpha(ink, k);
    let r = c.at(at.rect);
    let start = match (kind, icon) {
        (Kind::Primary | Kind::Ghost, Some(_)) => 12.0,
        (Kind::Secondary, Some(_)) => 13.0,
        _ => 0.0,
    };
    match icon {
        Some(i) => {
            p.icon(i, RectDip::new(r.x + start, r.y + 6.0, 16.0, 16.0), ink);
            p.text(
                label,
                RectDip::new(r.x + start + 20.0, r.y + 5.0, r.w - start - 20.0, 18.0),
                style(LABEL_SIZE, LABEL_WEIGHT, ink, Align::Start),
            );
        }
        None => p.text(
            label,
            RectDip::new(r.x, r.y + 5.0, r.w, 18.0),
            style(LABEL_SIZE, LABEL_WEIGHT, ink, Align::Center),
        ),
    }
}

/// Odak modu düğmesi (F-06).
fn focus_button(p: &mut Painter<'_>, c: &Ctx<'_>, at: &Placed) {
    let t = &c.texts.pomodoro;
    let (kind, label) = if c.focus_on {
        (Kind::Secondary, &t.focus_mode_on)
    } else {
        (Kind::Ghost, &t.focus_mode)
    };
    button(p, c, at, kind, Some(Icon::Odak), label);
}

/// Yuvarlak ikon düğmesi (Figma "Bileşen/İkon Düğme").
fn icon_button(p: &mut Painter<'_>, c: &Ctx<'_>, at: &Placed, icon: Icon) {
    let r = c.at(at.rect);
    let s = rounded(r, r.w / 2.0);
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    p.fill_shape(s, c.c(tokens::color::SURFACE_RAISED));
    if at.enabled && hovered(c, at.button) {
        p.fill_shape(s, hover_layer(primary));
    }
    let ink = if at.enabled {
        primary
    } else {
        c.c(tokens::color::TEXT_DISABLED)
    };
    p.icon(icon, RectDip::new(r.x + 6.0, r.y + 6.0, 20.0, 20.0), ink);
}

/// Süre ayarı (P-01).
fn setup(p: &mut Painter<'_>, c: &Ctx<'_>, d: PomodoroDetail) {
    let PomodoroDetail::Setup {
        focus_min,
        break_min,
        sessions,
    } = d
    else {
        return;
    };
    let t: &Texts = &c.texts.pomodoro;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    header(p, c, Icon::Zamanlayici, primary, &t.new_session);
    let minutes = |m: Option<u16>| match m {
        Some(m) => fill(&t.minutes, &[("value", &m.to_string())]),
        None => t.minutes_empty.clone(),
    };
    for (field, y) in ROWS {
        let (label, value, color) = match field {
            PomodoroField::Focus => (
                &t.focus_length,
                minutes(focus_min),
                focus_min.map_or(secondary, |_| c.c(tokens::color::ACCENT)),
            ),
            PomodoroField::Break => (
                &t.break_length,
                minutes(break_min),
                break_min.map_or(secondary, |_| primary),
            ),
            PomodoroField::Sessions => (&t.count, sessions.to_string(), primary),
        };
        p.text(
            label,
            c.at(RectDip::new(20.0, y + 7.0, 220.0, 18.0)),
            style(LABEL_SIZE, 400, primary, Align::Start),
        );
        p.text(
            &value,
            c.at(value_rect(y)),
            style(LABEL_SIZE, 600, color, Align::Center),
        );
    }
    for b in placed(p, c, d) {
        match b.button {
            Button::Less(_) => icon_button(p, c, &b, Icon::Eksi),
            Button::More(_) => icon_button(p, c, &b, Icon::Arti),
            Button::Preset(m) => {
                let s = rounded(c.at(b.rect), b.rect.h / 2.0);
                let selected = focus_min == Some(m) && PRESETS.iter().any(|(v, ..)| *v == m);
                let (back, ink) = if selected {
                    (c.c(tokens::color::ACCENT), c.c(tokens::color::ON_ACCENT))
                } else {
                    (c.c(tokens::color::SURFACE_PRESSED), secondary)
                };
                p.fill_shape(s, back);
                if hovered(c, b.button) {
                    p.fill_shape(s, hover_layer(ink));
                }
                p.text(
                    &minutes(Some(m)),
                    c.at(b.rect),
                    style(tokens::r#type::TYPE_11, 500, ink, Align::Center),
                );
            }
            Button::Start => button(p, c, &b, Kind::Primary, Some(Icon::Oynat), &t.start),
            Button::Focus => focus_button(p, c, &b),
            _ => {}
        }
    }
}

/// Süren ya da duraklatılmış seans (P-02).
fn session(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, d: PomodoroDetail) {
    let PomodoroDetail::Session {
        phase,
        session,
        total,
        focus_min,
        break_min,
        paused,
    } = d
    else {
        return;
    };
    let t = &c.texts.pomodoro;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let numbers = [("n", session.to_string()), ("total", total.to_string())];
    let numbers: Vec<(&str, &str)> = numbers.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut title = fill(
        match phase {
            PomodoroPhase::Focus => &t.focus_header,
            PomodoroPhase::Break => &t.break_header,
        },
        &numbers,
    );
    if paused {
        title.push(' ');
        title.push_str(&t.paused_suffix);
    }
    let icon_color = match phase {
        PomodoroPhase::Focus => primary,
        PomodoroPhase::Break => c.c(tokens::color::SUCCESS),
    };
    header(p, c, phase_icon(phase), icon_color, &title);
    let next = match phase {
        PomodoroPhase::Focus if session < total => {
            fill(&t.next_break, &[("value", &break_min.to_string())])
        }
        PomodoroPhase::Focus => t.last.clone(),
        PomodoroPhase::Break => fill(&t.next_focus, &[("value", &focus_min.to_string())]),
    };
    p.text(
        &next,
        c.at(RectDip::new(240.0, 56.0, 140.0, 16.0)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::End),
    );

    let color = tone(c, phase, paused, primary);
    p.text(
        &clock(left(v.progress, c.now)),
        c.at(RectDip::new(20.0, 84.0, 170.0, 48.0)),
        style(tokens::r#type::TYPE_44, 600, color, Align::Start),
    );
    // Seans noktaları, sağa dayalı: biten dolu, süren yarı dolu, bekleyen iz renginde.
    let base = match phase {
        PomodoroPhase::Focus => c.c(tokens::color::ACCENT),
        PomodoroPhase::Break => c.c(tokens::color::SUCCESS),
    };
    let finished = match phase {
        PomodoroPhase::Focus => session.saturating_sub(1),
        PomodoroPhase::Break => session,
    };
    let first = 380.0 - (16.0 * f32::from(total) - 6.0);
    for k in 0..total {
        let fill = if k < finished {
            base
        } else if k + 1 == session && phase == PomodoroPhase::Focus {
            alpha(base, 0.5)
        } else {
            c.c(tokens::color::TRACK)
        };
        let dot = c.at(RectDip::new(first + 16.0 * f32::from(k), 103.0, 10.0, 10.0));
        p.fill_shape(rounded(dot, 5.0), fill);
    }

    let track = RectDip::new(20.0, 152.0, 360.0, 4.0);
    p.fill_shape(rounded(c.at(track), 2.0), c.c(tokens::color::TRACK));
    let ratio = v.progress.map_or(0.0, |pr| pr.ratio_at(c.now));
    if ratio > 0.0 {
        let done = RectDip::new(track.x, track.y, (track.w * ratio).max(track.h), track.h);
        p.fill_shape(rounded(c.at(done), 2.0), color);
    }

    for b in placed(p, c, d) {
        match b.button {
            Button::Toggle => {
                let (icon, label) = if paused {
                    (Icon::Oynat, &t.resume)
                } else {
                    (Icon::Duraklat, &t.pause)
                };
                button(p, c, &b, Kind::Primary, Some(icon), label);
            }
            Button::Reset => button(p, c, &b, Kind::Secondary, Some(Icon::Sifirla), &t.reset),
            Button::Skip => icon_button(p, c, &b, Icon::Atla),
            Button::Focus => focus_button(p, c, &b),
            _ => {}
        }
    }
}

/// Önceki seans sorusu (P-04).
fn resume(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, d: PomodoroDetail) {
    let PomodoroDetail::Resume {
        phase,
        session,
        total,
        expired,
    } = d
    else {
        return;
    };
    let t = &c.texts.pomodoro;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let card = rounded(c.at(RectDip::new(20.0, 56.0, 360.0, 132.0)), CARD_RADIUS);
    p.fill_shape(card, c.c(tokens::color::SURFACE_RAISED));
    p.icon(
        Icon::Zamanlayici,
        c.at(RectDip::new(36.0, 72.0, 20.0, 20.0)),
        primary,
    );
    let title = if expired {
        &t.expired_title
    } else {
        &t.ask_title
    };
    p.text(
        title,
        c.at(RectDip::new(64.0, 72.0, 300.0, 20.0)),
        style(tokens::r#type::TYPE_15, 600, primary, Align::Start),
    );
    let name = fill(
        match phase {
            PomodoroPhase::Focus => &t.ask_focus,
            PomodoroPhase::Break => &t.ask_break,
        },
        &[("n", &session.to_string()), ("total", &total.to_string())],
    );
    let time = clock(left(v.progress, c.now));
    let body = fill(
        if expired {
            &t.expired_body
        } else {
            &t.ask_body
        },
        &[("session", &name), ("time", &time)],
    );
    p.text_wrapped(
        &body,
        c.at(RectDip::new(36.0, 100.0, 328.0, 36.0)),
        style(
            LABEL_SIZE,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
    for b in placed(p, c, d) {
        match b.button {
            Button::Accept => button(p, c, &b, Kind::Primary, None, accept_label(d, t)),
            Button::Discard => button(p, c, &b, Kind::Secondary, None, &t.discard),
            _ => {}
        }
    }
}
