// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Süren seansın kaydı (`%LOCALAPPDATA%\NotchGlow\pomodoro.toml`; P-04).
//!
//! Yalnızca geçişlerde yazılır. Süre akarken bitiş anı (duvar saati), duraklatılınca ve
//! düzgün kapanışta kalan süre yazılır: uygulama kapalıyken süre durur (kullanıcı kararı
//! 2026-12-05). Çökme ya da elektrik kesintisinde kapanış anı bilinmez; kayıtta bitiş anı
//! kaldığı için geçen süre sayılır.
//!
//! `state.toml`'dan ayrı dosyadır: o dosyayı notch bütün olarak yazar.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ng_core::PomodoroPhase;
use serde::{Deserialize, Serialize};

use crate::engine::{Clock, Plan, Position, State};

pub const FILE_NAME: &str = "pomodoro.toml";
const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    version: u32,
    focus_min: u16,
    break_min: u16,
    sessions: u8,
    on_break: bool,
    session: u8,
    done: u8,
    done_min: u32,
    /// Kalan süre (süre durmuşken).
    #[serde(skip_serializing_if = "Option::is_none")]
    left_ms: Option<u64>,
    /// Evrenin biteceği an, Unix milisaniyesi (süre akarken).
    #[serde(skip_serializing_if = "Option::is_none")]
    ends_ms: Option<u64>,
}

enum Time {
    Left(Duration),
    Ends(SystemTime),
}

fn record(at: Position, time: Time) -> Record {
    let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    let (left_ms, ends_ms) = match time {
        Time::Left(d) => (Some(ms(d)), None),
        Time::Ends(t) => (
            None,
            Some(ms(t.duration_since(UNIX_EPOCH).unwrap_or_default())),
        ),
    };
    Record {
        version: VERSION,
        focus_min: at.plan.focus_min,
        break_min: at.plan.break_min,
        sessions: at.plan.sessions,
        on_break: at.phase == PomodoroPhase::Break,
        session: at.session,
        done: at.done,
        done_min: at.done_min,
        left_ms,
        ends_ms,
    }
}

/// Durumu kaydeder; seans yoksa kaydı siler. Hata yalnızca türüyle döner.
pub fn save(path: &Path, state: &State) -> Result<(), &'static str> {
    let rec = match *state {
        State::Idle => {
            return match fs::remove_file(path) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err("record_delete"),
                _ => Ok(()),
            };
        }
        State::Session { at, clock } => match clock {
            Clock::Running { ends } => record(at, Time::Ends(ends)),
            Clock::Paused { left } => record(at, Time::Left(left)),
        },
        State::Asking { at, left } => record(at, Time::Left(left)),
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|_| "record_dir")?;
    }
    let text = toml::to_string(&rec).map_err(|_| "record_encode")?;
    // Geçici dosyaya yazıp adlandırma: yarım kayıt süren seansı kaybettirmesin.
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|_| "record_write")?;
    fs::rename(&tmp, path).map_err(|_| "record_rename")
}

/// Açılışta: kayıtlı seans varsa kullanıcıya sorulacak durum, yoksa boş. Okunamayan ya da
/// tutarsız kayıt yok sayılır (NF-09).
pub fn load(path: &Path, now: SystemTime) -> State {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str::<Record>(&t).ok())
        .and_then(|r| restore(&r, now))
        .unwrap_or_default()
}

fn restore(r: &Record, now: SystemTime) -> Option<State> {
    let at = Position {
        plan: Plan {
            focus_min: r.focus_min,
            break_min: r.break_min,
            sessions: r.sessions,
        },
        phase: if r.on_break {
            PomodoroPhase::Break
        } else {
            PomodoroPhase::Focus
        },
        session: r.session,
        done: r.done,
        done_min: r.done_min,
    };
    if r.version != VERSION || !at.valid() {
        return None;
    }
    let left = match (r.left_ms, r.ends_ms) {
        (Some(ms), _) => Duration::from_millis(ms),
        (None, Some(ms)) => UNIX_EPOCH
            .checked_add(Duration::from_millis(ms))?
            .duration_since(now)
            .unwrap_or_default(),
        (None, None) => return None,
    };
    Some(State::Asking {
        at,
        left: left.min(at.plan.length(at.phase)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-pomodoro-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d.join(FILE_NAME)
    }

    fn t(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_000_000 + secs)
    }

    fn at() -> Position {
        Position {
            plan: Plan {
                focus_min: 25,
                break_min: 5,
                sessions: 4,
            },
            phase: PomodoroPhase::Focus,
            session: 2,
            done: 1,
            done_min: 25,
        }
    }

    fn asking(left: u64) -> State {
        State::Asking {
            at: at(),
            left: Duration::from_secs(left),
        }
    }

    #[test]
    fn stopped_time_survives_any_delay() {
        let p = temp("paused");
        assert_eq!(load(&p, t(0)), State::Idle, "kayıt yok");
        let paused = State::Session {
            at: at(),
            clock: Clock::Paused {
                left: Duration::from_secs(738),
            },
        };
        save(&p, &paused).unwrap();
        assert_eq!(load(&p, t(999_999)), asking(738));
        save(&p, &asking(738)).unwrap();
        assert_eq!(load(&p, t(999_999)), asking(738));
        save(&p, &State::Idle).unwrap();
        assert!(!p.exists());
        save(&p, &State::Idle).unwrap();
    }

    #[test]
    fn crash_counts_elapsed_time() {
        let p = temp("crash");
        let running = State::Session {
            at: at(),
            clock: Clock::Running { ends: t(600) },
        };
        save(&p, &running).unwrap();
        assert_eq!(load(&p, t(100)), asking(500));
        assert_eq!(load(&p, t(600)), asking(0), "süresi dolmuş");
        assert_eq!(load(&p, t(90_000)), asking(0));
    }

    #[test]
    fn bad_records_are_ignored() {
        let p = temp("bad");
        save(&p, &asking(10)).unwrap();
        let good = fs::read_to_string(&p).unwrap();
        for bad in [
            "[[[".to_owned(),
            good.replace("session = 2", "session = 9"),
            good.replace("focus_min = 25", "focus_min = 0"),
            good.replace("version = 1", "version = 2"),
            good.replace("left_ms = 10000", ""),
        ] {
            fs::write(&p, &bad).unwrap();
            assert_eq!(load(&p, t(0)), State::Idle, "{bad}");
        }
    }
}
