// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Öncelik seçici (N-09, 8.1 #11, 8.1 #12; ADR 0008).
//!
//! Modüllerin sunumlarından kapalı notch'ta gösterilecek tek ana öğeyi ve en fazla bir
//! ikincil noktayı seçer. Sıra ayarlardan gelir ([`PriorityItem`] listesi). "Etkileşim"
//! bir sınıf değildir: kullanıcının son tıkladığı veya üzerine geldiği modülün sunumu,
//! sırada `Interaction` nerede duruyorsa o konumdan yarışır. Eşit sıradakilerden en son
//! güncellenen önce gelir.

use std::time::{Duration, Instant};

use ng_core::{ModuleId, PriorityClass, PriorityItem, ViewState};

#[derive(Debug, Clone, PartialEq)]
pub struct Presentation {
    pub module: ModuleId,
    pub class: PriorityClass,
    pub view: ViewState,
    /// Son güncelleme sırası (büyük = daha yeni).
    seq: u64,
}

/// Seçim sonucu: ana öğe ve isteğe bağlı ikincil nokta (farklı bir modülden).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub primary: Option<ModuleId>,
    pub secondary: Option<ModuleId>,
}

#[derive(Debug, Default)]
pub struct Selector {
    items: Vec<Presentation>,
    interaction: Option<ModuleId>,
    seq: u64,
}

impl Selector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sunumu ekler veya aynı modülün önceki sunumunun yerine koyar.
    pub fn present(&mut self, module: ModuleId, class: PriorityClass, view: ViewState) {
        self.seq += 1;
        let p = Presentation {
            module,
            class,
            view,
            seq: self.seq,
        };
        match self.items.iter_mut().find(|i| i.module == module) {
            Some(slot) => *slot = p,
            None => self.items.push(p),
        }
    }

    /// Sarma gönderildi: modülün yanıtı gelene kadar çizim eski konuma dönmesin diye
    /// sunumun ilerlemesi hedefe alınır. Sıra (yakınlık) değişmez.
    pub fn seek(&mut self, module: ModuleId, to: Duration, now: Instant) {
        let item = self.items.iter_mut().find(|i| i.module == module);
        if let Some(p) = item.and_then(|i| i.view.progress.as_mut()) {
            p.position = to.min(p.duration);
            p.at = now;
        }
    }

    pub fn withdraw(&mut self, module: ModuleId) {
        self.items.retain(|i| i.module != module);
        if self.interaction == Some(module) {
            self.interaction = None;
        }
    }

    /// Kullanıcının etkileşimde olduğu modül (notch bilir; `None`: etkileşim yok).
    pub fn set_interaction(&mut self, module: Option<ModuleId>) {
        self.interaction = module;
    }

    pub fn get(&self, module: ModuleId) -> Option<&Presentation> {
        self.items.iter().find(|i| i.module == module)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn modules(&self) -> impl Iterator<Item = ModuleId> + '_ {
        self.items.iter().map(|i| i.module)
    }

    fn rank(&self, p: &Presentation, order: &[PriorityItem]) -> usize {
        let pos = |item: PriorityItem| order.iter().position(|o| *o == item).unwrap_or(order.len());
        let by_class = pos(PriorityItem::of(p.class));
        if self.interaction == Some(p.module) {
            by_class.min(pos(PriorityItem::Interaction))
        } else {
            by_class
        }
    }

    pub fn select(&self, order: &[PriorityItem]) -> Selection {
        let mut ranked: Vec<&Presentation> = self.items.iter().filter(|i| !i.view.idle()).collect();
        ranked.sort_by(|a, b| {
            self.rank(a, order)
                .cmp(&self.rank(b, order))
                .then(b.seq.cmp(&a.seq))
        });
        Selection {
            primary: ranked.first().map(|p| p.module),
            secondary: ranked.get(1).map(|p| p.module),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PriorityClass::*;

    fn view() -> ViewState {
        ViewState::default()
    }

    const DEFAULT: [PriorityItem; 6] = PriorityItem::DEFAULT_ORDER;

    #[test]
    fn empty_selects_nothing() {
        assert_eq!(Selector::new().select(&DEFAULT), Selection::default());
    }

    #[test]
    fn idle_setup_never_competes() {
        let setup = ViewState {
            detail: Some(Box::new(ng_core::Detail::Pomodoro(
                ng_core::PomodoroDetail::Setup {
                    focus_min: None,
                    break_min: None,
                    sessions: 4,
                },
            ))),
            ..view()
        };
        let mut s = Selector::new();
        s.present("pomodoro", Pomodoro, setup);
        assert_eq!(s.select(&DEFAULT), Selection::default());
        assert!(s.get("pomodoro").is_some(), "kendi sekmesinde gösterilir");
        s.present("media", Media, view());
        s.set_interaction(Some("pomodoro"));
        assert_eq!(
            s.select(&DEFAULT),
            Selection {
                primary: Some("media"),
                secondary: None
            }
        );
    }

    #[test]
    fn default_order_8_1_11() {
        let mut s = Selector::new();
        s.present("system", Info, view());
        s.present("media", Media, view());
        s.present("pomodoro", Pomodoro, view());
        s.present("agent", AgentApproval, view());
        assert_eq!(
            s.select(&DEFAULT),
            Selection {
                primary: Some("agent"),
                secondary: Some("pomodoro")
            }
        );
        s.present("calendar", CriticalTime, view());
        assert_eq!(s.select(&DEFAULT).primary, Some("calendar"));
    }

    #[test]
    fn interaction_wins_by_default() {
        let mut s = Selector::new();
        s.present("media", Media, view());
        s.present("agent", AgentApproval, view());
        s.set_interaction(Some("media"));
        assert_eq!(
            s.select(&DEFAULT),
            Selection {
                primary: Some("media"),
                secondary: Some("agent")
            }
        );
        s.set_interaction(None);
        assert_eq!(s.select(&DEFAULT).primary, Some("agent"));
    }

    #[test]
    fn custom_order_can_demote_interaction() {
        use PriorityItem as P;
        let order = [
            P::AgentApproval,
            P::Interaction,
            P::CriticalTime,
            P::Pomodoro,
            P::Media,
            P::Info,
        ];
        let mut s = Selector::new();
        s.present("media", Media, view());
        s.present("agent", AgentApproval, view());
        s.set_interaction(Some("media"));
        assert_eq!(s.select(&order).primary, Some("agent"));
        // Kullanıcı medyayı en üste aldıysa etkileşim olmadan da kazanır.
        let order = [
            P::Media,
            P::Interaction,
            P::CriticalTime,
            P::AgentApproval,
            P::Pomodoro,
            P::Info,
        ];
        s.set_interaction(None);
        assert_eq!(s.select(&order).primary, Some("media"));
    }

    #[test]
    fn seek_moves_progress_until_module_answers() {
        let t0 = std::time::Instant::now();
        let mut s = Selector::new();
        let mut v = view();
        v.progress = Some(ng_core::Progress {
            position: std::time::Duration::from_secs(10),
            at: t0,
            duration: std::time::Duration::from_secs(100),
            rate: 1.0,
        });
        s.present("media", Media, v);
        s.seek("media", std::time::Duration::from_secs(500), t0);
        let p = s.get("media").and_then(|p| p.view.progress).unwrap();
        assert_eq!(p.position, p.duration, "süreyi aşmaz");
        s.seek("yok", std::time::Duration::ZERO, t0);
    }

    #[test]
    fn ties_prefer_most_recent_and_update_replaces() {
        let mut s = Selector::new();
        s.present("a", Info, view());
        s.present("b", Info, view());
        assert_eq!(s.select(&DEFAULT).primary, Some("b"));
        s.present("a", Info, view());
        assert_eq!(s.select(&DEFAULT).primary, Some("a"));
        assert_eq!(s.modules().count(), 2, "güncelleme yeni öğe eklemez");
    }

    #[test]
    fn withdraw_removes_and_clears_interaction() {
        let mut s = Selector::new();
        s.present("media", Media, view());
        s.present("system", Info, view());
        s.set_interaction(Some("media"));
        s.withdraw("media");
        assert_eq!(
            s.select(&DEFAULT),
            Selection {
                primary: Some("system"),
                secondary: None
            }
        );
        // Medya geri gelince etkileşim önceliği taşımaz.
        s.present("media", Media, view());
        s.present("agent", AgentApproval, view());
        assert_eq!(s.select(&DEFAULT).primary, Some("agent"));
    }

    #[test]
    fn at_most_one_secondary() {
        let mut s = Selector::new();
        for (m, c) in [
            ("a", Info),
            ("b", Media),
            ("c", Pomodoro),
            ("d", AgentApproval),
        ] {
            s.present(m, c, view());
        }
        let sel = s.select(&DEFAULT);
        assert_eq!((sel.primary, sel.secondary), (Some("d"), Some("c")));
    }
}
