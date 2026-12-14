// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Agent ışığı, kapalı hapı ve paneli (A-02, A-03, A-05; ADR 0032). Ölçüler Figma v2
//! "Agent — çalışıyor / onay bekliyor / bitti" (`248:20103`, `248:20125`, `248:20147`),
//! "Maskot — agent çalışırken" (`248:20331`) ve "Agent paneli" (`246:5170`); ışık davranışı
//! "Bileşen/Agent Işığı" (`17:225`). Işığın nabzı saf koddur: test edilir.

use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{
    AgentAsk, AgentCommand, AgentDetail, AgentLight, AgentRow, AgentStep, AgentVerb, ModuleId,
    ReplyKey, ViewState, agent_text_weight,
};
use ng_render::{Align, Icon, Painter, RectDip, TextStyle};
use ng_theme::{Color, Look, Theme, tokens};

use crate::paint::{Ctx, clock_text, hover_layer, rounded, style};
use crate::panel::Hit;
use crate::state::Phase;

mod pages;
mod question;
mod reply;

pub(crate) const ID: ModuleId = "agent";

/// Listede en çok bu kadar oturum gösterilir.
pub(crate) const MAX_ROWS: usize = 4;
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

const CARD_Y: f32 = 96.0;
const BUTTON_H: f32 = 28.0;
const LINE_H: f32 = 18.0;
/// Düğmeler belirdikten sonra tıklamanın sayıldığı süre: açık panelde soru imlecin altında
/// belirirse yanlışlıkla onay verilmesin.
const ARM_DELAY: Duration = Duration::from_millis(600);

/// Agent panelinin en büyük yüksekliği: beş satırlık soru ve iki satır açıklamalı dört
/// seçenek (pencere buna göre ölçülür).
pub(crate) const OPEN_MAX_H: f32 = 556.0;

/// Agent panelinin tıklanan öğeleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Allow,
    Deny,
    /// "Agent'ta yanıtla".
    Terminal,
    /// Sorunun seçeneği.
    Option(u8),
    /// Çoklu seçimi gönderir.
    Send,
    /// Listede oturum kartı.
    Row(u8),
    Back,
    /// "Agent'a git".
    Go,
    /// Ayrıntıdaki "Kaldır".
    Remove,
    /// Listede büyüyen kartın "Agent'a git"i.
    RowGo(u8),
    /// Listede büyüyen kartın "Kaldır"ı.
    RowRemove(u8),
    /// "Yanıtla" (ADR 0037).
    Write,
    /// "Gerek yok" ya da "Vazgeç".
    Skip,
    ReplySend,
    /// Yazma kutusu: klavyeyi geri alır.
    ReplyBox,
}

impl Button {
    /// Listede ait olduğu kart.
    pub(crate) fn row(self) -> Option<u8> {
        match self {
            Button::Row(i) | Button::RowGo(i) | Button::RowRemove(i) => Some(i),
            _ => None,
        }
    }

    /// Yanıt düğmesinin komutu; düğmeler henüz yeni belirdiyse `None`.
    pub(crate) fn command(self, a: &AgentAsk, now: SystemTime) -> Option<AgentCommand> {
        if now.duration_since(a.asked).unwrap_or_default() < ARM_DELAY {
            return None;
        }
        if let Some(q) = &a.question {
            return question::command(self, a.id, q);
        }
        Some(match self {
            Button::Allow if a.can_allow => AgentCommand::Allow(a.id),
            Button::Deny => AgentCommand::Deny(a.id),
            Button::Terminal => AgentCommand::Terminal(a.id),
            _ => return None,
        })
    }
}

/// Hover büyümesinin süresi.
const GROW: Duration = Duration::from_millis(140);

/// Panelde gezinme ve hover büyümesi; panel kapanınca sıfırlanır.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Nav {
    /// Ayrıntısı açık oturum.
    open: Option<u64>,
    /// Geri dönülen sorunun kimliği: aynı soru sayfayı yeniden kaplamaz.
    backed: Option<u64>,
    grow: Option<u8>,
    shrink: Option<u8>,
    since: Option<Instant>,
}

impl Nav {
    /// Fare listedeki bir kartın üstüne geldi ya da ayrıldı.
    /// Büyüyen kart değiştiyse `true` (animasyon saati kurulmalı).
    pub(crate) fn hover(&mut self, row: Option<u8>, now: Instant) -> bool {
        if row == self.grow {
            return false;
        }
        self.shrink = self.grow;
        self.grow = row;
        self.since = Some(now);
        true
    }

    pub(crate) fn growing(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|t| now.saturating_duration_since(t) < GROW)
    }

    /// Klavye düğmeye geçince kart animasyonunu beklemeden tam açık konuma sabitler.
    pub(crate) fn snap(&mut self) {
        self.since = None;
    }

    /// Kartın büyüme oranı (0..=1).
    fn factor(&self, row: u8, now: Instant) -> f32 {
        let t = self.since.map_or(1.0, |t| {
            (now.saturating_duration_since(t).as_secs_f32() / GROW.as_secs_f32()).min(1.0)
        });
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        if self.grow == Some(row) {
            eased
        } else if self.shrink == Some(row) {
            1.0 - eased
        } else {
            0.0
        }
    }
}

/// Oturum yokken agent sekmesinin içeriği.
pub(crate) fn empty_view() -> ViewState {
    ViewState {
        icon: ID,
        detail: Some(Box::new(ng_core::Detail::Agent(AgentDetail {
            rows: Vec::new(),
            lit: false,
            ask: None,
        }))),
        ..ViewState::default()
    }
}

/// Ekranda hangi sayfa var.
pub(crate) enum Page<'a> {
    Empty,
    Ask(&'a AgentAsk),
    Detail(&'a AgentRow),
    List,
}

pub(crate) fn page<'a>(d: &'a AgentDetail, nav: Nav) -> Page<'a> {
    if let Some(a) = d.ask.as_ref().filter(|a| nav.backed != Some(a.id)) {
        return Page::Ask(a);
    }
    if d.rows.is_empty() {
        return Page::Empty;
    }
    if let Some(r) = d.rows.iter().find(|r| nav.open == Some(r.key)) {
        return Page::Detail(r);
    }
    // Tek yanıt teklifi sorular gibi kendiliğinden açılır.
    let mut offers = d.rows.iter().filter(|r| r.reply.is_some());
    match (offers.next(), offers.next()) {
        (Some(r), None) if r.reply.as_ref().is_some_and(|o| nav.backed != Some(o.id)) => {
            Page::Detail(r)
        }
        _ => Page::List,
    }
}

/// Tıklama: gezinmeyi uygular, modüle gidecek komut varsa döner.
pub(crate) fn press(
    b: Button,
    d: &AgentDetail,
    nav: &mut Nav,
    now: SystemTime,
) -> Option<AgentCommand> {
    match (b, page(d, *nav)) {
        (Button::Row(i), Page::List) => {
            let key = d.rows.get(usize::from(i))?.key;
            // Soru soran oturumun kartı soru sayfasına döner.
            *nav = Nav::default();
            if d.ask.as_ref().is_none_or(|a| a.key != key) {
                nav.open = Some(key);
                nav.backed = d.ask.as_ref().map(|a| a.id);
            }
            None
        }
        (Button::Back, Page::Ask(a)) => {
            *nav = Nav {
                backed: Some(a.id),
                ..Nav::default()
            };
            None
        }
        (Button::Back, Page::Detail(r)) => {
            nav.open = None;
            if let Some(o) = &r.reply {
                nav.backed = Some(o.id);
            }
            None
        }
        (Button::Write | Button::Skip | Button::ReplySend | Button::ReplyBox, Page::Detail(r)) => {
            let id = r.reply.as_ref()?.id;
            // Başka teklif gelse de sayfa bu oturumda kalır.
            nav.open = Some(r.key);
            let key = match b {
                Button::Skip => ReplyKey::Dismiss,
                Button::ReplySend => ReplyKey::Send,
                _ => ReplyKey::Write,
            };
            Some(AgentCommand::Reply(id, key))
        }
        (Button::Go, Page::Detail(r)) => r.can_go.then_some(AgentCommand::Go(r.key)),
        (Button::Remove, Page::Detail(r)) => removable(r).then_some(AgentCommand::Remove(r.key)),
        (Button::RowGo(i), Page::List) => {
            let r = d.rows.get(usize::from(i))?;
            r.can_go.then_some(AgentCommand::Go(r.key))
        }
        (Button::RowRemove(i), Page::List) => {
            let r = d.rows.get(usize::from(i))?;
            removable(r).then_some(AgentCommand::Remove(r.key))
        }
        (b, Page::Ask(a)) => b.command(a, now),
        _ => None,
    }
}

/// Yalnız biten ya da hata veren oturum kaldırılır; süren zaten yeniden belirirdi.
fn removable(r: &AgentRow) -> bool {
    matches!(r.light, AgentLight::Done | AgentLight::Error) && r.reply.is_none()
}

/// İstek metnine ayrılan satır: bol tutulur, izin verilen metnin tamamı görünür.
fn lines(text: &str) -> f32 {
    let w = agent_text_weight(text);
    if w <= 36 {
        1.0
    } else {
        (w / 40 + 2).min(6) as f32
    }
}

fn card_height(a: &AgentAsk) -> f32 {
    36.0 + LINE_H * lines(&a.text)
}

fn buttons_y(a: &AgentAsk) -> f32 {
    CARD_Y + card_height(a) + 12.0
}

fn button_rect(a: &AgentAsk, b: Button) -> RectDip {
    let y = buttons_y(a);
    match b {
        Button::Allow => RectDip::new(20.0, y, 176.0, BUTTON_H),
        Button::Deny => RectDip::new(204.0, y, 176.0, BUTTON_H),
        // "Agent'ta yanıtla" kalan süreyle aynı satırda.
        _ => RectDip::new(230.0, y + BUTTON_H + 10.0, 150.0, BUTTON_H),
    }
}

fn permission_height(a: &AgentAsk) -> f32 {
    let note = if a.can_allow { 0.0 } else { 24.0 };
    button_rect(a, Button::Terminal).bottom() + note + 12.0
}

fn inside(x: f32, y: f32, r: RectDip) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

/// Fare hangi öğenin üstünde; kapalı "İzin ver" tıklanmaz.
pub(crate) fn hit(x: f32, y: f32, d: &AgentDetail, nav: Nav) -> Option<Button> {
    match page(d, nav) {
        Page::Empty => None,
        Page::List => pages::hit_list(x, y, d, nav),
        Page::Detail(r) => match &r.reply {
            Some(o) => reply::hit(x, y, o),
            None => pages::hit_detail(x, y, r),
        },
        Page::Ask(a) => {
            if inside(x, y, pages::BACK) {
                return Some(Button::Back);
            }
            if let Some(q) = &a.question {
                return question::hit(x, y, q);
            }
            [Button::Allow, Button::Deny, Button::Terminal]
                .into_iter()
                .filter(|&b| b != Button::Allow || a.can_allow)
                .find(|&b| inside(x, y, button_rect(a, b)))
        }
    }
}

/// Agent panelinin şu anki sayfasındaki klavyeyle gezilebilir öğeler (V-08, A-02).
pub(crate) fn kbd_items(d: &AgentDetail, nav: Nav) -> Vec<Button> {
    match page(d, nav) {
        Page::Empty => Vec::new(),
        Page::List => {
            let mut out = Vec::new();
            for (i, r) in d.rows.iter().take(MAX_ROWS).enumerate() {
                let row = i as u8;
                out.push(Button::Row(row));
                if nav.grow == Some(row) && removable(r) {
                    if r.can_go {
                        out.push(Button::RowGo(row));
                    }
                    out.push(Button::RowRemove(row));
                }
            }
            out
        }
        Page::Detail(r) => {
            let mut out = vec![Button::Back];
            if let Some(o) = &r.reply {
                if let Some((text, _)) = &o.draft {
                    out.push(Button::ReplyBox);
                    if !text.trim().is_empty() {
                        out.push(Button::ReplySend);
                    }
                    out.push(Button::Skip);
                } else {
                    out.push(Button::Write);
                    out.push(Button::Skip);
                }
            } else {
                out.extend(pages::foot_buttons(r).into_iter().map(|(b, _)| b));
            }
            out
        }
        Page::Ask(a) => {
            let mut out = vec![Button::Back];
            if let Some(q) = &a.question {
                out.extend((0..q.options.len()).map(|i| Button::Option(i as u8)));
                if q.multi && q.selected != 0 {
                    out.push(Button::Send);
                }
                out.push(Button::Terminal);
            } else {
                if a.can_allow {
                    out.push(Button::Allow);
                }
                out.push(Button::Deny);
                out.push(Button::Terminal);
            }
            out
        }
    }
}

/// Odaktaki Agent öğesinin `color/focus-ring` dikdörtgeni ve köşe yarıçapı (DIP).
pub(crate) fn focus_rect(
    b: Button,
    d: &AgentDetail,
    nav: Nav,
    look: Look,
    now: Instant,
) -> Option<(RectDip, f32)> {
    let card_r = tokens::radius::CARD.at(look);
    let ctrl_r = |r: RectDip| tokens::radius::CONTROL.at(look).min(r.h / 2.0);
    match page(d, nav) {
        Page::Empty => None,
        Page::List => {
            let wanted = b.row()?;
            let factor = |i: u8| {
                if look.custom.reduce_motion {
                    f32::from(u8::from(nav.grow == Some(i)))
                } else {
                    nav.factor(i, now)
                }
            };
            let (i, rect, f) = pages::rows(d, factor).find(|(i, _, _)| *i as u8 == wanted)?;
            match b {
                Button::Row(_) => Some((rect, card_r)),
                Button::RowGo(_) | Button::RowRemove(_) if f > pages::BUTTONS_AT => {
                    let (_, r) = pages::row_buttons(rect, &d.rows[i], wanted)
                        .into_iter()
                        .find(|(btn, _)| *btn == b)?;
                    Some((r, ctrl_r(r)))
                }
                _ => None,
            }
        }
        Page::Detail(r) => {
            if b == Button::Back {
                return Some((pages::BACK, tokens::radius::CONTROL.at(look).min(14.0)));
            }
            if let Some(o) = &r.reply {
                if b == Button::ReplyBox {
                    let (text, _) = o.draft.as_ref()?;
                    return Some((reply::input_box(o, text), card_r));
                }
                let (_, rect) = reply::buttons(o).into_iter().find(|(btn, _)| *btn == b)?;
                return Some((rect, ctrl_r(rect)));
            }
            let (_, rect) = pages::foot_buttons(r)
                .into_iter()
                .find(|(btn, _)| *btn == b)?;
            Some((rect, ctrl_r(rect)))
        }
        Page::Ask(a) => {
            if b == Button::Back {
                return Some((pages::BACK, tokens::radius::CONTROL.at(look).min(14.0)));
            }
            if let Some(q) = &a.question {
                return match b {
                    Button::Option(i) if usize::from(i) < q.options.len() => {
                        Some((question::option_rect(q, usize::from(i)), card_r))
                    }
                    Button::Send if q.multi && q.selected != 0 => {
                        let rect = question::button_rect(q, Button::Send);
                        Some((rect, ctrl_r(rect)))
                    }
                    Button::Terminal => {
                        let rect = question::button_rect(q, Button::Terminal);
                        Some((rect, ctrl_r(rect)))
                    }
                    _ => None,
                };
            }
            match b {
                Button::Allow if a.can_allow => {
                    let rect = button_rect(a, Button::Allow);
                    Some((rect, ctrl_r(rect)))
                }
                Button::Deny | Button::Terminal => {
                    let rect = button_rect(a, b);
                    Some((rect, ctrl_r(rect)))
                }
                _ => None,
            }
        }
    }
}

/// Açık panelin yüksekliği (sayfaya göre).
pub(crate) fn open_height(d: &AgentDetail, nav: Nav) -> f32 {
    match page(d, nav) {
        Page::Empty => 150.0,
        Page::List => pages::list_height(d),
        Page::Detail(r) => match &r.reply {
            Some(o) => reply::height(o),
            None => pages::detail_height(r),
        },
        Page::Ask(a) => match &a.question {
            Some(q) => question::height(q),
            None => permission_height(a),
        },
    }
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
    pub min: String,
    pub just: String,
    pub asks: String,
    pub asking: String,
    pub wants: String,
    pub allow: String,
    pub deny: String,
    pub terminal: String,
    pub hidden: String,
    pub question: String,
    pub question_of: String,
    pub send: String,
    pub seconds: String,
    pub now: String,
    pub past: String,
    pub thinking: String,
    pub go: String,
    pub remove: String,
    pub reply: String,
    pub reply_skip: String,
    pub reply_cancel: String,
    pub reply_send: String,
    pub reply_said: String,
    pub reply_closes: String,
    pub reply_hint: String,
    pub reply_click: String,
    pub reply_placeholder: String,
    pub reply_offer: String,
    pub reply_writing: String,
    pub reply_sent: String,
    pub pill_reply: String,
    pub pill_writing: String,
    pub disconnected: String,
    pub hint: String,
    /// [`AgentVerb`] sırasıyla: süren ve biten iş adları.
    pub doing: [String; 7],
    pub did: [String; 7],
}

fn verb_index(v: AgentVerb) -> usize {
    match v {
        AgentVerb::Command => 0,
        AgentVerb::Edit => 1,
        AgentVerb::Read => 2,
        AgentVerb::Search => 3,
        AgentVerb::Web => 4,
        AgentVerb::Task => 5,
        AgentVerb::Other => 6,
    }
}

impl Texts {
    pub(crate) fn from_i18n(i: &I18n) -> Self {
        let mut args = FluentArgs::new();
        args.set("n", "{n}".to_owned());
        args.set("tool", "{tool}".to_owned());
        args.set("i", "{i}".to_owned());
        let t = |key: &str| i.t_args(key, Some(&args));
        let verbs = ["command", "edit", "read", "search", "web", "task", "other"];
        Self {
            running: t("agent-running"),
            waiting: t("agent-waiting"),
            done: t("agent-done"),
            error: t("agent-error"),
            min: t("agent-min"),
            just: t("agent-just"),
            asks: t("agent-asks"),
            asking: t("agent-asking"),
            wants: t("agent-wants"),
            allow: t("agent-allow"),
            deny: t("agent-deny"),
            terminal: t("agent-terminal"),
            hidden: t("agent-hidden"),
            question: t("agent-question"),
            question_of: t("agent-question-of"),
            send: t("agent-send"),
            seconds: t("agent-seconds"),
            now: t("agent-now"),
            past: t("agent-past"),
            thinking: t("agent-thinking"),
            go: t("agent-go"),
            remove: t("agent-remove"),
            reply: t("agent-reply"),
            reply_skip: t("agent-reply-skip"),
            reply_cancel: t("agent-reply-cancel"),
            reply_send: t("agent-reply-send"),
            reply_said: t("agent-reply-said"),
            reply_closes: t("agent-reply-closes"),
            reply_hint: t("agent-reply-hint"),
            reply_click: t("agent-reply-click"),
            reply_placeholder: t("agent-reply-placeholder"),
            reply_offer: t("agent-reply-offer"),
            reply_writing: t("agent-reply-writing"),
            reply_sent: t("agent-reply-sent"),
            pill_reply: t("agent-pill-reply"),
            pill_writing: t("agent-pill-writing"),
            disconnected: t("agent-disconnected"),
            hint: t("agent-disconnected-hint"),
            doing: verbs.map(|v| t(&format!("agent-doing-{v}"))),
            did: verbs.map(|v| t(&format!("agent-did-{v}"))),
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

    /// "Dosya düzenliyor: module.rs"; `done` ise geçmiş zaman.
    fn step(&self, s: &AgentStep, done: bool) -> String {
        let names = if done { &self.did } else { &self.doing };
        let name = &names[verb_index(s.verb)];
        if s.target.is_empty() {
            name.clone()
        } else {
            format!("{name}: {}", s.target)
        }
    }

    fn age(&self, since: SystemTime, now: SystemTime) -> String {
        match minutes(since, now) {
            Some(m) => self.min.replace("{n}", &m.to_string()),
            None => self.just.clone(),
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

/// Kapalı hapta biten oturumun aktif yanıt teklifi ipucu (Figma `363:43052`).
/// Yalnız en yüksek öncelikli ışık `Done` iken gösterilir; başka oturum çalışıyor ya da
/// onay bekliyorsa onun durumu korunur.
fn reply_hint(d: &AgentDetail, t: &Texts, now: SystemTime) -> Option<String> {
    if d.light() != Some(AgentLight::Done) {
        return None;
    }
    let o = d.rows.iter().find_map(|r| r.reply.as_ref())?;
    Some(match o.draft {
        Some(_) => t.pill_writing.clone(),
        None => {
            let left = o.deadline.duration_since(now).map_or(0, |d| d.as_secs());
            t.pill_reply.replace("{n}", &left.to_string())
        }
    })
}

/// Kapalı, hover ve kısa genişleme hapı: ışık, durum, saat (ya da yanıt teklifi ipucu,
/// Figma `363:43052`). Işıl açıksa solda o, sağda durum/ipucu ve ışık (Figma `248:20331`).
fn pill(p: &mut Painter<'_>, c: &Ctx<'_>, d: &AgentDetail) {
    let Some(l) = d.light() else { return };
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    let label = c.texts.agent.state(l);
    let size = tokens::r#type::TYPE_13;
    let line = |x: f32, width: f32| c.at(RectDip::new(x, (h - 18.0) / 2.0, width, 18.0));
    let hint = reply_hint(d, &c.texts.agent, SystemTime::now());
    if let Some(pose) = c.mascot {
        if !c.in_flight {
            crate::firefly::paint_mascot(p, c.look, c.at(crate::panel::mascot(w, h)), pose);
        }
        let lx = w - INSET - LIGHT;
        light(p, c, l, lx, (h - LIGHT) / 2.0);
        let (text, text_style) = match hint.as_deref() {
            Some(h) => (
                h,
                style(tokens::r#type::TYPE_12, 600, c.look.accent(), Align::End),
            ),
            None => (label, style(size, 500, label_color(c, l), Align::End)),
        };
        p.text(
            text,
            line(INSET + 40.0, (lx - 8.0 - INSET - 40.0).max(0.0)),
            text_style,
        );
        return;
    }
    light(p, c, l, INSET, (h - LIGHT) / 2.0);
    let x = INSET + LIGHT + 8.0;
    if let Some(h) = hint {
        let mid = w * 0.44;
        p.text(
            label,
            line(x, (mid - x).max(0.0)),
            style(size, 500, label_color(c, l), Align::Start),
        );
        p.text(
            &h,
            line(mid, (w - INSET - mid).max(0.0)),
            style(tokens::r#type::TYPE_12, 600, c.look.accent(), Align::End),
        );
    } else {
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
}

/// Temalı yazılı düğme (Figma "Bileşen/Düğme"): birincil, ikincil, hayalet.
fn button(p: &mut Painter<'_>, c: &Ctx<'_>, rect: RectDip, b: Button, enabled: bool, label: &str) {
    let k = if enabled { 1.0 } else { 0.4 };
    let faded = |x: Color| Color { a: x.a * k, ..x };
    let r = c.at(rect);
    let s = rounded(r, tokens::radius::CONTROL.at(c.look).min(r.h / 2.0));
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let ink = match b {
        Button::Allow | Button::Send | Button::Write | Button::ReplySend => {
            p.fill_shape(s, faded(c.look.accent()));
            c.look.on_accent()
        }
        Button::Deny | Button::Remove | Button::RowRemove(_) | Button::Skip => {
            p.fill_shape(s, c.c(tokens::color::SURFACE_RAISED));
            p.stroke_shape(s, c.c(tokens::color::STROKE), 1.0);
            primary
        }
        Button::Go | Button::RowGo(_) => {
            p.fill_shape(s, faded(c.look.accent()));
            c.look.on_accent()
        }
        _ => primary,
    };
    if enabled && c.ui.hover == Hit::Agent(b) {
        p.fill_shape(s, hover_layer(ink));
    }
    p.text(
        label,
        RectDip::new(r.x, r.y + (r.h - 18.0) / 2.0, r.w, 18.0),
        style(tokens::r#type::TYPE_13, 600, faded(ink), Align::Center),
    );
}

/// İzin sayfası (Figma `354:42188` "Agent v2 — izin").
fn permission(p: &mut Painter<'_>, c: &Ctx<'_>, a: &AgentAsk) {
    let t = &c.texts.agent;
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    pages::head(p, c, &a.project, &a.agent, AgentLight::Waiting, &t.asks);
    card(
        p,
        c,
        RectDip::new(20.0, CARD_Y, 360.0, card_height(a)),
        c.c(tokens::color::SURFACE_RAISED),
    );
    p.text(
        &t.wants.replace("{tool}", &a.tool),
        c.at(RectDip::new(32.0, CARD_Y + 8.0, 336.0, 16.0)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
    );
    let room = RectDip::new(32.0, CARD_Y + 28.0, 336.0, LINE_H * lines(&a.text));
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let text_style = style(tokens::r#type::TYPE_13, 600, primary, Align::Start);
    fitted(p, c, &a.text, room, text_style);
    for (b, label) in [
        (Button::Allow, &t.allow),
        (Button::Deny, &t.deny),
        (Button::Terminal, &t.terminal),
    ] {
        let enabled = b != Button::Allow || a.can_allow;
        button(p, c, button_rect(a, b), b, enabled, label);
    }
    let link = button_rect(a, Button::Terminal);
    countdown(p, c, a, 20.0, link.y);
    if !a.can_allow {
        p.text(
            &t.hidden,
            c.at(RectDip::new(20.0, link.bottom() + 6.0, 360.0, 16.0)),
            style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
        );
    }
}

/// Kalan süre: dolunca soru agent'ta sorulur.
fn countdown(p: &mut Painter<'_>, c: &Ctx<'_>, a: &AgentAsk, x: f32, row_y: f32) {
    let left = a
        .deadline
        .duration_since(SystemTime::now())
        .map_or(0, |d| d.as_secs());
    p.text(
        &c.texts.agent.seconds.replace("{n}", &left.to_string()),
        c.at(RectDip::new(x, row_y + 6.0, 56.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );
}

/// Metni `room` alanına sığana kadar küçültüp sararak yazar (üstten başlar): sistem metin
/// ölçeği büyükken de hiçbir parçası kırpılmaz.
fn fitted(p: &mut Painter<'_>, c: &Ctx<'_>, text: &str, room: RectDip, mut s: TextStyle) {
    let mut height = p.wrapped_height(text, room.w, s.size, s.weight);
    while height > room.h && s.size > 5.0 {
        s.size -= 0.5;
        height = p.wrapped_height(text, room.w, s.size, s.weight);
    }
    let h = height.ceil().min(room.h);
    p.text_wrapped(text, c.at(RectDip::new(room.x, room.y, room.w, h)), s);
}

fn panel(p: &mut Painter<'_>, c: &Ctx<'_>, d: &AgentDetail) {
    match page(d, c.ui.agent) {
        Page::Empty => pages::empty(p, c),
        Page::List => pages::list(p, c, d),
        Page::Detail(r) => match &r.reply {
            Some(o) => reply::paint(p, c, r, o),
            None => pages::detail(p, c, r),
        },
        Page::Ask(a) => match &a.question {
            Some(q) => question::paint(p, c, a, q),
            None => permission(p, c, a),
        },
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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(l: AgentLight, since: u64) -> AgentRow {
        AgentRow {
            key: since,
            project: String::new(),
            agent: String::new(),
            detail: String::new(),
            light: l,
            since: SystemTime::UNIX_EPOCH + Duration::from_secs(since),
            now: None,
            past: Vec::new(),
            can_go: true,
            reply: None,
            sent: None,
        }
    }

    fn detail(rows: Vec<AgentRow>) -> AgentDetail {
        AgentDetail {
            rows,
            lit: true,
            ask: None,
        }
    }

    #[test]
    fn open_height_follows_rows() {
        let r = || row(AgentLight::Running, 0);
        let h = |rows| open_height(&detail(rows), Nav::default());
        assert_eq!(h(vec![]), 150.0);
        assert_eq!(h(vec![r()]), 158.0);
        assert_eq!(h(vec![r(), r(), r()]), 282.0);
        assert_eq!(h(vec![r(); 8]), 344.0, "en çok 4 kart");
        assert_eq!(h(vec![row(AgentLight::Done, 0)]), 166.0, "düğmeli büyüme");
    }

    #[test]
    fn a_finished_card_offers_go_and_remove() {
        let d = detail(vec![row(AgentLight::Running, 1), row(AgentLight::Done, 2)]);
        let mut nav = Nav::default();
        let now = SystemTime::UNIX_EPOCH;
        // Büyümeden düğme yok: kartın kendisi tıklanır.
        assert_eq!(hit(100.0, 150.0, &d, nav), Some(Button::Row(1)));
        nav.hover(Some(1), Instant::now());
        assert_eq!(
            hit(100.0, 186.0, &d, nav),
            Some(Button::Row(1)),
            "henüz görünmüyor"
        );
        nav.hover(None, Instant::now());
        nav.hover(Some(1), Instant::now() - Duration::from_secs(1));
        assert_eq!(hit(100.0, 186.0, &d, nav), Some(Button::RowGo(1)));
        assert_eq!(hit(300.0, 186.0, &d, nav), Some(Button::RowRemove(1)));
        assert_eq!(
            press(Button::RowRemove(1), &d, &mut nav, now),
            Some(AgentCommand::Remove(2))
        );
        assert_eq!(press(Button::RowRemove(0), &d, &mut nav, now), None);
        // Çalışan kartta düğme çıkmaz.
        nav.hover(Some(0), Instant::now());
        assert_eq!(hit(100.0, 124.0, &d, nav), Some(Button::Row(0)));
    }

    #[test]
    fn a_card_opens_its_page_and_back_returns() {
        let d = detail(vec![row(AgentLight::Running, 1), row(AgentLight::Done, 2)]);
        let mut nav = Nav::default();
        let now = SystemTime::UNIX_EPOCH;
        assert_eq!(press(Button::Row(1), &d, &mut nav, now), None);
        assert!(matches!(page(&d, nav), Page::Detail(r) if r.key == 2));
        assert_eq!(
            press(Button::Go, &d, &mut nav, now),
            Some(AgentCommand::Go(2))
        );
        press(Button::Back, &d, &mut nav, now);
        assert!(matches!(page(&d, nav), Page::List));
    }

    #[test]
    fn a_question_covers_the_list_until_backed_out() {
        let mut d = detail(vec![
            row(AgentLight::Waiting, 7),
            row(AgentLight::Running, 2),
        ]);
        d.ask = Some(ask("cargo test", true));
        let mut nav = Nav::default();
        let now = SystemTime::UNIX_EPOCH;
        assert!(matches!(page(&d, nav), Page::Ask(_)));
        press(Button::Back, &d, &mut nav, now);
        assert!(matches!(page(&d, nav), Page::List));
        // Başka oturumun ayrıntısı soruyu geri getirmez; soran kart getirir.
        press(Button::Row(1), &d, &mut nav, now);
        assert!(matches!(page(&d, nav), Page::Detail(_)));
        press(Button::Back, &d, &mut nav, now);
        press(Button::Row(0), &d, &mut nav, now);
        assert!(matches!(page(&d, nav), Page::Ask(_)));
        // Yeni soru geri dönülmüş sayılmaz.
        press(Button::Back, &d, &mut nav, now);
        d.ask.as_mut().unwrap().id = 99;
        assert!(matches!(page(&d, nav), Page::Ask(_)));
    }

    #[test]
    fn a_single_reply_offer_opens_by_itself() {
        let offer = |id| ng_core::AgentReply {
            id,
            said: "bitti".into(),
            draft: None,
            deadline: SystemTime::UNIX_EPOCH,
        };
        let mut d = detail(vec![row(AgentLight::Done, 1), row(AgentLight::Running, 2)]);
        d.rows[0].reply = Some(offer(5));
        let mut nav = Nav::default();
        let now = SystemTime::UNIX_EPOCH;
        assert!(matches!(page(&d, nav), Page::Detail(r) if r.key == 1));
        press(Button::Back, &d, &mut nav, now);
        assert!(matches!(page(&d, nav), Page::List));
        press(Button::Row(0), &d, &mut nav, now);
        assert_eq!(
            press(Button::Write, &d, &mut nav, now),
            Some(AgentCommand::Reply(5, ReplyKey::Write))
        );
        // İkinci teklif sayfayı değiştirmez; geri dönünce liste ikisini gösterir.
        d.rows[1].reply = Some(offer(6));
        assert!(matches!(page(&d, nav), Page::Detail(r) if r.key == 1));
        assert!(matches!(page(&d, Nav::default()), Page::List));
        assert!(!removable(&d.rows[0]), "teklif sürerken kaldırılmaz");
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

    fn ask(text: &str, can_allow: bool) -> AgentAsk {
        AgentAsk {
            id: 7,
            key: 7,
            project: String::new(),
            agent: String::new(),
            tool: "Bash".into(),
            text: text.into(),
            can_allow,
            asked: SystemTime::UNIX_EPOCH,
            deadline: SystemTime::UNIX_EPOCH + Duration::from_secs(55),
            question: None,
        }
    }

    #[test]
    fn permission_buttons_arm_late_and_respect_visibility() {
        let a = ask("cargo test", true);
        let mut d = detail(vec![row(AgentLight::Waiting, 0)]);
        d.ask = Some(a.clone());
        let nav = Nav::default();
        assert_eq!(
            open_height(&d, nav),
            240.0,
            "tek satırlık istek: kart 54, düğmeler 162"
        );
        let r = button_rect(&a, Button::Allow);
        assert_eq!(hit(r.x + 1.0, r.y + 1.0, &d, nav), Some(Button::Allow));
        let early = SystemTime::UNIX_EPOCH + Duration::from_millis(300);
        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(2);
        assert_eq!(Button::Allow.command(&a, early), None);
        assert_eq!(
            Button::Allow.command(&a, later),
            Some(AgentCommand::Allow(7))
        );
        // Tamamı görünmeyen istek: "İzin ver" ne tıklanır ne komut üretir.
        let hidden = ask(&"x".repeat(200), false);
        let r = button_rect(&hidden, Button::Allow);
        d.ask = Some(hidden.clone());
        assert_eq!(hit(r.x + 1.0, r.y + 1.0, &d, nav), None);
        assert_eq!(Button::Allow.command(&hidden, later), None);
        assert_eq!(
            Button::Deny.command(&hidden, later),
            Some(AgentCommand::Deny(7))
        );
        assert!(open_height(&d, nav) <= OPEN_MAX_H);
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

    #[test]
    fn keyboard_items_and_focus_rects_cover_all_agent_pages() {
        let look = Look::default();
        let now = Instant::now();
        // Boş sayfa.
        assert!(kbd_items(&detail(vec![]), Nav::default()).is_empty());

        // Liste: normal ve büyümüş biten kart (Go + Remove).
        let mut d = detail(vec![row(AgentLight::Running, 1), row(AgentLight::Done, 2)]);
        let mut nav = Nav::default();
        assert_eq!(kbd_items(&d, nav), [Button::Row(0), Button::Row(1)]);
        nav.hover(Some(1), now);
        nav.snap();
        let items = kbd_items(&d, nav);
        assert_eq!(
            items,
            [
                Button::Row(0),
                Button::Row(1),
                Button::RowGo(1),
                Button::RowRemove(1),
            ]
        );
        for b in items {
            assert!(focus_rect(b, &d, nav, look, now).is_some(), "{b:?}");
        }

        // Ayrıntı sayfası.
        let mut nav_detail = Nav::default();
        press(Button::Row(1), &d, &mut nav_detail, SystemTime::UNIX_EPOCH);
        let detail_items = kbd_items(&d, nav_detail);
        assert_eq!(detail_items, [Button::Back, Button::Go, Button::Remove]);
        for b in detail_items {
            assert!(focus_rect(b, &d, nav_detail, look, now).is_some(), "{b:?}");
        }

        // Yanıt teklifi ve yazım kutusu.
        d.rows[1].reply = Some(ng_core::AgentReply {
            id: 5,
            said: "bitti".into(),
            draft: Some(("evet".into(), 4)),
            deadline: SystemTime::UNIX_EPOCH,
        });
        let reply_items = kbd_items(&d, nav_detail);
        assert_eq!(
            reply_items,
            [
                Button::Back,
                Button::ReplyBox,
                Button::ReplySend,
                Button::Skip,
            ]
        );
        for b in reply_items {
            assert!(focus_rect(b, &d, nav_detail, look, now).is_some(), "{b:?}");
        }

        // İzin ve çoktan seçmeli soru sayfaları.
        d.ask = Some(ask("cargo test", true));
        let ask_items = kbd_items(&d, Nav::default());
        assert_eq!(
            ask_items,
            [Button::Back, Button::Allow, Button::Deny, Button::Terminal]
        );
        for b in ask_items {
            assert!(
                focus_rect(b, &d, Nav::default(), look, now).is_some(),
                "{b:?}"
            );
        }

        let mut q_ask = ask("Soru?", false);
        q_ask.question = Some(ng_core::AgentQuestion {
            step: 0,
            total: 1,
            text: "Sec?".into(),
            options: vec![
                ng_core::AgentOption {
                    label: "A".into(),
                    description: String::new(),
                },
                ng_core::AgentOption {
                    label: "B".into(),
                    description: String::new(),
                },
            ],
            multi: true,
            selected: 0b01,
            set: Vec::new(),
        });
        d.ask = Some(q_ask);
        let q_items = kbd_items(&d, Nav::default());
        assert_eq!(
            q_items,
            [
                Button::Back,
                Button::Option(0),
                Button::Option(1),
                Button::Send,
                Button::Terminal,
            ]
        );
        for b in q_items {
            assert!(
                focus_rect(b, &d, Nav::default(), look, now).is_some(),
                "{b:?}"
            );
        }
    }

    #[test]
    fn pill_reply_hint_follows_offer_and_priority() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let texts = Texts {
            pill_reply: "Yanıtla · {n}s".into(),
            pill_writing: "Yazıyorsun".into(),
            ..Texts::default()
        };
        let mut d = detail(vec![row(AgentLight::Done, 1)]);
        assert_eq!(reply_hint(&d, &texts, now), None);

        d.rows[0].reply = Some(ng_core::AgentReply {
            id: 1,
            said: "bitti".into(),
            draft: None,
            deadline: now + Duration::from_secs(18),
        });
        assert_eq!(
            reply_hint(&d, &texts, now).as_deref(),
            Some("Yanıtla · 18s")
        );

        d.rows[0].reply.as_mut().unwrap().draft = Some(("evet".into(), 4));
        assert_eq!(reply_hint(&d, &texts, now).as_deref(), Some("Yazıyorsun"));

        // Başka bir oturum çalışıyor ya da onay bekliyorsa onun durumu korunur.
        d.rows.insert(0, row(AgentLight::Running, 2));
        assert_eq!(reply_hint(&d, &texts, now), None);
    }
}
