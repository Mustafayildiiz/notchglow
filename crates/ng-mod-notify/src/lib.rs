// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uygulama bildirimleri modülü (`U-01..U-04`, ADR 0007, Figma `248:21238`, `246:5374`,
//! `246:5567`).
//!
//! - Yalnızca olay güdümlüdür (`NF-04`, polling yoktur).
//! - Bildirim içeriği hiçbir zaman diske veya log'a yazılmaz (`U-04`).
//! - Yalnızca Ayarlar › Bildirimler altında kapatılan uygulama kimlikleri yapılandırmada
//!   tutulur (`U-03`).
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ng_core::config::Notifications as NotificationsConfig;
use ng_core::setting::SettingChange;
use ng_core::{
    AppNotice, Command, Ctx, Detail, Event, ImageHandle, Module, ModuleError, ModuleId,
    NotifyAccess, NotifyApp, NotifyCommand, NotifyDetail, NotifyItem, PriorityClass, ViewState,
};
use ng_platform::notify::{self, NotifyEvent, NotifyWatch, RawNotification};

pub const ID: ModuleId = "notify";
const MAX_SESSION_ITEMS: usize = 20;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub disabled_apps: Vec<String>,
}

pub struct NotifyModule {
    cfg: NotificationsConfig,
    access: NotifyAccess,
    identity_msix_ready: bool,
    items: Vec<NotifyItem>,
    apps: Vec<(String, String)>,
    pending: Arc<Mutex<VecDeque<NotifyEvent>>>,
    watch: Option<NotifyWatch>,
    start_watch: bool,
    open_win_fn: fn() -> bool,
    msix_ready_fn: fn() -> bool,
}

impl NotifyModule {
    pub fn new(settings: Settings) -> Self {
        let mut m = Self {
            cfg: NotificationsConfig {
                disabled_apps: settings.disabled_apps,
            },
            access: NotifyAccess::NoIdentity,
            identity_msix_ready: false,
            items: Vec::new(),
            apps: Vec::new(),
            pending: Arc::new(Mutex::new(VecDeque::new())),
            watch: None,
            start_watch: true,
            open_win_fn: notify::open_windows_notification_settings,
            msix_ready_fn: || notify::identity_msix_path().is_some(),
        };
        m.merge_disabled_apps();
        m
    }

    fn merge_disabled_apps(&mut self) {
        let existing: Vec<String> = self.cfg.disabled_apps.clone();
        for id in existing {
            self.record_app(&id, "");
        }
    }

    fn record_app(&mut self, app_id: &str, app_name: &str) -> bool {
        let id = app_id.trim();
        let name = app_name.trim();
        if id.is_empty() && name.is_empty() {
            return false;
        }
        let effective_id = if id.is_empty() { name } else { id };
        let effective_name = if name.is_empty() {
            short_name(effective_id)
        } else {
            name.to_owned()
        };
        if let Some(slot) = self
            .apps
            .iter_mut()
            .find(|(existing_id, _)| existing_id.eq_ignore_ascii_case(effective_id))
        {
            if !name.is_empty() && slot.1 != effective_name {
                slot.1 = effective_name;
                return true;
            }
            return false;
        }
        self.apps.push((effective_id.to_owned(), effective_name));
        self.apps.sort_by_key(|a| a.1.to_lowercase());
        true
    }

    fn app_list(&self) -> Vec<NotifyApp> {
        self.apps
            .iter()
            .map(|(id, name)| NotifyApp {
                id: id.clone(),
                name: name.clone(),
                enabled: self.cfg.is_enabled(id),
            })
            .collect()
    }

    fn emit_status(&self, ctx: &mut Ctx<'_>) {
        let _ = ctx.events.send(Event::NotifyStatus {
            access: self.access,
            apps: self.app_list(),
            identity_msix_ready: self.identity_msix_ready,
        });
    }

    fn present(&self, ctx: &mut Ctx<'_>) {
        let detail = NotifyDetail {
            access: self.access,
            items: self.items.clone(),
            identity_msix_ready: self.identity_msix_ready,
        };
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class: PriorityClass::Info,
            view: Box::new(ViewState {
                icon: ID,
                detail: Some(Box::new(Detail::Notify(detail))),
                ..ViewState::default()
            }),
        });
    }

    fn apply_raw(&mut self, raw: RawNotification, ctx: &mut Ctx<'_>) {
        if self.record_app(&raw.app_id, &raw.app_name) {
            self.emit_status(ctx);
        }
        if !self.cfg.is_enabled(&raw.app_id) {
            return;
        }
        let icon = raw.icon.map(|(w, h, px)| ImageHandle {
            width: w,
            height: h,
            pixels: Arc::from(px),
        });
        let item = NotifyItem {
            id: raw.id,
            app_id: raw.app_id,
            app_name: raw.app_name.clone(),
            title: raw.title.clone(),
            body: raw.body.clone(),
            at_secs: raw.at_secs,
            icon: icon.clone(),
        };
        self.items.retain(|it| it.id != item.id);
        self.items.insert(0, item);
        self.items.truncate(MAX_SESSION_ITEMS);
        self.present(ctx);

        let notice = AppNotice {
            id: raw.id,
            app_name: raw.app_name,
            title: raw.title,
            body: raw.body,
            icon,
        };
        let _ = ctx.events.send(Event::Pulse {
            module: ID,
            view: Box::new(ViewState {
                icon: ID,
                detail: Some(Box::new(Detail::AppNotice(notice))),
                ..ViewState::default()
            }),
        });
    }

    fn handle_watch_event(&mut self, ev: NotifyEvent, ctx: &mut Ctx<'_>) {
        match ev {
            NotifyEvent::Status(access) => {
                self.access = access;
                self.identity_msix_ready = (self.msix_ready_fn)();
                self.present(ctx);
                self.emit_status(ctx);
            }
            NotifyEvent::SeededApps(pairs) => {
                let mut changed = false;
                for (id, name) in pairs {
                    changed |= self.record_app(&id, &name);
                }
                if changed {
                    self.emit_status(ctx);
                }
            }
            NotifyEvent::Added(raw) => self.apply_raw(raw, ctx),
            NotifyEvent::Removed(id) => {
                let before = self.items.len();
                self.items.retain(|it| it.id != id);
                if self.items.len() != before {
                    self.present(ctx);
                }
            }
            NotifyEvent::IdentityChanged(_ok) => {
                self.identity_msix_ready = (self.msix_ready_fn)();
                self.present(ctx);
                self.emit_status(ctx);
            }
        }
    }

    fn drain_watch(&mut self, ctx: &mut Ctx<'_>) {
        loop {
            let next = self.pending.lock().ok().and_then(|mut q| q.pop_front());
            let Some(ev) = next else { break };
            self.handle_watch_event(ev, ctx);
        }
    }

    fn handle_command(&mut self, cmd: NotifyCommand, ctx: &mut Ctx<'_>) {
        match cmd {
            NotifyCommand::Clear => {
                if !self.items.is_empty() {
                    self.items.clear();
                    self.present(ctx);
                }
            }
            NotifyCommand::Dismiss(id) => {
                self.items.retain(|it| it.id != id);
                if let Some(w) = &self.watch {
                    w.dismiss(id);
                }
                self.present(ctx);
            }
            NotifyCommand::RequestAccess => {
                if let Some(w) = &self.watch {
                    w.request_access();
                }
            }
            NotifyCommand::OpenWindowsSettings => {
                let _ = (self.open_win_fn)();
            }
            NotifyCommand::RegisterIdentity => {
                if let Some(w) = &self.watch {
                    w.register_identity();
                }
            }
            NotifyCommand::UnregisterIdentity => {
                if let Some(w) = &self.watch {
                    w.unregister_identity();
                }
            }
        }
    }
}

fn short_name(app_id: &str) -> String {
    let seg = app_id
        .trim()
        .rsplit(['!', '\\', '/'])
        .find(|s| !s.is_empty())
        .unwrap_or(app_id);
    seg.strip_suffix(".exe").unwrap_or(seg).to_owned()
}

impl Module for NotifyModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        self.identity_msix_ready = (self.msix_ready_fn)();
        if self.start_watch {
            let pending = Arc::clone(&self.pending);
            let tx = ctx.events.clone();
            self.watch = NotifyWatch::start(move |ev| {
                if let Ok(mut q) = pending.lock() {
                    q.push_back(ev);
                }
                let _ = tx.send(Event::NotifyWake);
            });
        }
        self.present(ctx);
        self.emit_status(ctx);
        Ok(())
    }

    fn on_event(&mut self, event: &Event, ctx: &mut Ctx<'_>) {
        match event {
            Event::NotifyWake => self.drain_watch(ctx),
            Event::NotifySetup { disabled_apps } => {
                self.cfg.disabled_apps = disabled_apps.clone();
                self.merge_disabled_apps();
                self.emit_status(ctx);
            }
            Event::Setting(SettingChange::NotifyApp { app_id, enabled }) => {
                self.cfg.set_enabled(app_id, *enabled);
                self.record_app(app_id, "");
                self.emit_status(ctx);
            }
            Event::Command {
                module,
                command: Command::Notify(cmd),
            } if *module == ID => self.handle_command(*cmd, ctx),
            _ => {}
        }
    }

    fn shutdown(&mut self) {
        self.watch = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{EventBus, Waker};

    struct NoWake;
    impl Waker for NoWake {
        fn wake(&self) {}
    }

    fn headless_module(disabled: Vec<&str>) -> NotifyModule {
        let mut m = NotifyModule::new(Settings {
            disabled_apps: disabled.into_iter().map(str::to_owned).collect(),
        });
        m.start_watch = false;
        m.msix_ready_fn = || false;
        m.access = NotifyAccess::Allowed;
        m
    }

    fn raw(id: u32, app_id: &str, app_name: &str, title: &str, body: &str) -> RawNotification {
        RawNotification {
            id,
            app_id: app_id.into(),
            app_name: app_name.into(),
            title: title.into(),
            body: body.into(),
            at_secs: 100,
            icon: None,
        }
    }

    #[test]
    fn allowed_notification_adds_to_session_and_emits_pulse() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = headless_module(Vec::new());
        m.start(&mut ctx).unwrap();

        m.handle_watch_event(
            NotifyEvent::Added(raw(1, "wa", "WhatsApp", "Ayşe", "Geliyor musun?")),
            &mut ctx,
        );

        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        let detail = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Present { view, .. } => view.notify().cloned(),
                _ => None,
            })
            .expect("notify detail");
        assert_eq!(detail.items.len(), 1);
        assert_eq!(detail.items[0].title, "Ayşe");
        assert_eq!(detail.items[0].body, "Geliyor musun?");

        let notice = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Pulse { view, .. } => view.app_notice().cloned(),
                _ => None,
            })
            .expect("app notice pulse");
        assert_eq!(notice.app_name, "WhatsApp");
        assert_eq!(notice.title, "Ayşe");
    }

    #[test]
    fn disabled_app_is_filtered_out() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = headless_module(vec!["wa"]);
        m.start(&mut ctx).unwrap();

        m.handle_watch_event(
            NotifyEvent::Added(raw(1, "wa", "WhatsApp", "Gizli", "Mesaj")),
            &mut ctx,
        );

        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        assert!(!events.iter().any(|e| matches!(e, Event::Pulse { .. })));
        assert!(m.items.is_empty());
        assert_eq!(m.app_list().len(), 1);
        assert!(!m.app_list()[0].enabled);
    }

    #[test]
    fn clear_and_cap_keep_session_bounded() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = headless_module(Vec::new());
        m.start(&mut ctx).unwrap();

        for i in 0..30 {
            m.handle_watch_event(
                NotifyEvent::Added(raw(i, "mail", "Posta", "Konu", "İçerik")),
                &mut ctx,
            );
        }
        assert_eq!(m.items.len(), MAX_SESSION_ITEMS);
        assert_eq!(m.items[0].id, 29);

        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Notify(NotifyCommand::Clear),
            },
            &mut ctx,
        );
        assert!(m.items.is_empty());
    }

    #[test]
    fn no_identity_status_is_reported_to_settings_and_panel() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = headless_module(Vec::new());
        m.access = NotifyAccess::NoIdentity;
        m.msix_ready_fn = || true;
        m.start(&mut ctx).unwrap();

        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::NotifyStatus {
                access: NotifyAccess::NoIdentity,
                identity_msix_ready: true,
                ..
            }
        )));
        let detail = events
            .iter()
            .find_map(|e| match e {
                Event::Present { view, .. } => view.notify().cloned(),
                _ => None,
            })
            .expect("present");
        assert_eq!(detail.access, NotifyAccess::NoIdentity);
        assert!(detail.identity_msix_ready);
    }
}
