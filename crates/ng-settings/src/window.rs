// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ayarlar penceresi: pencere, yüzey ve UI Automation ağacı. Yalnızca açıkken vardır; bırakılınca
//! pencere, D2D yüzeyi ve erişilebilirlik ağacı gider (S-04). Zamanlayıcısı yoktur: yalnızca
//! kullanıcı girdisi ve ayar değişikliği çizdirir (NF-01).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use ng_core::i18n::I18n;
use ng_core::{NotifyCommand, SettingChange, UpdateCommand, Waker};
use ng_platform::appwin::{AppKey, AppMsg, AppWindow};
use ng_platform::desktop;
use ng_platform::event_loop::HwndWaker;
use ng_platform::geom::RectPx;
use ng_platform::monitor::{self, MonitorInfo};
use ng_platform::uia::{self, Change, Node, Role, Tree};
use ng_platform::{open, shell};
use ng_render::{Gpu, Surface};
use ng_theme::Look;

use crate::input::{self, Drag, Effect};
use crate::pages::{self, App, Env, Screen, State, Ui};
use crate::paint;
use crate::scene::{Act, HEIGHT, Kind, Layer, Modal, Scene, Tab, WIDTH, Widget};

const CLASS: &str = "NotchGlowSettings";
const REPO: &str = "https://github.com/Mustafayildiiz/notchglow";
/// Çalışma alanının kenarlarından bırakılan pay (DIP).
const EDGE: f32 = 16.0;
const LICENSE: &str = include_str!("../../../LICENSE");
const THIRD_PARTY: &str = include_str!("../../../THIRD-PARTY-LICENSES.txt");

/// Uygulamanın yapması gereken, pencerenin kendi başına yapamadığı işler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Pencereyi bırak.
    Close,
    Change(SettingChange),
    Autostart(bool),
    Update(UpdateCommand),
    Notify(NotifyCommand),
    Restart,
    /// Özel vurgu rengi seçici; başlangıç rengi şimdiki vurgu.
    PickColor,
    ImportTheme,
    ExportTheme,
    /// Kısayol yakalama başladı ya da bitti (S-08).
    KeyCapture(bool),
}

pub struct SettingsWindow {
    win: AppWindow,
    surface: Surface,
    gpu: Rc<Gpu>,
    inbox: Rc<RefCell<VecDeque<AppMsg>>>,
    access: uia::Shared,
    ui: Ui,
    state: State,
    i18n: I18n,
    scene: Scene,
    look: Look,
    scale: f32,
    /// Pencere boyutu (DIP).
    size: (f32, f32),
    drag: Option<Drag>,
    /// Yakalama durumu son bildirilen değer.
    capturing: bool,
    sent: Tree,
    /// Başlık alanı sınırı için çizim ölçeği ve genişlik (piksel); pencere yordamı okur.
    caption: Rc<std::cell::Cell<(f32, i32)>>,
}

fn monitor_of_user() -> Option<MonitorInfo> {
    shell::foreground()
        .and_then(|f| monitor::of_window(f.hwnd))
        .or_else(monitor::primary)
}

fn screens() -> Vec<Screen> {
    let primary = monitor::primary().map(|m| m.device_name());
    monitor::all()
        .into_iter()
        .map(|m| Screen {
            device: m.device_name(),
            width: m.rect.width(),
            height: m.rect.height(),
            primary: Some(m.device_name()) == primary,
        })
        .collect()
}

impl SettingsWindow {
    /// Pencereyi kurar ve gösterir. `state.apps` ve `state.screens` burada doldurulur.
    pub fn open(
        state: State,
        look: Look,
        i18n: I18n,
        gpu: Rc<Gpu>,
        waker: HwndWaker,
        tab: Tab,
    ) -> Result<Self, &'static str> {
        let ui = Ui {
            tab,
            ..Ui::default()
        };
        Self::create(state, look, i18n, gpu, waker, ui, (WIDTH, HEIGHT))
    }

    /// İlk açılış karşılaması (S-07): 720×520, sistem düğmesiz; kapatmak atlamaktır.
    pub fn open_wizard(
        state: State,
        look: Look,
        i18n: I18n,
        gpu: Rc<Gpu>,
        waker: HwndWaker,
    ) -> Result<Self, &'static str> {
        let ui = Ui {
            wizard: Some(0),
            focus: Some(crate::wizard::ID_NEXT),
            ..Ui::default()
        };
        let want = (crate::wizard::WIDTH, crate::wizard::HEIGHT);
        Self::create(state, look, i18n, gpu, waker, ui, want)
    }

    fn create(
        mut state: State,
        look: Look,
        i18n: I18n,
        gpu: Rc<Gpu>,
        waker: HwndWaker,
        ui: Ui,
        want: (f32, f32),
    ) -> Result<Self, &'static str> {
        let wizard = ui.wizard.is_some();
        state.screens = screens();
        gpu.set_text_scale(look.font_scale());
        let mon = monitor_of_user().ok_or("settings_no_monitor")?;
        let scale = mon.scale();
        let fit = |avail: i32, want: f32| want.min(avail as f32 / scale - 2.0 * EDGE);
        let size = (
            fit(mon.work.width(), want.0),
            fit(mon.work.height(), want.1),
        );
        let px = |d: f32| (d * scale).round() as i32;
        let (w, h) = (px(size.0), px(size.1));
        let left = mon.work.left + (mon.work.width() - w) / 2;
        let top = mon.work.top + (mon.work.height() - h) / 2;
        let bounds = RectPx::new(left, top, left + w, top + h);

        let inbox = Rc::new(RefCell::new(VecDeque::new()));
        let access = uia::shared();
        uia::lock(&access).set_wake(move || waker.wake());
        let caption = Rc::new(std::cell::Cell::new((scale, w)));
        let hit = Rc::clone(&caption);
        let queue = Rc::clone(&inbox);
        let win = AppWindow::new(
            CLASS,
            &i18n.t(if wizard {
                "wizard-window"
            } else {
                "settings-window"
            }),
            bounds,
            Box::new(move |x, y| {
                let (scale, width) = hit.get();
                let bar = (crate::scene::TITLE_H * scale) as i32;
                let buttons = if wizard {
                    0
                } else {
                    (2.0 * crate::scene::SYSTEM_W * scale) as i32
                };
                y < bar && x < width - buttons
            }),
            Arc_clone(&access),
            move |m| {
                queue.borrow_mut().push_back(m);
                waker.wake();
            },
        )
        .map_err(|_| "settings_window")?;
        let surface =
            Surface::new(&gpu, win.hwnd(), (w as u32, h as u32), mon.dpi).map_err(|e| e.kind)?;
        let mut me = Self {
            win,
            surface,
            gpu,
            inbox,
            access,
            ui,
            state,
            i18n,
            scene: Scene::default(),
            look,
            scale,
            size,
            drag: None,
            capturing: false,
            sent: Tree::default(),
            caption,
        };
        me.redraw();
        me.win.show();
        Ok(me)
    }

    /// Uygulamanın verdiği durumu değiştirir ve yeniden çizer (ayar dosyası değişti, güncelleme
    /// durumu geldi, dil değişti).
    pub fn set(&mut self, look: Look, i18n: Option<I18n>, f: impl FnOnce(&mut State)) {
        let hide = self.state.config.general.hide_from_capture;
        f(&mut self.state);
        if self.state.config.general.hide_from_capture != hide {
            self.win
                .set_capture_hidden(self.state.config.general.hide_from_capture);
        }
        self.look = look;
        self.ui.slide = None;
        self.gpu.set_text_scale(look.font_scale());
        if let Some(i) = i18n {
            self.i18n = i;
            let key = if self.ui.wizard.is_some() {
                "wizard-window"
            } else {
                "settings-window"
            };
            self.win.set_title(&self.i18n.t(key));
        }
        self.redraw();
    }

    pub fn show(&mut self, tab: Option<Tab>) {
        if let Some(t) = tab.filter(|_| self.ui.wizard.is_none()) {
            input::show(&mut self.ui, t);
            self.redraw();
        }
        self.win.show();
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    fn scene(&self) -> Scene {
        let gpu = &self.gpu;
        let measure = |t: &str, size: f32, weight: u16| gpu.text_width(t, size, weight);
        let env = Env {
            i18n: &self.i18n,
            size: self.size,
            measure: &measure,
        };
        pages::build(&env, &self.state, &self.ui)
    }

    fn redraw(&mut self) {
        for _ in 0..4 {
            self.scene = self.scene();
            if !input::settle(&mut self.ui, &self.scene) {
                break;
            }
        }
        let (look, ui, scene, size) = (self.look, &self.ui, &self.scene, self.size);
        let drawn = self
            .surface
            .draw(|p| paint::paint(p, look, ui, scene, size))
            .and_then(|()| self.gpu.commit());
        if let Err(e) = drawn
            && e.is_device_lost()
        {
            self.recover();
        }
        self.publish();
    }

    /// Cihaz kaybı: kendi cihazını yeniden kurar (notch'unkinden bağımsız).
    fn recover(&mut self) {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let px = self.size_px();
        let dpi = (self.scale * 96.0).round() as u32;
        if let Ok(s) = Surface::new(&gpu, self.win.hwnd(), px, dpi) {
            self.surface = s;
            gpu.set_text_scale(self.look.font_scale());
            self.gpu = gpu;
            let (look, ui, scene, size) = (self.look, &self.ui, &self.scene, self.size);
            let _ = self
                .surface
                .draw(|p| paint::paint(p, look, ui, scene, size))
                .and_then(|()| self.gpu.commit());
        }
    }

    fn size_px(&self) -> (u32, u32) {
        (
            (self.size.0 * self.scale).round() as u32,
            (self.size.1 * self.scale).round() as u32,
        )
    }

    /// UI Automation ağacını sahneden günceller ve değişimi bildirir.
    fn publish(&mut self) {
        let tree = self.tree();
        let old = std::mem::replace(&mut self.sent, tree.clone());
        let change = if old.nodes.len() != tree.nodes.len()
            || old.nodes.iter().zip(&tree.nodes).any(|(a, b)| {
                a.id != b.id || a.name != b.name || a.enabled != b.enabled || a.rect != b.rect
            }) {
            Some(Change::Structure)
        } else {
            old.nodes
                .iter()
                .zip(&tree.nodes)
                .find(|(a, b)| a.on != b.on || a.value != b.value || a.selected != b.selected)
                .map(|(_, b)| Change::Value(b.id))
        };
        let focus_moved = old.focus != tree.focus;
        uia::lock(&self.access).tree = tree;
        if let Some(c) = change {
            self.win.accessibility_changed(c);
        }
        if focus_moved {
            self.win.accessibility_changed(Change::Focus);
        }
    }

    fn tree(&self) -> Tree {
        let s = self.scale;
        let px = |r: ng_render::RectDip| {
            let r = r.to_px(s);
            RectPx::new(r.left, r.top, r.right, r.bottom)
        };
        let mut nodes = Vec::new();
        for w in &self.scene.widgets {
            let interactive = self.scene.reachable(w) && !matches!(w.kind, Kind::Thumb);
            let spoken = w.id != 0 && w.act.is_none() && matches!(w.kind, Kind::Text { .. });
            let visible = self.scene.modal.is_none_or(|m| match m {
                Modal::Popup | Modal::Dialog => w.layer != Layer::Content,
            });
            if !(interactive || spoken) || !visible {
                continue;
            }
            let role = match w.kind {
                Kind::Switch { .. } => Role::Switch,
                Kind::Slider { .. } => Role::Slider,
                Kind::Combo { .. } => Role::Combo,
                Kind::Button { .. } | Kind::IconButton { .. } | Kind::SystemButton { .. } => {
                    Role::Button
                }
                Kind::Text { .. } => Role::Text,
                _ => Role::Item,
            };
            let mut n = Node::new(w.id, role, w.accessible_name(), px(w.rect));
            n.help = w.help.clone();
            n.enabled = w.enabled;
            n.focusable = interactive;
            match w.kind {
                Kind::Switch { on } => n.on = on,
                Kind::Slider { value, min, max } => {
                    n.range = (min, max, value);
                    n.value.clone_from(&w.text);
                }
                Kind::Swatch { selected, .. } => n.selected = selected,
                Kind::MyTheme { .. } => n.selected = !w.help.is_empty(),
                Kind::Combo { open } => {
                    n.expanded = open;
                    n.value = w.text.clone();
                }
                Kind::Nav { selected, .. }
                | Kind::Chip { selected }
                | Kind::OptionCard { selected, .. }
                | Kind::ThemeCard { selected, .. }
                | Kind::ShapeCard { selected, .. }
                | Kind::Choice { selected } => n.selected = selected,
                _ => {}
            }
            nodes.push(n);
        }
        let focus = self
            .ui
            .focus
            .filter(|f| nodes.iter().any(|n| n.id == *f && n.focusable));
        Tree {
            name: self.i18n.t("settings-window"),
            nodes,
            focus,
        }
    }

    /// Bekleyen pencere iletilerini ve erişilebilirlik isteklerini işler. Döngü uyandığında
    /// çağrılır.
    pub fn pump(&mut self) -> Vec<Request> {
        let mut effects = Vec::new();
        loop {
            let Some(m) = self.inbox.borrow_mut().pop_front() else {
                break;
            };
            effects.extend(self.message(m));
        }
        loop {
            let Some(a) = uia::lock(&self.access).actions.pop_front() else {
                break;
            };
            effects.extend(self.access_action(a));
        }
        let mut out = Vec::new();
        for e in effects {
            out.extend(self.perform(e));
        }
        let capture = self.ui.capture.is_some();
        if capture != self.capturing {
            self.capturing = capture;
            self.win.set_key_capture(capture);
            out.push(Request::KeyCapture(capture));
        }
        self.redraw();
        out
    }

    fn access_action(&mut self, a: uia::Action) -> Vec<Effect> {
        match a {
            uia::Action::Activate(id) => input::activate(&mut self.ui, &self.scene, id),
            uia::Action::Expand(id) => {
                if self.ui.open != Some(id) {
                    return input::activate(&mut self.ui, &self.scene, id);
                }
                Vec::new()
            }
            uia::Action::Collapse(id) => {
                if self.ui.open == Some(id) {
                    return input::activate(&mut self.ui, &self.scene, id);
                }
                Vec::new()
            }
            uia::Action::SetValue(id, v) => input::set_slider(&mut self.ui, &self.scene, id, v),
            uia::Action::Focus(id) => {
                if self.scene.get(id).is_some_and(|w| self.scene.reachable(w)) {
                    self.ui.focus = Some(id);
                    self.ui.ring = true;
                }
                Vec::new()
            }
        }
    }

    fn message(&mut self, m: AppMsg) -> Vec<Effect> {
        let s = self.scale;
        let d = |v: i32| v as f32 / s;
        match m {
            AppMsg::MouseMove { x, y } => {
                input::pointer_move(&mut self.ui, &self.scene, &self.drag, d(x), d(y));
            }
            AppMsg::MouseLeave => self.ui.hover = None,
            AppMsg::LButtonDown { x, y } => {
                input::pointer_down(&mut self.ui, &self.scene, &mut self.drag, d(x), d(y));
                if self.ui.pressed.is_some() {
                    self.win.capture();
                }
            }
            AppMsg::LButtonUp { x, y } => {
                self.win.release();
                let e = input::pointer_up(&mut self.ui, &self.scene, &mut self.drag, d(x), d(y));
                self.ui.hover = self.scene.hit(d(x), d(y)).map(|w| w.id);
                return e;
            }
            AppMsg::CaptureChanged => {
                // Sürükleme yarıda kesildiyse bekleyen değer atılır; bırakılmışsa yazılmıştır.
                if self.ui.pressed.take().is_some() {
                    self.ui.slide = None;
                }
                self.drag = None;
            }
            AppMsg::Wheel { delta } => {
                input::wheel(&mut self.ui, &self.scene, &self.state, delta);
            }
            AppMsg::Key(k) => return self.key(k),
            AppMsg::Chord {
                win,
                ctrl,
                alt,
                shift,
                vk,
            } => {
                return input::chord(&mut self.ui, &self.state, [win, ctrl, alt, shift], vk);
            }
            AppMsg::Activated(false) => {
                input::cancel_capture(&mut self.ui);
                self.ui.hover = None;
                self.ui.pressed = None;
            }
            AppMsg::Activated(true) | AppMsg::DisplayChanged | AppMsg::SettingChanged => {}
            AppMsg::CloseRequested => {
                // Karşılamayı kapatmak atlamaktır (S-07).
                if self.ui.wizard.is_some() {
                    return vec![Effect::Change(SettingChange::FirstRunDone), Effect::Close];
                }
                return vec![Effect::Close];
            }
            AppMsg::Char(c) => return input::typed(&mut self.ui, &mut self.state, c),
            AppMsg::DpiChanged { dpi, suggested } => self.dpi_changed(dpi, suggested),
        }
        Vec::new()
    }

    fn key(&mut self, k: AppKey) -> Vec<Effect> {
        input::key(&mut self.ui, &self.scene, &self.state, k)
    }

    fn dpi_changed(&mut self, dpi: u32, suggested: RectPx) {
        self.scale = dpi as f32 / 96.0;
        let _ = self.win.set_bounds(suggested);
        let px = self.size_px();
        let _ = self.surface.resize(px, dpi);
        self.caption.set((self.scale, px.0 as i32));
    }

    fn perform(&mut self, e: Effect) -> Vec<Request> {
        match e {
            Effect::Close => return vec![Request::Close],
            Effect::Minimize => self.win.minimize(),
            Effect::Change(c) => return vec![Request::Change(c)],
            Effect::Autostart(on) => return vec![Request::Autostart(on)],
            Effect::Update(c) => return vec![Request::Update(c)],
            Effect::Notify(c) => return vec![Request::Notify(c)],
            Effect::Restart => return vec![Request::Restart],
            Effect::PickColor => return vec![Request::PickColor],
            Effect::ImportTheme => return vec![Request::ImportTheme],
            Effect::ExportTheme => return vec![Request::ExportTheme],
            Effect::OpenFolder => {
                open::open(&self.state.folder);
            }
            Effect::ReleaseNotes(v) => {
                let v = v.strip_prefix('v').unwrap_or(&v);
                open::open(&format!("{REPO}/releases/tag/v{v}"));
            }
            Effect::Licenses => open_licenses(),
            Effect::Source => {
                open::open(REPO);
            }
            Effect::LoadClipboard => {
                self.state.clip = ng_platform::clipboard::read_text();
            }
            Effect::LoadApps => {
                self.state.apps = desktop::apps()
                    .into_iter()
                    .map(|a| App {
                        exe: a.exe,
                        name: a.name,
                    })
                    .collect();
            }
        }
        Vec::new()
    }

    /// Bu pencerenin pencere tanıtıcısı (testler ve odak modu için).
    pub fn hwnd(&self) -> ng_platform::window::Hwnd {
        self.win.hwnd()
    }

    /// Bir pencere öğesine, sanki kullanıcı basmış gibi basar (testler).
    pub fn press(&mut self, id: u32) -> Vec<Request> {
        let e = input::activate(&mut self.ui, &self.scene, id);
        let out: Vec<Request> = e.into_iter().flat_map(|e| self.perform(e)).collect();
        self.redraw();
        out
    }

    pub fn widget(&self, id: u32) -> Option<&Widget> {
        self.scene.get(id)
    }

    pub fn act_of(&self, id: u32) -> Option<&Act> {
        self.scene.get(id).and_then(|w| w.act.as_ref())
    }
}

/// Lisans metinlerini kullanıcının verisine yazar ve varsayılan uygulamayla açar. Metinler
/// exe'ye gömülüdür; açılırken ağa çıkılmaz.
fn open_licenses() {
    let Some(dir) = ng_core::config::local_dir() else {
        return;
    };
    let path = dir.join("licenses.txt");
    let text = format!("{LICENSE}\n\n{THIRD_PARTY}");
    if std::fs::create_dir_all(&dir).is_ok()
        && std::fs::write(&path, text).is_ok()
        && let Some(p) = path.to_str()
    {
        open::open(p);
    }
}

#[allow(non_snake_case)]
fn Arc_clone(a: &uia::Shared) -> uia::Shared {
    std::sync::Arc::clone(a)
}
