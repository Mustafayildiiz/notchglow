// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Pomodoro durum makinesi (P-01..P-04). Saf kod: zaman duvar saati olarak dışarıdan gelir.
//!
//! Kurallar (kullanıcı kararı 2026-12-05): evre bitince sıradaki kendiliğinden başlar; son
//! odaktan sonra mola yoktur; uzun mola yoktur; "Sıfırla" bütün seansı bitirir; seans
//! sayısı 4 gelir, süreler boş gelir.

use std::time::{Duration, SystemTime};

use ng_core::{PomodoroCommand, PomodoroDetail, PomodoroField, PomodoroPhase};

pub const MAX_FOCUS_MIN: u16 = 180;
pub const MAX_BREAK_MIN: u16 = 60;
pub const MAX_SESSIONS: u8 = 12;
pub const DEFAULT_SESSIONS: u8 = 4;

/// Bir seans dizisinin kullanıcının girdiği ölçüleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub focus_min: u16,
    pub break_min: u16,
    pub sessions: u8,
}

impl Plan {
    pub fn valid(self) -> bool {
        (1..=MAX_FOCUS_MIN).contains(&self.focus_min)
            && (1..=MAX_BREAK_MIN).contains(&self.break_min)
            && (1..=MAX_SESSIONS).contains(&self.sessions)
    }

    pub fn length(self, phase: PomodoroPhase) -> Duration {
        let min = match phase {
            PomodoroPhase::Focus => self.focus_min,
            PomodoroPhase::Break => self.break_min,
        };
        Duration::from_secs(u64::from(min) * 60)
    }
}

/// Seans dizisinde bulunulan yer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub plan: Plan,
    pub phase: PomodoroPhase,
    /// 1'den başlar; mola, aynı numaralı odaktan sonraki moladır.
    pub session: u8,
    /// Kendiliğinden tamamlanan odak sayısı ve toplam dakikası (atlananlar sayılmaz).
    pub done: u8,
    pub done_min: u32,
}

impl Position {
    fn start(plan: Plan) -> Self {
        Self {
            plan,
            phase: PomodoroPhase::Focus,
            session: 1,
            done: 0,
            done_min: 0,
        }
    }

    pub fn valid(self) -> bool {
        self.plan.valid()
            && (1..=self.plan.sessions).contains(&self.session)
            && (self.phase == PomodoroPhase::Focus || self.session < self.plan.sessions)
    }

    /// Bu evreyi tamamlanmış sayar.
    fn credit(mut self) -> Self {
        if self.phase == PomodoroPhase::Focus {
            self.done = self.done.saturating_add(1);
            self.done_min = self.done_min.saturating_add(u32::from(self.plan.focus_min));
        }
        self
    }

    /// Sıradaki evre; seans dizisi bittiyse `None`.
    pub fn next(self) -> Option<Self> {
        match self.phase {
            PomodoroPhase::Focus if self.session < self.plan.sessions => Some(Self {
                phase: PomodoroPhase::Break,
                ..self
            }),
            PomodoroPhase::Focus => None,
            PomodoroPhase::Break => Some(Self {
                phase: PomodoroPhase::Focus,
                session: self.session + 1,
                ..self
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    Running { ends: SystemTime },
    Paused { left: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    Session {
        at: Position,
        clock: Clock,
    },
    /// Önceki çalışmadan kalan seans; `left` sıfırsa süresi dolmuş (P-04).
    Asking {
        at: Position,
        left: Duration,
    },
}

/// Süre ayarı ekranındaki girişler; uygulama kapanana kadar kalır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub focus_min: Option<u16>,
    pub break_min: Option<u16>,
    pub sessions: u8,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            focus_min: None,
            break_min: None,
            sessions: DEFAULT_SESSIONS,
        }
    }
}

impl Form {
    pub fn plan(self) -> Option<Plan> {
        Some(Plan {
            focus_min: self.focus_min?,
            break_min: self.break_min?,
            sessions: self.sessions,
        })
        .filter(|p| p.valid())
    }

    /// Boş süre alanı artırınca 1 olur, azaltınca boş kalır.
    fn adjust(&mut self, field: PomodoroField, by: i8) {
        let step = |v: u16, max: u16| {
            let n = i32::from(v) + i32::from(by);
            u16::try_from(n.clamp(1, i32::from(max))).unwrap_or(1)
        };
        let minutes = |v: Option<u16>, max: u16| match v {
            Some(v) => Some(step(v, max)),
            None => (by > 0).then_some(1),
        };
        match field {
            PomodoroField::Focus => self.focus_min = minutes(self.focus_min, MAX_FOCUS_MIN),
            PomodoroField::Break => self.break_min = minutes(self.break_min, MAX_BREAK_MIN),
            PomodoroField::Sessions => {
                let n = step(u16::from(self.sessions), u16::from(MAX_SESSIONS));
                self.sessions = u8::try_from(n).unwrap_or(1);
            }
        }
    }
}

/// Kendiliğinden biten evre (P-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    pub at: Position,
}

impl Ended {
    pub fn detail(self) -> PomodoroDetail {
        let at = self.at;
        PomodoroDetail::Ended {
            phase: at.phase,
            session: at.session,
            total: at.plan.sessions,
            focus_min: at.plan.focus_min,
            break_min: at.plan.break_min,
            done: at.done,
            done_min: at.done_min,
        }
    }
}

#[derive(Debug, Default)]
pub struct Engine {
    pub form: Form,
    pub state: State,
}

fn running(at: Position, now: SystemTime) -> State {
    State::Session {
        at,
        clock: Clock::Running {
            ends: now + at.plan.length(at.phase),
        },
    }
}

fn following(next: Option<Position>, now: SystemTime) -> State {
    next.map_or(State::Idle, |at| running(at, now))
}

/// Evrede kalan süre. Saat geri alınırsa evre süresini aşmaz.
fn left_of(at: Position, clock: Clock, now: SystemTime) -> Duration {
    let left = match clock {
        Clock::Running { ends } => ends.duration_since(now).unwrap_or_default(),
        Clock::Paused { left } => left,
    };
    left.min(at.plan.length(at.phase))
}

impl Engine {
    /// Şimdi kalan süre.
    pub fn left(&self, now: SystemTime) -> Duration {
        match self.state {
            State::Idle => Duration::ZERO,
            State::Session { at, clock } => left_of(at, clock, now),
            State::Asking { left, .. } => left,
        }
    }

    /// Alarmın kurulacağı an: yalnızca süre akarken.
    pub fn deadline(&self) -> Option<SystemTime> {
        match self.state {
            State::Session {
                clock: Clock::Running { ends },
                ..
            } => Some(ends),
            _ => None,
        }
    }

    /// Süresi dolan evreyi kapatır ve sıradakini başlatır. Dolan evre yoksa `None`.
    pub fn elapse(&mut self, now: SystemTime) -> Option<Ended> {
        let State::Session {
            at,
            clock: Clock::Running { ends },
        } = self.state
        else {
            return None;
        };
        if now < ends {
            return None;
        }
        let at = at.credit();
        self.state = following(at.next(), now);
        Some(Ended { at })
    }

    /// Komutu uygular; durum ya da girişler değiştiyse `true`. Duruma uymayan komut
    /// yok sayılır.
    pub fn command(&mut self, c: PomodoroCommand, now: SystemTime) -> bool {
        use PomodoroCommand as C;
        let before = (self.form, self.state);
        match (c, self.state) {
            (C::Adjust(field, by), State::Idle) => self.form.adjust(field, by),
            (C::Preset(m), State::Idle) if (1..=MAX_FOCUS_MIN).contains(&m) => {
                self.form.focus_min = Some(m);
            }
            (C::Start, State::Idle) => {
                if let Some(plan) = self.form.plan() {
                    self.state = running(Position::start(plan), now);
                }
            }
            (
                C::Pause,
                State::Session {
                    at,
                    clock: clock @ Clock::Running { .. },
                },
            ) => {
                self.state = State::Session {
                    at,
                    clock: Clock::Paused {
                        left: left_of(at, clock, now),
                    },
                };
            }
            (
                C::Resume,
                State::Session {
                    at,
                    clock: Clock::Paused { left },
                },
            ) => {
                self.state = State::Session {
                    at,
                    clock: Clock::Running { ends: now + left },
                };
            }
            (C::Reset, State::Session { .. }) => self.state = State::Idle,
            (C::Skip, State::Session { at, .. }) => self.state = following(at.next(), now),
            (C::ContinueSaved, State::Asking { at, left }) => {
                self.state = if left.is_zero() {
                    following(at.credit().next(), now)
                } else {
                    State::Session {
                        at,
                        clock: Clock::Running { ends: now + left },
                    }
                };
            }
            (C::DiscardSaved, State::Asking { .. }) => self.state = State::Idle,
            _ => {}
        }
        before != (self.form, self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PomodoroCommand as C;
    use PomodoroField as F;
    use PomodoroPhase::{Break, Focus};

    fn t(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + secs)
    }

    const MIN: u64 = 60;

    fn started(sessions: u8) -> Engine {
        let mut e = Engine::default();
        e.command(C::Preset(25), t(0));
        for _ in 0..5 {
            e.command(C::Adjust(F::Break, 1), t(0));
        }
        for _ in sessions..DEFAULT_SESSIONS {
            e.command(C::Adjust(F::Sessions, -1), t(0));
        }
        assert!(e.command(C::Start, t(0)));
        e
    }

    fn at(e: &Engine) -> (PomodoroPhase, u8) {
        match e.state {
            State::Session { at, .. } | State::Asking { at, .. } => (at.phase, at.session),
            State::Idle => panic!("seans yok"),
        }
    }

    #[test]
    fn durations_must_be_entered() {
        let mut e = Engine::default();
        assert_eq!(e.form.sessions, 4);
        assert!(!e.command(C::Start, t(0)), "süre girilmeden başlamaz");
        assert!(
            !e.command(C::Adjust(F::Focus, -1), t(0)),
            "boş alan boş kalır"
        );
        e.command(C::Adjust(F::Focus, 1), t(0));
        assert_eq!(e.form.focus_min, Some(1));
        e.command(C::Adjust(F::Focus, -1), t(0));
        assert_eq!(e.form.focus_min, Some(1), "1'in altına inmez");
        assert!(!e.command(C::Start, t(0)), "mola da girilmeli");
        e.command(C::Adjust(F::Break, 1), t(0));
        assert!(e.command(C::Start, t(0)));
        assert_eq!(e.left(t(0)), Duration::from_secs(MIN));
    }

    #[test]
    fn bounds() {
        let mut f = Form {
            focus_min: Some(MAX_FOCUS_MIN),
            break_min: Some(MAX_BREAK_MIN),
            sessions: DEFAULT_SESSIONS,
        };
        f.adjust(F::Focus, 1);
        f.adjust(F::Break, 1);
        assert_eq!(
            (f.focus_min, f.break_min),
            (Some(MAX_FOCUS_MIN), Some(MAX_BREAK_MIN))
        );
        for _ in 0..20 {
            f.adjust(F::Sessions, 1);
        }
        assert_eq!(f.sessions, MAX_SESSIONS);
        for _ in 0..20 {
            f.adjust(F::Sessions, -1);
        }
        assert_eq!(f.sessions, 1);
    }

    #[test]
    fn phases_follow_and_last_focus_has_no_break() {
        let mut e = started(2);
        assert_eq!(e.deadline(), Some(t(25 * MIN)));
        assert_eq!(e.elapse(t(25 * MIN - 1)), None);
        let end = e.elapse(t(25 * MIN)).unwrap().at;
        assert_eq!((end.phase, end.session, end.done), (Focus, 1, 1));
        assert_eq!(at(&e), (Break, 1));
        let end = e.elapse(t(30 * MIN)).unwrap().at;
        assert_eq!((end.phase, end.session), (Break, 1));
        assert_eq!(at(&e), (Focus, 2));
        let end = e.elapse(t(55 * MIN)).unwrap().at;
        assert_eq!((end.done, end.done_min), (2, 50));
        assert_eq!(e.state, State::Idle);
        assert_eq!(e.deadline(), None);
        // Girişler uygulama açıkken kalır.
        assert_eq!(e.form.focus_min, Some(25));
    }

    #[test]
    fn late_wake_starts_next_phase_from_now() {
        let mut e = started(4);
        // Bilgisayar uykudaydı: tek evre kapanır, mola şimdi başlar.
        e.elapse(t(3 * 3600)).unwrap();
        assert_eq!(at(&e), (Break, 1));
        assert_eq!(e.left(t(3 * 3600)), Duration::from_secs(5 * MIN));
    }

    #[test]
    fn pause_freezes_and_resume_continues() {
        let mut e = started(4);
        assert!(e.command(C::Pause, t(60)));
        assert_eq!(e.left(t(10_000)), Duration::from_secs(24 * MIN));
        assert_eq!(e.deadline(), None);
        assert_eq!(e.elapse(t(10_000)), None);
        assert!(!e.command(C::Pause, t(10_000)));
        assert!(e.command(C::Resume, t(10_000)));
        assert_eq!(e.deadline(), Some(t(10_000 + 24 * MIN)));
    }

    #[test]
    fn clock_set_back_never_exceeds_phase() {
        let e = started(4);
        let early = SystemTime::UNIX_EPOCH;
        assert_eq!(e.left(early), Duration::from_secs(25 * MIN));
    }

    #[test]
    fn skip_does_not_count_and_reset_ends_everything() {
        let mut e = started(2);
        e.command(C::Skip, t(1));
        assert_eq!(at(&e), (Break, 1));
        e.command(C::Pause, t(2));
        e.command(C::Skip, t(3));
        assert_eq!(at(&e), (Focus, 2));
        assert!(e.deadline().is_some(), "atlayınca sıradaki çalışır");
        assert!(matches!(e.state, State::Session { at, .. } if at.done == 0));
        e.command(C::Skip, t(4));
        assert_eq!(e.state, State::Idle, "son odak atlanınca biter");
        let mut e = started(4);
        assert!(
            !e.command(C::Adjust(F::Focus, 1), t(1)),
            "seansta giriş yok"
        );
        e.command(C::Reset, t(1));
        assert_eq!(e.state, State::Idle);
    }

    #[test]
    fn saved_session_waits_for_the_user() {
        let mut e = started(4);
        let State::Session { at: pos, .. } = e.state else {
            panic!("seans beklenir");
        };
        e.state = State::Asking {
            at: pos,
            left: Duration::from_secs(738),
        };
        assert_eq!(e.deadline(), None);
        assert!(!e.command(C::Start, t(5)));
        assert!(!e.command(C::Reset, t(5)));
        assert!(e.command(C::ContinueSaved, t(100)));
        assert_eq!(e.deadline(), Some(t(838)));

        // Süresi dolmuş odak: devam molaya geçer ve odak sayılır.
        e.state = State::Asking {
            at: pos,
            left: Duration::ZERO,
        };
        e.command(C::ContinueSaved, t(200));
        assert_eq!(at(&e), (Break, 1));
        assert!(matches!(e.state, State::Session { at, .. } if at.done == 1));

        e.state = State::Asking {
            at: pos,
            left: Duration::ZERO,
        };
        e.command(C::DiscardSaved, t(300));
        assert_eq!(e.state, State::Idle);
    }
}
