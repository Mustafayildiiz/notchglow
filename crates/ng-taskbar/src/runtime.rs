// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar çalışma zamanı (`T-01..T-04`, `T-06..T-10`, `T-13`, `T-14`, `V-06`; ADR 0046).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ng_core::config::{Config, Taskbar as TaskbarConfig, TaskbarMonitors, Visibility};
use ng_core::{Event, EventSender, Waker, logging};
use ng_notch::layout::look_of;
use ng_platform::clock;
use ng_platform::event_loop::{APP_TIMER_BASE, HwndWaker, TimerHandle};
use ng_platform::geom::RectPx;
use ng_platform::monitor::{self, MonitorInfo};
use ng_platform::shell::{self, FullscreenHint, ShellEvents};
use ng_platform::taskbar::{
    BottomAppBar, TaskWindow, TaskbarWinWatch, WinTaskbarGuard, activate_or_toggle,
    enumerate_windows, toggle_show_desktop, window_icon,
};
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::{Gpu, Image, Surface};
use ng_theme::Look;

use crate::dock::{self, DockSprings};
use crate::layout::{self, BarLayout, Hit, TaskItem};
use crate::paint::{self, PaintCtx};
use crate::visibility;

/// Uygulama döngüsünde notch zamanlayıcılarıyla çakışmayan başlangıç kimliği.
pub const TIMER_BASE: u32 = APP_TIMER_BASE + 0x1000;
const TIMER_DOCK_OFFSET: u32 = 0;
const TIMER_PEEK_OFFSET: u32 = 1;
const TIMER_CLOCK_OFFSET: u32 = 2;
const TIMER_SLOTS_PER_VIEW: usize = 4;

const DOCK_TICK: Duration = Duration::from_millis(16);
const PEEK_HOLD: Duration = Duration::from_millis(350);
const MAX_ICON_CACHE: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MsgSrc {
    Bar,
    Peek,
}

type Inbox = Rc<RefCell<VecDeque<(usize, MsgSrc, WindowMsg)>>>;

struct BarView {
    mon: MonitorInfo,
    bar_bounds: RectPx,
    window: PopupWindow,
    peek_window: PopupWindow,
    surface: Surface,
    _appbar: Option<BottomAppBar>,
    items: Vec<TaskItem>,
    springs: DockSprings,
    last_step: Option<Instant>,
    cursor_x: Option<f32>,
    hovered: Option<Hit>,
    pressed: Option<Hit>,
    pointer_in: bool,
    peeking: bool,
    visible: bool,
    fullscreen: bool,
    layout: BarLayout,
    last_region_sig: (i32, i32, i32, i32),
}

impl BarView {
    fn timer_id(view_idx: usize, offset: u32) -> u32 {
        TIMER_BASE + (view_idx * TIMER_SLOTS_PER_VIEW) as u32 + offset
    }
}

pub struct Taskbar {
    cfg: Config,
    look: Look,
    timers: TimerHandle,
    waker: HwndWaker,
    events: EventSender,
    gpu: Option<Rc<Gpu>>,
    guard: Option<WinTaskbarGuard>,
    watch: Option<TaskbarWinWatch>,
    inbox: Inbox,
    views: Vec<BarView>,
    windows: Vec<TaskWindow>,
    icon_cache: HashMap<String, Option<Image>>,
}

impl Taskbar {
    pub fn new(cfg: Config, timers: TimerHandle, waker: HwndWaker, events: EventSender) -> Self {
        let look = look_of(&cfg.notch, &cfg.custom);
        let mut tb = Self {
            cfg,
            look,
            timers,
            waker,
            events,
            gpu: None,
            guard: None,
            watch: None,
            inbox: Rc::new(RefCell::new(VecDeque::new())),
            views: Vec::new(),
            windows: Vec::new(),
            icon_cache: HashMap::new(),
        };
        if tb.cfg.taskbar.enabled {
            tb.enable();
        }
        tb
    }

    pub fn enabled(&self) -> bool {
        self.cfg.taskbar.enabled
    }

    pub fn apply_config(&mut self, cfg: &Config) {
        let was_enabled = self.cfg.taskbar.enabled;
        let rebuild_needed = self.cfg.taskbar != cfg.taskbar
            || self.cfg.notch.theme != cfg.notch.theme
            || self.cfg.notch.tone != cfg.notch.tone
            || self.cfg.custom != cfg.custom;
        self.cfg = cfg.clone();
        self.look = look_of(&self.cfg.notch, &self.cfg.custom);
        if let Some(gpu) = &self.gpu {
            gpu.set_text_scale(self.look.font_scale());
        }

        if !self.cfg.taskbar.enabled {
            if was_enabled || !self.views.is_empty() || self.guard.is_some() {
                self.disable();
            }
            return;
        }
        if !was_enabled {
            self.enable();
        } else if rebuild_needed {
            self.rebuild_views();
        }
    }

    pub fn on_taskbar_created(&mut self) {
        if let Some(g) = &self.guard {
            g.rehide();
        }
        if self.cfg.taskbar.enabled {
            self.rebuild_views();
        }
    }

    pub fn on_tray_shown(&mut self) {
        if let Some(g) = &self.guard {
            g.rehide();
        }
    }

    pub fn on_windows_changed(&mut self) {
        if !self.cfg.taskbar.enabled {
            return;
        }
        self.windows = enumerate_windows();
        self.sync_all_items();
        self.reevaluate_all();
    }

    pub fn on_display_change(&mut self) {
        if self.cfg.taskbar.enabled {
            self.rebuild_views();
        }
    }

    pub fn on_resume(&mut self) {
        if !self.cfg.taskbar.enabled {
            return;
        }
        self.views.clear();
        self.icon_cache.clear();
        self.gpu = None;
        self.rebuild_views();
    }

    pub fn on_shell(&mut self, ev: ShellEvents) {
        if !self.cfg.taskbar.enabled || ev.is_empty() {
            return;
        }
        if ev.contains(ShellEvents::FOREGROUND)
            || ev.contains(ShellEvents::MINIMIZE)
            || ev.contains(ShellEvents::MOVE_SIZE)
        {
            self.windows = enumerate_windows();
            self.sync_all_items();
        }
        if ev.contains(ShellEvents::FULLSCREEN_ON)
            || ev.contains(ShellEvents::FULLSCREEN_OFF)
            || ev.contains(ShellEvents::FOREGROUND)
            || ev.contains(ShellEvents::LOCATION)
            || ev.contains(ShellEvents::MINIMIZE)
            || ev.contains(ShellEvents::MOVE_SIZE)
        {
            self.reevaluate_all();
        }
    }

    pub fn on_timer(&mut self, id: u32) {
        if id < TIMER_BASE {
            return;
        }
        let rel = (id - TIMER_BASE) as usize;
        let idx = rel / TIMER_SLOTS_PER_VIEW;
        let slot = (rel % TIMER_SLOTS_PER_VIEW) as u32;
        if idx >= self.views.len() {
            return;
        }
        match slot {
            TIMER_DOCK_OFFSET => {
                let reduce = self.cfg.custom.reduce_motion;
                let now = Instant::now();
                let moving = {
                    let v = &mut self.views[idx];
                    let dt = v.last_step.replace(now).map_or(1.0 / 60.0, |t| {
                        now.saturating_duration_since(t)
                            .as_secs_f32()
                            .clamp(0.001, 0.05)
                    });
                    let still = v.springs.step(dt);
                    let scales = if reduce {
                        dock::targets_for(v.cursor_x, &v.layout.app_centers_x)
                    } else {
                        v.springs.scales()
                    };
                    let mon_w = v.mon.rect.width() as f32 / v.mon.scale();
                    v.layout =
                        layout::compute(mon_w, &self.cfg.taskbar, &v.items, &scales, v.hovered);
                    still
                };
                if !moving {
                    self.timers.stop(id);
                    if let Some(v) = self.views.get_mut(idx) {
                        v.last_step = None;
                    }
                }
                self.paint_view(idx);
                self.commit();
            }
            TIMER_PEEK_OFFSET => {
                self.timers.stop(id);
                if let Some(v) = self.views.get_mut(idx) {
                    v.peeking = false;
                }
                self.reevaluate_view(idx);
            }
            TIMER_CLOCK_OFFSET => {
                self.paint_view(idx);
                self.commit();
                self.schedule_clock_timer(idx);
            }
            _ => {}
        }
    }

    pub fn pump(&mut self) {
        let mut drained = Vec::new();
        {
            let mut q = self.inbox.borrow_mut();
            while let Some(item) = q.pop_front() {
                drained.push(item);
            }
        }
        for (idx, src, msg) in drained {
            if idx >= self.views.len() {
                continue;
            }
            self.handle_msg(idx, src, msg);
        }
    }

    fn enable(&mut self) {
        if self.guard.is_none() {
            self.guard = Some(WinTaskbarGuard::hide());
        }
        if self.watch.is_none() {
            self.watch = Some(TaskbarWinWatch::install());
        }
        self.windows = enumerate_windows();
        self.rebuild_views();
    }

    fn disable(&mut self) {
        self.stop_all_timers();
        self.views.clear();
        self.icon_cache.clear();
        self.gpu = None;
        self.watch = None;
        self.guard = None;
    }

    fn stop_all_timers(&self) {
        for i in 0..self.views.len() {
            self.timers.stop(BarView::timer_id(i, TIMER_DOCK_OFFSET));
            self.timers.stop(BarView::timer_id(i, TIMER_PEEK_OFFSET));
            self.timers.stop(BarView::timer_id(i, TIMER_CLOCK_OFFSET));
        }
    }

    fn ensure_gpu(&mut self) -> Option<Rc<Gpu>> {
        if let Some(g) = &self.gpu
            && g.check().is_ok()
        {
            return Some(Rc::clone(g));
        }
        self.views.clear();
        self.icon_cache.clear();
        match Gpu::new() {
            Ok(rc) => {
                rc.set_text_scale(self.look.font_scale());
                self.gpu = Some(Rc::clone(&rc));
                Some(rc)
            }
            Err(err) => {
                logging::warn("taskbar", err.kind);
                None
            }
        }
    }

    fn rebuild_views(&mut self) {
        self.stop_all_timers();
        self.views.clear();
        if !self.cfg.taskbar.enabled {
            return;
        }
        let Some(gpu) = self.ensure_gpu() else {
            return;
        };
        let mons = monitor::all();
        for (idx, mon) in mons.into_iter().enumerate() {
            let bounds = layout::bar_window_bounds(&mon, &self.cfg.taskbar);
            let waker = self.waker;
            let sink = Rc::clone(&self.inbox);
            let Ok(window) = PopupWindow::new("NotchGlow.Taskbar", bounds, move |msg| {
                sink.borrow_mut().push_back((idx, MsgSrc::Bar, msg));
                Waker::wake(&waker);
            }) else {
                continue;
            };

            let peek_bounds = layout::peek_strip_bounds(&mon);
            let sink_p = Rc::clone(&self.inbox);
            let Ok(peek_window) =
                PopupWindow::new("NotchGlow.TaskbarPeek", peek_bounds, move |msg| {
                    sink_p.borrow_mut().push_back((idx, MsgSrc::Peek, msg));
                    Waker::wake(&waker);
                })
            else {
                continue;
            };

            let size_px = (bounds.width().max(1) as u32, bounds.height().max(1) as u32);
            let surface = match Surface::new(&gpu, window.hwnd(), size_px, mon.dpi) {
                Ok(s) => s,
                Err(err) => {
                    logging::warn("taskbar", err.kind);
                    continue;
                }
            };

            let appbar = (self.cfg.taskbar.visibility == Visibility::Fixed)
                .then(|| {
                    let h_px = ((f32::from(self.cfg.taskbar.height)
                        + if self.cfg.taskbar.style == ng_core::config::TaskbarStyle::Island {
                            f32::from(self.cfg.taskbar.bottom_gap)
                        } else {
                            0.0
                        })
                        * mon.scale())
                    .ceil() as i32;
                    BottomAppBar::register(window.hwnd(), mon.rect, h_px)
                })
                .flatten();

            let items = build_items(&self.cfg.taskbar, &mon, &self.windows);
            let mut springs = DockSprings::new();
            springs.sync_len(items.len());
            let scales = springs.scales();
            let mon_w = mon.rect.width() as f32 / mon.scale();
            let layout = layout::compute(mon_w, &self.cfg.taskbar, &items, &scales, None);

            self.views.push(BarView {
                mon,
                bar_bounds: bounds,
                window,
                peek_window,
                surface,
                _appbar: appbar,
                items,
                springs,
                last_step: None,
                cursor_x: None,
                hovered: None,
                pressed: None,
                pointer_in: false,
                peeking: false,
                visible: false,
                fullscreen: false,
                layout,
                last_region_sig: (0, 0, 0, 0),
            });
        }
        self.reevaluate_all();
    }

    fn sync_all_items(&mut self) {
        let mut changed = Vec::new();
        for (i, v) in self.views.iter_mut().enumerate() {
            let next = build_items(&self.cfg.taskbar, &v.mon, &self.windows);
            if next != v.items {
                v.items = next;
                v.springs.sync_len(v.items.len());
                let scales = v.springs.scales();
                let mon_w = v.mon.rect.width() as f32 / v.mon.scale();
                v.layout = layout::compute(mon_w, &self.cfg.taskbar, &v.items, &scales, v.hovered);
                changed.push(i);
            }
        }
        for i in changed {
            self.paint_view(i);
        }
        self.commit();
    }

    fn handle_msg(&mut self, idx: usize, src: MsgSrc, msg: WindowMsg) {
        match src {
            MsgSrc::Peek => {
                if matches!(msg, WindowMsg::MouseMove { .. }) {
                    self.timers.stop(BarView::timer_id(idx, TIMER_PEEK_OFFSET));
                    if let Some(v) = self.views.get_mut(idx) {
                        v.peeking = true;
                    }
                    self.reevaluate_view(idx);
                } else if matches!(msg, WindowMsg::MouseLeave) {
                    self.timers
                        .start(BarView::timer_id(idx, TIMER_PEEK_OFFSET), PEEK_HOLD);
                }
            }
            MsgSrc::Bar => match msg {
                WindowMsg::MouseMove { x, y } => {
                    self.timers.stop(BarView::timer_id(idx, TIMER_PEEK_OFFSET));
                    let v = &mut self.views[idx];
                    let scale = v.mon.scale();
                    let xd = x as f32 / scale;
                    let yd = y as f32 / scale;
                    let hovered = layout::hit_test(&v.layout, xd, yd);
                    let need_hover_repaint = hovered != v.hovered;
                    v.pointer_in = true;
                    v.peeking = true;
                    v.cursor_x = Some(xd);
                    v.hovered = hovered;

                    let targets = dock::targets_for(v.cursor_x, &v.layout.app_centers_x);
                    let reduce = self.cfg.custom.reduce_motion;
                    v.springs.set_targets(&targets, reduce);
                    if reduce {
                        let mon_w = v.mon.rect.width() as f32 / scale;
                        v.layout = layout::compute(
                            mon_w,
                            &self.cfg.taskbar,
                            &v.items,
                            &targets,
                            v.hovered,
                        );
                        self.paint_view(idx);
                        self.commit();
                    } else if v.springs.is_moving() {
                        if v.last_step.is_none() {
                            v.last_step = Some(Instant::now());
                            self.timers
                                .start(BarView::timer_id(idx, TIMER_DOCK_OFFSET), DOCK_TICK);
                        }
                        if need_hover_repaint {
                            self.paint_view(idx);
                            self.commit();
                        }
                    } else if need_hover_repaint {
                        self.paint_view(idx);
                        self.commit();
                    }
                }
                WindowMsg::MouseLeave => {
                    let v = &mut self.views[idx];
                    v.pointer_in = false;
                    v.cursor_x = None;
                    v.hovered = None;
                    v.pressed = None;
                    let targets = dock::targets_for(None, &v.layout.app_centers_x);
                    let reduce = self.cfg.custom.reduce_motion;
                    v.springs.set_targets(&targets, reduce);
                    if reduce {
                        let mon_w = v.mon.rect.width() as f32 / v.mon.scale();
                        v.layout =
                            layout::compute(mon_w, &self.cfg.taskbar, &v.items, &targets, None);
                        self.paint_view(idx);
                        self.commit();
                    } else if v.springs.is_moving() && v.last_step.is_none() {
                        v.last_step = Some(Instant::now());
                        self.timers
                            .start(BarView::timer_id(idx, TIMER_DOCK_OFFSET), DOCK_TICK);
                    }
                    self.timers
                        .start(BarView::timer_id(idx, TIMER_PEEK_OFFSET), PEEK_HOLD);
                }
                WindowMsg::LButtonDown { x, y } => {
                    let v = &mut self.views[idx];
                    let scale = v.mon.scale();
                    v.pressed = layout::hit_test(&v.layout, x as f32 / scale, y as f32 / scale);
                    self.paint_view(idx);
                    self.commit();
                }
                WindowMsg::LButtonUp { x, y } => {
                    let action = {
                        let v = &mut self.views[idx];
                        let scale = v.mon.scale();
                        let hit = layout::hit_test(&v.layout, x as f32 / scale, y as f32 / scale);
                        v.pressed.take().filter(|p| Some(*p) == hit)
                    };
                    self.paint_view(idx);
                    self.commit();
                    if let Some(hit) = action {
                        self.activate_hit(idx, hit);
                    }
                }
                WindowMsg::CaptureChanged => {
                    self.views[idx].pressed = None;
                    self.paint_view(idx);
                    self.commit();
                }
                WindowMsg::DpiChanged { .. } | WindowMsg::DisplayChanged => {
                    self.rebuild_views();
                }
                _ => {}
            },
        }
    }

    fn activate_hit(&mut self, idx: usize, hit: Hit) {
        match hit {
            Hit::Launcher | Hit::SystemArea | Hit::Clock => {
                let _ = self.events.send(Event::OpenSettings);
            }
            Hit::ShowDesktop => {
                toggle_show_desktop();
            }
            Hit::App(i) => {
                let Some(item) = self.views.get(idx).and_then(|v| v.items.get(i)) else {
                    return;
                };
                if let Some(hwnd) = item.hwnd {
                    activate_or_toggle(hwnd);
                } else if let Some(path) = &item.exe_path {
                    let _ = ng_platform::open::open(path);
                }
            }
        }
    }

    fn reevaluate_all(&mut self) {
        let fg = shell::foreground();
        let fs_hint = shell::fullscreen_hint();
        let fg_mon = fg
            .as_ref()
            .filter(|f| !f.ignorable)
            .and_then(|f| monitor::of_window(f.hwnd))
            .map(|m| m.rect);
        for i in 0..self.views.len() {
            let mon_rect = self.views[i].mon.rect;
            let fs = match (fs_hint, fg) {
                (FullscreenHint::Exclusive, _) => true,
                (FullscreenHint::Busy, Some(f)) if !f.ignorable => {
                    fg_mon == Some(mon_rect) && !f.caption && f.rect == mon_rect
                }
                _ => false,
            };
            self.views[i].fullscreen = fs;
            let reserve =
                ((f32::from(self.cfg.taskbar.height) + 12.0) * self.views[i].mon.scale()) as i32;
            let fg_rect = fg.filter(|f| !f.ignorable).map(|f| f.rect);
            let covered = visibility::bottom_covered(mon_rect, fg_rect, reserve);
            self.apply_visibility(i, covered);
        }
        self.commit();
    }

    fn reevaluate_view(&mut self, idx: usize) {
        let fg = shell::foreground().filter(|f| !f.ignorable);
        let mon_rect = self.views[idx].mon.rect;
        let reserve =
            ((f32::from(self.cfg.taskbar.height) + 12.0) * self.views[idx].mon.scale()) as i32;
        let covered = visibility::bottom_covered(mon_rect, fg.map(|f| f.rect), reserve);
        self.apply_visibility(idx, covered);
        self.commit();
    }

    fn apply_visibility(&mut self, idx: usize, covered: bool) {
        let show = visibility::decide(
            self.cfg.taskbar.visibility,
            self.views[idx].fullscreen,
            covered,
            self.views[idx].peeking,
            self.views[idx].pointer_in,
        );
        let prev = self.views[idx].visible;
        self.views[idx].visible = show;
        if show {
            self.paint_view(idx);
            self.views[idx].window.show();
            self.views[idx].peek_window.hide();
            if !prev {
                self.schedule_clock_timer(idx);
            }
        } else {
            self.timers.stop(BarView::timer_id(idx, TIMER_CLOCK_OFFSET));
            self.views[idx].window.hide();
            if !self.views[idx].fullscreen && self.cfg.taskbar.visibility != Visibility::Fixed {
                self.views[idx].peek_window.show();
            } else {
                self.views[idx].peek_window.hide();
            }
        }
    }

    fn schedule_clock_timer(&self, idx: usize) {
        let now = clock::now();
        let rem = u64::from(60u16.saturating_sub(u16::from(now.second))).max(1);
        self.timers.start(
            BarView::timer_id(idx, TIMER_CLOCK_OFFSET),
            Duration::from_secs(rem),
        );
    }

    fn icon_for(&mut self, idx: usize, item: &TaskItem) -> Option<Image> {
        let key = item
            .exe_path
            .as_deref()
            .filter(|s| {
                !s.is_empty()
                    && !Path::new(s)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("applicationframehost.exe"))
            })
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| format!("hwnd:{}", item.hwnd.map_or(0, |h| h.raw())));
        if let Some(cached) = self.icon_cache.get(&key) {
            return cached.clone();
        }
        let icon_px = match (item.hwnd, item.exe_path.as_deref()) {
            (Some(hwnd), path) => window_icon(hwnd, path, 128),
            (None, Some(path)) => ng_platform::app_icon::for_path(path, 128),
            (None, None) => None,
        };
        let uploaded = icon_px.and_then(|px| {
            self.views[idx]
                .surface
                .upload_pixels(px.width, px.height, &px.pixels)
                .ok()
        });
        if self.icon_cache.len() >= MAX_ICON_CACHE {
            self.icon_cache.clear();
        }
        self.icon_cache.insert(key, uploaded.clone());
        uploaded
    }

    fn paint_view(&mut self, idx: usize) {
        if idx >= self.views.len() {
            return;
        }
        let items = self.views[idx].items.clone();
        let mut icons = Vec::with_capacity(items.len());
        for item in &items {
            icons.push(if item.hwnd.is_some() || item.exe_path.is_some() {
                self.icon_for(idx, item)
            } else {
                None
            });
        }

        let t = clock::now();
        let hm = format!("{:02}:{:02}", t.hour, t.minute);
        let dm = format!("{:02}.{:02}", t.day, t.month);
        let look = self.look;
        let v = &mut self.views[idx];
        let region = layout::hit_region(&v.layout, v.mon.scale());
        let sig = (
            region.rect.left,
            region.rect.top,
            region.rect.width(),
            region.rect.height(),
        );
        if sig != v.last_region_sig {
            v.last_region_sig = sig;
            let _ = v.window.set_region(region);
        }
        let _ = v.bar_bounds;
        let ctx = PaintCtx {
            layout: &v.layout,
            look,
            items: &v.items,
            icons: &icons,
            hovered: v.hovered,
            pressed: v.pressed,
            clock_hm: &hm,
            clock_dm: &dm,
        };
        if let Err(err) = v.surface.draw(|p| paint::paint(p, &ctx)) {
            logging::warn("taskbar", err.kind);
        }
    }

    fn commit(&self) {
        if let Some(gpu) = &self.gpu
            && let Err(err) = gpu.commit()
        {
            logging::warn("taskbar", err.kind);
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        self.stop_all_timers();
        self.views.clear();
        self.watch = None;
        self.guard = None;
    }
}

/// Sabit uygulamalar ile açık pencereleri birleştirir (`T-02`, `T-04`, `T-09`).
pub fn build_items(
    cfg: &TaskbarConfig,
    mon: &MonitorInfo,
    windows: &[TaskWindow],
) -> Vec<TaskItem> {
    let mon_name = mon.device_name();
    let visible_windows: Vec<&TaskWindow> = windows
        .iter()
        .filter(|w| match cfg.monitors {
            TaskbarMonitors::PerMonitor => {
                w.monitor_device.is_empty() || w.monitor_device.eq_ignore_ascii_case(&mon_name)
            }
            TaskbarMonitors::AllOnEvery => true,
        })
        .collect();

    let mut out = Vec::new();
    let mut used = vec![false; visible_windows.len()];

    for pin in &cfg.pinned {
        let pin_file = Path::new(&pin.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&pin.path);
        let matched = visible_windows.iter().enumerate().find(|(i, w)| {
            !used[*i]
                && (w
                    .exe_path
                    .as_deref()
                    .is_some_and(|p| p.eq_ignore_ascii_case(&pin.path))
                    || w.exe_name.eq_ignore_ascii_case(pin_file))
        });
        if let Some((i, w)) = matched {
            used[i] = true;
            out.push(TaskItem {
                hwnd: Some(w.hwnd),
                title: w.title.clone(),
                exe_name: w.exe_name.clone(),
                exe_path: w.exe_path.clone().or_else(|| Some(pin.path.clone())),
                active: w.active,
                minimized: w.minimized,
                pinned: true,
            });
        } else {
            out.push(TaskItem {
                hwnd: None,
                title: pin.label.clone(),
                exe_name: pin_file.to_owned(),
                exe_path: Some(pin.path.clone()),
                active: false,
                minimized: false,
                pinned: true,
            });
        }
    }

    for (i, w) in visible_windows.into_iter().enumerate() {
        if !used[i] {
            out.push(TaskItem {
                hwnd: Some(w.hwnd),
                title: w.title.clone(),
                exe_name: w.exe_name.clone(),
                exe_path: w.exe_path.clone(),
                active: w.active,
                minimized: w.minimized,
                pinned: false,
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_platform::window::Hwnd;

    #[test]
    fn build_items_filters_by_monitor_and_merges_pinned() {
        let mon = MonitorInfo {
            device: {
                let mut a = [0u16; 32];
                for (i, ch) in "\\\\.\\DISPLAY1".encode_utf16().enumerate() {
                    a[i] = ch;
                }
                a
            },
            ..Default::default()
        };
        let wins = vec![
            TaskWindow {
                hwnd: Hwnd::from_raw(1),
                pid: 10,
                title: "Not Defteri".into(),
                exe_name: "notepad.exe".into(),
                exe_path: Some(r"C:\Windows\notepad.exe".into()),
                monitor_device: "\\\\.\\DISPLAY1".into(),
                active: true,
                minimized: false,
            },
            TaskWindow {
                hwnd: Hwnd::from_raw(2),
                pid: 20,
                title: "Hesap".into(),
                exe_name: "calc.exe".into(),
                exe_path: None,
                monitor_device: "\\\\.\\DISPLAY2".into(),
                active: false,
                minimized: false,
            },
        ];
        let mut cfg = TaskbarConfig::default();
        cfg.pinned.push(ng_core::config::PinnedApp {
            path: r"C:\Windows\notepad.exe".into(),
            label: "Notepad".into(),
        });
        let per = build_items(&cfg, &mon, &wins);
        assert_eq!(per.len(), 1);
        assert!(per[0].pinned);
        assert!(per[0].active);

        cfg.monitors = TaskbarMonitors::AllOnEvery;
        let all = build_items(&cfg, &mon, &wins);
        assert_eq!(all.len(), 2);
    }
}
