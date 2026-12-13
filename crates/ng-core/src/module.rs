// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Modül arayüzü ve hata yalıtımı (NF-06, NF-11).
//!
//! Her özellik bir [`Module`] olarak yazılır. [`ModuleHost`] her çağrıyı
//! `catch_unwind` ile sarar: panik atan ya da başlatılamayan modül devre dışı kalır,
//! [`Event::ModuleFailed`] yayılır ve diğer modüller çalışmaya devam eder.
//!
//! Not: bu yalıtım `panic = "unwind"` gerektirir; profil ayarı için ADR 0003'e bakın.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::event::{Event, EventSender};
use crate::logging;

/// Modülün sabit kimliği (ör. `"media"`).
pub type ModuleId = &'static str;

/// Modül başlatma hatası. `kind` kişisel veri içermeyen sabit bir metindir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleError {
    pub kind: &'static str,
}

impl ModuleError {
    pub const fn new(kind: &'static str) -> Self {
        Self { kind }
    }
}

/// Modüllere verilen bağlam: yalnızca olay yolu üzerinden konuşabilirler.
pub struct Ctx<'a> {
    pub events: &'a EventSender,
}

pub trait Module {
    fn id(&self) -> ModuleId;
    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError>;
    fn on_event(&mut self, ev: &Event, ctx: &mut Ctx<'_>);
    /// Modülün bir öğesi şu an ekranda mı? Zamanlayıcılar buna göre çalışır (NF-04).
    fn is_visible(&self) -> bool {
        false
    }
    fn shutdown(&mut self) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleState {
    Registered,
    Running,
    Disabled,
}

struct Slot {
    module: Box<dyn Module>,
    state: ModuleState,
}

pub struct ModuleHost {
    slots: Vec<Slot>,
    events: EventSender,
}

impl ModuleHost {
    pub fn new(events: EventSender) -> Self {
        Self {
            slots: Vec::new(),
            events,
        }
    }

    pub fn register(&mut self, module: Box<dyn Module>) {
        self.slots.push(Slot {
            module,
            state: ModuleState::Registered,
        });
    }

    pub fn start_all(&mut self) {
        for i in 0..self.slots.len() {
            if self.slots[i].state != ModuleState::Registered {
                continue;
            }
            let events = &self.events;
            let slot = &mut self.slots[i];
            let result = catch_unwind(AssertUnwindSafe(|| slot.module.start(&mut Ctx { events })));
            match result {
                Ok(Ok(())) => slot.state = ModuleState::Running,
                Ok(Err(e)) => self.fail(i, e.kind),
                Err(_) => self.fail(i, "panic_in_start"),
            }
        }
    }

    /// Olayı çalışan bütün modüllere iletir.
    pub fn dispatch(&mut self, ev: &Event) {
        for i in 0..self.slots.len() {
            if self.slots[i].state != ModuleState::Running {
                continue;
            }
            let events = &self.events;
            let slot = &mut self.slots[i];
            let result = catch_unwind(AssertUnwindSafe(|| {
                slot.module.on_event(ev, &mut Ctx { events });
            }));
            if result.is_err() {
                self.fail(i, "panic_in_event");
            }
        }
    }

    /// Görünür olan çalışan modüllerin kimlikleri.
    pub fn visible_modules(&self) -> impl Iterator<Item = ModuleId> + '_ {
        self.slots
            .iter()
            .filter(|s| s.state == ModuleState::Running)
            .filter(|s| catch_unwind(AssertUnwindSafe(|| s.module.is_visible())).unwrap_or(false))
            .map(|s| s.module.id())
    }

    pub fn state_of(&self, id: ModuleId) -> Option<ModuleState> {
        self.slots
            .iter()
            .find(|s| s.module.id() == id)
            .map(|s| s.state)
    }

    pub fn shutdown_all(&mut self) {
        for slot in &mut self.slots {
            if slot.state == ModuleState::Running {
                let _ = catch_unwind(AssertUnwindSafe(|| slot.module.shutdown()));
                // Oturum kapanışında hemen, döngü bitince yeniden çağrılır: bir kez yeter.
                slot.state = ModuleState::Disabled;
            }
        }
    }

    fn fail(&mut self, i: usize, kind: &'static str) {
        let slot = &mut self.slots[i];
        slot.state = ModuleState::Disabled;
        let id = slot.module.id();
        logging::error(id, kind);
        // Alıcı kapanmışsa uygulama zaten kapanıyordur; bildirim düşebilir.
        let _ = self.events.send(Event::ModuleFailed { module: id, kind });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{EventBus, Waker};
    use std::cell::Cell;
    use std::rc::Rc;

    struct NoWake;
    impl Waker for NoWake {
        fn wake(&self) {}
    }

    struct Good {
        seen: Rc<Cell<u32>>,
    }
    impl Module for Good {
        fn id(&self) -> ModuleId {
            "good"
        }
        fn start(&mut self, _: &mut Ctx<'_>) -> Result<(), ModuleError> {
            Ok(())
        }
        fn on_event(&mut self, _: &Event, _: &mut Ctx<'_>) {
            self.seen.set(self.seen.get() + 1);
        }
    }

    struct Panicky;
    impl Module for Panicky {
        fn id(&self) -> ModuleId {
            "panicky"
        }
        fn start(&mut self, _: &mut Ctx<'_>) -> Result<(), ModuleError> {
            Ok(())
        }
        fn on_event(&mut self, _: &Event, _: &mut Ctx<'_>) {
            panic!("test: modül paniği");
        }
    }

    struct FailsToStart;
    impl Module for FailsToStart {
        fn id(&self) -> ModuleId {
            "fails"
        }
        fn start(&mut self, _: &mut Ctx<'_>) -> Result<(), ModuleError> {
            Err(ModuleError::new("ics_unreachable"))
        }
        fn on_event(&mut self, _: &Event, _: &mut Ctx<'_>) {
            unreachable!("başlatılamayan modül olay almaz");
        }
    }

    #[test]
    fn panicking_module_is_isolated() {
        let bus = EventBus::new(Box::new(NoWake));
        let mut host = ModuleHost::new(bus.sender());
        let seen = Rc::new(Cell::new(0));
        host.register(Box::new(Panicky));
        host.register(Box::new(Good {
            seen: Rc::clone(&seen),
        }));
        host.register(Box::new(FailsToStart));
        host.start_all();

        assert_eq!(host.state_of("fails"), Some(ModuleState::Disabled));
        host.dispatch(&Event::ConfigChanged);
        host.dispatch(&Event::ConfigChanged);

        assert_eq!(host.state_of("panicky"), Some(ModuleState::Disabled));
        assert_eq!(host.state_of("good"), Some(ModuleState::Running));
        assert_eq!(seen.get(), 2, "sağlam modül iki olayı da almalı");

        let mut failed = Vec::new();
        bus.drain(|e| {
            if let Event::ModuleFailed { module, kind } = e {
                failed.push((module, kind));
            }
        });
        assert_eq!(
            failed,
            vec![("fails", "ics_unreachable"), ("panicky", "panic_in_event")]
        );
    }
}
