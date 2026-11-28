// SPDX-License-Identifier: MIT
//! NotchGlow uygulama kabuğu (Faz 0 iskeleti).
//!
//! Modülleri bağlar ve tek UI iş parçacığında olay güdümlü döngüyü çalıştırır.
//! Bu crate `unsafe` içermez; platform çağrıları `ng-platform` üzerinden yapılır.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod shell;

use std::cell::RefCell;
use std::rc::Rc;

use ng_core::config::{self, LoadOutcome};
use ng_core::i18n::I18n;
use ng_core::{Ctx, Event, EventBus, Module, ModuleError, ModuleHost, ModuleId, logging};
use ng_platform::event_loop::{Control, EventLoop, Signal};
use ng_platform::single_instance::SingleInstance;

const INSTANCE_LOCK: &str = "Local\\NotchGlow.SingleInstance";

/// Geliştirici seçeneği: `--debug-toggles N` hapı 1,2 s arayla N kez aç/kapar (ölçüm için).
fn debug_toggles() -> u32 {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--debug-toggles" {
            return args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
    }
    0
}

/// Faz 0 iskeletinde olay akışını doğrulayan boş modül. Faz 1'de notch modülüyle
/// değiştirilecek.
struct DemoModule;

impl Module for DemoModule {
    fn id(&self) -> ModuleId {
        "demo"
    }

    fn start(&mut self, _: &mut Ctx<'_>) -> Result<(), ModuleError> {
        logging::info(self.id(), "started");
        Ok(())
    }

    fn on_event(&mut self, _: &Event, _: &mut Ctx<'_>) {}
}

fn main() {
    let Some(_instance) = SingleInstance::acquire(INSTANCE_LOCK) else {
        return;
    };

    ng_platform::dpi::enable_per_monitor_v2();

    let cfg_path = config::app_dir().map(|d| {
        logging::init(&d.join("logs"));
        d.join(config::FILE_NAME)
    });
    install_panic_hook();

    let (cfg, outcome) = match &cfg_path {
        Some(p) => config::load(p),
        None => (config::Config::default(), LoadOutcome::Missing),
    };
    if let LoadOutcome::Corrupt { .. } = outcome {
        logging::warn("config", "corrupt_reset_to_defaults");
    }
    let _i18n = I18n::new(cfg.general.language);

    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(_) => {
            logging::error("app", "event_loop_create_failed");
            return;
        }
    };
    let bus = EventBus::new(Box::new(event_loop.waker()));
    let host = Rc::new(RefCell::new(ModuleHost::new(bus.sender())));
    host.borrow_mut().register(Box::new(DemoModule));
    host.borrow_mut().start_all();

    // Faz 1 adım 2: geçici kabuk (kapalı hap, tıklayınca aç/kapa). Hata kabuğu durdurur,
    // uygulamayı değil (NF-06).
    let mut shell = match shell::Shell::new(
        ng_theme::Look::default(),
        event_loop.timers(),
        event_loop.waker(),
        debug_toggles(),
    ) {
        Ok(s) => Some(s),
        Err(kind) => {
            logging::error("notch", kind);
            None
        }
    };
    logging::info("app", "started");

    let loop_host = Rc::clone(&host);
    let code = event_loop.run(move |signal| {
        match signal {
            Signal::EndSession => return Control::Quit,
            Signal::Timer(id) => {
                if let Some(s) = shell.as_mut() {
                    s.on_timer(id);
                }
                return Control::Continue;
            }
            Signal::Events => {
                if let Some(s) = shell.as_mut() {
                    s.pump();
                }
            }
        }
        let mut quit = false;
        bus.drain(|ev| {
            quit |= ev == Event::Shutdown;
            loop_host.borrow_mut().dispatch(&ev);
        });
        if quit {
            Control::Quit
        } else {
            Control::Continue
        }
    });

    host.borrow_mut().shutdown_all();
    logging::info("app", "stopped");
    std::process::exit(code);
}

/// Panik mesajı ve konumu kişisel veri içerebileceği için yalnızca sabit bir tür yazılır.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|_info| {
        logging::error("app", "panic");
    }));
}
