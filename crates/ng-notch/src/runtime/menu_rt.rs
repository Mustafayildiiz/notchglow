// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Tepsi simgesinin davranışı ve menüsü (T-24, ADR 0015).
//!
//! Menü yalnızca açıkken var olan iki penceredir: etkinleşen menü ve altında tıklamayı
//! geçiren gölge (ADR 0010). Seçince, Esc'e basınca ya da başka yere tıklayınca kapanır.
//! Görünüm sayfası açık kalır: seçim hemen uygulanır ve menü yeni görünümle yeniden kurulur.

use std::rc::Rc;

use ng_core::config;
use ng_core::{Event, logging};
use ng_platform::geom::RectPx;
use ng_platform::monitor;
use ng_platform::window::{MenuKey, PopupWindow, WindowMsg};
use ng_render::backdrop::Backdrop;
use ng_render::{Radii, RectDip, ShapeDip, Surface};
use ng_theme::tokens;

use super::{Notch, PEEK_GRACE, ViewTimer};
use crate::menu::{self, Item, MenuCtx, Page};
use crate::view::{EFFECT_PAD, SHADOW_OFFSET_Y, SHADOW_RADIUS, Src};

const FADE: f64 = 0.1;

pub(super) struct MenuView {
    // Bırakma sırası: yüzeyler ve cam, sonra pencereler.
    surface: Surface,
    _shadow: Option<Surface>,
    _backdrop: Option<Backdrop>,
    window: PopupWindow,
    _shadow_window: Option<PopupWindow>,
    /// Gelen kutusunda bu menüye ait iletileri ayırır: sayfa değişince bırakılan eski
    /// pencerenin "etkinlik yitti" iletisi yeni menüyü kapatmasın.
    id: u32,
    page: Page,
    /// Açıldığı simge noktası; sayfa değişince menü aynı yere göre yerleşir.
    anchor: (i32, i32),
    scale: f32,
    hover: Option<Item>,
}

impl Notch {
    /// Kullanıcı notch'u gizledi mi (tepsi simgesi buna göre çizilir).
    pub fn is_dismissed(&self) -> bool {
        self.dismissed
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

    /// Tepsi simgesine tıklama; `x`, `y` simgenin ekran noktası.
    pub fn open_menu(&mut self, x: i32, y: i32) {
        self.close_menu();
        let update = self.update.is_some();
        self.show_menu(Page::Main { update }, (x, y), None);
    }

    /// Açık menüyü görünüm sayfasına geçirir (görsel karşılaştırma).
    pub(super) fn open_theme_page(&mut self) {
        if let Some(anchor) = self.menu.as_ref().map(|m| m.anchor) {
            self.show_menu(Page::Look, anchor, None);
        }
    }

    /// Menünün bir sayfasını kurar. Açık menü varsa yenisi öne geldikten sonra bırakılır;
    /// o durumda belirme animasyonu yoktur.
    fn show_menu(&mut self, page: Page, (x, y): (i32, i32), hover: Option<Item>) {
        let old = self.menu.take();
        let fade = old.is_none();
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
        let bounds = menu::place(page, (x, y), mon.work, scale);
        self.next_view_id += 1;
        let id = self.next_view_id;
        let sink = Rc::clone(&self.inbox);
        let waker = self.waker;
        let Ok(window) = PopupWindow::new_menu("NotchGlow.TrayMenu", bounds, move |m| {
            sink.borrow_mut().push_back((id, Src::Menu, m));
            ng_core::Waker::wake(&waker);
        }) else {
            logging::warn("notch", "menu_window_failed");
            return;
        };
        let size = (bounds.width() as u32, bounds.height() as u32);
        let shape = menu::shape(page, self.look);
        let surface = Surface::new(&gpu, window.hwnd(), size, mon.dpi)
            .and_then(|s| s.set_clip(shape).map(|()| s));
        let surface = match surface {
            Ok(s) => s,
            Err(e) => return self.report(Err(e)),
        };
        let backdrop = (self.look.blur() > 0.0)
            .then(|| {
                let b = Backdrop::new(&self.winrt, window.hwnd(), size, scale, true)?;
                b.set_shape(shape)?;
                b.set_visible(self.glass_on)?;
                Ok(b)
            })
            .and_then(|r: ng_render::Result<_>| r.map_err(|e| logging::warn("notch", e.kind)).ok());
        window.set_region(shape.region(0.0, scale));
        // Gölge süstür: kurulamazsa menü gölgesiz açılır.
        let (shadow_window, shadow) = self
            .look
            .shadow()
            .then(|| self.menu_shadow(&gpu, bounds, mon.dpi, shape, fade))
            .flatten()
            .unzip();
        self.menu = Some(MenuView {
            surface,
            _shadow: shadow,
            _backdrop: backdrop,
            window,
            _shadow_window: shadow_window,
            id,
            page,
            anchor: (x, y),
            scale,
            hover,
        });
        self.redraw_menu();
        if let Some(m) = &self.menu {
            let r = if fade {
                m.surface.fade_in(0.0, FADE)
            } else {
                Ok(())
            };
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
        drop(old);
        self.commit();
    }

    fn menu_shadow(
        &self,
        gpu: &Rc<ng_render::Gpu>,
        b: RectPx,
        dpi: u32,
        shape: ShapeDip,
        fade: bool,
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
            if fade {
                s.fade_in(0.0, FADE)?;
            }
            Ok(s)
        };
        let s = draw().map_err(|e| logging::warn("notch", e.kind)).ok()?;
        Some((w, s))
    }

    pub(super) fn close_menu(&mut self) {
        self.menu = None;
    }

    pub(super) fn redraw_menu(&mut self) {
        let body = self.style().body(None);
        let (look, dismissed) = (self.look, self.dismissed);
        let (theme, tone, form) = (self.cfg.theme, self.cfg.tone, self.cfg.shape);
        let Some(m) = self.menu.as_mut() else { return };
        let ctx = MenuCtx {
            page: m.page,
            theme,
            tone,
            shape: form,
            look,
            body,
            dismissed,
            focus_on: self.focus.on(),
            focus_hotkey: self.focus.hotkey(),
            taskbar_on: self.taskbar_on,
            update: self.update.as_ref(),
            hover: m.hover,
            texts: &self.texts,
        };
        let r = m.surface.draw(|p| menu::paint(p, &ctx));
        self.report(r);
        self.commit();
    }

    /// `keyboard`: yeni sayfada ya da yeniden kurulan menüde vurgu korunur.
    fn menu_pick(&mut self, item: Item, keyboard: bool) {
        let Some((page, anchor)) = self.menu.as_ref().map(|m| (m.page, m.anchor)) else {
            return;
        };
        let kept = |i: Item| keyboard.then_some(i);
        let now = (self.cfg.theme, self.cfg.tone, self.cfg.shape);
        let (theme, tone, form) = now;
        match item {
            Item::Toggle => {
                self.close_menu();
                self.set_dismissed(!self.dismissed);
            }
            Item::Exit => {
                self.close_menu();
                let _ = self.events.send(Event::Shutdown);
            }
            Item::Settings => {
                self.close_menu();
                let _ = self.events.send(Event::OpenSettings);
            }
            Item::Appearance => self.show_menu(Page::Look, anchor, kept(Item::Theme(theme))),
            Item::Back => {
                let update = self.update.is_some();
                self.show_menu(Page::Main { update }, anchor, kept(Item::Appearance));
            }
            Item::Focus => {
                self.close_menu();
                self.toggle_focus();
            }
            Item::Taskbar => {
                self.close_menu();
                let next = !self.taskbar_on;
                self.taskbar_on = next;
                let _ = self
                    .events
                    .send(Event::Setting(ng_core::SettingChange::TaskbarEnabled(next)));
            }
            // Menü açık kalır: ilerleme satırda görünür.
            Item::Update => self.update_pick(),
            Item::Theme(t) if t != theme => {
                self.pick_look(page, anchor, (t, tone, form), kept(item));
            }
            Item::Tone(t) if t != tone => {
                self.pick_look(page, anchor, (theme, t, form), kept(item));
            }
            Item::Shape(s) if s != form => {
                self.pick_look(page, anchor, (theme, tone, s), kept(item));
            }
            Item::Theme(_) | Item::Tone(_) | Item::Shape(_) => {}
        }
    }

    fn pick_look(
        &mut self,
        page: Page,
        anchor: (i32, i32),
        (theme, tone, form): (config::ThemeChoice, config::ToneChoice, config::ShapeChoice),
        hover: Option<Item>,
    ) {
        // Yeniden kurulum menüyü kapatır; eskisi yenisi gelene kadar ekranda kalır.
        let old = self.menu.take();
        self.set_look(theme, tone, form);
        self.menu = old;
        self.show_menu(page, anchor, hover);
    }

    pub(super) fn menu_msg(&mut self, id: u32, msg: WindowMsg) {
        let Some(m) = self.menu.as_mut().filter(|m| m.id == id) else {
            return;
        };
        let (s, page, current) = (m.scale, m.page, m.hover);
        let anchor = m.anchor;
        let busy = self.update_busy();
        let has_update = self.update.is_some();
        // Süren güncelleme satırı seçilemez: üstünde vurgu yok, klavye atlar.
        let open = move |i: &Item| !(busy && *i == Item::Update);
        let at = |x: i32, y: i32| menu::hit(page, x as f32 / s, y as f32 / s).filter(open);
        let step = |from, forward| {
            let to = menu::next(page, from, forward);
            match to {
                Some(i) if !open(&i) => menu::next(page, to, forward),
                _ => to,
            }
        };
        let hover = match msg {
            WindowMsg::MouseMove { x, y } => at(x, y),
            WindowMsg::MouseLeave => None,
            WindowMsg::LButtonUp { x, y } => {
                if let Some(i) = at(x, y) {
                    self.menu_pick(i, false);
                }
                return;
            }
            WindowMsg::Key(MenuKey::Down) => step(current, true),
            WindowMsg::Key(MenuKey::Up) => step(current, false),
            WindowMsg::Key(MenuKey::Home) => step(None, true),
            WindowMsg::Key(MenuKey::End) => step(None, false),
            WindowMsg::Key(MenuKey::Activate) => {
                if let Some(i) = current {
                    self.menu_pick(i, true);
                }
                return;
            }
            WindowMsg::Key(MenuKey::Right) => {
                if current == Some(Item::Appearance) {
                    self.menu_pick(Item::Appearance, true);
                }
                return;
            }
            WindowMsg::Key(MenuKey::Left) => {
                if page == Page::Look {
                    self.menu_pick(Item::Back, true);
                }
                return;
            }
            // Esc bir sayfa geri gider; ana sayfada menüyü kapatır.
            WindowMsg::Key(MenuKey::Escape) => {
                return match page {
                    Page::Look => self.show_menu(
                        Page::Main { update: has_update },
                        anchor,
                        Some(Item::Appearance),
                    ),
                    Page::Main { .. } => self.close_menu(),
                };
            }
            // Görsel karşılaştırmada odak yakalama betiğine geçer; menü açık kalmalı.
            WindowMsg::Deactivated if self.dev.tray_menu.is_none() => return self.close_menu(),
            WindowMsg::DpiChanged { .. } | WindowMsg::DisplayChanged => return self.close_menu(),
            _ => return,
        };
        if hover != current {
            if let Some(m) = self.menu.as_mut() {
                m.hover = hover;
            }
            self.redraw_menu();
        }
    }
}
