// SPDX-License-Identifier: MIT
//! Agent modülü: kanaldan gelen satırları oturum takibine işler (A-01, A-03; ADR 0031).
//!
//! Kanal iş parçacığı geçerli mesajları sınırlı bir kuyruğa koyar ve `Event::Alarm` yollar;
//! takip UI iş parçacığındadır. Süre dolumu için tek bir duvar saati alarmı kurulur (NF-04).
//! Oturumlar `Event::Present` ile notch'a sunulur; sunum kalmadığında geri çekilir.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use ng_core::{
    AgentDetail, AgentLight, AgentRow, Ctx, Detail, Event, Module, ModuleError, ModuleId,
    PriorityClass, ViewState, logging,
};
use ng_platform::alarm::Alarm;
use ng_platform::pipe::{PipeServer, user_sid};

use crate::protocol::{AgentState, MAX_LINE, Message, Reject, parse_line};
use crate::sessions::Tracker;

pub const ID: ModuleId = "agent";

/// İşlenmeyi bekleyen en çok mesaj; dolarsa en eskisi düşer.
const QUEUE: usize = 64;
/// Biten oturumun ışığı bu kadar yanar (A-05, Figma "Bileşen/Agent Işığı").
pub const DONE_LIT: Duration = Duration::from_secs(3);

/// Kaynağın okunur adı; bilinmeyen kaynak kendi adıyla gösterilir.
fn source_name(source: &str) -> String {
    match source {
        "claude-code" => "Claude Code".to_owned(),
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

/// Oturumlardan panel verisi; `now` anında ışığın yanıp yanmadığı da hesaplanır.
pub fn detail(tracker: &Tracker, now: Instant) -> AgentDetail {
    let wall = SystemTime::now();
    let rows: Vec<AgentRow> = tracker
        .ordered()
        .into_iter()
        .map(|s| AgentRow {
            name: if s.title.is_empty() {
                source_name(&s.source)
            } else {
                format!("{} \u{b7} {}", source_name(&s.source), s.title)
            },
            detail: s.detail.clone(),
            light: light(s.state),
            since: wall - now.saturating_duration_since(s.seen),
        })
        .collect();
    let lit = tracker
        .ordered()
        .iter()
        .any(|s| s.state != AgentState::Done || now.saturating_duration_since(s.seen) < DONE_LIT);
    AgentDetail { rows, lit }
}

/// Geçerli kullanıcının kanal adı; hook istemcisi de bunu kullanır. `dev` derlemesinin
/// deneme örneği ayrı ad alır.
pub fn pipe_name(dev: bool) -> Option<String> {
    let dev = if dev { ".Dev" } else { "" };
    Some(format!(r"\\.\pipe\NotchGlow{dev}.Agent.{}", user_sid()?))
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

type Queue = Arc<Mutex<VecDeque<Message>>>;

pub struct AgentModule {
    name: String,
    queue: Queue,
    tracker: Tracker,
    server: Option<PipeServer>,
    alarm: Option<Alarm>,
    headline: Option<AgentState>,
    /// Notch'ta bir sunum var.
    shown: bool,
}

impl AgentModule {
    pub fn new(name: String) -> Self {
        Self {
            name,
            queue: Queue::default(),
            tracker: Tracker::default(),
            server: None,
            alarm: None,
            headline: None,
            shown: false,
        }
    }

    fn update(&mut self, ctx: &mut Ctx<'_>) {
        let now = Instant::now();
        let fresh: Vec<Message> = self
            .queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        for m in fresh {
            self.tracker.apply(m, now);
        }
        self.tracker.expire(now);
        let headline = self.tracker.headline();
        let pulse = headline == Some(AgentState::Waiting) && self.headline != headline;
        if headline != self.headline {
            self.headline = headline;
            logging::info(ID, state_kind(headline));
        }
        self.present(ctx, now, pulse);
        self.rearm(now);
    }

    fn present(&mut self, ctx: &mut Ctx<'_>, now: Instant, pulse: bool) {
        let d = detail(&self.tracker, now);
        if d.rows.is_empty() {
            if std::mem::take(&mut self.shown) {
                let _ = ctx.events.send(Event::Withdraw { module: ID });
            }
            return;
        }
        let class = match d.light() {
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
            .ordered()
            .into_iter()
            .filter(|s| s.state == AgentState::Done)
            .map(|s| s.seen + DONE_LIT)
            .filter(|t| *t > now);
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
                    if let Ok(mut q) = queue.lock() {
                        if q.len() >= QUEUE {
                            q.pop_front();
                        }
                        q.push_back(m);
                    }
                    let _ = events.send(Event::Alarm { module: ID });
                }
                // İçerik asla yazılmaz (NF-09): yalnızca red nedeni.
                Err(r) => logging::warn(ID, reject_kind(r)),
            }
        });
        self.server = Some(server.ok_or(ModuleError::new("pipe_unavailable"))?);
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, ctx: &mut Ctx<'_>) {
        if matches!(ev, Event::Alarm { module } if *module == ID) {
            self.update(ctx);
        }
    }

    fn shutdown(&mut self) {
        self.server = None;
        self.alarm = None;
    }
}
