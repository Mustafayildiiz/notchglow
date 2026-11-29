// SPDX-License-Identifier: MIT
//! Cam temaların bulanık arka planı (V-05, ADR 0006).
//!
//! Tek izinli istisna: Windows.UI.Composition `HostBackdropBrush`. Yalnızca arka plan
//! katmanıdır; içerik, metin ve şekil animasyonları DComp'ta kalır. Ağaç:
//!
//! ```text
//! DesktopWindowTarget (topmost=false, DComp hedefinin altında)
//! └─ ContainerVisual (geometrik clip: yuvarlak dikdörtgen)
//!    ├─ SpriteVisual  ← HostBackdropBrush
//!    └─ SpriteVisual  ← ton (color/surface)
//! ```
//!
//! Notch şeklinde üst köşeler düzdür; WinRT yuvarlak dikdörtgeni tek yarıçap aldığı için
//! geometri pencerenin üst kenarının yukarısına taşırılır, üst köşeler pencere dışında
//! kalır (notch'ta `shape/margin-top` = 0).
//!
//! Şekil animasyonu DComp clip'iyle aynı yaydan örneklenen anahtar karelerle eşlenir.
//! Saydamlık efektleri kapalıysa veya güç tasarrufu açıksa çağıran ton + gren yedeğine
//! geçer ([`effects_available`]); değişiklikler olay güdümlü bildirilir ([`EffectsWatch`]).

use ng_anim::{Spring, SpringParams};
use ng_platform::window::Hwnd;
use ng_theme::Color;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::System::DispatcherQueueController;
use windows::System::Power::{EnergySaverStatus, PowerManager};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionEasingFunction, CompositionLinearGradientBrush,
    CompositionMappingMode, CompositionRoundedRectangleGeometry, CompositionSpriteShape,
    Compositor, ContainerVisual,
};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::core::{HSTRING, IInspectable, Interface};
use windows_numerics::{Vector2, Vector3};

use crate::error::{Result, e};
use crate::geom::ShapeDip;
use crate::motion::{POS_EPS, STEP, ShapeMotion, VEL_EPS};

/// UI iş parçacığının WinRT kompozitörü. **UI iş parçacığında, COM başka bir kipte
/// başlatılmadan önce** oluşturulmalıdır (dağıtıcı kuyruğu STA ister).
pub struct WinrtCompositor {
    _queue: DispatcherQueueController,
    comp: Compositor,
}

impl WinrtCompositor {
    pub fn new() -> Result<Self> {
        let opts = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        // SAFETY: Seçenekler yerel ve doğru boyutlu; denetleyici bu yapıda yaşar.
        let queue =
            unsafe { CreateDispatcherQueueController(opts) }.map_err(e("dispatcher_queue"))?;
        let comp = Compositor::new().map_err(e("winrt_compositor"))?;
        Ok(Self {
            _queue: queue,
            comp,
        })
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn ui_color(c: Color) -> windows::UI::Color {
    let q = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color {
        A: q(c.a),
        R: q(c.r),
        G: q(c.g),
        B: q(c.b),
    }
}

/// Clip geometrisi (piksel): ofset, boyut, yarıçap.
/// Geometriyi her kenardan `inset` piksel içeri alır (kenar çizgisi Figma'daki gibi
/// "INSIDE" hizalansın).
fn inset_geometry(g: (Vector2, Vector2, f32), inset: f32) -> (Vector2, Vector2, f32) {
    let (o, s, r) = g;
    (
        v2(o.X + inset, o.Y + inset),
        v2((s.X - 2.0 * inset).max(0.0), (s.Y - 2.0 * inset).max(0.0)),
        (r - inset).max(0.0),
    )
}

fn geometry(shape: ShapeDip, scale: f32) -> (Vector2, Vector2, f32) {
    let r = shape.rect;
    let radii = shape.radii.clamp_to(&r);
    if radii.top + 0.5 < radii.bottom {
        // Üst kenara yapışık şekil: yuvarlak üst köşeleri pencerenin üstüne taşır.
        let rb = radii.bottom;
        return (
            v2(r.x * scale, (r.y - rb) * scale),
            v2(r.w * scale, (r.h + rb) * scale),
            rb * scale,
        );
    }
    let rad = (radii.top + radii.bottom) / 2.0;
    (
        v2(r.x * scale, r.y * scale),
        v2(r.w * scale, r.h * scale),
        rad * scale,
    )
}

/// Notch penceresinin WinRT katmanı (DComp içeriğinin altında, ADR 0006):
/// - cam: HostBackdropBrush + ton, şekle kırpılmış (yalnızca cam temalarda)
/// - kenar: şeklin kenarında kenar çizgisi (`stroke/hairline`) ve kenar ışığı (`fx/rim`).
///   Geometri compositor'da şekille aynı yaydan canlanır; kenar her aşamada (büyürken,
///   küçülürken) şekli izler (kullanıcı denemesi 2026-11-28). Gövde saydamsa (cam) çizgi
///   Figma'daki gibi şeklin içindedir; gövde opaksa iç yarısı içeriğin altında kalacağı
///   için kenara ortalanır ve görünen dış yarısı aynı kalınlıkta olsun diye kalınlaşır.
pub struct Backdrop {
    comp: Compositor,
    _target: DesktopWindowTarget,
    /// Kırpılmamış kök: kaydırma (iniş/çekilme) buna uygulanır.
    root: ContainerVisual,
    /// Cam: kırpılmış kap (yalnızca cam temalarda).
    glass: Option<ContainerVisual>,
    geom: CompositionRoundedRectangleGeometry,
    edge_geom: CompositionRoundedRectangleGeometry,
    hair: CompositionSpriteShape,
    hair_brush: CompositionColorBrush,
    rim: CompositionSpriteShape,
    rim_brush: CompositionLinearGradientBrush,
    tint: CompositionColorBrush,
    linear: CompositionEasingFunction,
    scale: f32,
    /// Kenar geometrisinin içe alınması (piksel; opak gövdede 0).
    edge_inset: std::cell::Cell<f32>,
}

impl Backdrop {
    /// `hwnd` notch penceresidir; DComp içerik hedefi aynı pencerede üstte durur. `glass`:
    /// bulanık cam katmanı kurulsun mu (`effect/blur > 0` temalar).
    pub fn new(
        c: &WinrtCompositor,
        hwnd: Hwnd,
        size_px: (u32, u32),
        scale: f32,
        glass: bool,
    ) -> Result<Self> {
        let hwnd = HWND(hwnd.raw() as *mut _);
        if glass {
            let on: i32 = 1;
            // SAFETY: Belgelenmiş DWM özniteliği; değer yerel bir i32 (ADR 0006: verilmezse
            // fırça siyah çizer).
            unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_HOSTBACKDROPBRUSH,
                    (&raw const on).cast(),
                    size_of::<i32>() as u32,
                )
                .map_err(e("dwm_hostbackdrop"))?;
            }
        }
        let comp = c.comp.clone();
        let interop: ICompositorDesktopInterop = comp.cast().map_err(e("winrt_interop"))?;
        // SAFETY: Pencere çağıranın sahipliğinde ve hedeften uzun yaşar.
        let target =
            unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }.map_err(e("winrt_target"))?;
        let size = v2(size_px.0 as f32, size_px.1 as f32);
        let w = |r: windows::core::Result<()>| r.map_err(e("winrt_visual"));
        let root = comp.CreateContainerVisual().map_err(e("winrt_visual"))?;
        w(root.SetSize(size))?;
        let top = root.Children().map_err(e("winrt_visual"))?;
        let geom = comp
            .CreateRoundedRectangleGeometry()
            .map_err(e("winrt_geometry"))?;
        let tint = comp
            .CreateColorBrushWithColor(ui_color(Color::rgba(0.0, 0.0, 0.0, 0.0)))
            .map_err(e("winrt_tint"))?;
        let glass_root = if glass {
            let g = comp.CreateContainerVisual().map_err(e("winrt_visual"))?;
            w(g.SetSize(size))?;
            let clip = comp
                .CreateGeometricClipWithGeometry(&geom)
                .map_err(e("winrt_clip"))?;
            w(g.SetClip(&clip))?;
            let backdrop = comp.CreateSpriteVisual().map_err(e("winrt_visual"))?;
            w(backdrop.SetSize(size))?;
            let brush = comp
                .CreateHostBackdropBrush()
                .map_err(e("winrt_backdrop_brush"))?;
            w(backdrop.SetBrush(&brush))?;
            let tint_visual = comp.CreateSpriteVisual().map_err(e("winrt_visual"))?;
            w(tint_visual.SetSize(size))?;
            w(tint_visual.SetBrush(&tint))?;
            let children = g.Children().map_err(e("winrt_visual"))?;
            w(children.InsertAtTop(&backdrop))?;
            w(children.InsertAtTop(&tint_visual))?;
            w(top.InsertAtTop(&g))?;
            Some(g)
        } else {
            None
        };
        // Kenar: aynı şekli izleyen ayrı geometri üzerinde iki çizgi.
        let edge_geom = comp
            .CreateRoundedRectangleGeometry()
            .map_err(e("winrt_geometry"))?;
        let shapes = comp.CreateShapeVisual().map_err(e("winrt_visual"))?;
        w(shapes.SetSize(size))?;
        let hair_brush = comp
            .CreateColorBrushWithColor(ui_color(Color::rgba(0.0, 0.0, 0.0, 0.0)))
            .map_err(e("winrt_brush"))?;
        let hair = comp
            .CreateSpriteShapeWithGeometry(&edge_geom)
            .map_err(e("winrt_shape"))?;
        w(hair.SetStrokeBrush(&hair_brush))?;
        let rim_brush = comp.CreateLinearGradientBrush().map_err(e("winrt_brush"))?;
        w(rim_brush.SetMappingMode(CompositionMappingMode::Absolute))?;
        let rim = comp
            .CreateSpriteShapeWithGeometry(&edge_geom)
            .map_err(e("winrt_shape"))?;
        w(rim.SetStrokeBrush(&rim_brush))?;
        w(rim.SetStrokeThickness(0.0))?;
        let list = shapes.Shapes().map_err(e("winrt_shape"))?;
        w(list.Append(&hair))?;
        w(list.Append(&rim))?;
        w(top.InsertAtTop(&shapes))?;
        w(target.SetRoot(&root))?;
        let linear: CompositionEasingFunction = comp
            .CreateLinearEasingFunction()
            .map_err(e("winrt_easing"))?
            .cast()
            .map_err(e("winrt_easing"))?;
        Ok(Self {
            comp,
            _target: target,
            root,
            glass: glass_root,
            geom,
            edge_geom,
            hair,
            hair_brush,
            rim,
            rim_brush,
            tint,
            linear,
            scale,
            edge_inset: std::cell::Cell::new(0.0),
        })
    }

    /// Kenar görünümü. `opaque`: gövde opak (çizginin iç yarısı içeriğin altında kalır;
    /// görünen genişlik aynı kalsın diye çizgi iki kat kalın). `rim`: kenar ışığı
    /// duraklarıyla (konum 0–1 yukarıdan aşağı, renk) veya yok.
    pub fn set_edges(
        &self,
        hair: Color,
        hair_w: f32,
        rim: Option<(&[(f32, Color)], f32)>,
        opaque: bool,
    ) -> Result<()> {
        let k = if opaque { 2.0 } else { 1.0 } * self.scale;
        // Saydam gövdede çizgiler içeride: kalın olanın yarısı kadar içe alınır.
        let widest = rim.map_or(hair_w, |(_, rw)| rw.max(hair_w));
        self.edge_inset.set(if opaque {
            0.0
        } else {
            widest * self.scale / 2.0
        });
        let w = |r: windows::core::Result<()>| r.map_err(e("winrt_shape"));
        w(self.hair_brush.SetColor(ui_color(hair)))?;
        w(self.hair.SetStrokeThickness(hair_w * k))?;
        match rim {
            Some((stops, rim_w)) => {
                let list = self.rim_brush.ColorStops().map_err(e("winrt_brush"))?;
                w(list.Clear())?;
                for (o, c) in stops {
                    let stop = self
                        .comp
                        .CreateColorGradientStopWithOffsetAndColor(*o, ui_color(*c))
                        .map_err(e("winrt_brush"))?;
                    w(list.Append(&stop))?;
                }
                w(self.rim.SetStrokeThickness(rim_w * k))
            }
            None => w(self.rim.SetStrokeThickness(0.0)),
        }
    }

    /// Ton rengi (V-06 "bulanıklık yoğunluğu" da ton/opaklık karışımıyla uygulanır).
    pub fn set_tint(&self, c: Color) -> Result<()> {
        self.tint.SetColor(ui_color(c)).map_err(e("winrt_tint"))
    }

    /// Cam görünürlüğü (saydamlık kapalıysa ton + gren yedeği; kenar kalır).
    pub fn set_visible(&self, on: bool) -> Result<()> {
        match &self.glass {
            Some(g) => g.SetIsVisible(on).map_err(e("winrt_visual")),
            None => Ok(()),
        }
    }

    /// Cam katmanını dikey kaydırır (DIP; negatif = yukarı), animasyonu durdurarak.
    pub fn set_offset_y(&self, y: f32) -> Result<()> {
        let _ = self.root.StopAnimation(&HSTRING::from("Offset.Y"));
        self.root
            .SetOffset(Vector3 {
                X: 0.0,
                Y: y * self.scale,
                Z: 0.0,
            })
            .map_err(e("winrt_visual"))
    }

    /// DComp yüzeyinin `slide`'ıyla aynı yaydan anahtar kareler üretip cam katmanını
    /// kaydırır (notch yukarıdan iner / yukarı çekilir).
    pub fn slide(&self, from: f32, to: f32, params: SpringParams) -> Result<()> {
        let s = f64::from(self.scale);
        let spring = Spring::new(params, f64::from(from) * s, f64::from(to) * s);
        let n = spring.cubic_segments(STEP, POS_EPS, VEL_EPS).len().max(1);
        let dur = n as f64 * STEP;
        let a = self
            .comp
            .CreateScalarKeyFrameAnimation()
            .map_err(e("winrt_anim"))?;
        for i in 0..=n {
            let t = (i as f64 * STEP).min(dur);
            let y = if i == n {
                f64::from(to) * s
            } else {
                spring.sample(t).0
            };
            a.InsertKeyFrameWithEasingFunction((t / dur) as f32, y as f32, &self.linear)
                .map_err(e("winrt_anim"))?;
        }
        a.SetDuration(TimeSpan {
            Duration: (dur * 1e7) as i64,
        })
        .map_err(e("winrt_anim"))?;
        self.root
            .StartAnimation(&HSTRING::from("Offset.Y"), &a)
            .map_err(e("winrt_anim"))
    }

    /// Sabit şekil (yerleşmiş durum).
    pub fn set_shape(&self, shape: ShapeDip) -> Result<()> {
        let full = geometry(shape, self.scale);
        let edge = inset_geometry(full, self.edge_inset.get());
        for (g, (o, sz, r)) in [(&self.geom, full), (&self.edge_geom, edge)] {
            for p in ["Offset", "Size", "CornerRadius"] {
                let _ = g.StopAnimation(&HSTRING::from(p));
            }
            g.SetOffset(o).map_err(e("winrt_geometry"))?;
            g.SetSize(sz).map_err(e("winrt_geometry"))?;
            g.SetCornerRadius(v2(r, r)).map_err(e("winrt_geometry"))?;
        }
        self.set_rim_span(shape)
    }

    /// Kenar ışığı gradyanı şeklin üstünden altına uzanır (mutlak koordinat).
    fn set_rim_span(&self, shape: ShapeDip) -> Result<()> {
        let s = self.scale;
        let r = shape.rect;
        self.rim_brush
            .SetStartPoint(v2(0.0, r.y * s))
            .map_err(e("winrt_brush"))?;
        self.rim_brush
            .SetEndPoint(v2(0.0, r.bottom() * s))
            .map_err(e("winrt_brush"))
    }

    /// DComp clip'iyle aynı yaydan anahtar kareler üretip geometriyi canlandırır.
    pub fn animate(&self, motion: &ShapeMotion) -> Result<()> {
        let dur = motion.settle_after().as_secs_f64().max(STEP);
        let n = (dur / STEP).ceil() as usize;
        let mk = |pick: &dyn Fn(ShapeDip) -> Vector2| -> Result<_> {
            let a = self
                .comp
                .CreateVector2KeyFrameAnimation()
                .map_err(e("winrt_anim"))?;
            for i in 0..=n {
                let t = (i as f64 * STEP).min(dur);
                a.InsertKeyFrameWithEasingFunction(
                    (t / dur) as f32,
                    pick(motion.at(t)),
                    &self.linear,
                )
                .map_err(e("winrt_anim"))?;
            }
            a.SetDuration(TimeSpan {
                Duration: (dur * 1e7) as i64,
            })
            .map_err(e("winrt_anim"))?;
            Ok(a)
        };
        let sc = self.scale;
        for (g, inset) in [(&self.geom, 0.0), (&self.edge_geom, self.edge_inset.get())] {
            let at = |s: ShapeDip| inset_geometry(geometry(s, sc), inset);
            let offset = mk(&|s| at(s).0)?;
            let size = mk(&|s| at(s).1)?;
            let radius = mk(&|s| {
                let r = at(s).2;
                v2(r, r)
            })?;
            let start = |p: &str, a: &windows::UI::Composition::Vector2KeyFrameAnimation| {
                g.StartAnimation(&HSTRING::from(p), a)
                    .map_err(e("winrt_anim"))
            };
            start("Offset", &offset)?;
            start("Size", &size)?;
            start("CornerRadius", &radius)?;
        }
        self.set_rim_span(motion.target())
    }
}

/// Saydamlık efektleri açık ve güç tasarrufu kapalı mı? Değilse cam temalar ton + gren
/// yedeğine düşer (ADR 0006).
pub fn effects_available() -> bool {
    let transparency = UISettings::new()
        .and_then(|u| u.AdvancedEffectsEnabled())
        .unwrap_or(true);
    let saver = PowerManager::EnergySaverStatus()
        .map(|s| s == EnergySaverStatus::On)
        .unwrap_or(false);
    transparency && !saver
}

/// Saydamlık ve güç tasarrufu değişikliklerini dinler (olay güdümlü, polling yok).
/// Geri çağırma arka plan iş parçacığından gelebilir; çağıran onu UI'ya taşır
/// (ör. `Waker::wake`). Bırakılınca abonelikler kaldırılır.
pub struct EffectsWatch {
    settings: UISettings,
    settings_token: i64,
    power_token: Option<i64>,
}

impl EffectsWatch {
    pub fn new(notify: impl Fn() + Send + Sync + Clone + 'static) -> Result<Self> {
        let settings = UISettings::new().map_err(e("ui_settings"))?;
        let n1 = notify.clone();
        let settings_token = settings
            .AdvancedEffectsEnabledChanged(&TypedEventHandler::<UISettings, IInspectable>::new(
                move |_, _| {
                    n1();
                    Ok(())
                },
            ))
            .map_err(e("ui_settings_event"))?;
        let power_token =
            PowerManager::EnergySaverStatusChanged(&windows::Foundation::EventHandler::<
                IInspectable,
            >::new(move |_, _| {
                notify();
                Ok(())
            }))
            .ok();
        Ok(Self {
            settings,
            settings_token,
            power_token,
        })
    }
}

impl Drop for EffectsWatch {
    fn drop(&mut self) {
        let _ = self
            .settings
            .RemoveAdvancedEffectsEnabledChanged(self.settings_token);
        if let Some(t) = self.power_token {
            let _ = PowerManager::RemoveEnergySaverStatusChanged(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Radii, RectDip};

    #[test]
    fn notch_geometry_hides_top_corners_above_window() {
        let s = ShapeDip {
            rect: RectDip::new(10.0, 0.0, 190.0, 34.0),
            radii: Radii::new(0.0, 14.0),
        };
        let (o, sz, r) = geometry(s, 1.0);
        assert_eq!((o.X, o.Y), (10.0, -14.0));
        assert_eq!((sz.X, sz.Y), (190.0, 48.0));
        assert_eq!(r, 14.0);
    }

    #[test]
    fn island_geometry_is_plain() {
        let s = ShapeDip {
            rect: RectDip::new(10.0, 14.0, 190.0, 34.0),
            radii: Radii::new(17.0, 17.0),
        };
        let (o, sz, r) = geometry(s, 2.0);
        assert_eq!((o.X, o.Y, sz.X, sz.Y, r), (20.0, 28.0, 380.0, 68.0, 34.0));
    }

    #[test]
    fn color_quantizes() {
        let c = ui_color(Color::rgba(1.0, 0.5, 0.0, 0.45));
        assert_eq!((c.R, c.G, c.B, c.A), (255, 128, 0, 115));
    }
}
