// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ayarlar penceresinin uygulama tarafı (S-01..S-05): açma, durum besleme ve pencerenin
//! istekleri. Pencere yalnızca açıkken vardır (S-04); kapanınca GPU kaynakları da gider.
//! Ayar yazımı burada değil, `main`'deki tek yoldadır (ADR 0019).

use std::path::{Path, PathBuf};

use ng_core::SettingChange;
use ng_core::config::Config;
use ng_core::hotkey::{self, HotkeySlot};
use ng_core::i18n::I18n;
use ng_core::saved_theme::{MAX_FILE, SavedTheme, clean_name};
use ng_core::{
    Command, Event, EventSender, ModuleHost, NotifyAccess, NotifyApp, NotifyCommand, UpdateCommand,
    UpdateStatus, logging,
};
use ng_platform::autostart::Entry;
use ng_platform::event_loop::HwndWaker;
use ng_settings::{Request, SettingsWindow, State, Tab};

/// Run anahtarındaki değer adı.
const RUN_NAME: &str = "NotchGlow";

/// Ayarlar penceresinin uygulamadaki durumu.
pub struct Settings {
    win: Option<SettingsWindow>,
    /// Son bilinen güncelleme durumu; pencere açılınca gösterilir. `None`: özellik yok.
    update: Option<UpdateStatus>,
    /// Takvim bağlantılarının son durumu.
    calendar: Vec<ng_core::CalendarSourceStatus>,
    /// Uygulama bildirimlerinin son durumu (`U-01..U-04`).
    notify_access: NotifyAccess,
    notify_apps: Vec<NotifyApp>,
    notify_identity_msix_ready: bool,
    config_path: Option<PathBuf>,
    /// Geliştirme derlemesi ya da başka ayar dosyası: kayıt defterine dokunulmaz.
    autostart: bool,
    /// Açık bir iletişim kutusu varken ikincisi açılmaz.
    dialog_open: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Pencere kısayol yakalıyor: kapanırken kısayollar geri verilir.
    capturing: bool,
}

impl Settings {
    pub fn new(has_update: bool, config_path: Option<&Path>, custom_config: bool) -> Self {
        Self {
            win: None,
            update: has_update.then_some(UpdateStatus::Idle),
            calendar: Vec::new(),
            notify_access: NotifyAccess::NoIdentity,
            notify_apps: Vec::new(),
            notify_identity_msix_ready: false,
            config_path: config_path.map(Path::to_path_buf),
            autostart: !cfg!(feature = "dev") && !custom_config,
            dialog_open: std::sync::Arc::default(),
            capturing: false,
        }
    }

    /// Açılışta: kayıtlı girdinin yolu bu exe'yi göstersin (taşınmış ya da güncellenmiş olabilir).
    /// Girdi yoksa oluşturulmaz.
    pub fn refresh_autostart(&self) {
        if !self.autostart {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            Entry::run(RUN_NAME).refresh(&exe);
        }
    }

    pub fn on_update(&mut self, status: &UpdateStatus, cfg: &Config) {
        self.update = Some(status.clone());
        self.push(cfg, false);
    }

    pub fn on_calendar(&mut self, status: &[ng_core::CalendarSourceStatus], cfg: &Config) {
        self.calendar = status.to_vec();
        self.push(cfg, false);
    }

    pub fn on_notify(
        &mut self,
        access: NotifyAccess,
        apps: &[NotifyApp],
        identity_msix_ready: bool,
        cfg: &Config,
    ) {
        self.notify_access = access;
        self.notify_apps = apps.to_vec();
        self.notify_identity_msix_ready = identity_msix_ready;
        self.push(cfg, false);
    }

    fn state(&self, cfg: &Config) -> State {
        let version = env!("CARGO_PKG_VERSION");
        let (path, folder) = match &self.config_path {
            Some(p) => (
                p.display().to_string(),
                p.parent()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default(),
            ),
            None => (String::new(), String::new()),
        };
        State {
            config: cfg.clone(),
            autostart: self.autostart.then(|| Entry::run(RUN_NAME).enabled()),
            update: self.update.clone(),
            version: version.to_string(),
            prerelease: version.contains('-'),
            config_path: path,
            folder,
            apps: Vec::new(),
            screens: Vec::new(),
            notch_blocked: hotkey::blocked(HotkeySlot::Notch),
            focus_blocked: hotkey::blocked(HotkeySlot::Focus),
            screenshot_blocked: hotkey::blocked(HotkeySlot::Screenshot),
            snap_blocked: hotkey::blocked(HotkeySlot::SnapLayout),
            calendar: self.calendar.clone(),
            clip: None,
            notify_access: self.notify_access,
            notify_apps: self.notify_apps.clone(),
            notify_identity_msix_ready: self.notify_identity_msix_ready,
        }
    }

    /// Pencere açıksa durumunu yeniler (ayar dosyası değişti, dil değişti, güncelleme geldi).
    /// `language`: dil değişti, metinler yeniden kurulur.
    pub fn push(&mut self, cfg: &Config, language: bool) {
        let state = self.state(cfg);
        let look = ng_notch::layout::look_of(&cfg.notch, &cfg.custom);
        if let Some(w) = self.win.as_mut() {
            let i18n = language.then(|| I18n::new(cfg.general.language));
            w.set(look, i18n, |s| {
                s.config = state.config;
                s.autostart = state.autostart;
                s.update = state.update;
                s.notch_blocked = state.notch_blocked;
                s.focus_blocked = state.focus_blocked;
                s.screenshot_blocked = state.screenshot_blocked;
                s.snap_blocked = state.snap_blocked;
                s.calendar = state.calendar;
                s.notify_access = state.notify_access;
                s.notify_apps = state.notify_apps;
                s.notify_identity_msix_ready = state.notify_identity_msix_ready;
            });
        }
    }

    /// İlk açılış karşılamasını açar (S-07).
    pub fn open_wizard(&mut self, cfg: &Config, waker: HwndWaker) {
        if self.win.is_some() {
            return;
        }
        let Ok(gpu) = ng_render::Gpu::new() else {
            return;
        };
        let look = ng_notch::layout::look_of(&cfg.notch, &cfg.custom);
        match SettingsWindow::open_wizard(
            self.state(cfg),
            look,
            I18n::new(cfg.general.language),
            gpu,
            waker,
        ) {
            Ok(w) => {
                logging::info("settings", "wizard_opened");
                self.win = Some(w);
            }
            Err(kind) => logging::error("settings", kind),
        }
    }

    /// Pencereyi açar; açıksa öne getirir (`tab`: istenen sayfa).
    pub fn open(&mut self, cfg: &Config, waker: HwndWaker, tab: Option<Tab>) {
        if let Some(w) = self.win.as_mut() {
            w.show(tab);
            return;
        }
        let gpu = match ng_render::Gpu::new() {
            Ok(g) => g,
            Err(e) => {
                logging::error("settings", e.kind);
                return;
            }
        };
        let look = ng_notch::layout::look_of(&cfg.notch, &cfg.custom);
        match SettingsWindow::open(
            self.state(cfg),
            look,
            I18n::new(cfg.general.language),
            gpu,
            waker,
            tab.unwrap_or_default(),
        ) {
            Ok(w) => {
                logging::info("settings", "opened");
                self.win = Some(w);
            }
            Err(kind) => logging::error("settings", kind),
        }
    }

    /// Kipli iletişim kutusunu ayrı iş parçacığında çalıştırır; sonuç olay olarak döner.
    fn dialog(
        flag: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        tx: &EventSender,
        run: impl FnOnce(EventSender) + Send + 'static,
    ) {
        use std::sync::atomic::Ordering;
        if flag.swap(true, Ordering::AcqRel) {
            return;
        }
        let (open, tx) = (std::sync::Arc::clone(flag), tx.clone());
        let spawned = std::thread::Builder::new()
            .name("dialog".into())
            .spawn(move || {
                run(tx);
                open.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            flag.store(false, Ordering::Release);
            logging::warn("settings", "dialog_thread_failed");
        }
    }

    /// Pencerenin bekleyen girdisini işler; uygulamaya düşen işleri yapar.
    pub fn pump(&mut self, cfg: &Config, host: &std::cell::RefCell<ModuleHost>, tx: &EventSender) {
        let Some(win) = self.win.as_mut() else { return };
        let requests = win.pump();
        let mut close = false;
        let mut refresh = false;
        for r in requests {
            match r {
                Request::Close => close = true,
                Request::Change(c) => {
                    let _ = tx.send(Event::Setting(c));
                }
                Request::Autostart(on) => {
                    if self.autostart
                        && let Ok(exe) = std::env::current_exe()
                    {
                        if Entry::run(RUN_NAME).set(&exe, on).is_err() {
                            logging::warn("settings", "autostart_failed");
                        }
                        refresh = true;
                    }
                }
                Request::Update(cmd) => command(host, cmd),
                Request::Notify(cmd) => notify_command(host, cmd),
                Request::Restart => {
                    let _ = tx.send(Event::RestartForUpdate);
                }
                Request::PickColor => {
                    let (owner, from) =
                        (win.hwnd(), cfg.custom.accent.unwrap_or([0x7A, 0xB4, 0xFF]));
                    Self::dialog(&self.dialog_open, tx, move |tx| {
                        if let Some(c) = ng_platform::dialog::pick_color(owner, from) {
                            let _ = tx.send(Event::Setting(SettingChange::Accent(Some(c))));
                        }
                    });
                }
                Request::ImportTheme => {
                    let (owner, cfg) = (win.hwnd(), cfg.clone());
                    Self::dialog(&self.dialog_open, tx, move |tx| {
                        import_theme(owner, &cfg, &tx)
                    });
                }
                Request::KeyCapture(on) => {
                    self.capturing = on;
                    let _ = tx.send(Event::HotkeyCapture(on));
                }
                Request::ExportTheme => {
                    let (owner, cfg) = (win.hwnd(), cfg.clone());
                    Self::dialog(&self.dialog_open, tx, move |_| export_theme(owner, &cfg));
                }
            }
        }
        if close {
            // Pencere, D2D yüzeyi ve erişilebilirlik ağacı birlikte bırakılır (S-04).
            self.win = None;
            if std::mem::take(&mut self.capturing) {
                let _ = tx.send(Event::HotkeyCapture(false));
            }
            logging::info("settings", "closed");
        } else if refresh {
            self.push(cfg, false);
        }
    }
}

fn command(host: &std::cell::RefCell<ModuleHost>, cmd: UpdateCommand) {
    host.borrow_mut().dispatch(&Event::Command {
        module: ng_mod_update::ID,
        command: Command::Update(cmd),
    });
}

fn notify_command(host: &std::cell::RefCell<ModuleHost>, cmd: NotifyCommand) {
    host.borrow_mut().dispatch(&Event::Command {
        module: ng_mod_notify::ID,
        command: Command::Notify(cmd),
    });
}

/// Dosya iletişim kutularının metinleri seçili dildedir.
fn texts(cfg: &Config) -> I18n {
    I18n::new(cfg.general.language)
}

/// `.notchtheme` seçtirir, doğrular ve içe aktarır. Bozuk ya da büyük dosya sessizce
/// atlanır (NF-09); dosyanın içeriği kayıt dışına yazılmaz.
fn import_theme(owner: ng_platform::window::Hwnd, cfg: &Config, tx: &EventSender) {
    let t = texts(cfg);
    let Some(path) = ng_platform::dialog::open_file(
        owner,
        &t.t("settings-mytheme-import"),
        &t.t("settings-mytheme-filter"),
        "notchtheme",
    ) else {
        return;
    };
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_FILE as u64);
    let theme = small
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|text| SavedTheme::parse_file(&text));
    match theme {
        Some(theme) => {
            let _ = tx.send(Event::Setting(SettingChange::ImportTheme(Box::new(theme))));
            logging::info("theme", "imported");
        }
        None => logging::warn("theme", "import_invalid"),
    }
}

/// Şimdiki görünümü `.notchtheme` olarak kaydeder; tema adı dosya adıdır.
fn export_theme(owner: ng_platform::window::Hwnd, cfg: &Config) {
    let t = texts(cfg);
    let Some(path) = ng_platform::dialog::save_file(
        owner,
        &t.t("settings-mytheme-export"),
        &t.t("settings-mytheme-filter"),
        "notchtheme",
        "NotchGlow.notchtheme",
    ) else {
        return;
    };
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(clean_name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "NotchGlow".to_owned());
    let theme = SavedTheme {
        name,
        theme: cfg.notch.theme,
        tone: cfg.notch.tone,
        shape: cfg.notch.shape,
        custom: cfg.custom,
    };
    if std::fs::write(&path, theme.to_file()).is_ok() {
        logging::info("theme", "exported");
    } else {
        logging::warn("theme", "export_failed");
    }
}
