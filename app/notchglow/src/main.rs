// SPDX-License-Identifier: MIT
//! NotchGlow uygulama kabuğu.
//!
//! Modülleri ve notch'u bağlar, tek UI iş parçacığında olay güdümlü döngüyü çalıştırır.
//! Bu crate `unsafe` içermez; platform çağrıları `ng-platform` üzerinden yapılır.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(feature = "dev")]
mod dev;
mod update;

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ng_core::config::{self, LoadOutcome};
use ng_core::i18n::I18n;
use ng_core::timer::TimerId;
use ng_core::{Event, EventBus, ModuleHost, logging};
use ng_notch::{DevOptions, Notch, Texts};
use ng_platform::event_loop::{APP_TIMER_BASE, Control, EventLoop, Signal};
use ng_platform::single_instance::SingleInstance;
use ng_platform::tray::{TrayEvent, TrayIcon};

const INSTANCE_LOCK: &str = "Local\\NotchGlow.SingleInstance";

/// Geliştirici seçenekleri yalnızca `dev` özelliğiyle derlenir (ölçüm ve görsel
/// karşılaştırma); üründe yapılandırma her zaman `%APPDATA%\NotchGlow`'dan okunur.
/// Dördüncü değer: sahte söz durumu (`--fake-lyrics`); varsa söz modülü kaydedilmez.
fn dev_args() -> (
    Option<PathBuf>,
    DevOptions,
    bool,
    Option<ng_core::LyricsState>,
) {
    #[cfg(feature = "dev")]
    {
        let d = dev::parse(std::env::args().skip(1));
        (d.config, d.notch, d.fake_media, d.fake_lyrics)
    }
    #[cfg(not(feature = "dev"))]
    {
        (None, DevOptions::default(), false, None)
    }
}

/// Menüden seçilen görünümü yazar. Yazılamazsa seçim bu oturumda geçerli kalır.
fn save_look(path: Option<&Path>, cfg: &config::Config) {
    let Some(path) = path else { return };
    let n = &cfg.notch;
    match config::save_look(path, cfg, n.theme, n.tone, n.shape) {
        Ok(true) => logging::info("config", "look_saved"),
        Ok(false) => logging::warn("config", "newer_schema_not_written"),
        Err(_) => logging::warn("config", "save_failed"),
    }
}

/// Notch çağrılarını paniğe karşı yalıtır (ADR 0008: notch bir modül değildir). Panik
/// olursa notch devre dışı kalır, uygulama ve modüller çalışmaya devam eder (NF-06).
fn with_notch(notch: &mut Option<Notch>, f: impl FnOnce(&mut Notch)) {
    let Some(n) = notch.as_mut() else { return };
    if catch_unwind(AssertUnwindSafe(|| f(n))).is_err() {
        logging::error("notch", "panic_disabled");
        *notch = None;
    }
}

fn main() {
    let Some(instance) = SingleInstance::acquire(INSTANCE_LOCK) else {
        return;
    };

    ng_platform::dpi::enable_per_monitor_v2();

    let (cfg_override, dev, fake_media, fake_lyrics) = dev_args();
    let app_dir = config::app_dir();
    if let Some(d) = &app_dir {
        logging::init(&d.join("logs"));
    }
    install_panic_hook();
    // Bekleyen güncelleme açılışta uygulanır (S-09). Kilit, yeni exe başlamadan bırakılır.
    let updater = update::settings();
    if let Some(s) = &updater
        && update::apply(s)
    {
        drop(instance);
        update::relaunch(s);
        return;
    }
    let cfg_path = cfg_override.or_else(|| app_dir.map(|d| d.join(config::FILE_NAME)));

    let (mut cfg, outcome) = match &cfg_path {
        Some(p) => config::load(p),
        None => (config::Config::default(), LoadOutcome::Missing),
    };
    if let LoadOutcome::Corrupt { .. } = outcome {
        logging::warn("config", "corrupt_reset_to_defaults");
    }
    let i18n = I18n::new(cfg.general.language);
    // S-06: ilk pencereden önce; sonradan kurulan pencereler de aynı ayarı alır.
    ng_platform::window::set_hide_from_capture(cfg.general.hide_from_capture);

    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(_) => {
            logging::error("app", "event_loop_create_failed");
            return;
        }
    };
    let bus = EventBus::new(Box::new(event_loop.waker()));
    let host = Rc::new(RefCell::new(ModuleHost::new(bus.sender())));
    // Medya (M-01..M-05): SMTC iş parçacığı; içerik sunum olaylarıyla notch'a gider.
    if !fake_media {
        host.borrow_mut()
            .register(Box::new(ng_mod_media::MediaModule::new()));
    }
    #[cfg(feature = "dev")]
    if fake_media {
        host.borrow_mut()
            .register(Box::new(dev::FakeVolume::default()));
    }
    // Sözler (M-06, ADR 0013): istek yalnızca notch sözleri gösterirken gider.
    if fake_lyrics.is_none() {
        host.borrow_mut()
            .register(Box::new(ng_mod_lyrics::LyricsModule::new()));
    }
    // Güncelleme (S-09, ADR 0018): anahtarsız derlemede kaydedilmez.
    if let Some(mut s) = updater.clone() {
        s.auto = cfg.update.check;
        host.borrow_mut()
            .register(Box::new(ng_mod_update::UpdateModule::new(s)));
    }
    host.borrow_mut().start_all();

    // Notch hatası notch'u durdurur, uygulamayı değil (NF-06).
    let mut notch = match catch_unwind(AssertUnwindSafe(|| {
        Notch::new(
            &cfg.notch,
            &cfg.media,
            &cfg.lyrics,
            Texts::from_i18n(&i18n),
            bus.sender(),
            &event_loop,
            dev,
        )
    })) {
        Ok(Ok(n)) => Some(n),
        Ok(Err(kind)) => {
            logging::error("notch", kind);
            None
        }
        Err(_) => {
            logging::error("notch", "panic_in_start");
            None
        }
    };
    // Tepsi simgesi (T-24) notch'a değil uygulamaya aittir: notch dursa da çıkış çalışır.
    let mut tray = TrayIcon::new(&event_loop, &i18n.t("app-name"), ng_notch::tray_image);
    let exit_label = i18n.t("tray-exit");
    if notch.is_none() {
        tray.set_fallback_exit(&exit_label);
    }
    if ng_platform::window::take_hide_from_capture_failure() {
        logging::warn("capture", "hide_failed");
    }
    logging::info("app", "started");
    #[cfg(feature = "dev")]
    if fake_media {
        let view = dev::fake_media();
        let track = ng_core::TrackKey::of_view(&view);
        let _ = bus.sender().send(Event::Present {
            module: ng_mod_media::ID,
            class: ng_core::PriorityClass::Media,
            view: Box::new(view),
        });
        if let (Some(track), Some(state)) = (track, fake_lyrics) {
            let _ = bus.sender().send(Event::Lyrics {
                track,
                state: Box::new(state),
            });
        }
    }

    let tx = bus.sender();
    let loop_host = Rc::clone(&host);
    let restart = Rc::new(Cell::new(false));
    let loop_restart = Rc::clone(&restart);
    let code = event_loop.run(move |signal| {
        match signal {
            Signal::EndSession => return Control::Quit,
            // Modül zamanlayıcıları (TimerRegistry) olay olarak modüllere gider (ADR 0008).
            Signal::Timer(id) if id < APP_TIMER_BASE => {
                let _ = tx.send(Event::TimerFired(TimerId(id)));
            }
            Signal::Timer(id) => with_notch(&mut notch, |n| {
                n.on_timer(id);
            }),
            Signal::Hotkey(id) => with_notch(&mut notch, |n| n.on_hotkey(id)),
            Signal::Shell(ev) => with_notch(&mut notch, |n| n.on_shell(ev)),
            Signal::Events => with_notch(&mut notch, Notch::pump),
            Signal::Tray(TrayEvent::Refresh) => tray.refresh(),
            Signal::Tray(TrayEvent::Exit) => return Control::Quit,
            Signal::Tray(TrayEvent::Menu { x, y }) => {
                with_notch(&mut notch, |n| n.open_menu(x, y));
            }
        }
        if notch.is_none() {
            tray.set_fallback_exit(&exit_label);
        }
        let mut quit = false;
        bus.drain(|ev| {
            quit |= matches!(ev, Event::Shutdown | Event::RestartForUpdate);
            if ev == Event::RestartForUpdate {
                loop_restart.set(true);
            }
            if let Event::LookChanged { theme, tone, shape } = ev {
                cfg.notch.theme = theme;
                cfg.notch.tone = tone;
                cfg.notch.shape = shape;
                save_look(cfg_path.as_deref(), &cfg);
            }
            loop_host.borrow_mut().dispatch(&ev);
            with_notch(&mut notch, |n| n.on_event(&ev));
        });
        if ng_platform::window::take_hide_from_capture_failure() {
            logging::warn("capture", "hide_failed");
        }
        // Gizleme menüden ya da kısayoldan değişir; her sinyalden sonra bakılır.
        let hidden = notch.as_ref().is_some_and(Notch::is_dismissed);
        if tray.set_hidden(hidden) {
            logging::info(
                "app",
                if hidden {
                    "tray_light_off"
                } else {
                    "tray_light_on"
                },
            );
        }
        if quit {
            Control::Quit
        } else {
            Control::Continue
        }
    });

    host.borrow_mut().shutdown_all();
    logging::info("app", "stopped");
    if restart.get()
        && let Some(s) = &updater
    {
        // Uygulanamazsa eski sürüm geri açılır: kullanıcı uygulamasız kalmasın.
        update::apply(s);
        drop(instance);
        update::relaunch(s);
    }
    std::process::exit(code);
}

/// Panik mesajı ve konumu kişisel veri içerebileceği için yalnızca sabit bir tür yazılır.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|_info| {
        logging::error("app", "panic");
    }));
}
