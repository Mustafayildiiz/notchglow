// SPDX-License-Identifier: MIT
//! Agent modülü: kanaldan gelen satırları oturum takibine işler (A-01, A-03; ADR 0031).
//!
//! Kanal iş parçacığı geçerli mesajları sınırlı bir kuyruğa koyar ve `Event::Alarm` yollar;
//! takip UI iş parçacığındadır. Süre dolumu için tek bir duvar saati alarmı kurulur (NF-04).
//! Notch gösterimi sonraki dilimde; şimdilik yalnızca öne çıkan durum günlüğe yazılır.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use ng_core::{Ctx, Event, Module, ModuleError, ModuleId, logging};
use ng_platform::alarm::Alarm;
use ng_platform::pipe::{PipeServer, user_sid};

use crate::protocol::{AgentState, MAX_LINE, Message, Reject, parse_line};
use crate::sessions::Tracker;

pub const ID: ModuleId = "agent";

/// İşlenmeyi bekleyen en çok mesaj; dolarsa en eskisi düşer.
const QUEUE: usize = 64;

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
        }
    }

    fn update(&mut self) {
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
        if headline != self.headline {
            self.headline = headline;
            logging::info(ID, state_kind(headline));
        }
        if let Some(a) = &self.alarm {
            match self.tracker.next_expiry() {
                Some(at) => {
                    if !a.set(SystemTime::now() + at.saturating_duration_since(now)) {
                        logging::warn(ID, "alarm_set_failed");
                    }
                }
                None => a.clear(),
            }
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

    fn on_event(&mut self, ev: &Event, _ctx: &mut Ctx<'_>) {
        if matches!(ev, Event::Alarm { module } if *module == ID) {
            self.update();
        }
    }

    fn shutdown(&mut self) {
        self.server = None;
        self.alarm = None;
    }
}
