// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow Pomodoro modülü (P-01..P-04, ADR 0020).
//!
//! - [`engine`]: durum makinesi (saf)
//! - [`store`]: süren seansın kaydı
//!
//! Modül her zaman bir görünüm sunar: seans yoksa süre ayarı (yalnızca kendi sekmesinde
//! görünür). Kalan süre her saniye gönderilmez; görünüm süreyi `Progress` olarak taşır ve
//! notch görünürken kendisi hesaplar. Evrenin bitişi duvar saati alarmıyla gelir.
#![forbid(unsafe_code)]

pub mod engine;
pub mod store;

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use ng_core::{
    Command, Ctx, Detail, Event, Module, ModuleError, ModuleId, PomodoroCommand, PomodoroDetail,
    PriorityClass, Progress, ViewState, logging,
};
use ng_platform::alarm::Alarm;

use engine::{Clock, Ended, Engine, State};

pub const ID: ModuleId = "pomodoro";

#[derive(Debug, Clone)]
pub struct Settings {
    /// Seans kaydı; `None`: saklanmaz.
    pub path: Option<PathBuf>,
    /// Evre bitince ses (`[pomodoro] sound`).
    pub sound: bool,
}

pub struct PomodoroModule {
    settings: Settings,
    engine: Engine,
    alarm: Option<Alarm>,
}

impl PomodoroModule {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            engine: Engine::default(),
            alarm: None,
        }
    }

    fn save(&self, state: &State) {
        if let Some(p) = &self.settings.path
            && let Err(kind) = store::save(p, state)
        {
            logging::warn(ID, kind);
        }
    }

    fn arm(&self) {
        let Some(a) = &self.alarm else { return };
        match self.engine.deadline() {
            Some(at) => {
                if !a.set(at) {
                    logging::warn(ID, "alarm_set_failed");
                }
            }
            None => a.clear(),
        }
    }

    fn present(&self, ctx: &mut Ctx<'_>) {
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class: PriorityClass::Pomodoro,
            view: Box::new(view(&self.engine, SystemTime::now(), Instant::now())),
        });
    }

    /// Durum değişti: kaydet, alarmı kur, görünümü gönder.
    fn state_changed(&self, ctx: &mut Ctx<'_>) {
        self.save(&self.engine.state);
        self.arm();
        self.present(ctx);
    }

    fn ended(&mut self, end: Ended, ctx: &mut Ctx<'_>) {
        self.state_changed(ctx);
        if self.settings.sound && !ng_platform::sound::notify() {
            logging::warn(ID, "sound_failed");
        }
        let _ = ctx.events.send(Event::Pulse {
            module: ID,
            view: Box::new(ViewState {
                icon: ID,
                detail: Some(Box::new(Detail::Pomodoro(end.detail()))),
                ..ViewState::default()
            }),
        });
    }
}

/// Durumun notch görünümü.
pub fn view(e: &Engine, now: SystemTime, instant: Instant) -> ViewState {
    let progress = |length: Duration, rate: f32| {
        Some(Progress {
            position: length.saturating_sub(e.left(now)),
            at: instant,
            duration: length,
            rate,
        })
    };
    let (detail, progress, live) = match e.state {
        State::Idle => (
            PomodoroDetail::Setup {
                focus_min: e.form.focus_min,
                break_min: e.form.break_min,
                sessions: e.form.sessions,
            },
            None,
            false,
        ),
        State::Session { at, clock } => {
            let paused = matches!(clock, Clock::Paused { .. });
            (
                PomodoroDetail::Session {
                    phase: at.phase,
                    session: at.session,
                    total: at.plan.sessions,
                    focus_min: at.plan.focus_min,
                    break_min: at.plan.break_min,
                    paused,
                },
                progress(at.plan.length(at.phase), if paused { 0.0 } else { 1.0 }),
                !paused,
            )
        }
        State::Asking { at, left } => (
            PomodoroDetail::Resume {
                phase: at.phase,
                session: at.session,
                total: at.plan.sessions,
                expired: left.is_zero(),
            },
            progress(at.plan.length(at.phase), 0.0),
            false,
        ),
    };
    ViewState {
        icon: ID,
        progress,
        live,
        detail: Some(Box::new(Detail::Pomodoro(detail))),
        ..ViewState::default()
    }
}

impl Module for PomodoroModule {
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
        if let Some(p) = &self.settings.path {
            self.engine.state = store::load(p, SystemTime::now());
        }
        // Soru beklerken kayıt da "süre duruyor" biçimine geçer.
        if self.engine.state != State::Idle {
            self.save(&self.engine.state);
        }
        self.present(ctx);
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, ctx: &mut Ctx<'_>) {
        match ev {
            Event::Alarm { module } if *module == ID => {
                match self.engine.elapse(SystemTime::now()) {
                    Some(end) => self.ended(end, ctx),
                    // Saat değişmiş olabilir: alarm yeniden kurulur, süre güncellenir.
                    None => {
                        self.arm();
                        self.present(ctx);
                    }
                }
            }
            Event::Command {
                module,
                command: Command::Pomodoro(c),
            } if *module == ID => {
                if let PomodoroCommand::SetSound(on) = c {
                    self.settings.sound = *on;
                    return;
                }
                let now = SystemTime::now();
                // Alarm olayı henüz işlenmemiş olabilir: süresi dolan evre önce kapanır ve
                // komut düşer (kullanıcı biten evreye basmıştı).
                if let Some(end) = self.engine.elapse(now) {
                    self.ended(end, ctx);
                    return;
                }
                let state = self.engine.state;
                if self.engine.command(*c, now) {
                    // Süre ayarındaki girişler saklanmaz.
                    if state == self.engine.state {
                        self.present(ctx);
                    } else {
                        self.state_changed(ctx);
                    }
                }
            }
            _ => {}
        }
    }

    /// Süren seansta kalan süre yazılır: uygulama kapalıyken süre durur (P-04).
    fn shutdown(&mut self) {
        self.alarm = None;
        if let State::Session { at, .. } = self.engine.state {
            let left = self.engine.left(SystemTime::now());
            self.save(&State::Asking { at, left });
        }
    }
}

#[cfg(test)]
mod tests;
