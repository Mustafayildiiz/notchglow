// SPDX-License-Identifier: MIT
//! Tepsi simgesinin davranışı ve menüsü (T-24, ADR 0015).
//!
//! Menü yalnızca açıkken var olan iki penceredir: etkinleşen menü ve altında tıklamayı
//! geçiren gölge (ADR 0010). Seçince, Esc'e basınca ya da başka yere tıklayınca kapanır.

use std::rc::Rc;

use ng_core::{Event, logging};
use ng_platform::geom::RectPx;
use ng_platform::monitor;
use ng_platform::window::{MenuKey, PopupWindow, WindowMsg};
use ng_render::backdrop::Backdrop;
use ng_render::{Radii, RectDip, ShapeDip, Surface};
use ng_theme::tokens;

use super::{Notch, PEEK_GRACE, ViewTimer};
use crate::menu::{self, Item, MenuCtx};
use crate::view::{EFFECT_PAD, SHADOW_OFFSET_Y, SHADOW_RADIUS, Src};

/// Menünün gelen kutusundaki kimliği.
pub(super) const MENU_ID: u32 = u32::MAX - 2;
const FADE: f64 = 0.1;

pub(super) struct MenuView {
    // Bırakma sırası: yüzeyler ve cam, sonra pencereler.
    surface: Surface,
    _shadow: Option<Surface>,
    _backdrop: Option<Backdrop>,
    window: PopupWindow,
    _shadow_window: Option<PopupWindow>,
    scale: f32,
    hover: Option<Item>,
}

impl Notch {
    /// Tepsi simgesine sol tık: notch görünüyorsa gizler, görünmüyorsa gösterir. Başka bir
    /// pencere örttüğü için gizliyse kısa süre görünür (göz atma gibi).
    pub fn toggle_dismissed(&mut self) {
        let visible = self.views.iter().any(|v| !v.machine.is_hidden());
        self.set_dismissed(visible);
    }

    fn set_dismissed(&mut self, on: bool) {
        self.dismissed = on;
        for i in 0..self.views.len() {
            self.views[i].peeking = !on;
            if on {
                self.timers.stop(ViewTimer::Peek.id(i));
            } else {
                self.timers.start(ViewTimer::Peek.id(i), PEEK_GRACE);
            }
        }
        if on {
            self.close_volume();
        }
        self.reevaluate_all();
    }

    /// Tepsi simgesine sağ tık; `x`, `y` simgenin ekran noktası.
    pub fn open_menu(&mut self, x: i32, y: i32) {
        self.close_menu();
        let Some(gpu) = self.gpu.clone() else { return };
        let inside = |r: &RectPx| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let Some(mon) = monitor::all()
            .into_iter()
            .find(|m| inside(&m.rect))
            .or_else(monitor::primary)
        else {
            return;
        };
        let scale = mon.scale();
        let bounds = menu::place((x, y), mon.work, scale);
        let sink = Rc::clone(&self.inbox);
        let waker = self.waker;
        let Ok(window) = PopupWindow::new_menu("NotchGlow.TrayMenu", bounds, move |m| {
            sink.borrow_mut().push_back((MENU_ID, Src::Menu, m));
            ng_core::Waker::wake(&waker);
        }) else {
            logging::warn("notch", "menu_window_failed");
            return;
        };
        let size = (bounds.width() as u32, bounds.height() as u32);
        let shape = menu::shape(self.look);
        let surface = Surface::new(&gpu, window.hwnd(), size, mon.dpi)
            .and_then(|s| s.set_clip(shape).map(|()| s));
        let surface = match surface {
            Ok(s) => s,
            Err(e) => return self.report(Err(e)),
        };
        let backdrop = (tokens::effect::BLUR.at(self.look) > 0.0)
            .then(|| {
                let b = Backdrop::new(&self.winrt, window.hwnd(), size, scale, true)?;
                b.set_shape(shape)?;
                b.set_visible(self.glass_on)?;
                Ok(b)
            })
            .and_then(|r: ng_render::Result<_>| r.map_err(|e| logging::warn("notch", e.kind)).ok());
        window.set_region(shape.region(0.0, scale));
        // Gölge süstür: kurulamazsa menü gölgesiz açılır.
        let (shadow_window, shadow) = tokens::fx::SHADOW
            .at(self.look)
            .then(|| self.menu_shadow(&gpu, bounds, mon.dpi, shape))
            .flatten()
            .unzip();
        self.menu = Some(MenuView {
            surface,
            _shadow: shadow,
            _backdrop: backdrop,
            window,
            _shadow_window: shadow_window,
            scale,
            hover: None,
        });
        self.redraw_menu();
        if let Some(m) = &self.menu {
            let r = m.surface.fade_in(0.0, FADE);
            m.window.show();
            let _ = m.window.reassert_topmost();
            if let Some(w) = &m._shadow_window {
                w.show();
                let _ = w.place_below(m.window.hwnd());
            }
            // Öne alınmazsa dışarı tıklama ve klavye gelmez; menü yine seçince kapanır.
            if !m.window.activate() {
                logging::warn("notch", "menu_not_activated");
            }
            self.report(r);
        }
        self.commit();
    }

    fn menu_shadow(
        &self,
        gpu: &Rc<ng_render::Gpu>,
        b: RectPx,
        dpi: u32,
        shape: ShapeDip,
    ) -> Option<(PopupWindow, Surface)> {
        let pad = (EFFECT_PAD * dpi as f32 / 96.0).round() as i32;
        let r = RectPx::new(b.left - pad, b.top - pad, b.right + pad, b.bottom + pad);
        let w = PopupWindow::new_click_through("NotchGlow.TrayMenuShadow", r).ok()?;
        let size = (r.width() as u32, r.height() as u32);
        let draw = || -> ng_render::Result<Surface> {
            let mut s = Surface::new(gpu, w.hwnd(), size, dpi)?;
            let mut fx = shape;
            fx.rect.x += EFFECT_PAD;
            fx.rect.y += EFFECT_PAD;
            s.set_clip(ShapeDip {
                rect: RectDip::new(
                    0.0,
                    0.0,
                    shape.rect.w + 2.0 * EFFECT_PAD,
                    shape.rect.h + 2.0 * EFFECT_PAD,
                ),
                radii: Radii::default(),
            })?;
            let color = tokens::color::SHADOW.at(self.look);
            s.draw(|p| {
                p.drop_shadow(fx, color, SHADOW_RADIUS, SHADOW_OFFSET_Y);
                p.cut_out(fx);
            })?;
            s.fade_in(0.0, FADE)?;
            Ok(s)
        };
        let s = draw().map_err(|e| logging::warn("notch", e.kind)).ok()?;
        Some((w, s))
    }

    pub(super) fn close_menu(&mut self) {
        self.menu = None;
    }

    fn redraw_menu(&mut self) {
        let body = self.style().body(None);
        let (look, dismissed) = (self.look, self.dismissed);
        let Some(m) = self.menu.as_mut() else { return };
        let ctx = MenuCtx {
            look,
            body,
            dismissed,
            hover: m.hover,
            texts: &self.texts,
        };
        let r = m.surface.draw(|p| menu::paint(p, &ctx));
        self.report(r);
        self.commit();
    }

    fn menu_pick(&mut self, item: Item) {
        self.close_menu();
        match item {
            Item::Toggle => self.set_dismissed(!self.dismissed),
            Item::Exit => {
                let _ = self.events.send(Event::Shutdown);
            }
        }
    }

    pub(super) fn menu_msg(&mut self, msg: WindowMsg) {
        let Some(m) = self.menu.as_mut() else { return };
        let s = m.scale;
        let at = |x: i32, y: i32| menu::hit(x as f32 / s, y as f32 / s);
        let hover = match msg {
            WindowMsg::MouseMove { x, y } => at(x, y),
            WindowMsg::MouseLeave => None,
            WindowMsg::LButtonUp { x, y } => {
                if let Some(i) = at(x, y) {
                    self.menu_pick(i);
                }
                return;
            }
            WindowMsg::Key(MenuKey::Down) => Some(menu::next(m.hover, true)),
            WindowMsg::Key(MenuKey::Up) => Some(menu::next(m.hover, false)),
            WindowMsg::Key(MenuKey::Home) => Some(menu::next(None, true)),
            WindowMsg::Key(MenuKey::End) => Some(menu::next(None, false)),
            WindowMsg::Key(MenuKey::Activate) => {
                if let Some(i) = m.hover {
                    self.menu_pick(i);
                }
                return;
            }
            WindowMsg::Key(MenuKey::Escape) => return self.close_menu(),
            // Görsel karşılaştırmada odak yakalama betiğine geçer; menü açık kalmalı.
            WindowMsg::Deactivated if self.dev.tray_menu.is_none() => return self.close_menu(),
            WindowMsg::DpiChanged { .. } | WindowMsg::DisplayChanged => return self.close_menu(),
            _ => return,
        };
        if hover != m.hover {
            m.hover = hover;
            self.redraw_menu();
        }
    }
}
