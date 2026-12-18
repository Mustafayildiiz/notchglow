// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar geometri ve tıklama düzeni (`T-01`, `T-08`, `T-13`, `V-06`).

use ng_core::config::{Taskbar as TaskbarConfig, TaskbarStyle};
use ng_platform::geom::{RectPx, RegionShape};
use ng_platform::monitor::MonitorInfo;
use ng_platform::window::Hwnd;
use ng_render::{Radii, RectDip, ShapeDip};
use ng_theme::tokens;

/// Bar içinde temsil edilen sabit veya açık pencere öğesi (`T-02`, `T-04`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItem {
    pub hwnd: Option<Hwnd>,
    pub title: String,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub active: bool,
    pub minimized: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Launcher,
    App(usize),
    Overflow,
    SystemArea,
    Clock,
    ShowDesktop,
}

const PAD_X: f32 = 12.0;
const DIVIDER_PAD: f32 = 8.0;
const OVERFLOW_W: f32 = 22.0;
const SYSTEM_W: f32 = 64.0;
const CLOCK_W: f32 = 58.0;
const DESKTOP_W: f32 = 8.0;

pub fn headroom_dip(cfg: &TaskbarConfig) -> f32 {
    let icon = f32::from(cfg.icon_size);
    (icon * (tokens::dock::MAX_SCALE - 1.0)).ceil() + 30.0
}

pub fn window_height_dip(cfg: &TaskbarConfig) -> f32 {
    let gap = match cfg.style {
        TaskbarStyle::Island => f32::from(cfg.bottom_gap),
        TaskbarStyle::FullWidth => 0.0,
    };
    f32::from(cfg.height) + headroom_dip(cfg) + gap
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarLayout {
    pub win_w: f32,
    pub win_h: f32,
    pub bar_shape: ShapeDip,
    pub launcher: RectDip,
    pub divider_left: RectDip,
    pub app_slots: Vec<RectDip>,
    pub app_centers_x: Vec<f32>,
    pub divider_right: RectDip,
    pub overflow: RectDip,
    pub system_area: RectDip,
    pub clock: RectDip,
    pub show_desktop: RectDip,
    pub tooltip: Option<(RectDip, String)>,
}

pub fn compute(
    mon_w_dip: f32,
    cfg: &TaskbarConfig,
    items: &[TaskItem],
    scales: &[f32],
    hovered: Option<Hit>,
) -> BarLayout {
    let win_w = mon_w_dip.max(320.0);
    let win_h = window_height_dip(cfg);
    let bar_h = f32::from(cfg.height);
    let icon_base = f32::from(cfg.icon_size).min(bar_h - 8.0).max(20.0);
    let gap_bottom = match cfg.style {
        TaskbarStyle::Island => f32::from(cfg.bottom_gap),
        TaskbarStyle::FullWidth => 0.0,
    };
    let bar_y = win_h - gap_bottom - bar_h;
    let icon_gap = tokens::dock::GAP;

    let app_scales: Vec<f32> = (0..items.len())
        .map(|i| {
            scales
                .get(i)
                .copied()
                .unwrap_or(1.0)
                .clamp(1.0, tokens::dock::MAX_SCALE)
        })
        .collect();
    let apps_w: f32 = if items.is_empty() {
        icon_base
    } else {
        app_scales.iter().map(|&s| icon_base * s).sum::<f32>()
            + icon_gap * (items.len().saturating_sub(1) as f32)
    };

    let launcher_w = (icon_base + 4.0).min(bar_h - 6.0);
    let inner_w = launcher_w
        + DIVIDER_PAD * 2.0
        + 1.0
        + apps_w
        + DIVIDER_PAD * 2.0
        + 1.0
        + OVERFLOW_W
        + 6.0
        + SYSTEM_W
        + 8.0
        + CLOCK_W
        + 8.0
        + DESKTOP_W;

    let (bar_x, bar_w, radius) = match cfg.style {
        TaskbarStyle::Island => {
            let w = (inner_w + PAD_X * 2.0).min((win_w - 24.0).max(300.0));
            let r = (bar_h * 0.42).min(22.0);
            ((win_w - w) * 0.5, w, r)
        }
        TaskbarStyle::FullWidth => (0.0, win_w, 0.0),
    };

    let bar_rect = RectDip::new(bar_x, bar_y, bar_w, bar_h);
    let bar_shape = ShapeDip {
        rect: bar_rect,
        radii: Radii::new(radius, radius),
    };

    let launcher = RectDip::new(
        bar_rect.x + PAD_X,
        bar_rect.y + (bar_h - launcher_w) * 0.5,
        launcher_w,
        launcher_w,
    );
    let divider_h = (bar_h * 0.48).round();
    let div_y = bar_rect.y + (bar_h - divider_h) * 0.5;
    let divider_left = RectDip::new(launcher.right() + DIVIDER_PAD, div_y, 1.0, divider_h);

    let show_desktop = RectDip::new(
        bar_rect.right() - PAD_X - DESKTOP_W,
        bar_rect.y + 8.0,
        DESKTOP_W,
        bar_h - 16.0,
    );
    let clock = RectDip::new(
        show_desktop.x - 8.0 - CLOCK_W,
        bar_rect.y + 6.0,
        CLOCK_W,
        bar_h - 12.0,
    );
    let system_area = RectDip::new(
        clock.x - 8.0 - SYSTEM_W,
        bar_rect.y + 6.0,
        SYSTEM_W,
        bar_h - 12.0,
    );
    let overflow = RectDip::new(
        system_area.x - 6.0 - OVERFLOW_W,
        bar_rect.y + 6.0,
        OVERFLOW_W,
        bar_h - 12.0,
    );
    let divider_right = RectDip::new(overflow.x - DIVIDER_PAD - 1.0, div_y, 1.0, divider_h);

    let apps_zone_left = divider_left.right() + DIVIDER_PAD;
    let apps_zone_right = (divider_right.x - DIVIDER_PAD).max(apps_zone_left + 16.0);
    let avail_apps_w = apps_zone_right - apps_zone_left;
    let mut x = match cfg.style {
        TaskbarStyle::Island => apps_zone_left + ((avail_apps_w - apps_w).max(0.0)) * 0.5,
        TaskbarStyle::FullWidth => apps_zone_left,
    };

    let base_bottom = bar_rect.y + (bar_h + icon_base) * 0.5;
    let mut app_slots = Vec::with_capacity(items.len());
    let mut app_centers_x = Vec::with_capacity(items.len());
    for &s in &app_scales {
        let side = icon_base * s;
        let rect = RectDip::new(x, base_bottom - side, side, side);
        app_centers_x.push(rect.x + side * 0.5);
        app_slots.push(rect);
        x += side + icon_gap;
    }

    let tooltip = match hovered {
        Some(Hit::App(idx)) => items.get(idx).and_then(|item| {
            let slot = app_slots.get(idx)?;
            let label = if item.title.trim().is_empty() {
                item.exe_name.clone()
            } else {
                item.title.clone()
            };
            let tw = ((label.chars().count().min(32) as f32) * 6.5 + 18.0).clamp(54.0, 220.0);
            let th = 22.0;
            let tx = (slot.x + (slot.w - tw) * 0.5).clamp(6.0, win_w - tw - 6.0);
            let ty = (slot.y - th - 6.0).max(2.0);
            Some((RectDip::new(tx, ty, tw, th), label))
        }),
        _ => None,
    };

    BarLayout {
        win_w,
        win_h,
        bar_shape,
        launcher,
        divider_left,
        app_slots,
        app_centers_x,
        divider_right,
        overflow,
        system_area,
        clock,
        show_desktop,
        tooltip,
    }
}

fn rect_contains(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

pub fn hit_test(l: &BarLayout, x: f32, y: f32) -> Option<Hit> {
    for (i, &r) in l.app_slots.iter().enumerate() {
        if rect_contains(r, x, y) {
            return Some(Hit::App(i));
        }
    }
    if rect_contains(l.launcher, x, y) {
        return Some(Hit::Launcher);
    }
    if rect_contains(l.show_desktop, x, y) {
        return Some(Hit::ShowDesktop);
    }
    if rect_contains(l.clock, x, y) {
        return Some(Hit::Clock);
    }
    if rect_contains(l.system_area, x, y) {
        return Some(Hit::SystemArea);
    }
    if rect_contains(l.overflow, x, y) {
        return Some(Hit::Overflow);
    }
    None
}

pub fn bar_window_bounds(mon: &MonitorInfo, cfg: &TaskbarConfig) -> RectPx {
    let s = mon.scale();
    let h_px = (window_height_dip(cfg) * s).ceil() as i32;
    RectPx::new(
        mon.rect.left,
        (mon.rect.bottom - h_px).max(mon.rect.top),
        mon.rect.right,
        mon.rect.bottom,
    )
}

pub fn peek_strip_bounds(mon: &MonitorInfo) -> RectPx {
    let h_px = (2.0 * mon.scale()).ceil().max(2.0) as i32;
    RectPx::new(
        mon.rect.left,
        mon.rect.bottom - h_px,
        mon.rect.right,
        mon.rect.bottom,
    )
}

/// Dışında tıklama geçirme bölgesi (`N-08`): büyümüş dok ikonu üst sınırına kadar izin verir.
pub fn hit_region(l: &BarLayout, scale: f32) -> RegionShape {
    let bar = l.bar_shape.rect;
    let min_top = l
        .app_slots
        .iter()
        .map(|r| r.y)
        .fold(bar.y, f32::min)
        .min(bar.y);
    let h = bar.bottom() - min_top;
    let rx = (bar.x * scale).floor() as i32;
    let ry = (min_top * scale).floor() as i32;
    let rw = (bar.w * scale).ceil() as i32;
    let rh = (h * scale).ceil() as i32;
    RegionShape {
        rect: RectPx::new(rx, ry, rx + rw, ry + rh),
        radius_top: (l.bar_shape.radii.top * scale) as i32,
        radius_bottom: (l.bar_shape.radii.bottom * scale) as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items() -> Vec<TaskItem> {
        vec![
            TaskItem {
                hwnd: None,
                title: "Not Defteri".into(),
                exe_name: "notepad.exe".into(),
                exe_path: None,
                active: true,
                minimized: false,
                pinned: true,
            },
            TaskItem {
                hwnd: None,
                title: "Tarayıcı".into(),
                exe_name: "msedge.exe".into(),
                exe_path: None,
                active: false,
                minimized: false,
                pinned: false,
            },
        ]
    }

    #[test]
    fn island_and_full_width_layouts_and_hit_testing() {
        let items = sample_items();
        let cfg = TaskbarConfig::default();
        let l = compute(1920.0, &cfg, &items, &[1.4, 1.0], Some(Hit::App(0)));
        assert!(l.bar_shape.rect.w < 1920.0);
        assert!(l.bar_shape.radii.top > 0.0);
        assert!(l.tooltip.is_some());
        assert_eq!(l.app_slots.len(), 2);
        let s0 = l.app_slots[0];
        assert_eq!(
            hit_test(&l, s0.x + s0.w * 0.5, s0.y + s0.h * 0.5),
            Some(Hit::App(0))
        );
        assert_eq!(
            hit_test(&l, l.launcher.x + 5.0, l.launcher.y + 5.0),
            Some(Hit::Launcher)
        );
        assert_eq!(
            hit_test(&l, l.show_desktop.x + 2.0, l.show_desktop.y + 5.0),
            Some(Hit::ShowDesktop)
        );
        assert_eq!(
            hit_test(&l, l.overflow.x + 4.0, l.overflow.y + 5.0),
            Some(Hit::Overflow)
        );

        let full_cfg = TaskbarConfig {
            style: TaskbarStyle::FullWidth,
            ..cfg
        };
        let lf = compute(1920.0, &full_cfg, &items, &[1.0, 1.0], None);
        assert_eq!(lf.bar_shape.rect.x, 0.0);
        assert_eq!(lf.bar_shape.rect.w, 1920.0);
        assert_eq!(lf.bar_shape.radii.top, 0.0);
    }
}
