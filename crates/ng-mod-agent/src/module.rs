// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Agent modülü: kanaldan gelen satırları oturum takibine işler (A-01, A-03; ADR 0031).
//!
//! Kanal iş parçacığı geçerli mesajları sınırlı bir kuyruğa koyar ve `Event::Alarm` yollar;
//! takip UI iş parçacığındadır. Süre dolumu için tek bir duvar saati alarmı kurulur (NF-04).
//! Yanıt teklifleri (ADR 0037) soru kanalını kullanır ve satırlarına iliştirilir.
//! Oturumlar `Event::Present` ile notch'a sunulur; sunum kalmadığında geri çekilir.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use ng_core::{
    AgentAsk, AgentCommand, AgentDetail, AgentLight, AgentOption, AgentQuestion, AgentReply,
    AgentRow, AgentStep, Command, Ctx, Detail, Event, Module, ModuleError, ModuleId, PriorityClass,
    ReplyKey, ViewState, logging,
};
use ng_platform::alarm::Alarm;
use ng_platform::pipe::{AskServer, PipeServer, Responder, user_sid};

use crate::client::{ANSWER_WAIT, QUESTION_WAIT};
use crate::permission::{Answer, Ask, Decision};
use crate::protocol::{AgentState, MAX_LINE, Message, Reject, parse_line};
use crate::question::Question;
use crate::reply::{self, Draft};
use crate::sessions::{ERROR_LIT, Session, Tracker};

pub const ID: ModuleId = "agent";

/// İşlenmeyi bekleyen en çok mesaj; dolarsa en eskisi düşer.
const QUEUE: usize = 64;
/// Biten oturumun ışığı bu kadar yanar (A-05, Figma "Bileşen/Agent Işığı").
pub const DONE_LIT: Duration = Duration::from_secs(3);

/// Kaynağın okunur adı; bilinmeyen kaynak kendi adıyla gösterilir.
fn source_name(source: &str) -> String {
    match source {
        "claude-code" => "Claude Code".to_owned(),
        "codex" => "Codex".to_owned(),
        "antigravity" => "Antigravity".to_owned(),
        other => other.to_owned(),
    }
}

fn light(s: AgentState) -> AgentLight {
    match s {
        AgentState::Running => AgentLight::Running,
        AgentState::Waiting => AgentLight::Waiting,
        AgentState::Done => AgentLight::Done,
        AgentState::Error => AgentLight::Error,
    }
}

/// Oturumun süreç boyunca sabit kimliği.
fn key(source: &str, session: &str) -> u64 {
    let mut h = DefaultHasher::new();
    (source, session).hash(&mut h);
    h.finish()
}

/// Proje adı ve agent adı; proje bilinmiyorsa yalnız agent adı.
fn names(source: &str, title: &str) -> (String, String) {
    if title.is_empty() {
        (source_name(source), String::new())
    } else {
        (title.to_owned(), source_name(source))
    }
}

fn row(s: &Session, now: Instant, wall: SystemTime) -> AgentRow {
    let at = |t: Instant| wall - now.saturating_duration_since(t);
    let mut steps = s.steps.iter().map(|(a, t)| AgentStep {
        verb: a.verb,
        target: a.target.clone(),
        at: at(*t),
    });
    let current = s.busy.then(|| steps.next()).flatten();
    let (project, agent) = names(&s.source, &s.title);
    AgentRow {
        key: key(&s.source, &s.session),
        project,
        agent,
        detail: s.detail.clone(),
        light: light(s.state),
        since: at(s.entered),
        now: current,
        past: steps.collect(),
        can_go: ng_platform::jump::has_window(&s.owners),
        reply: None,
        sent: None,
    }
}

/// Durumun ışığı ne kadar yanar; `None`: durum sürdükçe.
fn lit_for(state: AgentState) -> Option<Duration> {
    match state {
        AgentState::Done => Some(DONE_LIT),
        AgentState::Error => Some(ERROR_LIT),
        AgentState::Running | AgentState::Waiting => None,
    }
}

/// Oturumlardan panel verisi; `now` anında ışığın yanıp yanmadığı da hesaplanır.
pub fn detail(tracker: &Tracker, now: Instant) -> AgentDetail {
    let wall = SystemTime::now();
    let rows: Vec<AgentRow> = tracker
        .ordered(now)
        .into_iter()
        .map(|s| row(s, now, wall))
        .collect();
    let lit = tracker.ordered(now).iter().any(|s| match lit_for(s.state) {
        Some(time) => now.saturating_duration_since(s.seen) < time,
        None => true,
    });
    AgentDetail {
        rows,
        lit,
        ask: None,
    }
}

/// Geçerli kullanıcının kanal adı; hook istemcisi de bunu kullanır. `dev` derlemesinin
/// deneme örneği ayrı ad alır.
pub fn pipe_name(dev: bool) -> Option<String> {
    let dev = if dev { ".Dev" } else { "" };
    Some(format!(r"\\.\pipe\NotchGlow{dev}.Agent.{}", user_sid()?))
}

/// Soru-yanıt kanalının adı.
pub fn ask_name(dev: bool) -> Option<String> {
    Some(format!("{}.Ask", pipe_name(dev)?))
}

fn reject_kind(r: Reject) -> &'static str {
    match r {
        Reject::TooLong => "line_too_long",
        Reject::Malformed => "line_malformed",
        Reject::Version => "line_version",
        Reject::Identity => "line_identity",
    }
}

fn state_kind(s: Option<AgentState>) -> &'static str {
    match s {
        Some(AgentState::Running) => "state_running",
        Some(AgentState::Waiting) => "state_waiting",
        Some(AgentState::Done) => "state_done",
        Some(AgentState::Error) => "state_error",
        None => "state_idle",
    }
}

/// Kanal iş parçacıklarından modüle gelenler.
enum Incoming {
    Status(Message),
    Ask(u64, Ask, Responder),
    /// Soran gitti (terminalde yanıtlandı ya da süresi doldu).
    Gone(u64),
}

type Queue = Arc<Mutex<VecDeque<Incoming>>>;

fn push(queue: &Queue, item: Incoming) {
    if let Ok(mut q) = queue.lock() {
        if q.len() >= QUEUE {
            q.pop_front();
        }
        q.push_back(item);
    }
}

/// Yanıt bekleyen soru.
struct Pending {
    id: u64,
    ask: Ask,
    responder: Responder,
    deadline: Instant,
    choices: Choices,
    /// Yanıt teklifinde yazılan taslak.
    draft: Option<Draft>,
}

impl Pending {
    /// Oturumun satır kimliği.
    fn key(&self) -> u64 {
        key(&self.ask.source, &self.ask.session)
    }

    fn offer(&self, now: Instant) -> AgentReply {
        AgentReply {
            id: self.id,
            said: self.ask.text.clone(),
            draft: self.draft.as_ref().map(|d| (d.text.clone(), d.at)),
            deadline: SystemTime::now() + self.deadline.saturating_duration_since(now),
        }
    }

    /// Yoksayılan, süresi dolan ya da başka yerde yanıtlanan istek agent'a kalır.
    fn answer(self, decision: Decision) {
        let picks = match decision {
            Decision::Answer => self.choices.picks,
            _ => Vec::new(),
        };
        let text = match (decision, self.draft) {
            (Decision::Reply, Some(d)) => d.text,
            _ => String::new(),
        };
        let answer = Answer {
            decision,
            picks,
            text,
        };
        if let Ok(line) = serde_json::to_vec(&answer) {
            self.responder.reply(&line);
        }
    }
}

/// Çoktan seçmeli sorularda şimdiye kadar seçilenler.
#[derive(Default)]
struct Choices {
    picks: Vec<Vec<u8>>,
    /// Çoklu seçimde işaretliler (bit maskesi).
    marked: u8,
}

impl Choices {
    /// Sıradaki soru.
    fn step(&self) -> usize {
        self.picks.len()
    }

    /// Notch'tan gelen seçimi işler; eski soruya ya da geçersiz seçeneğe tıklama sayılmaz.
    /// Dönen değer: tüm sorular yanıtlandı.
    fn apply(&mut self, questions: &[Question], c: AgentCommand) -> bool {
        let step = self.step();
        let Some(q) = questions.get(step) else {
            return false;
        };
        match c {
            AgentCommand::Pick {
                step: s, option, ..
            } if usize::from(s) == step && usize::from(option) < q.options.len() => {
                if q.multi {
                    self.marked ^= 1 << option;
                } else {
                    self.picks.push(vec![option]);
                }
            }
            AgentCommand::Send { step: s, .. }
                if usize::from(s) == step && q.multi && self.marked != 0 =>
            {
                let marked = std::mem::take(&mut self.marked);
                self.picks
                    .push((0..8).filter(|i| marked & (1 << i) != 0).collect());
            }
            _ => return false,
        }
        self.step() == questions.len()
    }
}

fn status(ask: &Ask, state: AgentState, detail: String, ts: u64) -> Message {
    Message {
        v: 1,
        source: ask.source.clone(),
        session: ask.session.clone(),
        state,
        title: ask.title.clone(),
        detail,
        ts,
        activity: None,
        pids: Vec::new(),
    }
}

/// Soruyla aynı anda koşan hook'ların (araç öncesi, izin bildirimi) süre payı, ms.
const ECHO: u64 = 2_000;

fn echoes(ask: &Ask, m: &Message) -> bool {
    m.source == ask.source && m.session == ask.session && m.ts <= ask.ts.saturating_add(ECHO)
}

/// Oturumun yeni durumu bekleyen isteği geçersiz kılıyor mu.
fn overtaken(ask: &Ask, state: AgentState) -> bool {
    if ask.reply {
        // `Stop`'un kendi durum hook'u "bitti" der; yalnızca yeni iş teklifi düşürür.
        state == AgentState::Running
    } else {
        ask.questions.is_empty() || state != AgentState::Running
    }
}

/// Ekrandaki soru: istek kimliği ve o istekteki sırası.
type Shown = (u64, usize);

/// Gösterilen sorunun ekrana geldiği an. Yeni bir soru öne geçince sayaç baştan başlar:
/// yanıtlanan sorunun ardından gelen, çift tıklamayla görülmeden onaylanamaz.
fn shown_since(head: &mut Option<(Shown, Instant)>, id: Shown, now: Instant) -> Instant {
    match *head {
        Some((shown, since)) if shown == id => since,
        _ => {
            *head = Some((id, now));
            now
        }
    }
}

fn view_of(p: &Pending, since: Instant, now: Instant) -> AgentAsk {
    let (project, agent) = names(&p.ask.source, &p.ask.title);
    let step = p.choices.step();
    let options = |q: &Question| -> Vec<AgentOption> {
        q.options
            .iter()
            .map(|o| AgentOption {
                label: o.label.clone(),
                description: o.description.clone(),
            })
            .collect()
    };
    let question = p.ask.questions.get(step).map(|q| AgentQuestion {
        step: step as u8,
        total: p.ask.questions.len() as u8,
        text: q.text.clone(),
        options: options(q),
        set: p
            .ask
            .questions
            .iter()
            .map(|q| (q.text.clone(), options(q)))
            .collect(),
        multi: q.multi,
        selected: p.choices.marked,
    });
    AgentAsk {
        question,
        id: p.id,
        key: key(&p.ask.source, &p.ask.session),
        project,
        agent,
        tool: p.ask.tool.clone(),
        text: p.ask.text.clone(),
        can_allow: p.ask.allow,
        asked: SystemTime::now() - now.saturating_duration_since(since),
        deadline: SystemTime::now() + p.deadline.saturating_duration_since(now),
    }
}

pub struct AgentModule {
    name: String,
    ask_name: String,
    queue: Queue,
    tracker: Tracker,
    server: Option<PipeServer>,
    askers: Option<AskServer>,
    pending: Vec<Pending>,
    /// "Bitince yanıtla" açık.
    replies: bool,
    /// Notch'tan yollanan yanıtlar, satır kimliğine göre.
    sent: HashMap<u64, String>,
    /// Gösterilen soru ve ekrana geldiği an.
    head: Option<(Shown, Instant)>,
    alarm: Option<Alarm>,
    headline: Option<AgentState>,
    /// Notch'ta bir sunum var.
    shown: bool,
}

impl AgentModule {
    pub fn new(name: String, replies: bool) -> Self {
        Self {
            ask_name: format!("{name}.Ask"),
            name,
            queue: Queue::default(),
            tracker: Tracker::default(),
            server: None,
            askers: None,
            pending: Vec::new(),
            replies,
            sent: HashMap::new(),
            head: None,
            alarm: None,
            headline: None,
            shown: false,
        }
    }

    fn update(&mut self, ctx: &mut Ctx<'_>) {
        let now = Instant::now();
        let fresh: Vec<Incoming> = self
            .queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        let mut asked = false;
        for item in fresh {
            match item {
                Incoming::Status(m) => {
                    // Aracın kendi hook'ları soruyla aynı anda gelir: durumu bozmasınlar.
                    if self.pending.iter().any(|p| echoes(&p.ask, &m)) {
                        continue;
                    }
                    // Oturum sorudan sonra ilerlediyse soru başka yerde yanıtlanmıştır.
                    // Çoktan seçmeli soru terminalde henüz sorulmadığı için yalnızca oturum
                    // bitince düşer: aynı oturumun başka araçları çalışmaya devam edebilir.
                    if m.state != AgentState::Waiting {
                        self.settle(|p| {
                            p.ask.source == m.source
                                && p.ask.session == m.session
                                && overtaken(&p.ask, m.state)
                        });
                    }
                    if m.state == AgentState::Running
                        && self.pending.iter().any(|p| {
                            p.ask.source == m.source
                                && p.ask.session == m.session
                                && !p.ask.questions.is_empty()
                        })
                    {
                        continue;
                    }
                    // Yeni bir işe başlayan ya da duran oturumun yanıtı artık gösterilmez.
                    if m.state != AgentState::Running || m.activity.is_some() {
                        self.sent.remove(&key(&m.source, &m.session));
                    }
                    let owners = ng_platform::jump::identify(&m.pids);
                    let (source, session) = (m.source.clone(), m.session.clone());
                    self.tracker.apply(m, now);
                    self.tracker.own(&source, &session, owners);
                }
                Incoming::Ask(id, ask, responder) if ask.reply => {
                    // Önceki teklif eskidi.
                    self.settle(|p| {
                        p.ask.reply && p.ask.source == ask.source && p.ask.session == ask.session
                    });
                    let owners = ng_platform::jump::identify(&ask.pids);
                    let offer = Pending {
                        id,
                        ask,
                        responder,
                        deadline: now + reply::OFFER,
                        choices: Choices::default(),
                        draft: None,
                    };
                    // Kullanıcı zaten agent'ın penceresindeyse bekletilmez.
                    if !self.replies || ng_platform::jump::is_front(&owners) {
                        offer.answer(Decision::Terminal);
                        continue;
                    }
                    let m = status(&offer.ask, AgentState::Done, String::new(), offer.ask.ts);
                    self.sent.remove(&offer.key());
                    self.tracker.apply(m, now);
                    self.tracker
                        .own(&offer.ask.source, &offer.ask.session, owners);
                    self.pending.push(offer);
                    asked = true;
                }
                Incoming::Ask(id, ask, responder) => {
                    let detail = if ask.questions.is_empty() {
                        format!("{}: {}", ask.tool, ask.text)
                    } else {
                        ask.text.clone()
                    };
                    let m = status(&ask, AgentState::Waiting, detail, ask.ts);
                    self.tracker.apply(m, now);
                    let wait = if ask.questions.is_empty() {
                        ANSWER_WAIT
                    } else {
                        QUESTION_WAIT
                    };
                    self.pending.push(Pending {
                        id,
                        ask,
                        responder,
                        deadline: now + wait,
                        choices: Choices::default(),
                        draft: None,
                    });
                    asked = true;
                }
                Incoming::Gone(id) => self.pending.retain(|p| p.id != id),
            }
        }
        self.settle(|p| p.deadline <= now);
        self.tracker.expire(now);
        self.publish(ctx, now, asked);
    }

    /// Koşula uyan soruları terminale bırakır.
    fn settle(&mut self, done: impl Fn(&Pending) -> bool) {
        let (gone, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(done);
        self.pending = keep;
        gone.into_iter().for_each(|p| p.answer(Decision::Terminal));
    }

    /// Yanıt teklifine notch'tan gelen işlem.
    fn reply(&mut self, ctx: &mut Ctx<'_>, id: u64, k: ReplyKey) {
        let now = Instant::now();
        let Some(i) = self.pending.iter().position(|p| p.id == id && p.ask.reply) else {
            return;
        };
        match k {
            ReplyKey::Write => {
                let p = &mut self.pending[i];
                if p.draft.is_none() {
                    p.draft = Some(Draft::default());
                    p.deadline = now + reply::WRITING;
                }
            }
            ReplyKey::Dismiss => {
                self.pending.remove(i).answer(Decision::Terminal);
            }
            ReplyKey::Send => {
                let written = self.pending[i]
                    .draft
                    .as_ref()
                    .is_some_and(|d| !d.text.trim().is_empty());
                if !written {
                    return;
                }
                let p = self.pending.remove(i);
                let m = status(&p.ask, AgentState::Running, String::new(), p.ask.ts);
                self.tracker.apply(m, now);
                if let Some(d) = &p.draft {
                    self.sent.insert(p.key(), d.text.trim().to_owned());
                }
                logging::info(ID, "reply_sent");
                p.answer(Decision::Reply);
            }
            edit => match &mut self.pending[i].draft {
                Some(d) => d.apply(edit, ng_platform::clipboard::read_text),
                None => return,
            },
        }
        self.publish(ctx, now, false);
    }

    /// Oturumun agent penceresini öne getirir.
    fn go(&self, wanted: u64) {
        let found = self
            .tracker
            .ordered(Instant::now())
            .into_iter()
            .find(|s| key(&s.source, &s.session) == wanted);
        if let Some(s) = found
            && !ng_platform::jump::focus(&s.owners, &s.title)
        {
            logging::warn(ID, "agent_window_not_found");
        }
    }

    /// Kullanıcının notch'taki yanıtı.
    fn command(&mut self, ctx: &mut Ctx<'_>, c: AgentCommand) {
        let (id, decision) = match c {
            AgentCommand::Go(key) => {
                self.go(key);
                // Pencere kapanmışsa düğme de kalksın.
                return self.publish(ctx, Instant::now(), false);
            }
            AgentCommand::Remove(wanted) => {
                if self
                    .tracker
                    .dismiss(|s| key(&s.source, &s.session) == wanted)
                {
                    self.publish(ctx, Instant::now(), false);
                }
                return;
            }
            AgentCommand::Refresh => return self.publish(ctx, Instant::now(), false),
            AgentCommand::Reply(id, k) => return self.reply(ctx, id, k),
            AgentCommand::SetReply(on) => {
                self.replies = on;
                if !on {
                    self.settle(|p| p.ask.reply);
                    self.publish(ctx, Instant::now(), false);
                }
                return;
            }
            AgentCommand::Allow(id) => (id, Decision::Allow),
            AgentCommand::Deny(id) => (id, Decision::Deny),
            AgentCommand::Terminal(id) => (id, Decision::Terminal),
            AgentCommand::Pick { id, .. } | AgentCommand::Send { id, .. } => (id, Decision::Answer),
        };
        let Some(i) = self.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let p = &mut self.pending[i];
        let valid = match decision {
            Decision::Allow => p.ask.allow,
            Decision::Deny => p.ask.questions.is_empty() && !p.ask.reply,
            // Yanıt metni yalnızca `ReplyKey::Send` ile yollanır.
            Decision::Reply => false,
            Decision::Terminal => true,
            // Son soru yanıtlanana kadar yalnızca ekran güncellenir.
            Decision::Answer => {
                let done = p.choices.apply(&p.ask.questions, c);
                if !done {
                    self.publish(ctx, Instant::now(), false);
                }
                done
            }
        };
        if !valid {
            return;
        }
        let p = self.pending.remove(i);
        let now = Instant::now();
        // Terminale bırakılan soru hâlâ bekliyor; yanıtlanan oturum çalışmaya döner.
        // Bırakılan yanıt teklifinin oturumu zaten bitmiştir.
        if decision != Decision::Terminal {
            let m = status(&p.ask, AgentState::Running, String::new(), p.ask.ts);
            self.tracker.apply(m, now);
        }
        logging::info(
            ID,
            match decision {
                Decision::Allow => "ask_allowed",
                Decision::Deny => "ask_denied",
                Decision::Terminal => "ask_to_terminal",
                Decision::Answer => "ask_answered",
                Decision::Reply => "reply_sent",
            },
        );
        p.answer(decision);
        self.publish(ctx, now, false);
    }

    fn publish(&mut self, ctx: &mut Ctx<'_>, now: Instant, asked: bool) {
        let pending = &self.pending;
        self.tracker.collapse(|s| {
            pending
                .iter()
                .any(|p| p.ask.session == s.session && s.source == p.ask.source)
        });
        let headline = self.tracker.headline(now);
        let pulse = asked || headline == Some(AgentState::Waiting) && self.headline != headline;
        if headline != self.headline {
            self.headline = headline;
            logging::info(ID, state_kind(headline));
        }
        self.present(ctx, now, pulse);
        self.rearm(now);
    }

    fn present(&mut self, ctx: &mut Ctx<'_>, now: Instant, pulse: bool) {
        let mut d = detail(&self.tracker, now);
        for r in &mut d.rows {
            r.sent = self.sent.get(&r.key).cloned();
            r.reply = self
                .pending
                .iter()
                .find(|p| p.ask.reply && p.key() == r.key)
                .map(|p| p.offer(now));
        }
        // Yanıt bekleyen, listede kesilmesin diye onay bekleyenlerin hemen ardında.
        d.rows.sort_by_key(|r| match (r.light, &r.reply) {
            (AgentLight::Waiting, _) => 0,
            (_, Some(_)) => 1,
            _ => 2,
        });
        let offering = d.rows.iter().any(|r| r.reply.is_some());
        d.lit |= offering;
        d.ask = match self.pending.iter().find(|p| !p.ask.reply) {
            Some(p) => {
                let shown = (p.id, p.choices.step());
                Some(view_of(p, shown_since(&mut self.head, shown, now), now))
            }
            None => {
                self.head = None;
                None
            }
        };
        if d.rows.is_empty() {
            if std::mem::take(&mut self.shown) {
                let _ = ctx.events.send(Event::Withdraw { module: ID });
            }
            return;
        }
        let class = match d.light() {
            _ if d.ask.is_some() || offering => PriorityClass::AgentApproval,
            Some(AgentLight::Waiting | AgentLight::Error) => PriorityClass::AgentApproval,
            _ => PriorityClass::Info,
        };
        let view = ViewState {
            icon: ID,
            live: d.lit && d.light() == Some(AgentLight::Running),
            detail: Some(Box::new(Detail::Agent(d))),
            ..ViewState::default()
        };
        self.shown = true;
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class,
            view: Box::new(view.clone()),
        });
        if pulse {
            let _ = ctx.events.send(Event::Pulse {
                module: ID,
                view: Box::new(view),
            });
        }
    }

    /// Tek alarm: ilk süre dolumu ya da biten bir oturumun ışığının sönmesi.
    fn rearm(&self, now: Instant) {
        let Some(a) = &self.alarm else { return };
        let off = self
            .tracker
            .ordered(now)
            .into_iter()
            .filter_map(|s| lit_for(s.state).map(|time| s.seen + time))
            .filter(|t| *t > now);
        let off = off.chain(self.pending.iter().map(|p| p.deadline));
        match self.tracker.next_expiry().into_iter().chain(off).min() {
            Some(at) => {
                if !a.set(SystemTime::now() + at.saturating_duration_since(now)) {
                    logging::warn(ID, "alarm_set_failed");
                }
            }
            None => a.clear(),
        }
    }
}

impl Module for AgentModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        let events = ctx.events.clone();
        self.alarm = Some(
            Alarm::new(move || {
                let _ = events.send(Event::Alarm { module: ID });
            })
            .ok_or(ModuleError::new("alarm_failed"))?,
        );
        let events = ctx.events.clone();
        let queue = Arc::clone(&self.queue);
        let server = PipeServer::new(&self.name, MAX_LINE, move |line| {
            let parsed = std::str::from_utf8(line)
                .map_err(|_| Reject::Malformed)
                .and_then(parse_line);
            match parsed {
                Ok(m) => {
                    push(&queue, Incoming::Status(m));
                    let _ = events.send(Event::Alarm { module: ID });
                }
                // İçerik asla yazılmaz (NF-09): yalnızca red nedeni.
                Err(r) => logging::warn(ID, reject_kind(r)),
            }
        });
        self.server = Some(server.ok_or(ModuleError::new("pipe_unavailable"))?);
        let events = ctx.events.clone();
        let queue = Arc::clone(&self.queue);
        let next = AtomicU64::new(1);
        let askers = AskServer::new(&self.ask_name, MAX_LINE, move |line, responder| {
            let id = next.fetch_add(1, Ordering::Relaxed);
            let ask = serde_json::from_slice::<Ask>(line)
                .ok()
                .and_then(Ask::checked);
            match ask {
                Some(ask) => {
                    push(&queue, Incoming::Ask(id, ask, responder));
                    let _ = events.send(Event::Alarm { module: ID });
                }
                None => logging::warn(ID, "ask_malformed"),
            }
            let (queue, events) = (Arc::clone(&queue), events.clone());
            Box::new(move || {
                push(&queue, Incoming::Gone(id));
                let _ = events.send(Event::Alarm { module: ID });
            })
        });
        // Soru kanalı kurulamazsa durum gösterimi çalışmaya devam eder.
        if askers.is_none() {
            logging::warn(ID, "ask_pipe_unavailable");
        }
        self.askers = askers;
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, ctx: &mut Ctx<'_>) {
        match ev {
            Event::Alarm { module } if *module == ID => self.update(ctx),
            Event::Command {
                module,
                command: Command::Agent(c),
            } if *module == ID => self.command(ctx, *c),
            _ => {}
        }
    }

    fn shutdown(&mut self) {
        self.pending.clear();
        self.askers = None;
        self.server = None;
        self.alarm = None;
    }
}

#[cfg(test)]
mod head_tests {
    use super::*;

    #[test]
    fn a_new_head_question_restarts_the_arm_clock() {
        let t = Instant::now();
        let later = t + std::time::Duration::from_secs(5);
        let mut head = None;
        assert_eq!(shown_since(&mut head, (1, 0), t), t);
        assert_eq!(shown_since(&mut head, (1, 0), later), t);
        // İkinci soru beklerken birinci yanıtlandı: ikincinin sayacı şimdi başlar.
        assert_eq!(shown_since(&mut head, (2, 0), later), later);
        // Aynı isteğin sonraki sorusu da yeni sorudur.
        let next = later + Duration::from_secs(1);
        assert_eq!(shown_since(&mut head, (2, 1), next), next);
    }

    #[test]
    fn choices_collect_one_answer_per_question() {
        let q = |multi| Question {
            text: "?".into(),
            options: vec![
                crate::question::Choice {
                    label: "a".into(),
                    description: String::new(),
                };
                3
            ],
            multi,
        };
        let all = [q(false), q(true)];
        let pick = |step, option| AgentCommand::Pick {
            id: 1,
            step,
            option,
        };
        let mut c = Choices::default();
        assert!(!c.apply(&all, pick(0, 7)), "olmayan seçenek");
        assert!(!c.apply(&all, pick(0, 1)));
        // Çift tıklamanın ikincisi eski soruya aittir.
        assert!(!c.apply(&all, pick(0, 1)));
        assert_eq!((c.step(), c.marked), (1, 0));
        assert!(!c.apply(&all, AgentCommand::Send { id: 1, step: 1 }), "boş");
        for o in [2, 0, 1, 1] {
            assert!(!c.apply(&all, pick(1, o)));
        }
        assert!(c.apply(&all, AgentCommand::Send { id: 1, step: 1 }));
        assert_eq!(c.picks, vec![vec![1], vec![0, 2]]);
    }
}
