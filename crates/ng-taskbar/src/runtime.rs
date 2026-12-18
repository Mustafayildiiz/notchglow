// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar çalışma zamanı (`T-01..T-10`, `T-13`, `T-14`, `T-18`, `T-23`, `V-06`; ADR 0046).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_core::config::{
    Config, PinnedApp, QuickTile, Taskbar as TaskbarConfig, TaskbarMonitors, Visibility,
};
use ng_core::hotkey::{self, HotkeySlot};
use ng_core::present::{
    CalendarEvent, Command, Detail, MediaCommand, NotifyCommand, NotifyItem, SystemControl,
    SystemSignal,
};
use ng_core::{Event, EventSender, SettingChange, Waker, logging};
use ng_notch::layout::look_of;
use ng_platform::audio_watch::list_endpoints;
use ng_platform::clock;
use ng_platform::event_loop::{APP_TIMER_BASE, HwndWaker, TimerHandle};
use ng_platform::geom::RectPx;
use ng_platform::hotkey::{HotkeyError, HotkeyHandle};
use ng_platform::monitor::{self, MonitorInfo};
use ng_platform::shell::{self, FullscreenHint, ShellEvents};
use ng_platform::taskbar::{
    BottomAppBar, DwmThumbnail, TaskWindow, TaskbarWinWatch, WinTaskbarGuard, activate_or_toggle,
    bring_to_front, close_window, enumerate_windows, snap_window_to_rect, toggle_show_desktop,
    window_icon,
};
use ng_platform::window::{Hwnd, PopupWindow, WindowMsg};
use ng_render::{Gpu, Image, RectDip, Surface};
use ng_theme::Look;

use crate::TaskbarTexts;
use crate::calendar_panel::{self, CalendarHit, CalendarPaintCtx, CalendarPanelLayout};
use crate::control::{
    self, BtDeviceState, ControlHit, ControlLayout, ControlPage, ControlPaintCtx, ControlState,
    MediaSummary,
};
use crate::dock::{self, DockSprings};
use crate::layout::{self, BarLayout, Hit, TaskItem};
use crate::overflow::{self, OverflowEntry, OverflowHit, OverflowLayout, OverflowPaintCtx};
use crate::paint::{self, PaintCtx};
use crate::preview::{
    self, AssistCandidate, PreviewHit, PreviewLayout, PreviewMode, PreviewPaintCtx,
};
use crate::snap::{self, SnapLayout};
use crate::visibility;

const MOD_MEDIA: &str = "media";
const MOD_CALENDAR: &str = "calendar";
const MOD_NOTIFY: &str = "notify";

/// Uygulama döngüsünde notch zamanlayıcılarıyla çakışmayan başlangıç kimliği.
pub const TIMER_BASE: u32 = APP_TIMER_BASE + 0x1000;
const TIMER_DOCK_OFFSET: u32 = 0;
const TIMER_PEEK_OFFSET: u32 = 1;
const TIMER_CLOCK_OFFSET: u32 = 2;
const TIMER_SLOTS_PER_VIEW: usize = 4;

const TIMER_PREVIEW_SHOW: u32 = TIMER_BASE + 900;
const TIMER_PREVIEW_HIDE: u32 = TIMER_BASE + 901;

/// Pencere yerleşimi (`T-18`) global kısayol kimliği (`ng-notch` 1..=3 kullanır).
pub const HOTKEY_SNAP: i32 = 10;

const DOCK_TICK: Duration = Duration::from_millis(16);
const PEEK_HOLD: Duration = Duration::from_millis(350);
const PREVIEW_SHOW_DELAY: Duration = Duration::from_millis(220);
const PREVIEW_HIDE_DELAY: Duration = Duration::from_millis(260);
const MAX_ICON_CACHE: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MsgSrc {
    Bar(usize),
    Peek(usize),
    Preview,
    Panel,
}

type Inbox = Rc<RefCell<VecDeque<(MsgSrc, WindowMsg)>>>;

#[derive(Debug, Clone, Copy)]
struct DragState {
    idx: usize,
    outside: bool,
    reordered: bool,
}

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
    drag_candidate: Option<(usize, f32, f32)>,
    drag: Option<DragState>,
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

#[derive(Debug, Clone, PartialEq)]
enum PanelMode {
    Control(ControlPage),
    Calendar { year: i32, month: u8 },
    Overflow(Vec<OverflowEntry>),
}

struct PanelHost {
    window: PopupWindow,
    surface: Surface,
    mode: PanelMode,
    mon: MonitorInfo,
    bar_right_dip: f32,
    bar_top_px: i32,
    open: bool,
    ctrl_layout: Option<ControlLayout>,
    cal_layout: Option<CalendarPanelLayout>,
    ovf_layout: Option<OverflowLayout>,
    hovered_ctrl: Option<ControlHit>,
    hovered_cal: Option<CalendarHit>,
    hovered_ovf: Option<OverflowHit>,
    pressed_ctrl: Option<ControlHit>,
    pressed_cal: Option<CalendarHit>,
    pressed_ovf: Option<OverflowHit>,
    dragging_slider: Option<ControlHit>,
}

fn local_today_ymd() -> (i32, u8, u8) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() / 86_400) as i64);
    let (mut y, cm, _) = ng_core::time::civil_from_days(days);
    let lt = clock::now();
    if cm == 12 && lt.month == 1 {
        y += 1;
    } else if cm == 1 && lt.month == 12 {
        y -= 1;
    }
    (y as i32, lt.month, lt.day)
}

fn panel_bounds_right_aligned(
    mon: &MonitorInfo,
    bar_right_dip: f32,
    bar_top_px: i32,
    card_w: f32,
    card_h: f32,
) -> RectPx {
    let scale = mon.scale();
    let w_px = (card_w * scale).round() as i32;
    let h_px = (card_h * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let right_px = mon.rect.left + (bar_right_dip * scale).round() as i32;
    let left = (right_px - w_px)
        .max(mon.rect.left + margin)
        .min(mon.rect.right - w_px - margin);
    let bottom = (bar_top_px - margin).max(mon.rect.top + h_px + margin);
    RectPx::new(left, bottom - h_px, left + w_px, bottom)
}

struct PreviewHost {
    window: PopupWindow,
    surface: Surface,
    thumb: Option<DwmThumbnail>,
    mode: PreviewMode,
    layout: PreviewLayout,
    mon: MonitorInfo,
    open: bool,
    pointer_in: bool,
    hovered: Option<PreviewHit>,
    pressed: Option<PreviewHit>,
}

fn contains_dip(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

fn item_order_key(item: &TaskItem) -> String {
    if let Some(p) = item.exe_path.as_deref().filter(|s| !s.is_empty()) {
        p.to_ascii_lowercase()
    } else if !item.exe_name.is_empty() {
        item.exe_name.to_ascii_lowercase()
    } else {
        format!("hwnd:{}", item.hwnd.map_or(0, Hwnd::raw))
    }
}

fn pinned_entry_from_item(item: &TaskItem) -> Option<PinnedApp> {
    let path = item.exe_path.as_deref()?.trim();
    if path.is_empty() {
        return None;
    }
    let label = if !item.title.trim().is_empty() {
        item.title.trim()
    } else if !item.exe_name.trim().is_empty() {
        item.exe_name.trim()
    } else {
        path
    };
    Some(PinnedApp {
        path: path.to_owned(),
        label: label.to_owned(),
    })
}

fn is_frame_host_path(path: Option<&str>) -> bool {
    path.and_then(|p| Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("applicationframehost.exe"))
}

fn register_snap_hotkey(hotkeys: HotkeyHandle, spec: &str) -> bool {
    let spec = spec.trim();
    if spec.is_empty() {
        hotkey::set_blocked(HotkeySlot::SnapLayout, false);
        return false;
    }
    match hotkeys.register(HOTKEY_SNAP, spec) {
        Ok(()) => {
            hotkey::set_blocked(HotkeySlot::SnapLayout, false);
            logging::info("taskbar", "snap_hotkey_registered");
            true
        }
        Err(e) => {
            hotkey::set_blocked(HotkeySlot::SnapLayout, e == HotkeyError::InUse);
            logging::warn("taskbar", e.kind());
            false
        }
    }
}

pub struct Taskbar {
    cfg: Config,
    look: Look,
    texts: TaskbarTexts,
    timers: TimerHandle,
    waker: HwndWaker,
    hotkeys: HotkeyHandle,
    snap_hotkey_ok: bool,
    events: EventSender,
    gpu: Option<Rc<Gpu>>,
    guard: Option<WinTaskbarGuard>,
    watch: Option<TaskbarWinWatch>,
    inbox: Inbox,
    views: Vec<BarView>,
    windows: Vec<TaskWindow>,
    session_order: Vec<String>,
    pending_hover: Option<(usize, usize)>,
    preview: Option<PreviewHost>,
    panel: Option<PanelHost>,
    control: ControlState,
    today_events: Vec<CalendarEvent>,
    notify_items: Vec<NotifyItem>,
    icon_cache: HashMap<String, Option<Image>>,
}

impl Taskbar {
    pub fn new(
        cfg: Config,
        timers: TimerHandle,
        waker: HwndWaker,
        hotkeys: HotkeyHandle,
        events: EventSender,
        texts: TaskbarTexts,
    ) -> Self {
        let look = look_of(&cfg.notch, &cfg.custom);
        let snap_hotkey_ok = register_snap_hotkey(hotkeys, &cfg.taskbar.snap_hotkey);
        let mut tb = Self {
            cfg,
            look,
            texts,
            timers,
            waker,
            hotkeys,
            snap_hotkey_ok,
            events,
            gpu: None,
            guard: None,
            watch: None,
            inbox: Rc::new(RefCell::new(VecDeque::new())),
            views: Vec::new(),
            windows: Vec::new(),
            session_order: Vec::new(),
            pending_hover: None,
            preview: None,
            panel: None,
            control: ControlState::default(),
            today_events: Vec::new(),
            notify_items: Vec::new(),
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

    pub fn set_texts(&mut self, texts: TaskbarTexts) {
        self.texts = texts;
        if self.preview.as_ref().is_some_and(|p| p.open) {
            self.paint_preview();
            self.commit();
        }
        if self.panel.as_ref().is_some_and(|p| p.open) {
            self.refresh_and_paint_panel();
        }
    }

    pub fn set_brightness(&mut self, pct: u8) {
        self.control.brightness_pct = pct.min(100);
        if self
            .panel
            .as_ref()
            .is_some_and(|p| p.open && matches!(p.mode, PanelMode::Control(_)))
        {
            self.refresh_and_paint_panel();
        }
    }

    /// Uygulama olay yolundan medya, takvim, bildirim ve sistem sinyallerini izler (`T-11`, `T-12`, `T-20`).
    pub fn on_event(&mut self, ev: &Event) {
        let mut dirty_ctrl = false;
        let mut dirty_cal = false;
        match ev {
            Event::Present { module, view, .. } => match view.detail.as_deref() {
                Some(Detail::Media(_)) => {
                    self.control.media = (!view.primary.is_empty()).then(|| MediaSummary {
                        title: view.primary.clone(),
                        artist: view.secondary.clone(),
                        playing: view.live,
                    });
                    dirty_ctrl = true;
                }
                Some(Detail::Calendar(cal)) => {
                    let mut list = Vec::new();
                    if let Some(n) = &cal.next
                        && n.day_offset == 0
                    {
                        list.push(n.clone());
                    }
                    for it in &cal.items {
                        if it.day_offset == 0 {
                            list.push(it.clone());
                        }
                    }
                    self.today_events = list;
                    dirty_cal = true;
                }
                Some(Detail::Notify(nd)) => {
                    self.notify_items = nd.items.clone();
                    dirty_cal = true;
                }
                _ if *module == MOD_MEDIA => {
                    self.control.media = (!view.primary.is_empty()).then(|| MediaSummary {
                        title: view.primary.clone(),
                        artist: view.secondary.clone(),
                        playing: view.live,
                    });
                    dirty_ctrl = true;
                }
                _ => {}
            },
            Event::Withdraw { module } => match *module {
                MOD_MEDIA => {
                    self.control.media = None;
                    dirty_ctrl = true;
                }
                MOD_CALENDAR => {
                    self.today_events.clear();
                    dirty_cal = true;
                }
                MOD_NOTIFY => {
                    self.notify_items.clear();
                    dirty_cal = true;
                }
                _ => {}
            },
            Event::System(sig) => {
                match sig {
                    SystemSignal::Wifi { connected, ssid } => {
                        self.control.wifi_on = *connected;
                        self.control.wifi_ssid = ssid.clone();
                    }
                    SystemSignal::BluetoothRadio(on) => self.control.bt_on = *on,
                    SystemSignal::RadiosOff(off) => self.control.radios_off = *off,
                    SystemSignal::Volume { percent, muted } => {
                        self.control.vol_pct = (*percent).min(100);
                        self.control.vol_muted = *muted;
                    }
                    SystemSignal::Mic { muted } => self.control.mic_muted = *muted,
                    SystemSignal::OutputDevice { name } => {
                        self.control.output_device = name.clone();
                    }
                    SystemSignal::BluetoothDevice {
                        name,
                        connected,
                        battery,
                        ..
                    } => {
                        if *connected {
                            if let Some(d) =
                                self.control.bt_devices.iter_mut().find(|d| d.name == *name)
                            {
                                d.battery = battery.or(d.battery);
                            } else {
                                self.control.bt_devices.push(BtDeviceState {
                                    name: name.clone(),
                                    battery: *battery,
                                });
                            }
                        } else {
                            self.control.bt_devices.retain(|d| d.name != *name);
                        }
                    }
                }
                dirty_ctrl = true;
            }
            _ => {}
        }
        if let Some(p) = &self.panel
            && p.open
        {
            let refresh = match p.mode {
                PanelMode::Control(_) => dirty_ctrl,
                PanelMode::Calendar { .. } => dirty_cal,
                PanelMode::Overflow(_) => false,
            };
            if refresh {
                self.refresh_and_paint_panel();
            }
        }
    }

    pub fn hold_hotkeys(&mut self, hold: bool) {
        if hold {
            if self.snap_hotkey_ok {
                self.hotkeys.unregister(HOTKEY_SNAP);
                self.snap_hotkey_ok = false;
            }
        } else {
            self.snap_hotkey_ok = register_snap_hotkey(self.hotkeys, &self.cfg.taskbar.snap_hotkey);
        }
    }

    pub fn apply_config(&mut self, cfg: &Config) {
        if self.cfg.taskbar.snap_hotkey != cfg.taskbar.snap_hotkey {
            if self.snap_hotkey_ok {
                self.hotkeys.unregister(HOTKEY_SNAP);
            }
            self.snap_hotkey_ok = register_snap_hotkey(self.hotkeys, &cfg.taskbar.snap_hotkey);
        }
        let was_enabled = self.cfg.taskbar.enabled;
        let only_bar_items_changed = was_enabled
            && cfg.taskbar.enabled
            && self.cfg.notch.theme == cfg.notch.theme
            && self.cfg.notch.tone == cfg.notch.tone
            && self.cfg.custom == cfg.custom
            && self.cfg.taskbar.style == cfg.taskbar.style
            && self.cfg.taskbar.visibility == cfg.taskbar.visibility
            && self.cfg.taskbar.monitors == cfg.taskbar.monitors
            && self.cfg.taskbar.height == cfg.taskbar.height
            && self.cfg.taskbar.icon_size == cfg.taskbar.icon_size
            && self.cfg.taskbar.bottom_gap == cfg.taskbar.bottom_gap
            && (self.cfg.taskbar.pinned != cfg.taskbar.pinned
                || self.cfg.taskbar.quick_tiles != cfg.taskbar.quick_tiles);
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
        } else if only_bar_items_changed {
            self.sync_all_items();
            self.reevaluate_all();
            if self.panel.as_ref().is_some_and(|p| p.open) {
                self.refresh_and_paint_panel();
            }
        } else if rebuild_needed {
            self.rebuild_views();
        }
    }

    /// Global `Win+Alt+Z` kısayoluyla etkin pencere için Pencere Yerleşimi seçicisini açar (`T-18`).
    pub fn on_snap_hotkey(&mut self) {
        let Some(fg) = shell::foreground() else {
            return;
        };
        if fg.ignorable {
            return;
        }
        self.windows = enumerate_windows();
        let Some(win_info) = self.windows.iter().find(|w| w.hwnd == fg.hwnd) else {
            return;
        };
        let mon = monitor::of_window(fg.hwnd)
            .or_else(|| monitor::all().into_iter().next())
            .unwrap_or_default();
        let mode = PreviewMode::SnapStandalone {
            hwnd: fg.hwnd,
            title: win_info.title.clone(),
        };
        let (cw, ch) = mode.card_size();
        let bounds = preview::card_bounds_centered(mon.rect, mon.scale(), cw, ch);
        self.show_preview(mon, bounds, mode);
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
        self.close_preview();
        self.close_panel();
        if self.cfg.taskbar.enabled {
            self.rebuild_views();
        }
    }

    pub fn on_resume(&mut self) {
        self.close_preview();
        self.close_panel();
        self.preview = None;
        self.panel = None;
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
        if id == TIMER_PREVIEW_SHOW {
            self.timers.stop(id);
            if let Some((view_idx, item_idx)) = self.pending_hover.take() {
                self.open_hover_preview(view_idx, item_idx);
            }
            return;
        }
        if id == TIMER_PREVIEW_HIDE {
            self.timers.stop(id);
            let bar_has_ptr = self.views.iter().any(|v| v.pointer_in);
            let prev_has_ptr = self.preview.as_ref().is_some_and(|p| p.pointer_in);
            let is_hover_mode = self
                .preview
                .as_ref()
                .is_some_and(|p| matches!(p.mode, PreviewMode::HoverWindow { .. }));
            if is_hover_mode && !bar_has_ptr && !prev_has_ptr {
                self.close_preview();
            }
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
        for (src, msg) in drained {
            match src {
                MsgSrc::Bar(idx) | MsgSrc::Peek(idx) if idx >= self.views.len() => continue,
                _ => {}
            }
            self.handle_msg(src, msg);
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
        self.close_preview();
        self.close_panel();
        self.preview = None;
        self.panel = None;
        self.views.clear();
        self.icon_cache.clear();
        self.gpu = None;
        self.watch = None;
        self.guard = None;
    }

    fn stop_all_timers(&self) {
        self.timers.stop(TIMER_PREVIEW_SHOW);
        self.timers.stop(TIMER_PREVIEW_HIDE);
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
        self.close_preview();
        self.close_panel();
        self.preview = None;
        self.panel = None;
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
        self.close_preview();
        self.close_panel();
        self.preview = None;
        self.panel = None;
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
                sink.borrow_mut().push_back((MsgSrc::Bar(idx), msg));
                Waker::wake(&waker);
            }) else {
                continue;
            };

            let peek_bounds = layout::peek_strip_bounds(&mon);
            let sink_p = Rc::clone(&self.inbox);
            let Ok(peek_window) =
                PopupWindow::new("NotchGlow.TaskbarPeek", peek_bounds, move |msg| {
                    sink_p.borrow_mut().push_back((MsgSrc::Peek(idx), msg));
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

            let mut items = build_items(&self.cfg.taskbar, &mon, &self.windows);
            apply_session_order(&mut items, &self.session_order);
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
                drag_candidate: None,
                drag: None,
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
            if v.drag.is_some() {
                continue;
            }
            let mut next = build_items(&self.cfg.taskbar, &v.mon, &self.windows);
            apply_session_order(&mut next, &self.session_order);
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

    fn handle_msg(&mut self, src: MsgSrc, msg: WindowMsg) {
        match src {
            MsgSrc::Preview => {
                self.handle_preview_msg(msg);
            }
            MsgSrc::Panel => {
                self.handle_panel_msg(msg);
            }
            MsgSrc::Peek(idx) => {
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
            MsgSrc::Bar(idx) => self.handle_bar_msg(idx, msg),
        }
    }

    fn handle_bar_msg(&mut self, idx: usize, msg: WindowMsg) {
        match msg {
            WindowMsg::MouseMove { x, y } => {
                self.timers.stop(BarView::timer_id(idx, TIMER_PEEK_OFFSET));
                self.timers.stop(TIMER_PREVIEW_HIDE);
                let (xd, yd) = {
                    let s = self.views[idx].mon.scale();
                    (x as f32 / s, y as f32 / s)
                };

                // Sürükleme aktifse sırayı canlı güncelle (`T-23`).
                if self.views[idx].drag.is_some() {
                    self.update_drag(idx, xd, yd);
                    return;
                }
                if let Some((di, sx, sy)) = self.views[idx].drag_candidate
                    && (xd - sx).hypot(yd - sy) > 6.0
                    && di < self.views[idx].items.len()
                {
                    self.views[idx].drag_candidate = None;
                    self.views[idx].pressed = None;
                    self.views[idx].drag = Some(DragState {
                        idx: di,
                        outside: false,
                        reordered: false,
                    });
                    self.pending_hover = None;
                    self.timers.stop(TIMER_PREVIEW_SHOW);
                    self.close_preview();
                    self.views[idx].window.capture();
                    self.update_drag(idx, xd, yd);
                    return;
                }

                let (hovered, need_hover_repaint, is_open_app) = {
                    let v = &mut self.views[idx];
                    let hovered = layout::hit_test(&v.layout, xd, yd);
                    let need_hover_repaint = hovered != v.hovered;
                    v.pointer_in = true;
                    v.peeking = true;
                    v.cursor_x = Some(xd);
                    v.hovered = hovered;
                    let is_open_app = match hovered {
                        Some(Hit::App(i)) => v.items.get(i).and_then(|it| it.hwnd),
                        _ => None,
                    };
                    (hovered, need_hover_repaint, is_open_app)
                };

                if let (Some(Hit::App(i)), Some(hwnd)) = (hovered, is_open_app) {
                    let already_showing = self.preview.as_ref().is_some_and(|p| {
                        p.open
                            && matches!(p.mode, PreviewMode::HoverWindow { hwnd: cur, .. } if cur == hwnd)
                    });
                    if !already_showing && self.pending_hover != Some((idx, i)) {
                        self.pending_hover = Some((idx, i));
                        self.timers.start(TIMER_PREVIEW_SHOW, PREVIEW_SHOW_DELAY);
                    }
                } else {
                    self.pending_hover = None;
                    self.timers.stop(TIMER_PREVIEW_SHOW);
                    if self.preview.as_ref().is_some_and(|p| p.open) {
                        self.timers.start(TIMER_PREVIEW_HIDE, PREVIEW_HIDE_DELAY);
                    }
                }

                let v = &mut self.views[idx];
                let scale = v.mon.scale();
                let targets = dock::targets_for(v.cursor_x, &v.layout.app_centers_x);
                let reduce = self.cfg.custom.reduce_motion;
                v.springs.set_targets(&targets, reduce);
                if reduce {
                    let mon_w = v.mon.rect.width() as f32 / scale;
                    v.layout =
                        layout::compute(mon_w, &self.cfg.taskbar, &v.items, &targets, v.hovered);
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
                let is_dragging = self.views[idx].drag.is_some();
                if is_dragging {
                    return;
                }
                self.pending_hover = None;
                self.timers.stop(TIMER_PREVIEW_SHOW);
                if self.preview.as_ref().is_some_and(|p| p.open) {
                    self.timers.start(TIMER_PREVIEW_HIDE, PREVIEW_HIDE_DELAY);
                }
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
                    v.layout = layout::compute(mon_w, &self.cfg.taskbar, &v.items, &targets, None);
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
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                let hit = layout::hit_test(&v.layout, xd, yd);
                v.pressed = hit;
                v.drag_candidate = match hit {
                    Some(Hit::App(i)) => Some((i, xd, yd)),
                    _ => None,
                };
                self.paint_view(idx);
                self.commit();
            }
            WindowMsg::LButtonUp { x, y } => {
                self.views[idx].drag_candidate = None;
                if let Some(drag) = self.views[idx].drag.take() {
                    self.views[idx].window.release();
                    self.finish_drag(idx, drag);
                    return;
                }
                let action = {
                    let v = &mut self.views[idx];
                    let scale = v.mon.scale();
                    let hit = layout::hit_test(&v.layout, x as f32 / scale, y as f32 / scale);
                    v.pressed.take().filter(|p| Some(*p) == hit)
                };
                self.paint_view(idx);
                self.commit();
                if let Some(hit) = action {
                    self.close_preview();
                    self.activate_hit(idx, hit);
                }
            }
            WindowMsg::CaptureChanged => {
                let v = &mut self.views[idx];
                v.drag = None;
                v.drag_candidate = None;
                v.pressed = None;
                self.paint_view(idx);
                self.commit();
            }
            WindowMsg::DpiChanged { .. } | WindowMsg::DisplayChanged => {
                self.close_preview();
                self.rebuild_views();
            }
            _ => {}
        }
    }

    fn update_drag(&mut self, idx: usize, xd: f32, yd: f32) {
        let Some(mut drag) = self.views[idx].drag else {
            return;
        };
        drag.outside = !contains_dip(self.views[idx].layout.bar_shape.rect.inflate(18.0), xd, yd);

        if drag.idx > 0
            && let Some(&prev_cx) = self.views[idx].layout.app_centers_x.get(drag.idx - 1)
            && xd < prev_cx
            && self.views[idx].items[drag.idx].pinned == self.views[idx].items[drag.idx - 1].pinned
        {
            self.views[idx].items.swap(drag.idx, drag.idx - 1);
            drag.idx -= 1;
            drag.reordered = true;
        } else if drag.idx + 1 < self.views[idx].items.len()
            && let Some(&next_cx) = self.views[idx].layout.app_centers_x.get(drag.idx + 1)
            && xd > next_cx
            && self.views[idx].items[drag.idx].pinned == self.views[idx].items[drag.idx + 1].pinned
        {
            self.views[idx].items.swap(drag.idx, drag.idx + 1);
            drag.idx += 1;
            drag.reordered = true;
        }

        let v = &mut self.views[idx];
        v.drag = Some(drag);
        v.hovered = Some(Hit::App(drag.idx));
        let targets = vec![1.0f32; v.items.len()];
        v.springs.set_targets(&targets, true);
        let mon_w = v.mon.rect.width() as f32 / v.mon.scale();
        v.layout = layout::compute(mon_w, &self.cfg.taskbar, &v.items, &targets, None);
        self.paint_view(idx);
        self.commit();
    }

    fn finish_drag(&mut self, idx: usize, drag: DragState) {
        let item = self
            .views
            .get(idx)
            .and_then(|v| v.items.get(drag.idx))
            .cloned();
        if drag.outside
            && let Some(it) = &item
            && it.pinned
        {
            self.unpin_item(it);
        } else if drag.reordered {
            if item.as_ref().is_some_and(|it| it.pinned) {
                let next: Vec<PinnedApp> = self.views[idx]
                    .items
                    .iter()
                    .filter(|it| it.pinned)
                    .filter_map(pinned_entry_from_item)
                    .collect();
                let clean = TaskbarConfig::sanitize_pinned(next);
                self.cfg.taskbar.pinned = clean.clone();
                let _ = self
                    .events
                    .send(Event::Setting(SettingChange::TaskbarPinned(clean)));
                self.sync_all_items();
            } else {
                self.session_order = self.views[idx]
                    .items
                    .iter()
                    .filter(|it| !it.pinned)
                    .map(item_order_key)
                    .collect();
                self.sync_all_items();
            }
        }
        let v = &mut self.views[idx];
        let scales = v.springs.scales();
        let mon_w = v.mon.rect.width() as f32 / v.mon.scale();
        v.layout = layout::compute(mon_w, &self.cfg.taskbar, &v.items, &scales, v.hovered);
        self.paint_view(idx);
        self.commit();
    }

    fn handle_preview_msg(&mut self, msg: WindowMsg) {
        let Some(scale) = self.preview.as_ref().map(|p| p.mon.scale()) else {
            return;
        };
        match msg {
            WindowMsg::MouseMove { x, y } => {
                self.timers.stop(TIMER_PREVIEW_HIDE);
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                let changed = if let Some(p) = &mut self.preview {
                    p.pointer_in = true;
                    let h = preview::hit_test(&p.layout, xd, yd);
                    let diff = h != p.hovered;
                    p.hovered = h;
                    diff
                } else {
                    false
                };
                if changed {
                    self.paint_preview();
                    self.commit();
                }
            }
            WindowMsg::MouseLeave => {
                if let Some(p) = &mut self.preview {
                    p.pointer_in = false;
                    p.hovered = None;
                    p.pressed = None;
                }
                self.paint_preview();
                self.commit();
                if self
                    .preview
                    .as_ref()
                    .is_some_and(|p| matches!(p.mode, PreviewMode::HoverWindow { .. }))
                {
                    self.timers.start(TIMER_PREVIEW_HIDE, PREVIEW_HIDE_DELAY);
                }
            }
            WindowMsg::LButtonDown { x, y } => {
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                if let Some(p) = &mut self.preview {
                    p.pressed = preview::hit_test(&p.layout, xd, yd);
                }
                self.paint_preview();
                self.commit();
            }
            WindowMsg::LButtonUp { x, y } => {
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                let action = if let Some(p) = &mut self.preview {
                    let hit = preview::hit_test(&p.layout, xd, yd);
                    p.pressed.take().filter(|prev| Some(*prev) == hit)
                } else {
                    None
                };
                if let Some(hit) = action {
                    self.activate_preview_hit(hit);
                } else {
                    self.paint_preview();
                    self.commit();
                }
            }
            WindowMsg::CaptureChanged => {
                if let Some(p) = &mut self.preview {
                    p.pressed = None;
                }
                self.paint_preview();
                self.commit();
            }
            _ => {}
        }
    }

    fn activate_preview_hit(&mut self, hit: PreviewHit) {
        let Some(mode) = self.preview.as_ref().map(|p| p.mode.clone()) else {
            return;
        };
        match (mode, hit) {
            (
                PreviewMode::HoverWindow {
                    hwnd,
                    exe_path,
                    title,
                    pinned,
                },
                PreviewHit::Pin,
            ) => {
                if pinned {
                    let dummy = TaskItem {
                        hwnd: Some(hwnd),
                        title,
                        exe_name: String::new(),
                        exe_path,
                        active: false,
                        minimized: false,
                        pinned: true,
                    };
                    self.unpin_item(&dummy);
                } else if let Some(path) = exe_path.as_deref().filter(|s| !s.is_empty()) {
                    let app = PinnedApp {
                        path: path.to_owned(),
                        label: if title.trim().is_empty() {
                            path.to_owned()
                        } else {
                            title
                        },
                    };
                    let mut next = self.cfg.taskbar.pinned.clone();
                    next.push(app);
                    let clean = TaskbarConfig::sanitize_pinned(next);
                    self.cfg.taskbar.pinned = clean.clone();
                    let _ = self
                        .events
                        .send(Event::Setting(SettingChange::TaskbarPinned(clean)));
                    self.sync_all_items();
                }
                if let Some(p) = &mut self.preview
                    && let PreviewMode::HoverWindow { pinned: cur, .. } = &mut p.mode
                {
                    *cur = !*cur;
                }
                self.paint_preview();
                self.commit();
            }
            (PreviewMode::HoverWindow { hwnd, .. }, PreviewHit::Close) => {
                self.close_preview();
                close_window(hwnd);
            }
            (PreviewMode::SnapStandalone { .. }, PreviewHit::Close) => {
                self.close_preview();
            }
            (PreviewMode::HoverWindow { hwnd, .. }, PreviewHit::Thumbnail) => {
                self.close_preview();
                bring_to_front(hwnd);
            }
            (
                PreviewMode::HoverWindow { hwnd, .. } | PreviewMode::SnapStandalone { hwnd, .. },
                PreviewHit::SnapZone(layout, zone_idx),
            ) => {
                self.apply_snap_zone(hwnd, layout, zone_idx);
            }
            (
                PreviewMode::SnapAssist {
                    layout,
                    mut filled,
                    next_zone,
                    mut candidates,
                },
                PreviewHit::AssistWindow(cand_idx),
            ) => {
                let Some(mon) = self.preview.as_ref().map(|p| p.mon) else {
                    self.close_preview();
                    return;
                };
                if cand_idx >= candidates.len() {
                    return;
                }
                let cand = candidates.remove(cand_idx);
                let work = self.work_area_for(&mon);
                if let Some(&z) = snap::zones(layout).get(next_zone) {
                    snap_window_to_rect(cand.hwnd, snap::zone_rect_px(work, z));
                }
                filled.push(next_zone);
                let total = snap::zones(layout).len();
                let next_empty = (0..total).find(|i| !filled.contains(i));
                if let Some(nz) = next_empty
                    && !candidates.is_empty()
                {
                    let next_mode = PreviewMode::SnapAssist {
                        layout,
                        filled,
                        next_zone: nz,
                        candidates,
                    };
                    let (cw, ch) = next_mode.card_size();
                    let bounds = preview::card_bounds_centered(mon.rect, mon.scale(), cw, ch);
                    self.show_preview(mon, bounds, next_mode);
                } else {
                    self.close_preview();
                }
            }
            (_, PreviewHit::AssistSkip) => {
                self.close_preview();
            }
            _ => {}
        }
    }

    fn work_area_for(&self, mon: &MonitorInfo) -> RectPx {
        let mon_name = mon.device_name();
        monitor::all()
            .into_iter()
            .find(|m| m.device_name().eq_ignore_ascii_case(&mon_name))
            .map_or(mon.work, |m| m.work)
    }

    fn apply_snap_zone(&mut self, hwnd: Hwnd, layout: SnapLayout, zone_idx: usize) {
        let Some(mon) = self.preview.as_ref().map(|p| p.mon) else {
            self.close_preview();
            return;
        };
        let work = self.work_area_for(&mon);
        let zs = snap::zones(layout);
        let Some(&z) = zs.get(zone_idx) else {
            self.close_preview();
            return;
        };
        snap_window_to_rect(hwnd, snap::zone_rect_px(work, z));

        let mon_name = mon.device_name();
        let candidates: Vec<AssistCandidate> = self
            .windows
            .iter()
            .filter(|w| w.hwnd != hwnd)
            .filter(|w| match self.cfg.taskbar.monitors {
                TaskbarMonitors::PerMonitor => {
                    w.monitor_device.is_empty() || w.monitor_device.eq_ignore_ascii_case(&mon_name)
                }
                TaskbarMonitors::AllOnEvery => true,
            })
            .take(4)
            .map(|w| AssistCandidate {
                hwnd: w.hwnd,
                title: w.title.clone(),
                exe_name: w.exe_name.clone(),
                exe_path: w.exe_path.clone(),
            })
            .collect();

        let filled = vec![zone_idx];
        let next_empty = (0..zs.len()).find(|i| *i != zone_idx);
        if let Some(next_zone) = next_empty
            && !candidates.is_empty()
        {
            let mode = PreviewMode::SnapAssist {
                layout,
                filled,
                next_zone,
                candidates,
            };
            let (cw, ch) = mode.card_size();
            let bounds = preview::card_bounds_centered(mon.rect, mon.scale(), cw, ch);
            self.show_preview(mon, bounds, mode);
        } else {
            self.close_preview();
        }
    }

    fn unpin_item(&mut self, item: &TaskItem) {
        let path = item.exe_path.as_deref().unwrap_or("");
        let next: Vec<PinnedApp> = self
            .cfg
            .taskbar
            .pinned
            .iter()
            .filter(|p| {
                !p.path.eq_ignore_ascii_case(path)
                    && (item.exe_name.is_empty()
                        || Path::new(&p.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_none_or(|n| !n.eq_ignore_ascii_case(&item.exe_name)))
            })
            .cloned()
            .collect();
        if next.len() != self.cfg.taskbar.pinned.len() {
            self.cfg.taskbar.pinned = next.clone();
            let _ = self
                .events
                .send(Event::Setting(SettingChange::TaskbarPinned(next)));
            self.sync_all_items();
        }
    }

    fn open_hover_preview(&mut self, view_idx: usize, item_idx: usize) {
        let Some(v) = self.views.get(view_idx) else {
            return;
        };
        if !v.visible || v.drag.is_some() {
            return;
        }
        let Some(item) = v.items.get(item_idx) else {
            return;
        };
        let Some(hwnd) = item.hwnd else {
            return;
        };
        let Some(&anchor_x) = v.layout.app_centers_x.get(item_idx) else {
            return;
        };
        let mon = v.mon;
        let bar_top_px = mon.rect.top + (v.layout.bar_shape.rect.y * mon.scale()).round() as i32;
        let mode = PreviewMode::HoverWindow {
            hwnd,
            title: item.title.clone(),
            exe_path: item.exe_path.clone(),
            pinned: item.pinned,
        };
        let (cw, ch) = mode.card_size();
        let bounds =
            preview::card_bounds_above_slot(mon.rect, mon.scale(), anchor_x, bar_top_px, cw, ch);
        self.show_preview(mon, bounds, mode);
    }

    fn show_preview(&mut self, mon: MonitorInfo, bounds: RectPx, mode: PreviewMode) {
        self.close_panel();
        self.timers.stop(TIMER_PREVIEW_HIDE);
        let Some(gpu) = self.ensure_gpu() else {
            return;
        };
        let layout = preview::compute_layout(&mode);
        let size_px = (bounds.width().max(1) as u32, bounds.height().max(1) as u32);

        if self.preview.is_none() {
            let waker = self.waker;
            let sink = Rc::clone(&self.inbox);
            let Ok(window) = PopupWindow::new("NotchGlow.TaskbarPreview", bounds, move |msg| {
                sink.borrow_mut().push_back((MsgSrc::Preview, msg));
                Waker::wake(&waker);
            }) else {
                return;
            };
            let Ok(surface) = Surface::new(&gpu, window.hwnd(), size_px, mon.dpi) else {
                return;
            };
            self.preview = Some(PreviewHost {
                window,
                surface,
                thumb: None,
                mode: mode.clone(),
                layout: layout.clone(),
                mon,
                open: false,
                pointer_in: false,
                hovered: None,
                pressed: None,
            });
        }

        let Some(p) = self.preview.as_mut() else {
            return;
        };
        p.thumb = None;
        let _ = p.window.set_bounds(bounds);
        if let Err(err) = p.surface.resize(size_px, mon.dpi) {
            logging::warn("taskbar", err.kind);
            return;
        }
        p.mode = mode;
        p.layout = layout;
        p.mon = mon;
        p.open = true;
        p.hovered = None;
        p.pressed = None;

        self.paint_preview();
        self.commit();

        let Some(p) = self.preview.as_mut() else {
            return;
        };
        p.window.show();
        let _ = p.window.reassert_topmost();

        if let (PreviewMode::HoverWindow { hwnd, .. }, Some(tr)) = (&p.mode, p.layout.thumb_rect)
            && let Some(th) = DwmThumbnail::register(p.window.hwnd(), *hwnd)
        {
            let s = p.mon.scale();
            let box_px = RectPx::new(
                (tr.x * s).round() as i32,
                (tr.y * s).round() as i32,
                (tr.right() * s).round() as i32,
                (tr.bottom() * s).round() as i32,
            );
            let dst = th
                .source_size()
                .map_or(box_px, |(sw, sh)| snap::fit_thumbnail_rect(box_px, sw, sh));
            let _ = th.update(dst, 255);
            p.thumb = Some(th);
        }
    }

    fn close_preview(&mut self) {
        self.timers.stop(TIMER_PREVIEW_SHOW);
        self.timers.stop(TIMER_PREVIEW_HIDE);
        self.pending_hover = None;
        if let Some(p) = &mut self.preview {
            p.thumb = None;
            p.open = false;
            p.pointer_in = false;
            p.hovered = None;
            p.pressed = None;
            p.window.hide();
        }
    }

    fn paint_preview(&mut self) {
        let Some(assist_candidates) = self.preview.as_ref().map(|p| match &p.mode {
            PreviewMode::SnapAssist { candidates, .. } => candidates.clone(),
            _ => Vec::new(),
        }) else {
            return;
        };
        let mut assist_icons = Vec::with_capacity(assist_candidates.len());
        for cand in &assist_candidates {
            assist_icons.push(self.assist_icon_for(cand));
        }

        let Some(p) = self.preview.as_mut() else {
            return;
        };
        let look = self.look;
        let texts = &self.texts.preview;
        let ctx = PreviewPaintCtx {
            mode: &p.mode,
            layout: &p.layout,
            look,
            texts,
            hovered: p.hovered,
            pressed: p.pressed,
            assist_icons: &assist_icons,
        };
        if let Err(err) = p.surface.draw(|painter| preview::paint(painter, &ctx)) {
            logging::warn("taskbar", err.kind);
        }
    }

    fn assist_icon_for(&mut self, cand: &AssistCandidate) -> Option<Image> {
        let dummy = TaskItem {
            hwnd: Some(cand.hwnd),
            title: cand.title.clone(),
            exe_name: cand.exe_name.clone(),
            exe_path: cand.exe_path.clone(),
            active: false,
            minimized: false,
            pinned: false,
        };
        if self.views.is_empty() {
            return None;
        }
        self.icon_for(0, &dummy)
    }

    fn activate_hit(&mut self, idx: usize, hit: Hit) {
        match hit {
            Hit::Launcher => {
                let _ = self.events.send(Event::OpenSettings);
            }
            Hit::SystemArea => {
                let already = self
                    .panel
                    .as_ref()
                    .is_some_and(|p| p.open && matches!(p.mode, PanelMode::Control(_)));
                if already {
                    self.close_panel();
                } else {
                    self.control.outputs = list_endpoints(false);
                    self.control.inputs = list_endpoints(true);
                    self.open_panel_for_view(idx, PanelMode::Control(ControlPage::Main));
                }
            }
            Hit::Clock => {
                let already = self
                    .panel
                    .as_ref()
                    .is_some_and(|p| p.open && matches!(p.mode, PanelMode::Calendar { .. }));
                if already {
                    self.close_panel();
                } else {
                    let (y, m, _) = local_today_ymd();
                    self.open_panel_for_view(idx, PanelMode::Calendar { year: y, month: m });
                }
            }
            Hit::Overflow => {
                let already = self
                    .panel
                    .as_ref()
                    .is_some_and(|p| p.open && matches!(p.mode, PanelMode::Overflow(_)));
                if already {
                    self.close_panel();
                } else {
                    let entries = self.overflow_entries_for_view(idx);
                    self.open_panel_for_view(idx, PanelMode::Overflow(entries));
                }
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

    fn overflow_entries_for_view(&self, idx: usize) -> Vec<OverflowEntry> {
        let Some(v) = self.views.get(idx) else {
            return Vec::new();
        };
        let mon_name = v.mon.device_name();
        let mut wins: Vec<&TaskWindow> = self
            .windows
            .iter()
            .filter(|w| match self.cfg.taskbar.monitors {
                TaskbarMonitors::PerMonitor => {
                    w.monitor_device.is_empty() || w.monitor_device.eq_ignore_ascii_case(&mon_name)
                }
                TaskbarMonitors::AllOnEvery => true,
            })
            .collect();
        // Küçültülmüş veya arka plandaki pencereler önce listelenir (`T-16`).
        wins.sort_by_key(|w| (!w.minimized, w.active));
        wins.into_iter()
            .take(6)
            .map(|w| {
                let pinned = self.cfg.taskbar.pinned.iter().any(|p| {
                    w.exe_path
                        .as_deref()
                        .is_some_and(|ep| ep.eq_ignore_ascii_case(&p.path))
                });
                OverflowEntry {
                    hwnd: w.hwnd,
                    title: w.title.clone(),
                    exe_name: w.exe_name.clone(),
                    exe_path: w.exe_path.clone(),
                    pinned,
                }
            })
            .collect()
    }

    fn open_panel_for_view(&mut self, idx: usize, mode: PanelMode) {
        let Some(v) = self.views.get(idx) else {
            return;
        };
        let mon = v.mon;
        let bar_right_dip = v.layout.bar_shape.rect.right();
        let bar_top_px = mon.rect.top + (v.layout.bar_shape.rect.y * mon.scale()).round() as i32;
        self.close_preview();
        let Some(gpu) = self.ensure_gpu() else {
            return;
        };
        let (cw, ch) = self.panel_size_for(&mode);
        let bounds = panel_bounds_right_aligned(&mon, bar_right_dip, bar_top_px, cw, ch);
        let size_px = (bounds.width().max(1) as u32, bounds.height().max(1) as u32);

        if self.panel.is_none() {
            let waker = self.waker;
            let sink = Rc::clone(&self.inbox);
            let Ok(window) = PopupWindow::new("NotchGlow.TaskbarPanel", bounds, move |msg| {
                sink.borrow_mut().push_back((MsgSrc::Panel, msg));
                Waker::wake(&waker);
            }) else {
                return;
            };
            let Ok(surface) = Surface::new(&gpu, window.hwnd(), size_px, mon.dpi) else {
                return;
            };
            self.panel = Some(PanelHost {
                window,
                surface,
                mode: mode.clone(),
                mon,
                bar_right_dip,
                bar_top_px,
                open: false,
                ctrl_layout: None,
                cal_layout: None,
                ovf_layout: None,
                hovered_ctrl: None,
                hovered_cal: None,
                hovered_ovf: None,
                pressed_ctrl: None,
                pressed_cal: None,
                pressed_ovf: None,
                dragging_slider: None,
            });
        }
        let Some(p) = self.panel.as_mut() else {
            return;
        };
        p.mode = mode;
        p.mon = mon;
        p.bar_right_dip = bar_right_dip;
        p.bar_top_px = bar_top_px;
        p.open = true;
        p.hovered_ctrl = None;
        p.hovered_cal = None;
        p.hovered_ovf = None;
        p.pressed_ctrl = None;
        p.pressed_cal = None;
        p.pressed_ovf = None;
        p.dragging_slider = None;
        self.refresh_and_paint_panel();
        if let Some(p) = &self.panel {
            p.window.show();
            let _ = p.window.reassert_topmost();
        }
    }

    fn panel_size_for(&self, mode: &PanelMode) -> (f32, f32) {
        match mode {
            PanelMode::Control(page) => {
                let l =
                    control::compute_layout(*page, &self.control, &self.cfg.taskbar.quick_tiles);
                (l.win_w, l.win_h)
            }
            PanelMode::Calendar { .. } => {
                let l = calendar_panel::compute_layout(&self.notify_items, &self.today_events);
                (l.win_w, l.win_h)
            }
            PanelMode::Overflow(entries) => {
                let l = overflow::compute_layout(entries);
                (l.win_w, l.win_h)
            }
        }
    }

    fn close_panel(&mut self) {
        if let Some(p) = &mut self.panel {
            p.open = false;
            p.dragging_slider = None;
            p.hovered_ctrl = None;
            p.hovered_cal = None;
            p.hovered_ovf = None;
            p.window.hide();
        }
    }

    fn refresh_and_paint_panel(&mut self) {
        let Some(mode) = self
            .panel
            .as_ref()
            .filter(|p| p.open)
            .map(|p| p.mode.clone())
        else {
            return;
        };
        let (mon, bar_right_dip, bar_top_px) = {
            let Some(p) = &self.panel else { return };
            (p.mon, p.bar_right_dip, p.bar_top_px)
        };
        let (cw, ch) = self.panel_size_for(&mode);
        let bounds = panel_bounds_right_aligned(&mon, bar_right_dip, bar_top_px, cw, ch);
        let size_px = (bounds.width().max(1) as u32, bounds.height().max(1) as u32);

        let mut ovf_icons = Vec::new();
        if let PanelMode::Overflow(entries) = &mode {
            for e in entries {
                let dummy = TaskItem {
                    hwnd: Some(e.hwnd),
                    title: e.title.clone(),
                    exe_name: e.exe_name.clone(),
                    exe_path: e.exe_path.clone(),
                    active: false,
                    minimized: false,
                    pinned: e.pinned,
                };
                ovf_icons.push(if self.views.is_empty() {
                    None
                } else {
                    self.icon_for(0, &dummy)
                });
            }
        }

        let Some(p) = self.panel.as_mut() else {
            return;
        };
        let _ = p.window.set_bounds(bounds);
        if let Err(err) = p.surface.resize(size_px, mon.dpi) {
            logging::warn("taskbar", err.kind);
            return;
        }
        let look = self.look;
        match &p.mode {
            PanelMode::Control(page) => {
                let layout =
                    control::compute_layout(*page, &self.control, &self.cfg.taskbar.quick_tiles);
                let ctx = ControlPaintCtx {
                    page: *page,
                    state: &self.control,
                    quick_tiles: &self.cfg.taskbar.quick_tiles,
                    layout: &layout,
                    look,
                    texts: &self.texts.control,
                    hovered: p.hovered_ctrl,
                };
                if let Err(err) = p.surface.draw(|painter| control::paint(painter, &ctx)) {
                    logging::warn("taskbar", err.kind);
                }
                p.ctrl_layout = Some(layout);
            }
            PanelMode::Calendar { year, month } => {
                let layout = calendar_panel::compute_layout(&self.notify_items, &self.today_events);
                let ctx = CalendarPaintCtx {
                    year: *year,
                    month: *month,
                    today_ymd: local_today_ymd(),
                    notifies: &self.notify_items,
                    today_events: &self.today_events,
                    layout: &layout,
                    look,
                    texts: &self.texts.calendar,
                    hovered: p.hovered_cal,
                };
                if let Err(err) = p
                    .surface
                    .draw(|painter| calendar_panel::paint(painter, &ctx))
                {
                    logging::warn("taskbar", err.kind);
                }
                p.cal_layout = Some(layout);
            }
            PanelMode::Overflow(entries) => {
                let layout = overflow::compute_layout(entries);
                let ctx = OverflowPaintCtx {
                    entries,
                    icons: &ovf_icons,
                    layout: &layout,
                    look,
                    texts: &self.texts.overflow,
                    hovered: p.hovered_ovf,
                };
                if let Err(err) = p.surface.draw(|painter| overflow::paint(painter, &ctx)) {
                    logging::warn("taskbar", err.kind);
                }
                p.ovf_layout = Some(layout);
            }
        }
        self.commit();
    }

    fn handle_panel_msg(&mut self, msg: WindowMsg) {
        let Some((scale, mode)) = self
            .panel
            .as_ref()
            .filter(|p| p.open)
            .map(|p| (p.mon.scale(), p.mode.clone()))
        else {
            return;
        };
        match msg {
            WindowMsg::MouseMove { x, y } => {
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                if let Some(ControlHit::VolumeSlider) =
                    self.panel.as_ref().and_then(|p| p.dragging_slider)
                {
                    if let Some(bar) = self
                        .panel
                        .as_ref()
                        .and_then(|p| p.ctrl_layout.as_ref())
                        .and_then(|l| l.volume_bar)
                    {
                        let pct = control::slider_percent(bar, xd);
                        self.control.vol_pct = pct;
                        self.control.vol_muted = pct == 0;
                        let _ = self
                            .events
                            .send(Event::SystemControl(SystemControl::SetVolume(pct)));
                        self.refresh_and_paint_panel();
                    }
                    return;
                }
                if let Some(ControlHit::BrightnessSlider) =
                    self.panel.as_ref().and_then(|p| p.dragging_slider)
                {
                    if let Some(bar) = self
                        .panel
                        .as_ref()
                        .and_then(|p| p.ctrl_layout.as_ref())
                        .and_then(|l| l.brightness_bar)
                    {
                        let pct = control::slider_percent(bar, xd);
                        self.control.brightness_pct = pct;
                        let _ = self
                            .events
                            .send(Event::SystemControl(SystemControl::SetBrightness(pct)));
                        self.refresh_and_paint_panel();
                    }
                    return;
                }

                let changed = if let Some(p) = self.panel.as_mut() {
                    match mode {
                        PanelMode::Control(_) => {
                            let h = p
                                .ctrl_layout
                                .as_ref()
                                .and_then(|l| control::hit_test(l, xd, yd));
                            let diff = h != p.hovered_ctrl;
                            p.hovered_ctrl = h;
                            diff
                        }
                        PanelMode::Calendar { .. } => {
                            let h = p
                                .cal_layout
                                .as_ref()
                                .and_then(|l| calendar_panel::hit_test(l, xd, yd));
                            let diff = h != p.hovered_cal;
                            p.hovered_cal = h;
                            diff
                        }
                        PanelMode::Overflow(_) => {
                            let h = p
                                .ovf_layout
                                .as_ref()
                                .and_then(|l| overflow::hit_test(l, xd, yd));
                            let diff = h != p.hovered_ovf;
                            p.hovered_ovf = h;
                            diff
                        }
                    }
                } else {
                    false
                };
                if changed {
                    self.refresh_and_paint_panel();
                }
            }
            WindowMsg::MouseLeave => {
                if let Some(p) = self.panel.as_mut() {
                    p.hovered_ctrl = None;
                    p.hovered_cal = None;
                    p.hovered_ovf = None;
                }
                self.refresh_and_paint_panel();
            }
            WindowMsg::LButtonDown { x, y } => {
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                let mut slider_start = None;
                if let Some(p) = self.panel.as_mut() {
                    match mode {
                        PanelMode::Control(_) => {
                            let h = p
                                .ctrl_layout
                                .as_ref()
                                .and_then(|l| control::hit_test(l, xd, yd));
                            p.pressed_ctrl = h;
                            if matches!(
                                h,
                                Some(ControlHit::VolumeSlider | ControlHit::BrightnessSlider)
                            ) {
                                p.dragging_slider = h;
                                p.window.capture();
                                slider_start = h;
                            }
                        }
                        PanelMode::Calendar { .. } => {
                            p.pressed_cal = p
                                .cal_layout
                                .as_ref()
                                .and_then(|l| calendar_panel::hit_test(l, xd, yd));
                        }
                        PanelMode::Overflow(_) => {
                            p.pressed_ovf = p
                                .ovf_layout
                                .as_ref()
                                .and_then(|l| overflow::hit_test(l, xd, yd));
                        }
                    }
                }
                if let Some(s) = slider_start {
                    self.apply_slider_click(s, xd);
                }
            }
            WindowMsg::LButtonUp { x, y } => {
                let xd = x as f32 / scale;
                let yd = y as f32 / scale;
                if let Some(p) = self.panel.as_mut()
                    && p.dragging_slider.take().is_some()
                {
                    p.window.release();
                    p.pressed_ctrl = None;
                    return;
                }
                match mode {
                    PanelMode::Control(page) => {
                        let act = self.panel.as_mut().and_then(|p| {
                            let h = p
                                .ctrl_layout
                                .as_ref()
                                .and_then(|l| control::hit_test(l, xd, yd));
                            p.pressed_ctrl.take().filter(|prev| Some(*prev) == h)
                        });
                        if let Some(hit) = act {
                            self.activate_control_hit(page, hit);
                        }
                    }
                    PanelMode::Calendar { year, month } => {
                        let act = self.panel.as_mut().and_then(|p| {
                            let h = p
                                .cal_layout
                                .as_ref()
                                .and_then(|l| calendar_panel::hit_test(l, xd, yd));
                            p.pressed_cal.take().filter(|prev| Some(*prev) == h)
                        });
                        if let Some(hit) = act {
                            self.activate_calendar_hit(year, month, hit);
                        }
                    }
                    PanelMode::Overflow(entries) => {
                        let act = self.panel.as_mut().and_then(|p| {
                            let h = p
                                .ovf_layout
                                .as_ref()
                                .and_then(|l| overflow::hit_test(l, xd, yd));
                            p.pressed_ovf.take().filter(|prev| Some(*prev) == h)
                        });
                        if let Some(hit) = act {
                            self.activate_overflow_hit(&entries, hit);
                        }
                    }
                }
            }
            WindowMsg::CaptureChanged => {
                if let Some(p) = self.panel.as_mut() {
                    p.dragging_slider = None;
                    p.pressed_ctrl = None;
                    p.pressed_cal = None;
                    p.pressed_ovf = None;
                }
            }
            _ => {}
        }
    }

    fn apply_slider_click(&mut self, hit: ControlHit, xd: f32) {
        let Some(layout) = self.panel.as_ref().and_then(|p| p.ctrl_layout.as_ref()) else {
            return;
        };
        match hit {
            ControlHit::VolumeSlider => {
                if let Some(bar) = layout.volume_bar {
                    let pct = control::slider_percent(bar, xd);
                    self.control.vol_pct = pct;
                    self.control.vol_muted = pct == 0;
                    let _ = self
                        .events
                        .send(Event::SystemControl(SystemControl::SetVolume(pct)));
                    self.refresh_and_paint_panel();
                }
            }
            ControlHit::BrightnessSlider => {
                if let Some(bar) = layout.brightness_bar {
                    let pct = control::slider_percent(bar, xd);
                    self.control.brightness_pct = pct;
                    let _ = self
                        .events
                        .send(Event::SystemControl(SystemControl::SetBrightness(pct)));
                    self.refresh_and_paint_panel();
                }
            }
            _ => {}
        }
    }

    fn activate_control_hit(&mut self, page: ControlPage, hit: ControlHit) {
        match hit {
            ControlHit::Wifi => {
                let _ = ng_platform::open::open("ms-settings:network-wifi");
            }
            ControlHit::Bluetooth => {
                let _ = ng_platform::open::open("ms-settings:bluetooth");
            }
            ControlHit::Airplane => {
                let _ = ng_platform::open::open("ms-settings:network-airplanemode");
            }
            ControlHit::Mic => {
                let _ = self
                    .events
                    .send(Event::SystemControl(SystemControl::ToggleMicMute));
            }
            ControlHit::VolumeMute => {
                let _ = self
                    .events
                    .send(Event::SystemControl(SystemControl::ToggleMute));
            }
            ControlHit::AudioPageBtn => {
                self.control.outputs = list_endpoints(false);
                self.control.inputs = list_endpoints(true);
                if let Some(p) = &mut self.panel {
                    p.mode = PanelMode::Control(ControlPage::Audio);
                }
                self.refresh_and_paint_panel();
            }
            ControlHit::MediaPrev => {
                let _ = self.events.send(Event::Command {
                    module: MOD_MEDIA,
                    command: Command::Media(MediaCommand::Previous),
                });
            }
            ControlHit::MediaPlayPause => {
                let _ = self.events.send(Event::Command {
                    module: MOD_MEDIA,
                    command: Command::Media(MediaCommand::TogglePlay),
                });
            }
            ControlHit::MediaNext => {
                let _ = self.events.send(Event::Command {
                    module: MOD_MEDIA,
                    command: Command::Media(MediaCommand::Next),
                });
            }
            ControlHit::EditBtn => {
                if let Some(p) = &mut self.panel {
                    p.mode = PanelMode::Control(ControlPage::Edit);
                }
                self.refresh_and_paint_panel();
            }
            ControlHit::BackBtn => {
                if page != ControlPage::Main
                    && let Some(p) = &mut self.panel
                {
                    p.mode = PanelMode::Control(ControlPage::Main);
                    self.refresh_and_paint_panel();
                }
            }
            ControlHit::EditToggle(tile) => {
                let mut next = self.cfg.taskbar.quick_tiles.clone();
                if let Some(pos) = next.iter().position(|t| *t == tile) {
                    next.remove(pos);
                } else {
                    next.push(tile);
                }
                let clean = TaskbarConfig::sanitize_quick_tiles(next);
                self.cfg.taskbar.quick_tiles = clean.clone();
                let _ = self
                    .events
                    .send(Event::Setting(SettingChange::TaskbarQuickTiles(clean)));
                self.refresh_and_paint_panel();
            }
            ControlHit::EditMoveLeft(pos) => {
                if pos > 0 && pos < self.cfg.taskbar.quick_tiles.len() {
                    self.cfg.taskbar.quick_tiles.swap(pos, pos - 1);
                    let clean = self.cfg.taskbar.quick_tiles.clone();
                    let _ = self
                        .events
                        .send(Event::Setting(SettingChange::TaskbarQuickTiles(clean)));
                    self.refresh_and_paint_panel();
                }
            }
            ControlHit::EditMoveRight(pos) => {
                if pos + 1 < self.cfg.taskbar.quick_tiles.len() {
                    self.cfg.taskbar.quick_tiles.swap(pos, pos + 1);
                    let clean = self.cfg.taskbar.quick_tiles.clone();
                    let _ = self
                        .events
                        .send(Event::Setting(SettingChange::TaskbarQuickTiles(clean)));
                    self.refresh_and_paint_panel();
                }
            }
            ControlHit::QuickTile(tile) => match tile {
                QuickTile::Hotspot => {
                    let _ = ng_platform::open::open("ms-settings:network-mobilehotspot");
                }
                QuickTile::NightLight => {
                    if let Some(p) = &mut self.panel {
                        p.mode = PanelMode::Control(ControlPage::NightLight);
                    }
                    self.refresh_and_paint_panel();
                }
                QuickTile::DoNotDisturb => {
                    if let Some(p) = &mut self.panel {
                        p.mode = PanelMode::Control(ControlPage::DoNotDisturb);
                    }
                    self.refresh_and_paint_panel();
                }
                QuickTile::BatterySaver => {
                    let _ = ng_platform::open::open("ms-settings:powersleep");
                }
                QuickTile::Project => {
                    let _ = ng_platform::open::open("ms-settings:display");
                }
                QuickTile::AudioDevices => {
                    self.control.outputs = list_endpoints(false);
                    self.control.inputs = list_endpoints(true);
                    if let Some(p) = &mut self.panel {
                        p.mode = PanelMode::Control(ControlPage::Audio);
                    }
                    self.refresh_and_paint_panel();
                }
            },
            ControlHit::OpenWinSound => {
                let _ = ng_platform::open::open("ms-settings:sound");
            }
            ControlHit::OpenWinNightLight => {
                let _ = ng_platform::open::open("ms-settings:nightlight");
            }
            ControlHit::OpenWinDnd => {
                let _ = ng_platform::open::open("ms-settings:quiethours");
            }
            ControlHit::VolumeSlider | ControlHit::BrightnessSlider => {}
        }
    }

    fn activate_calendar_hit(&mut self, year: i32, month: u8, hit: CalendarHit) {
        match hit {
            CalendarHit::NotifyClearAll => {
                self.notify_items.clear();
                let _ = self.events.send(Event::Command {
                    module: MOD_NOTIFY,
                    command: Command::Notify(NotifyCommand::Clear),
                });
                self.refresh_and_paint_panel();
            }
            CalendarHit::NotifyDismiss(id) => {
                self.notify_items.retain(|n| n.id != id);
                let _ = self.events.send(Event::Command {
                    module: MOD_NOTIFY,
                    command: Command::Notify(NotifyCommand::Dismiss(id)),
                });
                self.refresh_and_paint_panel();
            }
            CalendarHit::PrevMonth | CalendarHit::NextMonth => {
                let delta = if hit == CalendarHit::PrevMonth { -1 } else { 1 };
                let (ny, nm) = calendar_panel::step_month(year, month, delta);
                if let Some(p) = &mut self.panel {
                    p.mode = PanelMode::Calendar {
                        year: ny,
                        month: nm,
                    };
                }
                self.refresh_and_paint_panel();
            }
        }
    }

    fn activate_overflow_hit(&mut self, entries: &[OverflowEntry], hit: OverflowHit) {
        match hit {
            OverflowHit::Activate(i) => {
                if let Some(e) = entries.get(i) {
                    self.close_panel();
                    bring_to_front(e.hwnd);
                }
            }
            OverflowHit::Pin(i) => {
                let Some(e) = entries.get(i) else { return };
                let item = TaskItem {
                    hwnd: Some(e.hwnd),
                    title: e.title.clone(),
                    exe_name: e.exe_name.clone(),
                    exe_path: e.exe_path.clone(),
                    active: false,
                    minimized: false,
                    pinned: e.pinned,
                };
                if e.pinned {
                    self.unpin_item(&item);
                } else if let Some(entry) = pinned_entry_from_item(&item) {
                    let mut next = self.cfg.taskbar.pinned.clone();
                    next.push(entry);
                    let clean = TaskbarConfig::sanitize_pinned(next);
                    self.cfg.taskbar.pinned = clean.clone();
                    let _ = self
                        .events
                        .send(Event::Setting(SettingChange::TaskbarPinned(clean)));
                    self.sync_all_items();
                }
                let updated = entries
                    .iter()
                    .enumerate()
                    .map(|(j, old)| OverflowEntry {
                        pinned: if j == i { !old.pinned } else { old.pinned },
                        ..old.clone()
                    })
                    .collect();
                if let Some(p) = &mut self.panel {
                    p.mode = PanelMode::Overflow(updated);
                }
                self.refresh_and_paint_panel();
            }
            OverflowHit::OpenWinTray => {
                self.close_panel();
                let _ = ng_platform::open::open("ms-settings:taskbar");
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
            .filter(|s| !s.is_empty() && !is_frame_host_path(Some(s)))
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| format!("hwnd:{}", item.hwnd.map_or(0, Hwnd::raw)));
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
        let preview_open = self.preview.as_ref().is_some_and(|p| p.open);
        let drag_unpin = &self.texts.preview.drag_unpin;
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
        let mut layout_draw = v.layout.clone();
        if preview_open || v.drag.is_some() {
            layout_draw.tooltip = None;
        }
        let ctx = PaintCtx {
            layout: &layout_draw,
            look,
            items: &v.items,
            icons: &icons,
            hovered: v.hovered,
            pressed: v.pressed,
            dragging: v.drag.map(|d| (d.idx, d.outside)),
            drag_unpin,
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
        if self.snap_hotkey_ok {
            self.hotkeys.unregister(HOTKEY_SNAP);
        }
        self.close_preview();
        self.close_panel();
        self.preview = None;
        self.panel = None;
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

fn apply_session_order(items: &mut [TaskItem], session_order: &[String]) {
    if session_order.is_empty() {
        return;
    }
    let first_unpinned = items
        .iter()
        .position(|it| !it.pinned)
        .unwrap_or(items.len());
    items[first_unpinned..].sort_by_key(|it| {
        let key = item_order_key(it);
        session_order
            .iter()
            .position(|k| *k == key)
            .unwrap_or(usize::MAX)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
        cfg.pinned.push(PinnedApp {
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

    #[test]
    fn session_order_keeps_pinned_first_and_sorts_unpinned() {
        let mut items = vec![
            TaskItem {
                hwnd: None,
                title: "Pin".into(),
                exe_name: "pin.exe".into(),
                exe_path: Some(r"C:\pin.exe".into()),
                active: false,
                minimized: false,
                pinned: true,
            },
            TaskItem {
                hwnd: Some(Hwnd::from_raw(1)),
                title: "A".into(),
                exe_name: "a.exe".into(),
                exe_path: Some(r"C:\a.exe".into()),
                active: false,
                minimized: false,
                pinned: false,
            },
            TaskItem {
                hwnd: Some(Hwnd::from_raw(2)),
                title: "B".into(),
                exe_name: "b.exe".into(),
                exe_path: Some(r"C:\b.exe".into()),
                active: false,
                minimized: false,
                pinned: false,
            },
        ];
        apply_session_order(&mut items, &[r"c:\b.exe".into(), r"c:\a.exe".into()]);
        assert_eq!(items[0].exe_name, "pin.exe");
        assert_eq!(items[1].exe_name, "b.exe");
        assert_eq!(items[2].exe_name, "a.exe");
    }
}
