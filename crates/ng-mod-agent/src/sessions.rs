// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Eşzamanlı oturumlar (A-03). Zaman dışarıdan verilir; süresi dolanlar tek zamanlayıcıyla
//! atılır ([`Tracker::next_expiry`], NF-04).

use std::time::{Duration, Instant};

use crate::protocol::{Activity, AgentState, Message};

/// Aynı anda izlenen en çok oturum.
pub const MAX_SESSIONS: usize = 8;
/// Oturum başına tutulan en çok iş (süren dahil).
pub const MAX_STEPS: usize = 5;

/// Hatanın kapalı notch'u tuttuğu süre; sonrasında yalnız listede durur.
pub const ERROR_LIT: Duration = Duration::from_secs(5 * 60);

/// Haber gelmeyen oturumun ne kadar gösterileceği.
pub fn lifetime(state: AgentState) -> Duration {
    Duration::from_secs(match state {
        // Agent çökerse ışık sonsuza dek yanmasın.
        AgentState::Running => 30 * 60,
        AgentState::Waiting => 2 * 60 * 60,
        // Biten iş görülsün: kullanıcı kaldırmazsa uzun süre kalır.
        AgentState::Done | AgentState::Error => 2 * 60 * 60,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub source: String,
    pub session: String,
    pub state: AgentState,
    pub title: String,
    pub detail: String,
    ts: u64,
    /// Son mesajın geldiği an.
    pub seen: Instant,
    /// Bu duruma geçilen an.
    pub entered: Instant,
    /// Oturumun ilk görüldüğü an.
    born: Instant,
    /// Başlayan işler, en yenisi önce.
    pub steps: Vec<(Activity, Instant)>,
    /// İlk iş hâlâ sürüyor.
    pub busy: bool,
    /// Agent penceresini arayacağımız süreçler.
    pub owners: Vec<ng_platform::jump::Owner>,
}

impl Session {
    fn record(&mut self, activity: Option<Activity>, now: Instant) {
        match activity {
            Some(a) => {
                self.steps.insert(0, (a, now));
                self.steps.truncate(MAX_STEPS);
                self.busy = true;
            }
            // Onay bildirimi süren işi bitirmez.
            None if self.state != AgentState::Waiting => self.busy = false,
            None => {}
        }
    }
}

/// Öne çıkan durum sırası: onay bekleyen, hata, çalışan, biten.
fn rank(s: AgentState) -> u8 {
    match s {
        AgentState::Waiting => 0,
        AgentState::Error => 1,
        AgentState::Running => 2,
        AgentState::Done => 3,
    }
}

#[derive(Debug, Default)]
pub struct Tracker {
    list: Vec<Session>,
}

impl Tracker {
    /// Mesajı işler; gösterilen bir şey değiştiyse `true`.
    pub fn apply(&mut self, m: Message, now: Instant) -> bool {
        let found = self
            .list
            .iter()
            .position(|s| s.source == m.source && s.session == m.session);
        let Some(i) = found else {
            if self.list.len() >= MAX_SESSIONS {
                self.evict();
            }
            let mut s = Session {
                source: m.source,
                session: m.session,
                state: m.state,
                title: m.title,
                detail: m.detail,
                ts: m.ts,
                seen: now,
                entered: now,
                born: now,
                steps: Vec::new(),
                busy: false,
                owners: Vec::new(),
            };
            s.record(m.activity, now);
            self.list.push(s);
            return true;
        };
        let s = &mut self.list[i];
        // Hook'lar ayrı süreçlerdir: geç ulaşan eski mesaj yeni durumu ezmez.
        if m.ts != 0 && m.ts < s.ts {
            return false;
        }
        let title = if m.title.is_empty() {
            s.title.clone()
        } else {
            m.title
        };
        let changed = s.state != m.state
            || s.title != title
            || s.detail != m.detail
            || m.activity.is_some()
            || s.busy;
        if s.state != m.state {
            s.entered = now;
        }
        s.state = m.state;
        s.record(m.activity, now);
        s.title = title;
        s.detail = m.detail;
        s.ts = m.ts.max(s.ts);
        s.seen = now;
        changed
    }

    /// Yer açar: önce en az önemli durum, aynı durumda en eski.
    fn evict(&mut self) {
        if let Some(i) = (0..self.list.len()).max_by_key(|&i| {
            (
                rank(self.list[i].state),
                std::cmp::Reverse(self.list[i].seen),
            )
        }) {
            self.list.remove(i);
        }
    }

    /// Oturumun süreç kimliklerini yazar (mesajdaki numaralardan, geldiği anda alınır).
    pub fn own(&mut self, source: &str, session: &str, owners: Vec<ng_platform::jump::Owner>) {
        let found = self
            .list
            .iter_mut()
            .find(|s| s.source == source && s.session == session);
        if let Some(s) = found.filter(|_| !owners.is_empty()) {
            s.owners = owners;
        }
    }

    /// Aynı agent'ın aynı projesinde biten kartlar yığılmaz: sonradan biten ya da bitişten
    /// sonra açılan oturum eskisinin yerini alır. Zaten çalışmakta olan paralel oturum
    /// başkasının bitişini silmez. `keep` olanlara dokunulmaz; atılan olduysa `true`.
    pub fn collapse(&mut self, keep: impl Fn(&Session) -> bool) -> bool {
        let finished = |s: &Session| matches!(s.state, AgentState::Done | AgentState::Error);
        let stale: Vec<bool> = self
            .list
            .iter()
            .map(|old| {
                finished(old)
                    && !old.title.is_empty()
                    && !keep(old)
                    && self.list.iter().any(|new| {
                        let since = if finished(new) { new.entered } else { new.born };
                        new.source == old.source && new.title == old.title && since > old.entered
                    })
            })
            .collect();
        let mut drop = stale.iter();
        self.list.retain(|_| !drop.next().copied().unwrap_or(false));
        stale.contains(&true)
    }

    /// Seçilen biten ya da hata veren oturumu atar; atıldıysa `true`.
    pub fn dismiss(&mut self, wanted: impl Fn(&Session) -> bool) -> bool {
        let before = self.list.len();
        self.list
            .retain(|s| !(matches!(s.state, AgentState::Done | AgentState::Error) && wanted(s)));
        self.list.len() != before
    }

    /// Süresi dolanları atar; atılan olduysa `true`.
    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.list.len();
        self.list
            .retain(|s| now.saturating_duration_since(s.seen) < lifetime(s.state));
        self.list.len() != before
    }

    pub fn next_expiry(&self) -> Option<Instant> {
        self.list.iter().map(|s| s.seen + lifetime(s.state)).min()
    }

    /// Gösterim sırasıyla (önemli durum önce, aynı durumda en yeni önce).
    pub fn ordered(&self, now: Instant) -> Vec<&Session> {
        let mut v: Vec<&Session> = self.list.iter().collect();
        // Eskiyen hata, süren işin önüne geçmez: biten gibi sıralanır.
        let place = |s: &Session| {
            let stale =
                s.state == AgentState::Error && now.saturating_duration_since(s.seen) >= ERROR_LIT;
            rank(if stale { AgentState::Done } else { s.state })
        };
        v.sort_by_key(|s| (place(s), std::cmp::Reverse(s.seen)));
        v
    }

    /// Işığın göstereceği durum (A-05).
    pub fn headline(&self, now: Instant) -> Option<AgentState> {
        self.ordered(now).first().map(|s| s.state)
    }
}
