// SPDX-License-Identifier: MIT
//! Ayarlar penceresinin uygulama tarafı (S-01..S-05): açma, durum besleme ve pencerenin
//! istekleri. Pencere yalnızca açıkken vardır (S-04); kapanınca GPU kaynakları da gider.
//! Ayar yazımı burada değil, `main`'deki tek yoldadır (ADR 0019).

use std::path::{Path, PathBuf};

use ng_core::config::Config;
use ng_core::i18n::I18n;
use ng_core::{Command, Event, EventSender, ModuleHost, UpdateCommand, UpdateStatus, logging};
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
    config_path: Option<PathBuf>,
    /// Geliştirme derlemesi ya da başka ayar dosyası: kayıt defterine dokunulmaz.
    autostart: bool,
}

impl Settings {
    pub fn new(has_update: bool, config_path: Option<&Path>, custom_config: bool) -> Self {
        Self {
            win: None,
            update: has_update.then_some(UpdateStatus::Idle),
            config_path: config_path.map(Path::to_path_buf),
            autostart: !cfg!(feature = "dev") && !custom_config,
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
            });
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
                Request::Restart => {
                    let _ = tx.send(Event::RestartForUpdate);
                }
            }
        }
        if close {
            // Pencere, D2D yüzeyi ve erişilebilirlik ağacı birlikte bırakılır (S-04).
            self.win = None;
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
