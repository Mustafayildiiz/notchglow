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
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ng_anim::SpringParams;
use ng_core::Waker;
use ng_platform::event_loop::{HwndWaker, TimerHandle};
use ng_platform::geom::RectPx;
use ng_platform::monitor;
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::backdrop::{Backdrop, EffectsWatch, WinrtCompositor, effects_available};
use ng_render::{Gpu, Radii, RectDip, RenderError, ShapeDip, ShapeMotion, Surface};
use ng_theme::{Look, tokens};

/// Açık şekil çevresindeki pay (DIP; spike 03: açık bölge +8).
const OPEN_MARGIN: f32 = 8.0;
/// Kapalı şeklin isabet payı (DIP; spike 03).
const CLOSED_MARGIN: f32 = 2.0;
/// Kenar çizgisi kalınlığı (DIP; Figma `stroke/hairline`).
const HAIRLINE: f32 = tokens::stroke::HAIRLINE;
/// Figma "Kenar ışığı" (`fx/rim`): 1,2 DIP dikey gradyan kenar + beyaz iç gölge (r2, y+1,
/// %35). Efekt değerleridir, değişken değil.
const RIM_WIDTH: f32 = 1.2;
const RIM_STOPS: [(f32, ng_theme::Color); 3] = [
    (0.0, ng_theme::Color::rgba(1.0, 1.0, 1.0, 0.9)),
    (0.45, ng_theme::Color::rgba(1.0, 1.0, 1.0, 0.05)),
    (1.0, ng_theme::Color::rgba(1.0, 1.0, 1.0, 0.25)),
];
const RIM_INNER: ng_theme::Color = ng_theme::Color::rgba(1.0, 1.0, 1.0, 0.35);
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

/// GPU'ya bağlı her şey. Cihaz kaybında bütünüyle atılır ve yeniden kurulur; bir pencerede
/// aynı anda tek DComp hedefi olabildiği için yenisi kurulmadan önce eskisi bırakılır.
struct Gfx {
    gpu: Rc<Gpu>,
    surface: Surface,
    /// Gölge/parıltı yüzeyi: tıklama geçiren, notch'un hemen altındaki pencere.
    effects: Surface,
}

fn no_gpu() -> RenderError {
    RenderError::new("gpu_unavailable", 0)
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
    gfx: Option<Gfx>,
    window: PopupWindow,
    /// Yeniden kurma için yüzey ölçüleri (cihaz kaybı).
    dpi: u32,
    size_px: (u32, u32),
    fx_size_px: (u32, u32),
    fx_clip: ShapeDip,
    /// `--simulate-device-lost`: ilk aç/kapada cihaz kaybı taklit edilir.
    simulate_lost: bool,
    effect_window: PopupWindow,
    /// Cam arka plan (yalnızca `effect/blur > 0` temalarda, ADR 0006).
    backdrop: Option<Backdrop>,
    /// Saydamlık açık ve güç tasarrufu kapalı mı (cam mı, ton yedeği mi).
    glass_on: bool,
    effects_changed: Arc<AtomicBool>,
    _effects_watch: Option<EffectsWatch>,
    // Kompozitör en son bırakılır (görseller ona bağlı).
    _winrt: WinrtCompositor,
}

impl Shell {
    pub fn new(
        look: Look,
        timers: TimerHandle,
        waker: HwndWaker,
        debug_toggles: u32,
        simulate_lost: bool,
        no_glass: bool,
    ) -> Result<Self, &'static str> {
        // ADR 0006: dağıtıcı kuyruğu (STA) UI iş parçacığında her şeyden önce kurulur.
        let winrt = WinrtCompositor::new().map_err(|e| e.kind)?;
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
        // Saydamlık/güç değişimi: WinRT olayları (EffectsWatch) ve ek güvence olarak
        // WM_SETTINGCHANGE aynı bayrağı kurar; polling yok (ADR 0006).
        let effects_changed = Arc::new(AtomicBool::new(false));
        let setting_flag = Arc::clone(&effects_changed);
        let window = PopupWindow::new("NotchGlow.Notch", bounds, move |m| match m {
            WindowMsg::LButtonDown { .. } => {
                sink.borrow_mut().push_back(m);
                waker.wake();
            }
            WindowMsg::SettingChanged => {
                setting_flag.store(true, Ordering::Release);
                waker.wake();
            }
            _ => {}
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
        let fx_clip = ShapeDip {
            rect: RectDip::new(0.0, 0.0, win_w + 2.0 * EFFECT_PAD, win_h + EFFECT_PAD),
            radii: Radii::default(),
        };
        effects.set_clip(fx_clip).map_err(|e| e.kind)?;

        let backdrop = if tokens::effect::BLUR.at(look) > 0.0 {
            let b = Backdrop::new(&winrt, window.hwnd(), (w_px as u32, h_px as u32), scale)
                .map_err(|e| e.kind)?;
            b.set_tint(tokens::color::SURFACE.at(look))
                .map_err(|e| e.kind)?;
            Some(b)
        } else {
            None
        };
        let flag = Arc::clone(&effects_changed);
        let effects_watch = backdrop.as_ref().and_then(|_| {
            EffectsWatch::new(move || {
                flag.store(true, Ordering::Release);
                waker.wake();
            })
            .ok()
        });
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
            gfx: Some(Gfx {
                gpu,
                surface,
                effects,
            }),
            window,
            dpi: mon.dpi,
            size_px: (w_px as u32, h_px as u32),
            fx_size_px: (fx_bounds.width() as u32, fx_bounds.height() as u32),
            fx_clip,
            simulate_lost,
            effect_window,
            glass_on: backdrop.is_some() && effects_available() && !no_glass,
            backdrop,
            effects_changed,
            _effects_watch: effects_watch,
            _winrt: winrt,
        };
        shell.apply_glass().map_err(|e| e.kind)?;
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

    /// Gövde dolgusu: camda saydam (ton cam katmanında); cam yoksa yüzey rengi. Cam teması
    /// efektler kapalıyken ton yedeğine düşer: yüzey rengi daha opak (ADR 0006; gren
    /// dokusu dilim 5'te).
    fn body_fill(&self) -> ng_theme::Color {
        let c = tokens::color::SURFACE.at(self.look);
        if self.glass_on {
            ng_theme::Color::rgba(0.0, 0.0, 0.0, 0.0)
        } else if self.backdrop.is_some() {
            ng_theme::Color::rgba(c.r, c.g, c.b, c.a.max(0.92))
        } else {
            c
        }
    }

    /// Gren opaklığı: temanın `fx/grain`'i; cam teması ton yedeğindeyse de gren (ADR 0006).
    fn grain_opacity(&self) -> f32 {
        let theme = tokens::fx::GRAIN_OPACITY.at(self.look) / 100.0;
        if tokens::fx::GRAIN.at(self.look) {
            theme
        } else if self.backdrop.is_some() && !self.glass_on {
            0.5
        } else {
            0.0
        }
    }

    /// Cihaz kaybı (ör. sürücü güncellemesi, TDR): GPU ve yüzeyler yeniden kurulur, durum
    /// kabukta olduğu için yerleşmiş görünüm yeniden çizilir. Cam katmanı D3D'ye bağlı
    /// değildir, olduğu gibi kalır.
    fn recover(&mut self) -> ng_render::Result<()> {
        // Önce eski hedefler bırakılır (pencere başına tek DComp hedefi).
        self.gfx = None;
        let gpu = Gpu::new()?;
        let surface = Surface::new(&gpu, self.window.hwnd(), self.size_px, self.dpi)?;
        let effects = Surface::new(&gpu, self.effect_window.hwnd(), self.fx_size_px, self.dpi)?;
        effects.set_clip(self.fx_clip)?;
        self.gfx = Some(Gfx {
            gpu,
            surface,
            effects,
        });
        self.motion = ShapeMotion::new(spring_params(), self.target(), Instant::now());
        self.timers.stop(SETTLE_TIMER);
        self.settle()?;
        ng_core::logging::info("notch", "gpu_rebuilt");
        Ok(())
    }

    fn apply_glass(&mut self) -> ng_render::Result<()> {
        if let Some(b) = &self.backdrop {
            b.set_visible(self.glass_on)?;
            b.set_shape(self.target())?;
        }
        Ok(())
    }

    /// Yerleşmiş durumu çizer: dolgu + kenar, sabit clip, dar bölge; sonra kırpma.
    fn settle(&mut self) -> ng_render::Result<()> {
        let shape = self.target();
        let (fill, stroke) = (self.body_fill(), tokens::color::STROKE.at(self.look));
        let grain = self.grain_opacity();
        let look = self.look;
        let scrim = tokens::color::TEXT_SCRIM.at(look);
        let rim = tokens::fx::RIM.at(look);
        let g = self.gfx.as_mut().ok_or_else(no_gpu)?;
        // Figma "Kabuk" katman sırası: Yüzey (dolgu + kenar) → Metin perdesi → Kenar ışığı.
        g.surface.draw(|p| {
            p.fill_shape(shape, fill);
            p.grain(shape, grain);
            p.stroke_shape(shape, stroke, HAIRLINE);
            p.fill_shape(shape, scrim);
            if rim {
                p.inner_shadow(shape, RIM_INNER, 2.0, 1.0);
                p.stroke_gradient(shape, &RIM_STOPS, RIM_WIDTH);
            }
        })?;
        g.surface.set_clip(shape)?;
        if let Some(b) = &self.backdrop {
            b.set_shape(shape)?;
        }
        paint_effects(&mut g.effects, look, Some(shape))?;
        g.gpu.commit()?;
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
        let simulate = std::mem::take(&mut self.simulate_lost);
        self.is_open = !self.is_open;
        self.timers.stop(TRIM_TIMER);
        if self.is_open {
            // Spike 03: açılırken bölge hemen açık şekle genişler.
            self.window
                .set_region(self.open.region(OPEN_MARGIN, self.scale));
        }
        let now = Instant::now();
        let target = self.target();
        self.motion.retarget(target, now);
        // Animasyon boyunca açık şeklin tamamı dolgu; clip neyin görüneceğini seçer.
        let (open, fill, look) = (self.open, self.body_fill(), self.look);
        let g = self.gfx.as_mut().ok_or_else(no_gpu)?;
        if simulate {
            g.gpu.simulate_device_lost();
        }
        g.surface.draw(|p| p.fill_shape(open, fill))?;
        // Gölge yerleşmiş şekle göre çizilir; animasyon süresince gizli (ADR 0010).
        paint_effects(&mut g.effects, look, None)?;
        g.surface.animate_clip(&self.motion)?;
        g.gpu.commit()?;
        if let (Some(b), true) = (&self.backdrop, self.glass_on) {
            b.animate(&self.motion)?;
        }
        self.timers.start(
            SETTLE_TIMER,
            self.motion.settle_after() + Duration::from_millis(16),
        );
        Ok(())
    }

    /// Pencere kuyruğunu işler (olay döngüsünden, pencere yordamının dışında).
    pub fn pump(&mut self) {
        if self.effects_changed.swap(false, Ordering::AcqRel) && self.backdrop.is_some() {
            // Saydamlık veya güç tasarrufu değişti: cam ↔ ton yedeği (ADR 0006).
            let on = effects_available();
            if on != self.glass_on {
                self.glass_on = on;
                ng_core::logging::info(
                    "notch",
                    if on {
                        "glass_enabled"
                    } else {
                        "glass_fallback"
                    },
                );
                let r = self.apply_glass().and_then(|()| self.settle());
                self.report(r);
            }
        }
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

    fn report(&mut self, r: ng_render::Result<()>) {
        let Err(e) = r else { return };
        ng_core::logging::error("notch", e.kind);
        if e.is_device_lost()
            && let Err(e2) = self.recover()
        {
            ng_core::logging::error("notch", e2.kind);
        }
    }
}

/// Efekt penceresine gölgeyi çizer (`None`: temizle). Gölge saydam dolgunun arkasında
/// görünmez (Figma varsayılanı), bu yüzden şeklin içi kesilir.
fn paint_effects(
    effects: &mut Surface,
    look: Look,
    shape: Option<ShapeDip>,
) -> ng_render::Result<()> {
    let on = tokens::fx::SHADOW.at(look);
    let color = tokens::color::SHADOW.at(look);
    effects.draw(|p| {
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
