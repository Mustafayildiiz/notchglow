// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow uygulama kabuğu.
//!
//! Modülleri ve notch'u bağlar, tek UI iş parçacığında olay güdümlü döngüyü çalıştırır.
//! Bu crate `unsafe` içermez; platform çağrıları `ng-platform` üzerinden yapılır.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(feature = "dev")]
mod dev;
mod settings;
mod update;

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ng_core::config::{self, ConfigFile, LoadOutcome, Reread};
use ng_core::i18n::I18n;
use ng_core::timer::TimerId;
use ng_core::{
    Command, Event, EventBus, EventSender, ModuleHost, PomodoroCommand, SettingChange,
    SystemSignal, UpdateCommand, logging,
};
use ng_notch::{DevOptions, Notch, Texts};
use ng_platform::event_loop::{APP_TIMER_BASE, Control, EventLoop, Signal};
use ng_platform::single_instance::SingleInstance;
use ng_platform::tray::{TrayEvent, TrayIcon};
use ng_platform::watch::DirWatch;
use ng_settings::Tab;
use settings::Settings;

const INSTANCE_LOCK: &str = "Local\\NotchGlow.SingleInstance";

/// Geliştirici seçenekleri yalnızca `dev` özelliğiyle derlenir (ölçüm ve görsel
/// karşılaştırma); üründe yapılandırma her zaman `%APPDATA%\NotchGlow`'dan okunur.
/// Dördüncü değer: sahte söz durumu (`--fake-lyrics`); varsa söz modülü kaydedilmez.
/// Beşinci: açılışta Pomodoro'ya gönderilecek komutlar (`--pomodoro`). Altıncı: medya
/// modülü kaydedilmesin (`--no-media`).
fn dev_args() -> (
    Option<PathBuf>,
    DevOptions,
    bool,
    Option<ng_core::LyricsState>,
    Vec<PomodoroCommand>,
    bool,
) {
    #[cfg(feature = "dev")]
    {
        let d = dev::parse(std::env::args().skip(1));
        (
            d.config,
            d.notch,
            d.fake_media,
            d.fake_lyrics,
            d.pomodoro,
            d.no_media,
        )
    }
    #[cfg(not(feature = "dev"))]
    {
        (None, DevOptions::default(), false, None, Vec::new(), false)
    }
}

/// Menüden seçilen görünümü yazar. Dosya yazımdan önce okunduğu için elle yapılmış başka
/// değişiklikler de dönen ayardadır. Yazılamazsa `None`: seçim bu oturumda geçerli kalır.
fn save_look(file: &mut ConfigFile, cfg: &config::Config) -> Option<config::Config> {
    let n = &cfg.notch;
    let (theme, tone, shape) = (n.theme, n.tone, n.shape);
    let written = file.update(cfg, |c| {
        c.notch.theme = theme;
        c.notch.tone = tone;
        c.notch.shape = shape;
    });
    match written {
        Ok(Some(c)) => {
            logging::info("config", "look_saved");
            Some(c)
        }
        Ok(None) => {
            logging::warn("config", "newer_schema_not_written");
            None
        }
        Err(_) => {
            logging::warn("config", "save_failed");
            None
        }
    }
}

/// Ayar penceresinden gelen tek alanlık değişikliği yazar ve uygulanmış ayarı döndürür.
/// Yazılamazsa değişiklik bu oturumda geçerli kalır (menüdeki görünüm seçimiyle aynı).
fn apply_setting(
    file: Option<&mut ConfigFile>,
    base: &config::Config,
    change: &SettingChange,
) -> config::Config {
    if let Some(f) = file {
        match f.update(base, |c| change.apply(c)) {
            Ok(Some(c)) => {
                logging::info("config", "setting_saved");
                return c;
            }
            Ok(None) => logging::warn("config", "newer_schema_not_written"),
            Err(_) => logging::warn("config", "save_failed"),
        }
    }
    let mut c = base.clone();
    change.apply(&mut c);
    c
}

/// `--settings`: ayarlar penceresi açılışta açık (yalnızca `dev` derlemesi).
fn dev_settings() -> Option<Option<Tab>> {
    #[cfg(feature = "dev")]
    {
        dev::parse(std::env::args().skip(1)).settings
    }
    #[cfg(not(feature = "dev"))]
    {
        None
    }
}

/// Dışarıdan değişen ayar dosyasını okur. Çözümlenemezse eski ayar kalır.
fn reread(file: &mut ConfigFile) -> Option<config::Config> {
    match file.reread() {
        Reread::Changed(c) => Some(*c),
        Reread::Unchanged => None,
        Reread::Invalid => {
            logging::warn("config", "reload_invalid");
            None
        }
    }
}

/// Ayar klasörünü izler; her değişiklik [`Event::ConfigChanged`] olur (V-04).
fn watch_config(file: &ConfigFile, events: EventSender) -> Option<DirWatch> {
    let dir = match file.path().parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let watch = DirWatch::new(dir, move || {
        // Alıcı kapanmışsa uygulama kapanıyordur.
        let _ = events.send(Event::ConfigChanged);
    });
    if watch.is_none() {
        logging::warn("config", "watch_failed");
    }
    watch
}

/// Notch pencerelerinin yeniden kurulmasını gerektiren bir ayar mı değişti? Güncelleme
/// ayarı yalnızca modülü ilgilendirir.
fn rebuilds_notch(old: &config::Config, new: &config::Config) -> bool {
    old.general != new.general
        || old.notch != new.notch
        || old.media != new.media
        || old.lyrics != new.lyrics
        || old.custom != new.custom
}

/// Ekranda kullanılacak yapılandırma: "Windows vurgusunu izle" açıksa vurgu rengi Windows'un
/// rengidir (S-02). Dosyaya yazılan yapılandırma değişmez.
fn shown(cfg: &config::Config, win: WinEnv) -> config::Config {
    let mut c = cfg.clone();
    if c.custom.follow_windows {
        c.custom.accent = win.accent;
    }
    // Windows Yüksek Kontrast açıksa tema otomatik Yüksek Kontrast'tır (V-08); seçilen tema
    // dosyada korunur. Windows animasyonları kapalıysa hareket azaltılır.
    if win.contrast {
        c.notch.theme = config::ThemeChoice::YuksekKontrast;
    }
    if !win.animations {
        c.custom.reduce_motion = true;
    }
    c
}

/// Windows'tan okunan, ayar dosyasına yazılmayan ortam (S-02, V-08).
#[derive(Debug, Clone, Copy)]
struct WinEnv {
    accent: Option<[u8; 3]>,
    contrast: bool,
    animations: bool,
}

impl WinEnv {
    fn read() -> Self {
        Self {
            accent: ng_render::backdrop::windows_accent(),
            contrast: ng_platform::a11y::high_contrast(),
            animations: ng_platform::a11y::animations(),
        }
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

fn with_taskbar(
    taskbar: &mut Option<ng_taskbar::Taskbar>,
    f: impl FnOnce(&mut ng_taskbar::Taskbar),
) {
    let Some(tb) = taskbar.as_mut() else { return };
    if catch_unwind(AssertUnwindSafe(|| f(tb))).is_err() {
        logging::error("taskbar", "panic_disabled");
        *taskbar = None;
        ng_platform::taskbar::restore_if_hidden();
    }
}

/// `dev` derlemesi `--config` ile ayrı kilit kullanır: deneme, kullanıcının çalışan
/// NotchGlow'unu kapatmadan açılabilir.
fn instance_lock() -> &'static str {
    #[cfg(feature = "dev")]
    if dev::parse(std::env::args().skip(1)).config.is_some() {
        return r"Local\NotchGlow.Dev.SingleInstance";
    }
    INSTANCE_LOCK
}

fn parse_hook_source() -> ng_mod_agent::HookSource {
    let mut args = std::env::args().skip(2);
    while let Some(arg) = args.next() {
        if arg == "--source"
            && let Some(val) = args.next()
        {
            return match val.as_str() {
                "codex" => ng_mod_agent::HookSource::Codex,
                "claude" | "claude-code" => ng_mod_agent::HookSource::Claude,
                "antigravity" => ng_mod_agent::HookSource::Antigravity,
                _ => ng_mod_agent::HookSource::Auto,
            };
        }
    }
    ng_mod_agent::HookSource::Auto
}

fn main() {
    // Acil görev çubuğu kurtarma komutu (Spike 04, T-14): kilit beklemeden Windows çubuklarını gösterir.
    if std::env::args().nth(1).as_deref() == Some("--restore-taskbar") {
        let _ = ng_platform::taskbar::restore_taskbar_cli();
        return;
    }
    // Agent hook'u (ADR 0033, 0039, 0043): girdiyi kanala iletip çıkar; pencere, kilit ve günlük yok.
    // `--agent-hook-dev` geliştirme örneğinin kanalına yazar; `--source` kaynağı açıkça belirtir.
    if let Some(arg) = std::env::args().nth(1)
        && (arg == "--agent-hook" || arg == "--agent-hook-dev")
    {
        let output = ng_mod_agent::run_hook_with(
            std::io::stdin().lock(),
            arg == "--agent-hook-dev",
            parse_hook_source(),
        );
        if let Some(text) = output {
            use std::io::Write;
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        return;
    }
    // Codex `config.toml` `notify` komutu (JSON argüman veya stdin; ADR 0043).
    if let Some(arg) = std::env::args().nth(1)
        && (arg == "--codex-notify" || arg == "--codex-notify-dev")
    {
        let dev = arg == "--codex-notify-dev";
        if let Some(payload) = std::env::args().nth(2) {
            ng_mod_agent::run_codex_notify(&payload, dev);
        } else {
            let _ = ng_mod_agent::run_hook_with(
                std::io::stdin().lock(),
                dev,
                ng_mod_agent::HookSource::Codex,
            );
        }
        return;
    }
    // Claude'un çoktan seçmeli sorusu (ADR 0035): notch'ta seçilirse yanıt hook çıktısıdır.
    if let Some(arg) = std::env::args().nth(1)
        && (arg == "--agent-ask" || arg == "--agent-ask-dev")
    {
        let output = ng_mod_agent::run_question(std::io::stdin().lock(), arg == "--agent-ask-dev");
        if let Some(text) = output {
            use std::io::Write;
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        return;
    }
    // Bitince yanıtlama (ADR 0037, 0043): `Stop` hook'u; notch'ta yazılan yanıt hook çıktısıdır.
    if let Some(arg) = std::env::args().nth(1)
        && (arg == "--agent-reply" || arg == "--agent-reply-dev")
    {
        let output = ng_mod_agent::run_reply_with(
            std::io::stdin().lock(),
            arg == "--agent-reply-dev",
            parse_hook_source(),
        );
        if let Some(text) = output {
            use std::io::Write;
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        return;
    }
    let Some(instance) = SingleInstance::acquire(instance_lock()) else {
        return;
    };

    ng_platform::dpi::enable_per_monitor_v2();

    let (cfg_override, dev, fake_media, fake_lyrics, pomodoro_start, no_media) = dev_args();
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
    // Geliştirici yapılandırmasıyla çalışırken seans kaydı da onun yanındadır: ölçüm ve
    // deneme kullanıcının seansına dokunmaz.
    let pomodoro_record = cfg_override
        .as_ref()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .or_else(config::local_dir)
        .map(|d| d.join(ng_mod_pomodoro::store::FILE_NAME));
    let shelf_path = cfg_override
        .as_ref()
        .and_then(|p| p.parent().map(|d| d.join("shelf.toml")))
        .or_else(|| app_dir.as_ref().map(|d| d.join("shelf.toml")));
    let clip_cache_dir = cfg_override
        .as_ref()
        .and_then(|p| p.parent().map(|d| d.join("clips")))
        .or_else(|| config::local_dir().map(|d| d.join("cache").join("clips")));
    let custom_config = cfg_override.is_some();
    let cfg_path = cfg_override.or_else(|| app_dir.map(|d| d.join(config::FILE_NAME)));

    let (mut cfg_file, mut cfg, outcome) = match cfg_path {
        Some(p) => {
            let (file, cfg, outcome) = ConfigFile::open(p);
            (Some(file), cfg, outcome)
        }
        None => (None, config::Config::default(), LoadOutcome::Missing),
    };
    if let LoadOutcome::Corrupt { .. } = outcome {
        logging::warn("config", "corrupt_reset_to_defaults");
    }
    let mut i18n = I18n::new(cfg.general.language);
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
    if !fake_media && !no_media {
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
    // Pomodoro (P-01..P-04, ADR 0020).
    host.borrow_mut()
        .register(Box::new(ng_mod_pomodoro::PomodoroModule::new(
            ng_mod_pomodoro::Settings {
                path: pomodoro_record,
                sound: cfg.pomodoro.sound,
            },
        )));
    // Takvim (C-01..C-05, ADR 0029): adres yoksa modül hiçbir şey yapmaz.
    {
        let mut s = ng_mod_calendar::Settings::product(
            cfg.calendar.sources.iter().map(|c| c.url.clone()).collect(),
        );
        s.interval = std::time::Duration::from_secs(u64::from(cfg.calendar.refresh_minutes) * 60);
        // Yalnızca geliştirme sürümü: yerel düz `http://` sunucudan takvim okunabilir.
        s.allow_http = cfg!(feature = "dev");
        host.borrow_mut()
            .register(Box::new(ng_mod_calendar::CalendarModule::new(s)));
    }
    // Agent (A-01, A-04, ADR 0031): yalnızca bu kullanıcıya açık yerel kanal.
    if let Some(name) = ng_mod_agent::pipe_name(instance_lock() != INSTANCE_LOCK) {
        host.borrow_mut()
            .register(Box::new(ng_mod_agent::AgentModule::new(
                name,
                cfg.agent.reply_on_done,
            )));
    }
    // Raf ve Pano (R-01..R-04, 8.1 #15).
    host.borrow_mut()
        .register(Box::new(ng_mod_shelf::ShelfModule::new(
            ng_mod_shelf::Settings {
                shelf_path,
                clip_cache_dir,
                limit: cfg.shelf.limit,
                skip_passwords: cfg.shelf.skip_passwords,
                save_images: cfg.shelf.save_images,
            },
        )));
    // Ekran görüntüsü aracı (`X-10`).
    host.borrow_mut()
        .register(Box::new(ng_mod_shelf::ToolsModule::new(
            ng_mod_shelf::ToolsSettings {
                save_dir: ng_platform::capture::screenshots_dir(),
                video_dir: ng_platform::capture::videos_dir(),
                config: cfg.screenshot.clone(),
            },
        )));
    // Uygulama bildirimleri (`U-01..U-04`).
    host.borrow_mut()
        .register(Box::new(ng_mod_notify::NotifyModule::new(
            ng_mod_notify::Settings {
                disabled_apps: cfg.notifications.disabled_apps.clone(),
            },
        )));
    // Güncelleme (S-09, ADR 0018): anahtarsız derlemede kaydedilmez.
    if let Some(mut s) = updater.clone() {
        s.auto = cfg.update.check;
        s.beta = cfg.update.beta;
        host.borrow_mut()
            .register(Box::new(ng_mod_update::UpdateModule::new(s)));
    }
    host.borrow_mut().start_all();

    let mut win = WinEnv::read();
    // Notch hatası notch'u durdurur, uygulamayı değil (NF-06).
    let mut notch = match catch_unwind(AssertUnwindSafe(|| {
        Notch::new(
            &shown(&cfg, win),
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
    let mut exit_label = i18n.t("tray-exit");
    let waker = event_loop.waker();
    let mut settings = Settings::new(
        updater.is_some(),
        cfg_file.as_ref().map(|f| f.path()),
        custom_config,
    );
    settings.refresh_autostart();
    if let Some(tab) = dev_settings() {
        settings.open(&cfg, waker, tab);
    } else if !cfg.general.first_run_done {
        settings.open_wizard(&shown(&cfg, win), waker);
    }
    if notch.is_none() {
        tray.set_fallback_exit(&exit_label);
    }
    if ng_platform::window::take_hide_from_capture_failure() {
        logging::warn("capture", "hide_failed");
    }
    logging::info("app", "started");
    for c in pomodoro_start {
        let _ = bus.sender().send(Event::Command {
            module: ng_mod_pomodoro::ID,
            command: Command::Pomodoro(c),
        });
    }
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

    // Ayar dosyası elle ya da (sonra) ayar penceresinden değişince canlı uygulanır (V-04).
    let _watch = cfg_file
        .as_ref()
        .and_then(|f| watch_config(f, bus.sender()));
    // Sistem olayları (E-01..E-12, ADR 0041): başlangıç değerleri olay üretmez.
    let mut system = ng_mod_system::SystemTracker::new(
        cfg.system_events,
        ng_mod_system::Texts::from_i18n(&i18n),
    );
    let _ = system.on_battery(ng_platform::power::battery());
    let _ = system.on_monitors(ng_platform::monitor::all().len());
    let _power_settings = event_loop.register_power_settings();
    let lock_watch = event_loop.locks();
    lock_watch.set(cfg.system_events.locks);
    let tx = bus.sender();
    // Windows vurgu rengi değişince olay gelir (S-02); dinleyici uygulama boyunca yaşar.
    let accent_tx = bus.sender();
    let accent_watch = ng_render::backdrop::AccentWatch::new(move || {
        let _ = accent_tx.send(Event::AccentChanged);
    })
    .ok();
    let audio_tx = bus.sender();
    let audio_watch = ng_platform::audio_watch::AudioWatch::start(move |c| {
        let sig = match c {
            ng_platform::audio_watch::AudioChange::Volume { percent, muted } => {
                SystemSignal::Volume { percent, muted }
            }
            ng_platform::audio_watch::AudioChange::Mic { muted } => SystemSignal::Mic { muted },
            ng_platform::audio_watch::AudioChange::OutputDevice { name } => {
                SystemSignal::OutputDevice { name }
            }
        };
        let _ = audio_tx.send(Event::System(sig));
    });
    let brightness = ng_platform::brightness::BrightnessController::start();
    let wifi_tx = bus.sender();
    let _wifi_watch = ng_platform::wifi::WifiWatch::start(move |connected, ssid| {
        let _ = wifi_tx.send(Event::System(SystemSignal::Wifi { connected, ssid }));
    });
    let radio_tx = bus.sender();
    let _radio_watch = ng_platform::radio::RadioWatch::start(move |ev| {
        let sig = match ev {
            ng_platform::radio::RadioEvent::Bluetooth(on) => SystemSignal::BluetoothRadio(on),
            ng_platform::radio::RadioEvent::AllOff(off) => SystemSignal::RadiosOff(off),
        };
        let _ = radio_tx.send(Event::System(sig));
    });
    let bt_tx = bus.sender();
    let _bt_watch = ng_platform::bluetooth::BluetoothWatch::start(move |ev| {
        let _ = bt_tx.send(Event::System(SystemSignal::BluetoothDevice {
            name: ev.name,
            audio: ev.audio,
            connected: ev.connected,
            battery: ev.battery,
        }));
    });
    let privacy_tx = bus.sender();
    let _privacy_watch = ng_platform::privacy::PrivacyWatch::start(move |state| {
        let _ = privacy_tx.send(Event::Privacy(state));
    });
    let loop_host = Rc::clone(&host);
    let mut taskbar = Some(ng_taskbar::Taskbar::new(
        shown(&cfg, win),
        event_loop.timers(),
        event_loop.waker(),
        event_loop.hotkeys(),
        bus.sender(),
        ng_taskbar::TaskbarTexts::from_i18n(&i18n),
    ));
    let restart = Rc::new(Cell::new(false));
    let loop_restart = Rc::clone(&restart);
    let code = event_loop.run(move |signal| {
        match signal {
            // Oturum kapanırken süreç bu iletiden hemen sonra bitirilebilir: modüller
            // (süren seansın kaydı) burada kapatılır.
            Signal::EndSession => {
                taskbar = None;
                ng_platform::taskbar::restore_if_hidden();
                loop_host.borrow_mut().shutdown_all();
                return Control::Quit;
            }
            // Modül zamanlayıcıları (TimerRegistry) olay olarak modüllere gider (ADR 0008).
            Signal::Timer(id) if id < APP_TIMER_BASE => {
                let _ = tx.send(Event::TimerFired(TimerId(id)));
            }
            Signal::Timer(id) if id >= ng_taskbar::TIMER_BASE => {
                with_taskbar(&mut taskbar, |tb| tb.on_timer(id));
            }
            Signal::Timer(id) => with_notch(&mut notch, |n| {
                n.on_timer(id);
            }),
            Signal::Hotkey(id) => {
                if id == ng_taskbar::HOTKEY_SNAP {
                    with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_snap_hotkey);
                } else {
                    with_notch(&mut notch, |n| n.on_hotkey(id));
                }
            }
            Signal::Accessibility => {
                let _ = tx.send(Event::AccessibilityChanged);
            }
            Signal::Suspend => system.on_away(std::time::Instant::now()),
            Signal::SessionLock => system.on_away(std::time::Instant::now()),
            Signal::Resume => {
                with_notch(&mut notch, Notch::on_resume);
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_resume);
                let t = ng_platform::clock::now();
                let clock = format!("{:02}:{:02}", t.hour, t.minute);
                if let Some(v) = system.on_welcome(std::time::Instant::now(), &clock) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::SessionUnlock => {
                let t = ng_platform::clock::now();
                let clock = format!("{:02}:{:02}", t.hour, t.minute);
                if let Some(v) = system.on_welcome(std::time::Instant::now(), &clock) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::PowerStatus => {
                with_notch(&mut notch, Notch::on_power_change);
                for v in system.on_battery(ng_platform::power::battery()) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::PowerMode(mode) => {
                if let Some(v) = system.on_power_mode(mode) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::LockChanged(key, on) => {
                if let Some(v) = system.on_lock(key, on) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::DisplayChanged => {
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_display_change);
                let count = ng_platform::monitor::all().len();
                if let Some(v) = system.on_monitors(count) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::Brightness(pct) => {
                with_taskbar(&mut taskbar, |tb| tb.set_brightness(pct));
                if let Some(v) = system.on_brightness(pct) {
                    let _ = tx.send(Event::Pulse {
                        module: ng_mod_system::ID,
                        view: Box::new(v),
                    });
                }
            }
            Signal::Shell(ev) => {
                with_notch(&mut notch, |n| n.on_shell(ev));
                with_taskbar(&mut taskbar, |tb| tb.on_shell(ev));
            }
            Signal::Events => {
                with_notch(&mut notch, Notch::pump);
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::pump);
                settings.pump(&shown(&cfg, win), &loop_host, &tx);
            }
            Signal::Tray(TrayEvent::Refresh) => tray.refresh(),
            Signal::Tray(TrayEvent::Exit) => {
                taskbar = None;
                return Control::Quit;
            }
            Signal::Tray(TrayEvent::Menu { x, y }) => {
                with_notch(&mut notch, |n| n.open_menu(x, y));
            }
            Signal::ClipboardUpdate => {
                let _ = tx.send(Event::ClipboardUpdate);
            }
            Signal::TaskbarCreated => {
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_taskbar_created);
            }
            Signal::TaskbarWindows => {
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_windows_changed);
            }
            Signal::TaskbarTrayShown => {
                with_taskbar(&mut taskbar, ng_taskbar::Taskbar::on_tray_shown);
            }
        }
        if notch.is_none() {
            tray.set_fallback_exit(&exit_label);
        }
        let mut quit = false;
        // Boşaltma sırasında toplanır, sonra bir kez uygulanır.
        let mut next = None;
        let mut open_settings = None;
        let mut accent_changed = false;
        let mut a11y_changed = false;
        bus.drain(|ev| {
            quit |= matches!(ev, Event::Shutdown | Event::RestartForUpdate);
            if ev == Event::RestartForUpdate {
                loop_restart.set(true);
            }
            if let Event::LookChanged { theme, tone, shape } = ev {
                cfg.notch.theme = theme;
                cfg.notch.tone = tone;
                cfg.notch.shape = shape;
                if let Some(f) = cfg_file.as_mut() {
                    next = save_look(f, &cfg).or(next.take());
                }
            }
            match &ev {
                Event::OpenSettings => open_settings = Some(None),
                Event::AccentChanged => {
                    win.accent = accent_watch.as_ref().and_then(|w| w.accent());
                    accent_changed = true;
                }
                Event::AccessibilityChanged => {
                    win = WinEnv {
                        accent: win.accent,
                        ..WinEnv::read()
                    };
                    a11y_changed = true;
                    logging::info(
                        "a11y",
                        if win.contrast {
                            "high_contrast_on"
                        } else if win.animations {
                            "changed"
                        } else {
                            "animations_off"
                        },
                    );
                }
                Event::HotkeyCapture(on) => {
                    with_notch(&mut notch, |n| n.hold_hotkeys(*on));
                    with_taskbar(&mut taskbar, |tb| tb.hold_hotkeys(*on));
                }
                Event::ScreenshotCountdown(None) => {
                    with_notch(&mut notch, |n| n.close_for_capture());
                }
                Event::Update(status) => settings.on_update(status, &shown(&cfg, win)),
                Event::CalendarStatus(st) => settings.on_calendar(st, &shown(&cfg, win)),
                Event::NotifyStatus {
                    access,
                    apps,
                    identity_msix_ready,
                } => settings.on_notify(*access, apps, *identity_msix_ready, &shown(&cfg, win)),
                Event::System(sig) => {
                    if let Some(v) = system.on_signal(sig) {
                        let pulse = Event::Pulse {
                            module: ng_mod_system::ID,
                            view: Box::new(v),
                        };
                        with_notch(&mut notch, |n| n.on_event(&pulse));
                    }
                }
                Event::Privacy(state) => {
                    if let Some(v) = system.on_privacy(state) {
                        let pulse = Event::Pulse {
                            module: ng_mod_system::ID,
                            view: Box::new(v),
                        };
                        with_notch(&mut notch, |n| n.on_event(&pulse));
                    }
                }
                Event::SystemControl(ctrl) => match ctrl {
                    ng_core::SystemControl::SetVolume(pct) => {
                        if let Some(w) = &audio_watch {
                            w.set_volume(*pct);
                        }
                    }
                    ng_core::SystemControl::ToggleMute => {
                        if let Some(w) = &audio_watch {
                            w.toggle_mute();
                        }
                    }
                    ng_core::SystemControl::ToggleMicMute => {
                        if let Some(w) = &audio_watch {
                            w.toggle_mic_mute();
                        }
                    }
                    ng_core::SystemControl::SetBrightness(pct) => {
                        if let Some(b) = &brightness {
                            b.set(*pct);
                        }
                    }
                },
                Event::Setting(change) => {
                    let base = next.clone().unwrap_or_else(|| cfg.clone());
                    next = Some(apply_setting(cfg_file.as_mut(), &base, change));
                }
                _ => {}
            }
            if ev == Event::ConfigChanged
                && let Some(f) = cfg_file.as_mut()
            {
                next = reread(f).or(next.take());
            }
            loop_host.borrow_mut().dispatch(&ev);
            with_notch(&mut notch, |n| n.on_event(&ev));
            with_taskbar(&mut taskbar, |tb| tb.on_event(&ev));
        });
        let mut applied = false;
        if let Some(new) = next.filter(|c| *c != cfg) {
            applied = true;
            let old = std::mem::replace(&mut cfg, new);
            logging::info("config", "applied");
            if old.general.language != cfg.general.language {
                i18n = I18n::new(cfg.general.language);
                system.set_texts(ng_mod_system::Texts::from_i18n(&i18n));
                with_taskbar(&mut taskbar, |tb| {
                    tb.set_texts(ng_taskbar::TaskbarTexts::from_i18n(&i18n));
                });
                exit_label = i18n.t("tray-exit");
                if notch.is_none() {
                    tray.set_fallback_exit(&exit_label);
                }
            }
            // S-06: yeniden kurulan pencereler yeni ayarı alır.
            ng_platform::window::set_hide_from_capture(cfg.general.hide_from_capture);
            if old.update.check != cfg.update.check {
                loop_host.borrow_mut().dispatch(&Event::Command {
                    module: ng_mod_update::ID,
                    command: Command::Update(UpdateCommand::SetAuto(cfg.update.check)),
                });
            }
            if old.update.beta != cfg.update.beta {
                loop_host.borrow_mut().dispatch(&Event::Command {
                    module: ng_mod_update::ID,
                    command: Command::Update(UpdateCommand::SetBeta(cfg.update.beta)),
                });
            }
            if old.calendar != cfg.calendar {
                loop_host
                    .borrow_mut()
                    .dispatch(&Event::CalendarSetup(Box::new(ng_core::CalendarSetup {
                        urls: cfg.calendar.sources.iter().map(|c| c.url.clone()).collect(),
                        refresh: std::time::Duration::from_secs(
                            u64::from(cfg.calendar.refresh_minutes) * 60,
                        ),
                        auto_open: cfg.calendar.auto_open,
                    })));
            }
            if old.pomodoro.sound != cfg.pomodoro.sound {
                loop_host.borrow_mut().dispatch(&Event::Command {
                    module: ng_mod_pomodoro::ID,
                    command: Command::Pomodoro(PomodoroCommand::SetSound(cfg.pomodoro.sound)),
                });
            }
            if old.agent != cfg.agent {
                loop_host.borrow_mut().dispatch(&Event::Command {
                    module: ng_mod_agent::module::ID,
                    command: Command::Agent(ng_core::AgentCommand::SetReply(
                        cfg.agent.reply_on_done,
                    )),
                });
            }
            if old.shelf != cfg.shelf {
                loop_host.borrow_mut().dispatch(&Event::ShelfSetup {
                    limit: cfg.shelf.limit,
                    skip_passwords: cfg.shelf.skip_passwords,
                    save_images: cfg.shelf.save_images,
                });
            }
            if old.notifications != cfg.notifications {
                loop_host.borrow_mut().dispatch(&Event::NotifySetup {
                    disabled_apps: cfg.notifications.disabled_apps.clone(),
                });
            }
            if old.focus != cfg.focus {
                with_notch(&mut notch, |n| n.apply_focus(&cfg.focus));
            }
            if old.screenshot != cfg.screenshot {
                with_notch(&mut notch, |n| n.apply_screenshot(&cfg.screenshot));
                loop_host.borrow_mut().dispatch(&Event::ScreenshotSetup {
                    kind: cfg.screenshot.kind,
                    screenshot_mode: cfg.screenshot.screenshot_mode,
                    record_mode: cfg.screenshot.record_mode,
                    delay_secs: cfg.screenshot.delay_secs,
                    include_cursor: cfg.screenshot.include_cursor,
                });
            }
            if old.system_events != cfg.system_events {
                system.set_config(cfg.system_events);
                lock_watch.set(cfg.system_events.locks);
                with_notch(&mut notch, |n| {
                    n.set_system_duration(cfg.system_events.duration_ms)
                });
            }
            if old.taskbar != cfg.taskbar {
                with_notch(&mut notch, |n| n.set_taskbar_on(cfg.taskbar.enabled));
                let c = shown(&cfg, win);
                with_taskbar(&mut taskbar, |tb| tb.apply_config(&c));
            } else if rebuilds_notch(&old, &cfg) {
                let c = shown(&cfg, win);
                with_taskbar(&mut taskbar, |tb| tb.apply_config(&c));
            }
            if rebuilds_notch(&old, &cfg) {
                with_notch(&mut notch, |n| {
                    n.apply_config(
                        &cfg.notch,
                        &cfg.media,
                        &cfg.lyrics,
                        &shown(&cfg, win).custom,
                        Texts::from_i18n(&i18n),
                    );
                });
            }
            // Kısayol kaydı yukarıda yenilendi; pencere çakışma durumunu bundan sonra okur.
            settings.push(
                &shown(&cfg, win),
                old.general.language != cfg.general.language,
            );
        }
        // Yapılandırma aynı kaldı ama Windows vurgusu değişti (S-02).
        if (a11y_changed || accent_changed && cfg.custom.follow_windows) && !applied {
            let c = shown(&cfg, win);
            with_taskbar(&mut taskbar, |tb| tb.apply_config(&c));
            with_notch(&mut notch, |n| {
                n.apply_config(
                    &c.notch,
                    &c.media,
                    &c.lyrics,
                    &c.custom,
                    Texts::from_i18n(&i18n),
                );
            });
            settings.push(&c, false);
        }
        if let Some(tab) = open_settings {
            settings.open(&shown(&cfg, win), waker, tab);
        }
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
            taskbar = None;
            Control::Quit
        } else {
            Control::Continue
        }
    });

    host.borrow_mut().shutdown_all();
    ng_platform::taskbar::restore_if_hidden();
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
        ng_platform::taskbar::restore_if_hidden();
        logging::error("app", "panic");
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(contrast: bool, animations: bool) -> WinEnv {
        WinEnv {
            accent: Some([1, 2, 3]),
            contrast,
            animations,
        }
    }

    #[test]
    fn windows_environment_overrides_only_what_is_shown() {
        let cfg = config::Config::default();
        let plain = shown(&cfg, env(false, true));
        assert_eq!(plain.notch.theme, cfg.notch.theme);
        assert!(!plain.custom.reduce_motion);
        // Yüksek Kontrast: tema otomatik; dosyadaki ayar değişmez (V-08).
        let hc = shown(&cfg, env(true, true));
        assert_eq!(hc.notch.theme, config::ThemeChoice::YuksekKontrast);
        assert_ne!(cfg.notch.theme, config::ThemeChoice::YuksekKontrast);
        // Windows animasyonları kapalı: hareket azalır.
        assert!(shown(&cfg, env(false, false)).custom.reduce_motion);
        // Windows vurgusu yalnızca "izle" açıksa uygulanır (S-02).
        assert_eq!(plain.custom.accent, None);
        let mut follow = cfg.clone();
        follow.custom.follow_windows = true;
        assert_eq!(
            shown(&follow, env(false, true)).custom.accent,
            Some([1, 2, 3])
        );
    }
}
