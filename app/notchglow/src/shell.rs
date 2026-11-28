// SPDX-License-Identifier: MIT
//! Geçici notch kabuğu (Faz 1 adım 2): ana monitörde kapalı hap; tıklayınca açılıp
//! kapanır (compositor'da yay animasyonu).
//!
//! Amaç, çizim yığınını ve şekil geçişini ürün exe'sinde ölçmektir (NF-01, NF-02, N-02,
//! N-03). Durum makinesi, tetikler ve modül içeriği adım 3'te `ng-notch`'a gelir; bu
//! dosya o zaman kaldırılır.
//!
//! Kare politikası: içerik yalnızca animasyon başında (dolgu) ve yerleşince (dolgu +
//! kenar) çizilir; arada compositor clip'i oynatır, uygulama kare üretmez.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ng_anim::SpringParams;
use ng_core::Waker;
use ng_platform::event_loop::{HwndWaker, TimerHandle};
use ng_platform::geom::RectPx;
use ng_platform::monitor;
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::{Gpu, Radii, RectDip, ShapeDip, ShapeMotion, Surface};
use ng_theme::{Look, tokens};

/// Açık şekil çevresindeki pay (DIP; spike 03: açık bölge +8).
const OPEN_MARGIN: f32 = 8.0;
/// Kapalı şeklin isabet payı (DIP; spike 03).
const CLOSED_MARGIN: f32 = 2.0;
/// Kenar çizgisi kalınlığı (DIP; Figma `stroke/hairline`).
const HAIRLINE: f32 = tokens::stroke::HAIRLINE;
/// Figma kapalı notch DROP_SHADOW: yarıçap 24, y +8 (değişken değil, efekt değeri).
const SHADOW_RADIUS: f32 = 24.0;
const SHADOW_OFFSET_Y: f32 = 8.0;
/// Efekt penceresinin notch penceresine göre payı (DIP): gölge ~24 yana, ~32 aşağı,
/// parıltı ~22 taşar (ADR 0010).
const EFFECT_PAD: f32 = 40.0;

/// Uygulama içi tek atımlık zamanlayıcılar (`TimerRegistry` kimliklerinden ayrı aralık).
pub const TRIM_TIMER: u32 = 0x4000_0001;
const SETTLE_TIMER: u32 = 0x4000_0002;
const DEBUG_TIMER: u32 = 0x4000_0003;
/// Yerleşmeden sonra working set kırpma gecikmesi (ADR 0004).
pub const TRIM_DELAY: Duration = Duration::from_secs(2);
const DEBUG_INTERVAL: Duration = Duration::from_millis(1200);

fn spring_params() -> SpringParams {
    SpringParams {
        stiffness: f64::from(tokens::spring::STIFFNESS),
        damping: f64::from(tokens::spring::DAMPING),
        mass: f64::from(tokens::spring::MASS),
    }
}

pub struct Shell {
    look: Look,
    scale: f32,
    closed: ShapeDip,
    open: ShapeDip,
    is_open: bool,
    motion: ShapeMotion,
    timers: TimerHandle,
    inbox: Rc<RefCell<VecDeque<WindowMsg>>>,
    debug_toggles: u32,
    gpu: Rc<Gpu>,
    surface: Surface,
    window: PopupWindow,
    /// Gölge/parıltı yüzeyi: tıklama geçiren, notch'un hemen altındaki pencere.
    effects: Surface,
    effect_window: PopupWindow,
}

impl Shell {
    pub fn new(
        look: Look,
        timers: TimerHandle,
        waker: HwndWaker,
        debug_toggles: u32,
    ) -> Result<Self, &'static str> {
        let mon = monitor::primary().ok_or("monitor_query_failed")?;
        let scale = mon.scale();
        let sh = |v: ng_theme::ByShape<f32>| v.at(look);
        let top = sh(tokens::shape::MARGIN_TOP);
        let (open_w, open_h) = (
            sh(tokens::shape::OPEN_WIDTH),
            sh(tokens::shape::OPEN_HEIGHT),
        );
        let win_w = open_w + 2.0 * OPEN_MARGIN;
        let win_h = top + open_h + OPEN_MARGIN;
        let w_px = (win_w * scale).round() as i32;
        let h_px = (win_h * scale).round() as i32;
        let x = mon.rect.left + (mon.rect.width() - w_px) / 2;
        let bounds = RectPx::new(x, mon.rect.top, x + w_px, mon.rect.top + h_px);

        let centered = |w: f32, h: f32, rt: f32, rb: f32| ShapeDip {
            rect: RectDip::new((win_w - w) / 2.0, top, w, h),
            radii: Radii::new(rt, rb),
        };
        let closed = centered(
            sh(tokens::shape::CLOSED_WIDTH),
            sh(tokens::shape::CLOSED_HEIGHT),
            sh(tokens::shape::CLOSED_RADIUS_TOP),
            sh(tokens::shape::CLOSED_RADIUS_BOTTOM),
        );
        let open = centered(
            open_w,
            open_h,
            sh(tokens::shape::OPEN_RADIUS_TOP),
            sh(tokens::shape::OPEN_RADIUS_BOTTOM),
        );

        // İşleyici yalnızca kuyruğa yazar ve döngüyü uyandırır; pencere çağrıları
        // yordamın dışında yapılır (yeniden giriş kuralı, ng_platform::window).
        let inbox = Rc::new(RefCell::new(VecDeque::new()));
        let sink = Rc::clone(&inbox);
        let window = PopupWindow::new("NotchGlow.Notch", bounds, move |m| {
            if matches!(m, WindowMsg::LButtonDown { .. }) {
                sink.borrow_mut().push_back(m);
                waker.wake();
            }
        })
        .map_err(|_| "notch_window_failed")?;
        let gpu = Gpu::new().map_err(|e| e.kind)?;
        let surface = Surface::new(&gpu, window.hwnd(), (w_px as u32, h_px as u32), mon.dpi)
            .map_err(|e| e.kind)?;

        let pad_px = (EFFECT_PAD * scale).round() as i32;
        let fx_bounds = RectPx::new(
            bounds.left - pad_px,
            bounds.top,
            bounds.right + pad_px,
            bounds.bottom + pad_px,
        );
        let effect_window = PopupWindow::new_click_through("NotchGlow.NotchEffects", fx_bounds)
            .map_err(|_| "effect_window_failed")?;
        let effects = Surface::new(
            &gpu,
            effect_window.hwnd(),
            (fx_bounds.width() as u32, fx_bounds.height() as u32),
            mon.dpi,
        )
        .map_err(|e| e.kind)?;
        effects
            .set_clip(ShapeDip {
                rect: RectDip::new(0.0, 0.0, win_w + 2.0 * EFFECT_PAD, win_h + EFFECT_PAD),
                radii: Radii::default(),
            })
            .map_err(|e| e.kind)?;
        let mut shell = Self {
            look,
            scale,
            closed,
            open,
            is_open: false,
            motion: ShapeMotion::new(spring_params(), closed, Instant::now()),
            timers,
            inbox,
            debug_toggles,
            gpu,
            surface,
            window,
            effects,
            effect_window,
        };
        shell.settle().map_err(|e| e.kind)?;
        shell.effect_window.show();
        shell.window.show();
        let _ = shell.effect_window.place_below(shell.window.hwnd());
        if debug_toggles > 0 {
            timers.start(DEBUG_TIMER, DEBUG_INTERVAL);
        }
        Ok(shell)
    }

    fn target(&self) -> ShapeDip {
        if self.is_open { self.open } else { self.closed }
    }

    /// Yerleşmiş durumu çizer: dolgu + kenar, sabit clip, dar bölge; sonra kırpma.
    fn settle(&mut self) -> ng_render::Result<()> {
        let shape = self.target();
        let (fill, stroke) = (
            tokens::color::SURFACE.at(self.look),
            tokens::color::STROKE.at(self.look),
        );
        self.surface.draw(|p| {
            p.fill_shape(shape, fill);
            p.stroke_shape(shape, stroke, HAIRLINE);
        })?;
        self.surface.set_clip(shape)?;
        self.draw_effects(Some(shape))?;
        self.gpu.commit()?;
        let margin = if self.is_open {
            OPEN_MARGIN
        } else {
            CLOSED_MARGIN
        };
        self.window.set_region(shape.region(margin, self.scale));
        self.timers.start(TRIM_TIMER, TRIM_DELAY);
        Ok(())
    }

    fn toggle(&mut self) -> ng_render::Result<()> {
        self.is_open = !self.is_open;
        self.timers.stop(TRIM_TIMER);
        // Animasyon boyunca açık şeklin tamamı dolgu; clip neyin görüneceğini seçer.
        let (open, fill) = (self.open, tokens::color::SURFACE.at(self.look));
        self.surface.draw(|p| p.fill_shape(open, fill))?;
        // Gölge yerleşmiş şekle göre çizilir; animasyon süresince gizli (ADR 0010).
        self.draw_effects(None)?;
        if self.is_open {
            // Spike 03: açılırken bölge hemen açık şekle genişler.
            self.window.set_region(open.region(OPEN_MARGIN, self.scale));
        }
        let now = Instant::now();
        self.motion.retarget(self.target(), now);
        self.surface.animate_clip(&self.motion)?;
        self.gpu.commit()?;
        self.timers.start(
            SETTLE_TIMER,
            self.motion.settle_after() + Duration::from_millis(16),
        );
        Ok(())
    }

    /// Efekt penceresine gölgeyi çizer (`None`: temizle). Gölge saydam dolgunun arkasında
    /// görünmez (Figma varsayılanı), bu yüzden şeklin içi kesilir.
    fn draw_effects(&mut self, shape: Option<ShapeDip>) -> ng_render::Result<()> {
        let look = self.look;
        let on = tokens::fx::SHADOW.at(look);
        let color = tokens::color::SHADOW.at(look);
        self.effects.draw(|p| {
            let Some(s) = shape else { return };
            if !on {
                return;
            }
            // Notch penceresi koordinatlarından efekt penceresine: x + pay.
            let mut fx = s;
            fx.rect.x += EFFECT_PAD;
            p.drop_shadow(fx, color, SHADOW_RADIUS, SHADOW_OFFSET_Y);
            p.cut_out(fx);
        })
    }

    /// Pencere kuyruğunu işler (olay döngüsünden, pencere yordamının dışında).
    pub fn pump(&mut self) {
        let msgs: Vec<WindowMsg> = self.inbox.borrow_mut().drain(..).collect();
        for m in msgs {
            if matches!(m, WindowMsg::LButtonDown { .. }) {
                let r = self.toggle();
                self.report(r);
            }
        }
    }

    /// Kabuğun zamanlayıcısıysa işler ve `true` döner.
    pub fn on_timer(&mut self, id: u32) -> bool {
        match id {
            SETTLE_TIMER => {
                self.timers.stop(SETTLE_TIMER);
                let r = self.settle();
                self.report(r);
            }
            TRIM_TIMER => {
                self.timers.stop(TRIM_TIMER);
                if ng_platform::process::trim_working_set() {
                    ng_core::logging::info("notch", "working_set_trimmed");
                }
            }
            DEBUG_TIMER => {
                self.debug_toggles = self.debug_toggles.saturating_sub(1);
                if self.debug_toggles == 0 {
                    self.timers.stop(DEBUG_TIMER);
                }
                let r = self.toggle();
                self.report(r);
            }
            _ => return false,
        }
        true
    }

    fn report(&self, r: ng_render::Result<()>) {
        if let Err(e) = r {
            ng_core::logging::error("notch", e.kind);
        }
    }
}
