// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Pomodoro panelinin yerleşimi, isabet testi ve metinleri (P-01..P-04). Ölçüler
//! `docs/tasarim/arayuz.md`'de (Figma `303:32033`). Çizim `paint` alt modülündedir; çizim
//! ve isabet aynı [`buttons`] fonksiyonunu kullanır. Bu dosya saf koddur: test edilir.

pub(crate) mod paint;

use std::time::{Duration, Instant};

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{ModuleId, PomodoroCommand, PomodoroDetail, PomodoroField, PomodoroPhase, Progress};
use ng_render::RectDip;

pub(crate) const ID: ModuleId = "pomodoro";

/// Açık panel yükseklikleri: süre ayarı, seans, önceki seans sorusu.
const SETUP_H: f32 = 288.0;
const SESSION_H: f32 = 224.0;
const RESUME_H: f32 = 204.0;

/// Panel genişliği ve sağ kenarın içeriği.
const WIDTH: f32 = 400.0;
const LEFT: f32 = 20.0;
const RIGHT: f32 = 380.0;

/// Hazır odak süreleri (dakika) ve rozet yerleri (x, genişlik).
pub(crate) const PRESETS: [(u16, f32, f32); 4] = [
    (15, 20.0, 40.0),
    (25, 66.0, 42.0),
    (45, 114.0, 42.0),
    (50, 162.0, 42.0),
];

/// Süre ayarı satırları: alan ve üst kenar.
pub(crate) const ROWS: [(PomodoroField, f32); 3] = [
    (PomodoroField::Focus, 84.0),
    (PomodoroField::Break, 128.0),
    (PomodoroField::Sessions, 172.0),
];

/// Yazılı düğmenin yazı boyutu ve ağırlığı (genişlik ölçüsü bununla alınır).
pub(crate) const LABEL_SIZE: f32 = 13.0;
pub(crate) const LABEL_WEIGHT: u16 = 600;
const BUTTON_H: f32 = 28.0;
const GAP: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Less(PomodoroField),
    More(PomodoroField),
    Preset(u16),
    Start,
    /// Duraklat ya da devam et.
    Toggle,
    Reset,
    Skip,
    /// Önceki seans sorusu.
    Discard,
    Accept,
    /// Odak modunu açar ya da kapatır (F-06); Pomodoro modülüne gitmez.
    Focus,
}

impl Button {
    /// Düğmenin modüle gönderdiği komut; modüle gitmeyende `None`.
    pub(crate) fn command(self, d: PomodoroDetail) -> Option<PomodoroCommand> {
        use PomodoroCommand as C;
        Some(match self {
            Button::Less(f) => C::Adjust(f, -1),
            Button::More(f) => C::Adjust(f, 1),
            Button::Preset(m) => C::Preset(m),
            Button::Start => C::Start,
            Button::Toggle => match d {
                PomodoroDetail::Session { paused: true, .. } => C::Resume,
                _ => C::Pause,
            },
            Button::Reset => C::Reset,
            Button::Skip => C::Skip,
            Button::Discard => C::DiscardSaved,
            Button::Accept => C::ContinueSaved,
            Button::Focus => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub button: Button,
    pub rect: RectDip,
    pub enabled: bool,
}

/// Arayüz metinleri; `{…}` yer tutucuları çizimde doldurulur.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub new_session: String,
    pub focus_length: String,
    pub break_length: String,
    pub count: String,
    pub minutes: String,
    pub minutes_empty: String,
    pub start: String,
    pub pause: String,
    pub resume: String,
    pub reset: String,
    pub focus_header: String,
    pub break_header: String,
    pub paused_suffix: String,
    pub next_break: String,
    pub next_focus: String,
    pub last: String,
    pub pill_focus: String,
    pub pill_break: String,
    pub pill_paused: String,
    pub ask_title: String,
    pub ask_body: String,
    pub expired_title: String,
    pub expired_body: String,
    pub ask_focus: String,
    pub ask_break: String,
    pub discard: String,
    pub to_break: String,
    pub to_focus: String,
    pub ok: String,
    pub focus_done: String,
    pub break_started: String,
    pub break_done: String,
    pub focus_started: String,
    pub all_done: String,
    pub all_done_body: String,
    /// Odak modu düğmesi: kapalıyken ve açıkken.
    pub focus_mode: String,
    pub focus_mode_on: String,
}

impl Texts {
    pub(crate) fn from_i18n(i: &I18n) -> Self {
        let mut args = FluentArgs::new();
        for name in ["n", "total", "value", "session", "time", "count", "sum"] {
            args.set(name, format!("{{{name}}}"));
        }
        let t = |key: &str| i.t_args(key, Some(&args));
        Self {
            new_session: t("pomodoro-new"),
            focus_length: t("pomodoro-focus-length"),
            break_length: t("pomodoro-break-length"),
            count: t("pomodoro-count"),
            minutes: t("pomodoro-minutes"),
            minutes_empty: t("pomodoro-minutes-empty"),
            start: t("pomodoro-start"),
            pause: t("pomodoro-pause"),
            resume: t("pomodoro-resume"),
            reset: t("pomodoro-reset"),
            focus_header: t("pomodoro-focus-header"),
            break_header: t("pomodoro-break-header"),
            paused_suffix: t("pomodoro-paused-suffix"),
            next_break: t("pomodoro-next-break"),
            next_focus: t("pomodoro-next-focus"),
            last: t("pomodoro-last"),
            pill_focus: t("pomodoro-pill-focus"),
            pill_break: t("pomodoro-pill-break"),
            pill_paused: t("pomodoro-pill-paused"),
            ask_title: t("pomodoro-ask-title"),
            ask_body: t("pomodoro-ask-body"),
            expired_title: t("pomodoro-expired-title"),
            expired_body: t("pomodoro-expired-body"),
            ask_focus: t("pomodoro-ask-focus"),
            ask_break: t("pomodoro-ask-break"),
            discard: t("pomodoro-discard"),
            to_break: t("pomodoro-to-break"),
            to_focus: t("pomodoro-to-focus"),
            ok: t("pomodoro-ok"),
            focus_done: t("pomodoro-focus-done"),
            break_started: t("pomodoro-break-started"),
            break_done: t("pomodoro-break-done"),
            focus_started: t("pomodoro-focus-started"),
            all_done: t("pomodoro-all-done"),
            all_done_body: t("pomodoro-all-done-body"),
            focus_mode: t("focus-name"),
            focus_mode_on: t("focus-button-on"),
        }
    }
}

/// Yer tutucuları doldurur.
pub(crate) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(template.to_owned(), |s, (k, v)| {
        s.replace(&format!("{{{k}}}"), v)
    })
}

/// "DD:SS". Saniye yukarı yuvarlanır: süre dolmadan "00:00" görünmez.
pub(crate) fn clock(left: Duration) -> String {
    let secs = left.as_millis().div_ceil(1000);
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// Evrede kalan süre.
pub(crate) fn left(p: Option<Progress>, now: Instant) -> Duration {
    p.map_or(Duration::ZERO, |p| {
        p.duration.saturating_sub(p.position_at(now))
    })
}

/// Gösterilen saniyenin değişeceği ana kalan süre; süre akmıyorsa `None` (NF-04: tek
/// atımlık zamanlayıcı bununla kurulur).
pub(crate) fn tick_wait(p: Option<Progress>, now: Instant) -> Option<Duration> {
    const SLACK: Duration = Duration::from_millis(10);
    let running = p.filter(|p| p.rate > 0.0)?;
    let ms = left(Some(running), now).as_millis();
    let part = u64::try_from(ms.checked_sub(1)? % 1000).ok()? + 1;
    Some(Duration::from_millis(part) + SLACK)
}

/// Süre dolmuş seans sorusunda sıradaki evre; seans dizisi bitmişse `None`.
pub(crate) fn after(phase: PomodoroPhase, session: u8, total: u8) -> Option<PomodoroPhase> {
    match phase {
        PomodoroPhase::Focus => (session < total).then_some(PomodoroPhase::Break),
        PomodoroPhase::Break => Some(PomodoroPhase::Focus),
    }
}

/// Açık panelin yüksekliği.
pub(crate) fn open_height(d: PomodoroDetail) -> f32 {
    match d {
        PomodoroDetail::Setup { .. } => SETUP_H,
        PomodoroDetail::Session { .. } | PomodoroDetail::Ended { .. } => SESSION_H,
        PomodoroDetail::Resume { .. } => RESUME_H,
    }
}

/// Süre ayarı satırında eksi, değer ve artı.
pub(crate) fn less_rect(y: f32) -> RectDip {
    RectDip::new(252.0, y, 32.0, 32.0)
}
pub(crate) fn value_rect(y: f32) -> RectDip {
    RectDip::new(288.0, y + 2.0, 56.0, 28.0)
}
pub(crate) fn more_rect(y: f32) -> RectDip {
    RectDip::new(348.0, y, 32.0, 32.0)
}

/// Sorunun onay düğmesinin yazısı.
pub(crate) fn accept_label(d: PomodoroDetail, t: &Texts) -> &str {
    match d {
        PomodoroDetail::Resume {
            expired: true,
            phase,
            session,
            total,
        } => match after(phase, session, total) {
            Some(PomodoroPhase::Break) => &t.to_break,
            Some(PomodoroPhase::Focus) => &t.to_focus,
            None => &t.ok,
        },
        _ => &t.resume,
    }
}

/// Odak modu düğmesinin genişliği: kapalıyken hayalet (12 dolgu), açıkken ikincil
/// (13 dolgu); ikon 16 ve 4 boşluk.
fn focus_width(t: &Texts, on: bool, width: &dyn Fn(&str) -> f32) -> f32 {
    if on {
        46.0 + width(&t.focus_mode_on).ceil()
    } else {
        44.0 + width(&t.focus_mode).ceil()
    }
}

/// Paneldeki düğmeler. `width`: yazının [`LABEL_SIZE`] ve [`LABEL_WEIGHT`] ile genişliği.
/// `focus_on`: odak modu açık (düğmesinin yazısı ve genişliği değişir).
pub(crate) fn buttons(
    d: PomodoroDetail,
    t: &Texts,
    focus_on: bool,
    width: &dyn Fn(&str) -> f32,
) -> Vec<Placed> {
    let place = |button, rect, enabled| Placed {
        button,
        rect,
        enabled,
    };
    let rect = RectDip::new;
    match d {
        PomodoroDetail::Setup {
            focus_min,
            break_min,
            sessions,
        } => {
            let mut v = Vec::new();
            for (field, y) in ROWS {
                let (less, more) = match field {
                    PomodoroField::Focus => (
                        focus_min.is_some_and(|m| m > 1),
                        focus_min.is_none_or(|m| m < 180),
                    ),
                    PomodoroField::Break => (
                        break_min.is_some_and(|m| m > 1),
                        break_min.is_none_or(|m| m < 60),
                    ),
                    PomodoroField::Sessions => (sessions > 1, sessions < 12),
                };
                v.push(place(Button::Less(field), less_rect(y), less));
                v.push(place(Button::More(field), more_rect(y), more));
            }
            for (m, x, w) in PRESETS {
                v.push(place(Button::Preset(m), rect(x, 216.0, w, 16.0), true));
            }
            let w = 44.0 + width(&t.start).ceil();
            let ready = focus_min.is_some() && break_min.is_some();
            v.push(place(
                Button::Start,
                rect(RIGHT - w, 244.0, w, BUTTON_H),
                ready,
            ));
            let w = focus_width(t, focus_on, width);
            v.push(place(Button::Focus, rect(LEFT, 244.0, w, BUTTON_H), true));
            v
        }
        PomodoroDetail::Session { paused, .. } => {
            let label = if paused { &t.resume } else { &t.pause };
            let toggle = rect(LEFT, 178.0, 44.0 + width(label).ceil(), BUTTON_H);
            let reset = rect(
                toggle.right() + GAP,
                178.0,
                46.0 + width(&t.reset).ceil(),
                BUTTON_H,
            );
            vec![
                place(Button::Toggle, toggle, true),
                place(Button::Reset, reset, true),
                place(
                    Button::Skip,
                    rect(reset.right() + GAP, 176.0, 32.0, 32.0),
                    true,
                ),
                {
                    let w = focus_width(t, focus_on, width);
                    place(Button::Focus, rect(RIGHT - w, 178.0, w, BUTTON_H), true)
                },
            ]
        }
        PomodoroDetail::Resume {
            phase,
            session,
            total,
            expired,
        } => {
            let w = 24.0 + width(accept_label(d, t)).ceil();
            let accept = rect(364.0 - w, 144.0, w, BUTTON_H);
            let mut v = vec![place(Button::Accept, accept, true)];
            // Süresi dolmuş son odakta seçilecek bir şey yoktur: yalnızca "Tamam".
            if !expired || after(phase, session, total).is_some() {
                let w = 26.0 + width(&t.discard).ceil();
                v.push(place(
                    Button::Discard,
                    rect(accept.x - GAP - w, 144.0, w, BUTTON_H),
                    true,
                ));
            }
            v
        }
        PomodoroDetail::Ended { .. } => Vec::new(),
    }
}

/// Noktadaki etkin düğme (şeklin sol üstüne göre DIP).
pub(crate) fn hit(x: f32, y: f32, placed: &[Placed]) -> Option<Button> {
    placed
        .iter()
        .find(|p| {
            let r = p.rect;
            p.enabled && x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
        })
        .map(|p| p.button)
}

/// Panelin sekmelerin altında kalan alanı (ortak öğe geçişi).
pub(crate) fn body(h: f32) -> RectDip {
    RectDip::new(0.0, 48.0, WIDTH, h - 48.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel;

    fn texts() -> Texts {
        Texts {
            start: "Başlat".into(),
            pause: "Duraklat".into(),
            resume: "Devam et".into(),
            reset: "Sıfırla".into(),
            discard: "İptal et".into(),
            to_break: "Molaya geç".into(),
            to_focus: "Odağa geç".into(),
            ok: "Tamam".into(),
            focus_mode: "Odak modu".into(),
            focus_mode_on: "Odak açık".into(),
            ..Texts::default()
        }
    }

    /// Figma'daki yazı genişlikleri.
    fn width(s: &str) -> f32 {
        match s {
            "Başlat" => 39.0,
            "Duraklat" => 53.0,
            "Sıfırla" => 36.0,
            "Devam et" => 59.0,
            "İptal et" => 43.0,
            "Odak modu" => 71.0,
            "Odak açık" => 62.0,
            _ => 70.0,
        }
    }

    fn setup(focus: Option<u16>, brk: Option<u16>) -> PomodoroDetail {
        PomodoroDetail::Setup {
            focus_min: focus,
            break_min: brk,
            sessions: 4,
        }
    }

    fn session(paused: bool) -> PomodoroDetail {
        PomodoroDetail::Session {
            phase: PomodoroPhase::Focus,
            session: 2,
            total: 4,
            focus_min: 25,
            break_min: 5,
            paused,
        }
    }

    fn rect_of(v: &[Placed], b: Button) -> (f32, f32, f32, f32) {
        let r = v.iter().find(|p| p.button == b).unwrap().rect;
        (r.x, r.y, r.w, r.h)
    }

    #[test]
    fn matches_figma() {
        let t = texts();
        let v = buttons(setup(Some(25), Some(5)), &t, false, &width);
        assert_eq!(rect_of(&v, Button::Start), (297.0, 244.0, 83.0, 28.0));
        let v = buttons(session(false), &t, false, &width);
        assert_eq!(rect_of(&v, Button::Toggle), (20.0, 178.0, 97.0, 28.0));
        assert_eq!(rect_of(&v, Button::Reset), (125.0, 178.0, 82.0, 28.0));
        assert_eq!(rect_of(&v, Button::Skip), (215.0, 176.0, 32.0, 32.0));
        // Figma "Odak modu — taslak": kapalı hayalet, açık ikincil; sağa dayalı.
        assert_eq!(rect_of(&v, Button::Focus), (265.0, 178.0, 115.0, 28.0));
        let v = buttons(session(false), &t, true, &width);
        assert_eq!(rect_of(&v, Button::Focus), (272.0, 178.0, 108.0, 28.0));
        let v = buttons(setup(None, None), &t, false, &width);
        assert_eq!(rect_of(&v, Button::Focus), (20.0, 244.0, 115.0, 28.0));
        assert_eq!(Button::Focus.command(session(false)), None);
        let ask = PomodoroDetail::Resume {
            phase: PomodoroPhase::Focus,
            session: 2,
            total: 4,
            expired: false,
        };
        let v = buttons(ask, &t, false, &width);
        assert!(v.iter().all(|p| p.button != Button::Focus));
        assert_eq!(rect_of(&v, Button::Accept), (281.0, 144.0, 83.0, 28.0));
        assert_eq!(rect_of(&v, Button::Discard), (204.0, 144.0, 69.0, 28.0));
    }

    #[test]
    fn start_needs_both_durations() {
        let t = texts();
        for (d, ready) in [
            (setup(None, None), false),
            (setup(Some(25), None), false),
            (setup(None, Some(5)), false),
            (setup(Some(25), Some(5)), true),
        ] {
            let v = buttons(d, &t, false, &width);
            assert_eq!(
                hit(330.0, 258.0, &v),
                ready.then_some(Button::Start),
                "{d:?}"
            );
        }
        let v = buttons(setup(None, Some(60)), &t, false, &width);
        // Boş alanda eksi, sınırdaki alanda artı kapalı.
        assert_eq!(hit(268.0, 100.0, &v), None);
        assert_eq!(
            hit(364.0, 100.0, &v),
            Some(Button::More(PomodoroField::Focus))
        );
        assert_eq!(hit(364.0, 144.0, &v), None);
        assert_eq!(hit(180.0, 224.0, &v), Some(Button::Preset(50)));
    }

    #[test]
    fn buttons_stay_below_the_tabs_and_inside_the_panel() {
        let t = texts();
        let expired_last = PomodoroDetail::Resume {
            phase: PomodoroPhase::Focus,
            session: 4,
            total: 4,
            expired: true,
        };
        for d in [setup(Some(1), Some(1)), session(true), expired_last] {
            let tabs = panel::tab(0);
            for p in buttons(d, &t, true, &width) {
                assert!(p.rect.y >= tabs.bottom() && p.rect.bottom() <= open_height(d));
                assert!(p.rect.x >= LEFT && p.rect.right() <= RIGHT);
            }
            assert!(open_height(d) <= panel::OPEN_MAX_H);
        }
        assert_eq!(buttons(expired_last, &t, false, &width).len(), 1);
        assert_eq!(accept_label(expired_last, &t), "Tamam");
    }

    #[test]
    fn toggle_command_follows_state() {
        assert_eq!(
            Button::Toggle.command(session(false)),
            Some(PomodoroCommand::Pause)
        );
        assert_eq!(
            Button::Toggle.command(session(true)),
            Some(PomodoroCommand::Resume)
        );
    }

    #[test]
    fn clock_and_tick() {
        let ms = Duration::from_millis;
        assert_eq!(clock(ms(0)), "00:00");
        assert_eq!(clock(ms(1)), "00:01");
        assert_eq!(clock(ms(1_122_000)), "18:42");
        assert_eq!(clock(Duration::from_secs(125 * 60)), "125:00");
        let at = Instant::now();
        let p = |position, rate| {
            Some(Progress {
                position: ms(position),
                at,
                duration: ms(60_000),
                rate,
            })
        };
        assert_eq!(tick_wait(p(250, 1.0), at), Some(ms(760)));
        assert_eq!(tick_wait(p(1_000, 1.0), at), Some(ms(1_010)));
        assert_eq!(tick_wait(p(60_000, 1.0), at), None, "süre doldu");
        assert_eq!(tick_wait(p(250, 0.0), at), None, "duraklatıldı");
        assert_eq!(
            fill("Odak seansı {n}/{total}", &[("n", "2"), ("total", "4")]),
            "Odak seansı 2/4"
        );
    }
}
