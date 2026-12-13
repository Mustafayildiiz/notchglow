// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Görünürlüğe bağlı zamanlayıcı kaydı (NF-04, B-02, Y-02).
//!
//! Modüller zamanlayıcı *isteğini* kaydeder; kayıt yalnızca sahibi görünürken
//! zamanlayıcıyı etkin tutar. [`TimerRegistry::reconcile`] platformun uygulayacağı
//! başlat/durdur komutlarını üretir (`SetTimer` / `KillTimer`). Böylece görünmeyen bir
//! modül için hiçbir zamanlayıcı çalışmaz.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::module::ModuleId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerCmd {
    Start { id: TimerId, interval: Duration },
    Stop { id: TimerId },
}

#[derive(Debug, Clone, Copy)]
struct Request {
    owner: ModuleId,
    interval: Duration,
    active: bool,
}

#[derive(Debug, Default)]
pub struct TimerRegistry {
    next: u32,
    requests: BTreeMap<TimerId, Request>,
}

impl TimerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bir zamanlayıcı isteği kaydeder. Etkinleşmesi `reconcile` ile olur.
    pub fn request(&mut self, owner: ModuleId, interval: Duration) -> TimerId {
        self.next += 1;
        let id = TimerId(self.next);
        self.requests.insert(
            id,
            Request {
                owner,
                interval,
                active: false,
            },
        );
        id
    }

    /// İsteği kaldırır; etkinse durdurma komutu döner.
    pub fn cancel(&mut self, id: TimerId) -> Option<TimerCmd> {
        let r = self.requests.remove(&id)?;
        r.active.then_some(TimerCmd::Stop { id })
    }

    /// Görünürlüğe göre hangi zamanlayıcıların çalışması gerektiğini hesaplar.
    pub fn reconcile(&mut self, is_visible: impl Fn(ModuleId) -> bool) -> Vec<TimerCmd> {
        let mut cmds = Vec::new();
        for (&id, r) in &mut self.requests {
            let want = is_visible(r.owner);
            if want != r.active {
                r.active = want;
                cmds.push(if want {
                    TimerCmd::Start {
                        id,
                        interval: r.interval,
                    }
                } else {
                    TimerCmd::Stop { id }
                });
            }
        }
        cmds
    }

    pub fn active_count(&self) -> usize {
        self.requests.values().filter(|r| r.active).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_runs_only_while_owner_visible() {
        let mut reg = TimerRegistry::new();
        let clock = reg.request("clock", Duration::from_secs(60));
        let sys = reg.request("system", Duration::from_secs(2));

        // Hiçbiri görünür değil: hiçbir zamanlayıcı başlamaz.
        assert!(reg.reconcile(|_| false).is_empty());
        assert_eq!(reg.active_count(), 0);

        let cmds = reg.reconcile(|m| m == "clock");
        assert_eq!(
            cmds,
            vec![TimerCmd::Start {
                id: clock,
                interval: Duration::from_secs(60)
            }]
        );
        // Değişiklik yoksa komut yok.
        assert!(reg.reconcile(|m| m == "clock").is_empty());

        let cmds = reg.reconcile(|m| m == "system");
        assert_eq!(cmds.len(), 2);
        assert!(cmds.contains(&TimerCmd::Stop { id: clock }));
        assert!(cmds.contains(&TimerCmd::Start {
            id: sys,
            interval: Duration::from_secs(2)
        }));

        assert_eq!(reg.cancel(sys), Some(TimerCmd::Stop { id: sys }));
        assert_eq!(reg.cancel(clock), None);
        assert_eq!(reg.active_count(), 0);
    }
}
