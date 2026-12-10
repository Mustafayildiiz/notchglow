// SPDX-License-Identifier: MIT
//! Agent ışığı, kapalı hapı ve paneli (A-02, A-03, A-05; ADR 0032). Ölçüler Figma v2
//! "Agent — çalışıyor / onay bekliyor / bitti" (`248:20103`, `248:20125`, `248:20147`),
//! "Maskot — agent çalışırken" (`248:20331`) ve "Agent paneli" (`246:5170`); ışık davranışı
//! "Bileşen/Agent Işığı" (`17:225`). Işığın nabzı saf koddur: test edilir.

use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{AgentDetail, AgentLight, AgentRow, ModuleId, ViewState};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, Theme, tokens};

use crate::paint::{Ctx, clock_text, rounded, style};
use crate::state::Phase;

pub(crate) const ID: ModuleId = "agent";

/// Panelde en çok bu kadar oturum satırı gösterilir (başlık toplamı yazar).
pub(crate) const MAX_ROWS: usize = 4;
const ROWS_Y: f32 = 86.0;
const ROW_H: f32 = 52.0;
const ROW_STEP: f32 = 64.0;
const FOOT: f32 = 16.0;
const LIGHT: f32 = 16.0;
const INSET: f32 = 16.0;
/// Nabız, bir dönemde bu kadar adımla çizilir (kaba adım: işlemci yükü düşük kalır, NF-13).
const STEPS: u128 = 8;
/// Halonun en yüksek opaklığı (Figma: 0,3 ↔ 0).
const HALO: f32 = 0.3;

/// Nabzın sayıldığı an: süreç boyunca tek ve sabit; çizim ile zamanlayıcı aynı saati görür.
fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Nabız saati: şimdiye kadar geçen süre.
pub(crate) fn pulse_time() -> Duration {
    epoch().elapsed()
}

/// Açık panelin yüksekliği: sekmeler, başlık ve satırlar.
pub(crate) fn open_height(d: &AgentDetail) -> f32 {
    let n = d.rows.len().clamp(1, MAX_ROWS) as f32;
    ROWS_Y + ROW_STEP * (n - 1.0) + ROW_H + FOOT
}

/// Nabzın dönemi; sönük ve biten ışık nabız atmaz (NF-13).
pub(crate) fn period(l: AgentLight) -> Option<Duration> {
    match l {
        // Çalışıyor: 1,2 sn; onay bekliyor: yavaş, 2 sn.
        AgentLight::Running | AgentLight::Error => Some(Duration::from_millis(1200)),
        AgentLight::Waiting => Some(Duration::from_millis(2000)),
        AgentLight::Done => None,
    }
}

/// Halonun opaklığı `t` anında: dönem boyunca 0,3'ten 0'a ve geri, `STEPS` adımda.
pub(crate) fn halo(l: AgentLight, t: Duration) -> f32 {
    let Some(p) = period(l) else { return 0.0 };
    let step = t.as_millis() * STEPS / p.as_millis() % STEPS;
    let phase = step as f32 / STEPS as f32;
    HALO * (0.5 + 0.5 * (phase * std::f32::consts::TAU).cos())
}

/// Bir sonraki nabız adımına kalan süre.
pub(crate) fn step_wait(l: AgentLight, t: Duration) -> Option<Duration> {
    let p = period(l)?.as_millis();
    let step = p / STEPS;
    let into = t.as_millis() % step;
    Some(Duration::from_millis((step - into).max(1) as u64 + 5))
}

/// "4 dk" için geçen tam dakika; bir dakikadan azsa `None`.
fn minutes(since: SystemTime, now: SystemTime) -> Option<u64> {
    let m = now.duration_since(since).ok()?.as_secs() / 60;
    (m > 0).then_some(m)
}

/// Satır yaşının bir sonraki değişimine kalan süre (açık panelde, tek atımlık).
pub(crate) fn age_wait(d: &AgentDetail, now: SystemTime) -> Option<Duration> {
    d.rows
        .iter()
        .take(MAX_ROWS)
        .filter_map(|r| {
            let s = now.duration_since(r.since).ok()?.as_secs() % 60;
            Some(Duration::from_secs(60 - s) + Duration::from_millis(20))
        })
        .min()
}

/// Arayüz metinleri; `{n}` çizimde doldurulur.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub running: String,
    pub waiting: String,
    pub done: String,
    pub error: String,
    pub sessions: String,
    pub connected: String,
    pub min: String,
}

impl Texts {
    pub(crate) fn from_i18n(i: &I18n) -> Self {
        let mut args = FluentArgs::new();
        args.set("n", "{n}".to_owned());
        let t = |key: &str| i.t_args(key, Some(&args));
        Self {
            running: t("agent-running"),
            waiting: t("agent-waiting"),
            done: t("agent-done"),
            error: t("agent-error"),
            sessions: t("agent-sessions"),
            connected: t("agent-connected"),
            min: t("agent-min"),
        }
    }

    fn state(&self, l: AgentLight) -> &str {
        match l {
            AgentLight::Running => &self.running,
            AgentLight::Waiting => &self.waiting,
            AgentLight::Done => &self.done,
            AgentLight::Error => &self.error,
        }
    }
}

fn light_color(c: &Ctx<'_>, l: AgentLight) -> Color {
    // Çalışıyor: vurgu rengi (kullanıcının özel vurgusu dahil, V-06).
    if l == AgentLight::Running {
        return c.look.accent();
    }
    c.c(match l {
        AgentLight::Running => tokens::color::ACCENT,
        AgentLight::Waiting => tokens::color::WARNING,
        AgentLight::Done => tokens::color::SUCCESS,
        AgentLight::Error => tokens::color::DANGER,
    })
}

/// Pilde durum yazısının rengi: çalışıyor ikincil, diğerleri ışığın rengi (Figma).
fn label_color(c: &Ctx<'_>, l: AgentLight) -> Color {
    match l {
        AgentLight::Running => c.c(tokens::color::TEXT_SECONDARY),
        other => light_color(c, other),
    }
}

/// Işığı `x, y`'ye (16×16) çizer. Nabız zamanı `c.now`'dan alınır.
fn light(p: &mut Painter<'_>, c: &Ctx<'_>, l: AgentLight, x: f32, y: f32) {
    let color = light_color(c, l);
    let b = c.at(RectDip::new(x, y, LIGHT, LIGHT));
    if l == AgentLight::Done {
        p.fill_shape(rounded(b, LIGHT / 2.0), color);
        p.icon(
            Icon::Onay,
            RectDip::new(b.x + 3.0, b.y + 3.0, 10.0, 10.0),
            c.c(tokens::color::ON_ACCENT),
        );
        return;
    }
    let halo = if c.look.custom.reduce_motion {
        HALO
    } else {
        halo(l, pulse_time())
    };
    p.fill_shape(
        rounded(b, LIGHT / 2.0),
        Color {
            a: color.a * halo,
            ..color
        },
    );
    let d = 10.0;
    p.fill_shape(
        rounded(
            RectDip::new(b.x + (LIGHT - d) / 2.0, b.y + (LIGHT - d) / 2.0, d, d),
            d / 2.0,
        ),
        color,
    );
}

/// İçeriği çizer; sekmeleri çağıran çizer.
pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>, _v: &ViewState, d: &AgentDetail) {
    match c.phase {
        Phase::Closed | Phase::Hover | Phase::Short => pill(p, c, d),
        Phase::Open => panel(p, c, d),
    }
}

/// Kapalı, hover ve kısa genişleme hapı: ışık, durum, saat. Işıl açıksa solda o, sağda
/// durum ve ışık (Figma `248:20331`).
fn pill(p: &mut Painter<'_>, c: &Ctx<'_>, d: &AgentDetail) {
    let Some(l) = d.light() else { return };
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    let label = c.texts.agent.state(l);
    let size = tokens::r#type::TYPE_13;
    let line = |x: f32, width: f32| c.at(RectDip::new(x, (h - 18.0) / 2.0, width, 18.0));
    if let Some(pose) = c.mascot {
        if !c.in_flight {
            crate::firefly::paint_mascot(p, c.look, c.at(crate::panel::mascot(w, h)), pose);
        }
        let lx = w - INSET - LIGHT;
        light(p, c, l, lx, (h - LIGHT) / 2.0);
        p.text(
            label,
            line(INSET + 40.0, lx - 8.0 - INSET - 40.0),
            style(size, 500, label_color(c, l), Align::End),
        );
        return;
    }
    light(p, c, l, INSET, (h - LIGHT) / 2.0);
    let x = INSET + LIGHT + 8.0;
    p.text(
        label,
        line(x, (w / 2.0 - x).max(0.0)),
        style(size, 500, label_color(c, l), Align::Start),
    );
    p.text(
        &clock_text(),
        line(w / 2.0, w / 2.0 - INSET),
        style(size, 600, c.c(tokens::color::TEXT_PRIMARY), Align::End),
    );
}

fn panel(p: &mut Painter<'_>, c: &Ctx<'_>, d: &AgentDetail) {
    let t = &c.texts.agent;
    p.text(
        &t.sessions.replace("{n}", &d.rows.len().to_string()),
        c.at(RectDip::new(20.0, 56.0, 200.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    // Rozet (Bileşen/Rozet, başarı): kanal açıkken modül çalışır.
    let bw = p.text_width(&t.connected, 11.0, 500).ceil() + 12.0;
    p.fill_shape(
        rounded(c.at(RectDip::new(380.0 - bw, 57.0, bw, 16.0)), 8.0),
        c.c(tokens::color::SUCCESS),
    );
    p.text(
        &t.connected,
        c.at(RectDip::new(380.0 - bw, 58.0, bw, 14.0)),
        style(11.0, 500, c.c(tokens::color::ON_ACCENT), Align::Center),
    );
    let now = SystemTime::now();
    for (k, r) in d.rows.iter().take(MAX_ROWS).enumerate() {
        row(p, c, r, ROWS_Y + ROW_STEP * k as f32, now);
    }
}

/// Tema kartı: köşe `radius/card`; Yüksek Kontrast'ta kart zeminden ayrılmadığı için
/// çizgiyle çevrelenir.
fn card(p: &mut Painter<'_>, c: &Ctx<'_>, b: RectDip, fill: Color) {
    let s = rounded(c.at(b), tokens::radius::CARD.at(c.look));
    p.fill_shape(s, fill);
    if c.look.theme == Theme::YuksekKontrast {
        p.stroke_shape(s, c.c(tokens::color::STROKE), 1.0);
    }
}

fn row(p: &mut Painter<'_>, c: &Ctx<'_>, r: &AgentRow, y: f32, now: SystemTime) {
    let t = &c.texts.agent;
    // Onay bekleyen oturum vurgulu (surface-pressed).
    let fill = if r.light == AgentLight::Waiting {
        tokens::color::SURFACE_PRESSED
    } else {
        tokens::color::SURFACE_RAISED
    };
    card(p, c, RectDip::new(20.0, y, 360.0, ROW_H), c.c(fill));
    light(p, c, r.light, 32.0, y + (ROW_H - LIGHT) / 2.0);
    p.text(
        &r.name,
        c.at(RectDip::new(60.0, y + 8.0, 308.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    let what = if r.detail.is_empty() {
        t.state(r.light)
    } else {
        &r.detail
    };
    let sub = match minutes(r.since, now) {
        Some(m) => format!("{what} \u{b7} {}", t.min.replace("{n}", &m.to_string())),
        None => what.to_owned(),
    };
    let color = if r.light == AgentLight::Waiting {
        c.c(tokens::color::WARNING)
    } else {
        c.c(tokens::color::TEXT_SECONDARY)
    };
    p.text(
        &sub,
        c.at(RectDip::new(60.0, y + 28.0, 308.0, 16.0)),
        style(tokens::r#type::TYPE_12, 400, color, Align::Start),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(l: AgentLight, since: u64) -> AgentRow {
        AgentRow {
            name: String::new(),
            detail: String::new(),
            light: l,
            since: SystemTime::UNIX_EPOCH + Duration::from_secs(since),
        }
    }

    fn detail(rows: Vec<AgentRow>) -> AgentDetail {
        AgentDetail { rows, lit: true }
    }

    #[test]
    fn open_height_follows_rows() {
        let r = || row(AgentLight::Running, 0);
        assert_eq!(open_height(&detail(vec![r()])), 154.0);
        assert_eq!(
            open_height(&detail(vec![r(), r(), r()])),
            282.0,
            "Figma 246:5170"
        );
        assert_eq!(open_height(&detail(vec![r(); 8])), 346.0, "en çok 4 satır");
    }

    #[test]
    fn halo_pulses_only_while_a_state_lasts() {
        let at = |ms| Duration::from_millis(ms);
        // Çalışıyor: 1,2 sn dönem; başta en parlak, ortada sönük.
        assert!((halo(AgentLight::Running, at(0)) - HALO).abs() < 1e-6);
        assert!(halo(AgentLight::Running, at(600)) < 0.01);
        assert!((halo(AgentLight::Running, at(1200)) - HALO).abs() < 1e-6);
        // Onay bekliyor: 2 sn dönem, yavaş.
        assert!(halo(AgentLight::Waiting, at(1000)) < 0.01);
        assert!(halo(AgentLight::Waiting, at(600)) > 0.01);
        // Biten ışık nabız atmaz ve zamanlayıcı da istemez.
        assert_eq!(halo(AgentLight::Done, at(0)), 0.0);
        assert!(step_wait(AgentLight::Done, at(0)).is_none());
        // Bir sonraki adım dönemin sekizinden fazla beklemez.
        let w = step_wait(AgentLight::Running, at(10)).unwrap();
        assert!(w <= at(150 + 5));
    }

    #[test]
    fn age_counts_whole_minutes() {
        let t = SystemTime::UNIX_EPOCH;
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(minutes(at(0), at(59)), None);
        assert_eq!(minutes(at(0), at(60)), Some(1));
        assert_eq!(minutes(at(0), at(4 * 60 + 59)), Some(4));
        // Değişim, satırın bir sonraki tam dakikasında.
        let d = detail(vec![row(AgentLight::Done, 0)]);
        let w = age_wait(&d, at(90)).unwrap();
        assert!((w.as_secs_f64() - 30.0).abs() < 0.1);
    }
}
