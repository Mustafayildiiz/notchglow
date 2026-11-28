// SPDX-License-Identifier: MIT
//! Bir monitördeki notch: pencereler, yüzeyler, cam katmanı ve çizim.
//!
//! Her görünümün üç penceresi vardır:
//! - notch penceresi: içerik ve fare (bölge, N-08)
//! - efekt penceresi: gölge, tıklamayı geçirir, notch'un hemen altında (ADR 0010)
//! - göz atma şeridi: notch gizliyken üst kenarda 1 DIP (N-10, ADR 0011)
//!
//! Kare politikası: içerik yalnızca animasyon başında (dolgu) ve yerleşince (dolgu, kenar,
//! içerik) çizilir; arada compositor clip'i ve gölge opaklığını oynatır, uygulama kare
//! üretmez (N-03).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

use ng_core::{ModuleId, ViewState, Waker};
use ng_platform::event_loop::HwndWaker;
use ng_platform::geom::RectPx;
use ng_platform::monitor::MonitorInfo;
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::backdrop::{Backdrop, WinrtCompositor};
use ng_render::{Align, Gpu, Radii, RectDip, ShapeDip, ShapeMotion, Surface, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::layout::{Layout, spring};
use crate::state::{Machine, Phase, SpringKind, Triggers};

/// Kenar çizgisi kalınlığı (DIP; Figma `stroke/hairline`).
const HAIRLINE: f32 = tokens::stroke::HAIRLINE;
/// Figma "Kenar ışığı" (`fx/rim`): 1,2 DIP dikey gradyan kenar + beyaz iç gölge (r2, y+1,
/// %35). Efekt değerleridir, değişken değil.
const RIM_WIDTH: f32 = 1.2;
const RIM_STOPS: [(f32, Color); 3] = [
    (0.0, Color::rgba(1.0, 1.0, 1.0, 0.9)),
    (0.45, Color::rgba(1.0, 1.0, 1.0, 0.05)),
    (1.0, Color::rgba(1.0, 1.0, 1.0, 0.25)),
];
const RIM_INNER: Color = Color::rgba(1.0, 1.0, 1.0, 0.35);
/// Figma kapalı notch DROP_SHADOW: yarıçap 24, y +8 (efekt değeri).
const SHADOW_RADIUS: f32 = 24.0;
const SHADOW_OFFSET_Y: f32 = 8.0;
/// Efekt penceresinin notch penceresine göre payı (DIP; ADR 0010).
pub(crate) const EFFECT_PAD: f32 = 40.0;
/// Gölge yayın son bölümünde belirir (yerleşme süresinin oranı; ADR 0010 eki).
const SHADOW_FADE_START: f64 = 0.6;

/// Pencere mesajının kaynağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Src {
    Notch,
    Strip,
}

pub(crate) type Inbox = Rc<RefCell<VecDeque<(u32, Src, WindowMsg)>>>;

/// GPU'ya bağlı kısım; cihaz kaybında atılır ve yeniden kurulur (pencere başına tek DComp
/// hedefi olabildiği için önce eskisi bırakılır).
pub(crate) struct ViewGfx {
    pub surface: Surface,
    pub effects: Surface,
}

/// Çizimde kullanılan görünüm durumu.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub look: Look,
    pub glass_on: bool,
}

impl Style {
    /// Gövde dolgusu: camda saydam (ton cam katmanında); cam teması efektler kapalıyken
    /// ton yedeğine düşer: yüzey rengi tam opak, Windows'un saydamlık kapalı görünümü gibi
    /// (ADR 0006; kullanıcı denemesi 2026-11-28: %92 opaklık arkadakini gösteriyordu).
    fn body_fill(&self, has_backdrop: bool) -> Color {
        let c = tokens::color::SURFACE.at(self.look);
        if has_backdrop && self.glass_on {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        } else if has_backdrop {
            Color::rgba(c.r, c.g, c.b, 1.0)
        } else {
            c
        }
    }

    /// Gren: temanın `fx/grain`'i; cam teması ton yedeğindeyse de gren (ADR 0006).
    fn grain(&self, has_backdrop: bool) -> f32 {
        if tokens::fx::GRAIN.at(self.look) {
            tokens::fx::GRAIN_OPACITY.at(self.look) / 100.0
        } else if has_backdrop && !self.glass_on {
            0.5
        } else {
            0.0
        }
    }
}

pub(crate) struct View {
    pub id: u32,
    pub monitor: MonitorInfo,
    pub layout: Layout,
    pub machine: Machine,
    pub motion: ShapeMotion,
    pub animating: bool,
    /// Fare notch penceresinin içinde (mesajlardan).
    pub pointer_in: bool,
    /// Fare şeride geldi; notch kısa süre görünür (N-10).
    pub peeking: bool,
    pub covered: bool,
    /// Ön plan penceresi bu monitörün tamamını kaplıyor (tam ekran adayı, N-07).
    pub fills_monitor: bool,
    /// Kısa genişleme kuyruğu ve gösterilen öğe (N-04).
    pub pulses: VecDeque<(ModuleId, ViewState)>,
    pub pulse: Option<(ModuleId, ViewState)>,
    /// Bölgenin şu an uyduğu durum (spike 03: büyürken hemen, küçülürken yerleşince).
    region_phase: Phase,
    /// Pencereler görünür.
    pub shown: bool,
    /// Yukarı çekilme sürüyor (bitince pencereler gizlenir).
    pub hiding: bool,
    // Bırakma sırası: önce GPU yüzeyleri ve cam, sonra pencereler.
    pub gfx: Option<ViewGfx>,
    pub backdrop: Option<Backdrop>,
    pub strip: PopupWindow,
    pub effect_window: PopupWindow,
    pub window: PopupWindow,
}

fn area(s: ShapeDip) -> f32 {
    s.rect.w * s.rect.h
}

impl View {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u32,
        monitor: MonitorInfo,
        look: Look,
        triggers: Triggers,
        gpu: Option<&Rc<Gpu>>,
        winrt: &WinrtCompositor,
        inbox: &Inbox,
        waker: HwndWaker,
    ) -> Result<Self, &'static str> {
        let layout = Layout::new(look, &monitor);
        let bounds = layout.bounds;
        let scale = layout.scale;

        // İşleyiciler yalnızca kuyruğa yazar ve döngüyü uyandırır (yeniden giriş kuralı).
        let handler = |src: Src| {
            let sink = Rc::clone(inbox);
            move |m: WindowMsg| {
                sink.borrow_mut().push_back((id, src, m));
                waker.wake();
            }
        };
        let window = PopupWindow::new("NotchGlow.Notch", bounds, handler(Src::Notch))
            .map_err(|_| "notch_window_failed")?;
        let pad = (EFFECT_PAD * scale).round() as i32;
        let fx_bounds = RectPx::new(
            bounds.left - pad,
            bounds.top,
            bounds.right + pad,
            bounds.bottom + pad,
        );
        let effect_window = PopupWindow::new_click_through("NotchGlow.NotchEffects", fx_bounds)
            .map_err(|_| "effect_window_failed")?;
        let closed = layout.shape(Phase::Closed);
        let strip_w = (closed.rect.w * scale).round() as i32;
        let strip_x = monitor.rect.left + (monitor.rect.width() - strip_w) / 2;
        let strip_bounds = RectPx::new(
            strip_x,
            monitor.rect.top,
            strip_x + strip_w,
            monitor.rect.top + scale.round().max(1.0) as i32,
        );
        let strip = PopupWindow::new("NotchGlow.PeekStrip", strip_bounds, handler(Src::Strip))
            .map_err(|_| "strip_window_failed")?;

        let size = (bounds.width() as u32, bounds.height() as u32);
        let backdrop = if tokens::effect::BLUR.at(look) > 0.0 {
            let b = Backdrop::new(winrt, window.hwnd(), size, scale).map_err(|e| e.kind)?;
            b.set_tint(tokens::color::SURFACE.at(look))
                .map_err(|e| e.kind)?;
            Some(b)
        } else {
            None
        };
        let mut v = Self {
            id,
            monitor,
            layout,
            machine: Machine::new(triggers),
            motion: ShapeMotion::new(spring(SpringKind::Open), closed, Instant::now()),
            animating: false,
            pointer_in: false,
            peeking: false,
            covered: false,
            fills_monitor: false,
            pulses: VecDeque::new(),
            pulse: None,
            region_phase: Phase::Closed,
            shown: false,
            hiding: false,
            gfx: None,
            backdrop,
            strip,
            effect_window,
            window,
        };
        if let Some(gpu) = gpu {
            v.build_gfx(gpu).map_err(|e| e.kind)?;
        }
        Ok(v)
    }

    pub fn build_gfx(&mut self, gpu: &Rc<Gpu>) -> ng_render::Result<()> {
        self.gfx = None;
        let b = self.layout.bounds;
        let dpi = self.monitor.dpi;
        let surface = Surface::new(
            gpu,
            self.window.hwnd(),
            (b.width() as u32, b.height() as u32),
            dpi,
        )?
        .with_overlay()?;
        let pad = (EFFECT_PAD * self.layout.scale).round() as u32;
        let fx_size = (b.width() as u32 + 2 * pad, b.height() as u32 + pad);
        let effects = Surface::new(gpu, self.effect_window.hwnd(), fx_size, dpi)?;
        effects.set_clip(ShapeDip {
            rect: RectDip::new(
                0.0,
                0.0,
                self.layout.win_w + 2.0 * EFFECT_PAD,
                self.layout.win_h + EFFECT_PAD,
            ),
            radii: Radii::default(),
        })?;
        self.gfx = Some(ViewGfx { surface, effects });
        Ok(())
    }

    pub fn show(&mut self, visible: bool) {
        self.shown = visible;
        if visible {
            self.strip.hide();
            self.effect_window.show();
            self.window.show();
            self.restack();
        } else {
            self.window.hide();
            self.effect_window.hide();
        }
    }

    /// Notch'un ekranın üstünde, görünmez olduğu konum (DIP): kapalı şekil ve gölgesi
    /// pencerenin üst kenarının üstünde kalır.
    fn hidden_y(&self) -> f32 {
        -(self.layout.shape(Phase::Closed).rect.bottom() + EFFECT_PAD)
    }

    /// Yüzeyleri ekranın üstüne park eder (pencereler gösterilmeden önce; ilk karede
    /// notch tam konumunda belirmesin).
    pub fn park(&self) -> ng_render::Result<()> {
        let y = self.hidden_y();
        if let Some(g) = &self.gfx {
            g.surface.set_offset_y(y)?;
            g.effects.set_offset_y(y)?;
        }
        if let Some(b) = &self.backdrop {
            b.set_offset_y(y)?;
        }
        Ok(())
    }

    /// Notch yukarıdan yayla iner (kullanıcı isteği 2026-11-28; açılış yayı). Hareketin
    /// süresini döner.
    pub fn slide_in(&self) -> ng_render::Result<std::time::Duration> {
        self.slide(self.hidden_y(), 0.0, SpringKind::Open)
    }

    /// Notch yukarı çekilir (kapanış yayı); bitince pencereler gizlenir.
    pub fn slide_out(&self) -> ng_render::Result<std::time::Duration> {
        self.slide(0.0, self.hidden_y(), SpringKind::Close)
    }

    fn slide(
        &self,
        from: f32,
        to: f32,
        kind: SpringKind,
    ) -> ng_render::Result<std::time::Duration> {
        let params = spring(kind);
        let Some(g) = &self.gfx else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        let d = g.surface.slide(from, to, params)?;
        g.effects.slide(from, to, params)?;
        if let Some(b) = &self.backdrop {
            b.slide(from, to, params)?;
        }
        Ok(d)
    }

    pub fn show_strip(&self, on: bool) {
        if on {
            self.strip.show();
            let _ = self.strip.reassert_topmost();
        } else {
            self.strip.hide();
        }
    }

    /// Topmost sırasını yeniden uygular (spike 03) ve efekt penceresini notch'un altına koyar.
    pub fn restack(&self) {
        let _ = self.window.reassert_topmost();
        let _ = self.effect_window.place_below(self.window.hwnd());
    }

    /// Kapalı şeklin ekran dikdörtgeni (örtülme kararı, ADR 0011).
    pub fn closed_screen_rect(&self) -> RectPx {
        let r = self
            .layout
            .shape(Phase::Closed)
            .rect
            .to_px(self.layout.scale);
        let b = self.layout.bounds;
        RectPx::new(
            r.left + b.left,
            r.top + b.top,
            r.right + b.left,
            r.bottom + b.top,
        )
    }

    /// Geçişi başlatır: bölge büyüyorsa hemen genişler, gövde dolgusu çizilir, gölge hedef
    /// şekle göre çizilip yayın sonunda belirir, clip ve cam compositor'da oynar.
    /// Döndürdüğü süre sonra [`View::settle`] çağrılmalıdır.
    pub fn animate(
        &mut self,
        to: Phase,
        kind: SpringKind,
        style: Style,
        edges: bool,
    ) -> ng_render::Result<std::time::Duration> {
        let target = self.layout.shape(to);
        let scale = self.layout.scale;
        if area(target) > area(self.layout.shape(self.region_phase)) {
            self.window
                .set_region(target.region(Layout::margin(to), scale));
            self.region_phase = to;
        }
        self.motion
            .retarget_with(spring(kind), target, Instant::now());
        let settle = self.motion.settle_after();
        let open = self.layout.shape(Phase::Open);
        let has_backdrop = self.backdrop.is_some();
        let look = style.look;
        let (fill, grain) = (style.body_fill(has_backdrop), style.grain(has_backdrop));
        let scrim = tokens::color::TEXT_SCRIM.at(look);
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        // Animasyon boyunca açık şeklin tamamı yüzey; clip neyin görüneceğini seçer. Gren ve
        // metin perdesi de çizilir ki yerleşince ton sıçramasın.
        g.surface.draw(|p| {
            p.fill_shape(open, fill);
            p.grain(open, grain);
            p.fill_shape(open, scrim);
        })?;
        // Kenar çizgisi ve kenar ışığı hedef şekle göre üst katmana çizilir; gölge gibi
        // yayın sonunda belirir (önceden yerleşince birden geliyordu).
        // Notch hemen ardından gizlenecekse kenar hiç çizilmez: kaybolurken beyaz çizgi
        // belirmesin (kullanıcı denemesi 2026-11-28).
        g.surface.draw_overlay(|p| {
            if edges {
                paint_edges(p, target, look);
            }
        })?;
        paint_effects(&mut g.effects, look, target)?;
        let s = settle.as_secs_f64();
        let (delay, dur) = (s * SHADOW_FADE_START, s * (1.0 - SHADOW_FADE_START));
        g.surface.overlay_fade_in(delay, dur)?;
        g.effects.fade_in(delay, dur)?;
        g.surface.animate_clip(&self.motion)?;
        self.animating = true;
        Ok(settle)
    }

    /// Cam katmanının animasyonu (commit sonrası; ADR 0006).
    pub fn animate_backdrop(&self, glass_on: bool) -> ng_render::Result<()> {
        match (&self.backdrop, glass_on) {
            (Some(b), true) => b.animate(&self.motion),
            _ => Ok(()),
        }
    }

    /// Yerleşmiş durumu çizer: Figma "Kabuk" katman sırası (yüzey dolgusu + gren + kenar →
    /// metin perdesi → kenar ışığı), içerik, sabit clip, gölge, dar bölge.
    pub fn settle(
        &mut self,
        style: Style,
        content: Option<&ViewState>,
        edges: bool,
    ) -> ng_render::Result<()> {
        self.animating = false;
        let phase = self.machine.phase();
        let shape = self.layout.shape(phase);
        let look = style.look;
        let has_backdrop = self.backdrop.is_some();
        let (fill, grain) = (style.body_fill(has_backdrop), style.grain(has_backdrop));
        let scrim = tokens::color::TEXT_SCRIM.at(look);
        let pad = tokens::shape::PAD_X.at(look);
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        g.surface.draw(|p| {
            p.fill_shape(shape, fill);
            p.grain(shape, grain);
            p.fill_shape(shape, scrim);
            if let Some(v) = content {
                paint_content(p, phase, shape, pad, look, v);
            }
        })?;
        g.surface.set_clip(shape)?;
        g.surface.draw_overlay(|p| {
            if edges {
                paint_edges(p, shape, look);
            }
        })?;
        g.surface.set_overlay_opacity(1.0)?;
        g.surface.set_opacity(1.0)?;
        g.effects.set_opacity(1.0)?;
        paint_effects(&mut g.effects, look, shape)?;
        if let Some(b) = &self.backdrop {
            b.set_shape(shape)?;
        }
        self.window
            .set_region(shape.region(Layout::margin(phase), self.layout.scale));
        self.region_phase = phase;
        Ok(())
    }

    /// Cam görünürlüğü (saydamlık efektleri / güç tasarrufu değişince).
    pub fn apply_glass(&self, glass_on: bool) -> ng_render::Result<()> {
        if let Some(b) = &self.backdrop {
            b.set_visible(glass_on)?;
            b.set_shape(self.layout.shape(self.machine.phase()))?;
        }
        Ok(())
    }

    /// Cihaz kaybından sonra şekil yerleşmiş haliyle yeniden başlar.
    pub fn reset_motion(&mut self) {
        let shape = self.layout.shape(self.machine.phase());
        self.motion = ShapeMotion::new(spring(SpringKind::Open), shape, Instant::now());
        self.animating = false;
    }
}

/// Kenar çizgisi (`stroke/hairline`) ve kenar ışığı (`fx/rim`): Figma "Kabuk"un en üst
/// katmanları. Üst katmanda çizilir ki geçişte yumuşakça belirsin.
fn paint_edges(p: &mut ng_render::Painter<'_>, shape: ShapeDip, look: Look) {
    p.stroke_shape(shape, tokens::color::STROKE.at(look), HAIRLINE);
    if tokens::fx::RIM.at(look) {
        p.inner_shadow(shape, RIM_INNER, 2.0, 1.0);
        p.stroke_gradient(shape, &RIM_STOPS, RIM_WIDTH);
    }
}

/// Efekt penceresine gölgeyi çizer. Gölge saydam dolgunun arkasında görünmez (Figma
/// varsayılanı), bu yüzden şeklin içi kesilir.
fn paint_effects(effects: &mut Surface, look: Look, shape: ShapeDip) -> ng_render::Result<()> {
    let on = tokens::fx::SHADOW.at(look);
    let color = tokens::color::SHADOW.at(look);
    effects.draw(|p| {
        if !on {
            return;
        }
        // Notch penceresi koordinatlarından efekt penceresine: x + pay.
        let mut fx = shape;
        fx.rect.x += EFFECT_PAD;
        p.drop_shadow(fx, color, SHADOW_RADIUS, SHADOW_OFFSET_Y);
        p.cut_out(fx);
    })
}

/// Adım 3 içeriği: kısa genişlemede ana metin; açık panelde ana ve ikincil metin. Kapak,
/// ses dalgası ve ilerleme adım 4'te (medya) gelir.
fn paint_content(
    p: &mut ng_render::Painter<'_>,
    phase: Phase,
    shape: ShapeDip,
    pad: f32,
    look: Look,
    v: &ViewState,
) {
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let r = shape.rect;
    match phase {
        Phase::Short => p.text(
            &v.primary,
            RectDip::new(r.x + pad, r.y, r.w - 2.0 * pad, r.h),
            TextStyle {
                size: tokens::r#type::TYPE_13,
                weight: 600,
                color: primary,
                align: Align::Center,
            },
        ),
        Phase::Open => {
            p.text(
                &v.primary,
                RectDip::new(r.x + pad, r.y + pad, r.w - 2.0 * pad, 22.0),
                TextStyle {
                    size: tokens::r#type::TYPE_15,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            p.text(
                &v.secondary,
                RectDip::new(r.x + pad, r.y + pad + 22.0, r.w - 2.0 * pad, 20.0),
                TextStyle {
                    size: tokens::r#type::TYPE_13,
                    weight: 400,
                    color: secondary,
                    align: Align::Start,
                },
            );
        }
        Phase::Closed | Phase::Hover => {}
    }
}
