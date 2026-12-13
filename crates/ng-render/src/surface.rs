// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Pencere başına çizim yüzeyi: DComp hedefi + kök visual + gövde visual'ı (swapchain +
//! yuvarlak dikdörtgen clip).
//!
//! Spike 01 / ADR 0004 gereği pencere ömrü boyunca açık boyut + paydadır; şekil
//! değişimleri compositor'daki clip ile yapılır, içerik yalnızca durum veya veri
//! değişince yeniden çizilir. Boşta hiçbir kare üretilmez (N-03).

use std::rc::Rc;

use ng_platform::window::Hwnd;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BORDER_MODE_SOFT, IDCompositionAnimation, IDCompositionEffectGroup,
    IDCompositionRectangleClip, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGISurface, IDXGISwapChain1,
};

use crate::error::{Result, e};
use crate::geom::{ShapeDip, scale_of};
use crate::gpu::Gpu;
use crate::motion::{POS_EPS, STEP, ShapeMotion, VEL_EPS};
use crate::painter::{Painter, d2d_color};
use ng_anim::{Spring, SpringParams};
use std::time::Duration;

/// Gövdenin üstünde, aynı clip'i paylaşan ikinci içerik katmanı (ör. kenar ışığı).
/// Kendi opaklığıyla belirip kaybolabilir; gövde yeniden çizilmeden.
struct Overlay {
    swap: IDXGISwapChain1,
    _visual: IDCompositionVisual,
    fx: IDCompositionEffectGroup,
    bmp: Option<ID2D1Bitmap1>,
}

pub struct Surface {
    gpu: Rc<Gpu>,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
    body: IDCompositionVisual,
    /// Gövdenin opaklığı (içerik geçişte söner ve belirir; dolgu katmanı etkilenmez).
    content_fx: IDCompositionEffectGroup,
    /// Gövde dolgusu (yüzey rengi, gren, metin perdesi): içeriğin altında, aynı clip'le.
    /// İçerik geçişte solup belirirken panel dolu görünsün (kullanıcı denemesi 2026-11-29).
    fill: Option<IDCompositionVisual>,
    /// Ortak öğe geçişinin katmanı (geçiş sürerken; bkz. `transition`).
    transition: Option<IDCompositionVisual>,
    /// Kök visual'ın opaklığı (gölge akışı, gizlenirken solma; ADR 0010 eki).
    fx: IDCompositionEffectGroup,
    clip: IDCompositionRectangleClip,
    swap: IDXGISwapChain1,
    bmp: Option<ID2D1Bitmap1>,
    overlay: Option<Overlay>,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    grain: crate::painter::Image,
    svg: crate::icon::SvgCache,
    decor: crate::decor::Decor,
    size_px: (u32, u32),
    dpi: u32,
}

impl Surface {
    /// `size_px`: pencerenin piksel boyutu (açık şekil + pay). `dpi`: pencerenin monitörü.
    pub fn new(gpu: &Rc<Gpu>, hwnd: Hwnd, size_px: (u32, u32), dpi: u32) -> Result<Self> {
        let hwnd = HWND(hwnd.raw() as *mut _);
        // SAFETY: Bütün COM nesneleri bu iş parçacığında, aynı cihazdan oluşturulur ve
        // `Surface` içinde yaşar. Pencere çağıranın sahipliğindedir ve yüzeyden uzun yaşar.
        unsafe {
            let swap = create_swap(gpu, size_px)?;
            let ctx = gpu
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(e("d2d_context"))?;
            let brush = ctx
                .CreateSolidColorBrush(&d2d_color(ng_theme::Color::rgba(0.0, 0.0, 0.0, 0.0)), None)
                .map_err(e("d2d_brush"))?;

            let target = gpu
                .dcomp
                .CreateTargetForHwnd(hwnd, true)
                .map_err(e("dcomp_target"))?;
            let root = gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            let body = gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            body.SetContent(&swap).map_err(e("dcomp_content"))?;
            let clip = gpu.dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
            body.SetClip(&clip).map_err(e("dcomp_clip"))?;
            // Spike 03: clip'li visual'da yumuşak kenar.
            body.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            let content_fx = gpu.dcomp.CreateEffectGroup().map_err(e("dcomp_effect"))?;
            body.SetEffect(&content_fx).map_err(e("dcomp_effect"))?;
            root.AddVisual(&body, false, None).map_err(e("dcomp_add"))?;
            let fx = gpu.dcomp.CreateEffectGroup().map_err(e("dcomp_effect"))?;
            root.SetEffect(&fx).map_err(e("dcomp_effect"))?;
            target.SetRoot(&root).map_err(e("dcomp_root"))?;

            let grain = upload_bitmap(
                &ctx,
                &crate::image::Decoded {
                    width: crate::painter::GRAIN_SIZE,
                    height: crate::painter::GRAIN_SIZE,
                    pixels: crate::painter::grain_pixels(),
                },
            )?;
            let svg = crate::icon::SvgCache::new(&ctx);
            let decor = crate::decor::Decor::new(&gpu.dcomp, &body)?;
            let mut s = Self {
                gpu: Rc::clone(gpu),
                _target: target,
                root,
                body,
                content_fx,
                fill: None,
                transition: None,
                fx,
                clip,
                swap,
                bmp: None,
                overlay: None,
                ctx,
                brush,
                grain,
                svg,
                decor,
                size_px,
                dpi,
            };
            s.bind_target()?;
            Ok(s)
        }
    }

    /// Üst katmanı ekler (gövdenin üstünde, aynı clip). Notch penceresi kullanır; efekt
    /// penceresi kullanmaz. Bellek: ikinci swapchain (~1 MB commit).
    pub fn with_overlay(mut self) -> Result<Self> {
        // SAFETY: Nesneler aynı cihazdan oluşturulur ve bu yüzeye bağlanır; clip paylaşılır.
        unsafe {
            let swap = create_swap(&self.gpu, self.size_px)?;
            let visual = self.gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            visual.SetContent(&swap).map_err(e("dcomp_content"))?;
            visual.SetClip(&self.clip).map_err(e("dcomp_clip"))?;
            visual
                .SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            let fx = self
                .gpu
                .dcomp
                .CreateEffectGroup()
                .map_err(e("dcomp_effect"))?;
            visual.SetEffect(&fx).map_err(e("dcomp_effect"))?;
            self.root
                .AddVisual(&visual, true, &self.body)
                .map_err(e("dcomp_add"))?;
            self.overlay = Some(Overlay {
                swap,
                _visual: visual,
                fx,
                bmp: None,
            });
        }
        self.bind_target()?;
        Ok(self)
    }

    fn bind_target(&mut self) -> Result<()> {
        let dpi = self.dpi as f32;
        // SAFETY: Swapchain arabellekleri bu yüzeye aittir; bitmap'ler bağlama hedefi olur.
        unsafe {
            self.ctx.SetTarget(None);
            self.bmp = Some(target_bitmap(&self.ctx, &self.swap, dpi)?);
            if let Some(o) = self.overlay.as_mut() {
                o.bmp = Some(target_bitmap(&self.ctx, &o.swap, dpi)?);
            }
            set_target(&self.ctx, self.bmp.as_ref());
            self.ctx.SetDpi(dpi, dpi);
        }
        Ok(())
    }

    pub fn scale(&self) -> f32 {
        scale_of(self.dpi)
    }

    pub fn size_px(&self) -> (u32, u32) {
        self.size_px
    }

    /// Pencere boyutu veya DPI değişti (N-06): swapchain yeniden boyutlanır.
    pub fn resize(&mut self, size_px: (u32, u32), dpi: u32) -> Result<()> {
        if size_px == self.size_px && dpi == self.dpi {
            return Ok(());
        }
        // SAFETY: Hedef bitmap'ler bırakıldıktan sonra arabellekler yeniden boyutlanır.
        unsafe {
            self.ctx.SetTarget(None);
            self.bmp = None;
            let resize = |sw: &IDXGISwapChain1| {
                sw.ResizeBuffers(
                    0,
                    size_px.0.max(1),
                    size_px.1.max(1),
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    Default::default(),
                )
                .map_err(e("swap_resize"))
            };
            resize(&self.swap)?;
            if let Some(o) = self.overlay.as_mut() {
                o.bmp = None;
                resize(&o.swap)?;
            }
        }
        self.size_px = size_px;
        self.dpi = dpi;
        self.bind_target()
    }

    /// İçeriği yeniden çizer ve sunar. Yalnızca durum veya veri değişince çağrılır.
    pub fn draw(&mut self, f: impl FnOnce(&mut Painter<'_>)) -> Result<()> {
        // SAFETY: Hedef bu yüzeyin gövde bitmap'idir.
        unsafe { set_target(&self.ctx, self.bmp.as_ref()) };
        let swap = self.swap.clone();
        self.paint(&swap, f)
    }

    /// Üst katmanı yeniden çizer ve sunar (`with_overlay` gerekir).
    pub fn draw_overlay(&mut self, f: impl FnOnce(&mut Painter<'_>)) -> Result<()> {
        let Some(o) = self.overlay.as_ref() else {
            return Err(crate::error::RenderError::new("overlay_missing", 0));
        };
        let swap = o.swap.clone();
        // SAFETY: Hedef bu yüzeyin üst katman bitmap'idir; çizimden sonra gövdeye dönülür.
        unsafe { set_target(&self.ctx, o.bmp.as_ref()) };
        let r = self.paint(&swap, f);
        // SAFETY: Gövde bitmap'i bu yüzeye aittir.
        unsafe { set_target(&self.ctx, self.bmp.as_ref()) };
        r
    }

    fn paint(&mut self, swap: &IDXGISwapChain1, f: impl FnOnce(&mut Painter<'_>)) -> Result<()> {
        self.gpu.check()?;
        let mut p = Painter {
            ctx: &self.ctx,
            factory: &self.gpu.d2d_factory,
            brush: &self.brush,
            dwrite: &self.gpu.dwrite,
            fonts: self.gpu.fonts.as_ref().map(|f| &f.collection),
            grain: &self.grain.bmp,
            svg: &self.svg,
            err: None,
            text_scale: self.gpu.text_scale(),
        };
        // SAFETY: BeginDraw/EndDraw eşlenir; Present aynı iş parçacığında.
        unsafe {
            self.ctx.BeginDraw();
            self.ctx
                .Clear(Some(&d2d_color(ng_theme::Color::rgba(0.0, 0.0, 0.0, 0.0))));
            f(&mut p);
            let painted = p.err.take();
            self.ctx.EndDraw(None, None).map_err(e("d2d_end_draw"))?;
            swap.Present(1, DXGI_PRESENT(0))
                .ok()
                .map_err(e("present"))?;
            if let Some(err) = painted {
                return Err(err);
            }
        }
        Ok(())
    }

    /// Çözülmüş görseli GPU'ya yükler (UI iş parçacığında, `image::decode` sonrası).
    pub fn upload(&self, img: &crate::image::Decoded) -> Result<crate::painter::Image> {
        upload_bitmap(&self.ctx, img)
    }

    /// Çözülmüş PBGRA pikselleri (ör. modülün gönderdiği kapak) GPU'ya yükler.
    pub fn upload_pixels(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<crate::painter::Image> {
        upload_bitmap(
            &self.ctx,
            &crate::image::Decoded {
                width,
                height,
                pixels: pixels.to_vec(),
            },
        )
    }

    /// Gövde clip'ini sabit bir şekle ayarlar (DIP). Uygulanması için `Gpu::commit`.
    pub fn set_clip(&self, shape: ShapeDip) -> Result<()> {
        let s = self.scale();
        let r = shape.rect;
        let radii = shape.radii.clamp_to(&r);
        let (top, bottom) = (radii.top * s, radii.bottom * s);
        // SAFETY: Clip bu yüzeye aittir; yalnızca sayısal değerler atanır.
        unsafe {
            let c = &self.clip;
            c.SetLeft2(r.x * s).map_err(e("clip"))?;
            c.SetTop2(r.y * s).map_err(e("clip"))?;
            c.SetRight2(r.right() * s).map_err(e("clip"))?;
            c.SetBottom2(r.bottom() * s).map_err(e("clip"))?;
            c.SetTopLeftRadiusX2(top).map_err(e("clip"))?;
            c.SetTopLeftRadiusY2(top).map_err(e("clip"))?;
            c.SetTopRightRadiusX2(top).map_err(e("clip"))?;
            c.SetTopRightRadiusY2(top).map_err(e("clip"))?;
            c.SetBottomLeftRadiusX2(bottom).map_err(e("clip"))?;
            c.SetBottomLeftRadiusY2(bottom).map_err(e("clip"))?;
            c.SetBottomRightRadiusX2(bottom).map_err(e("clip"))?;
            c.SetBottomRightRadiusY2(bottom).map_err(e("clip"))?;
        }
        Ok(())
    }

    /// Ses dalgasını kurar (`None` kaldırır). Canlıysa compositor'da sonsuz döngüde
    /// oynar (M-03). Uygulanması için `Gpu::commit`.
    pub fn set_wave(&mut self, spec: Option<crate::decor::WaveSpec>) -> Result<()> {
        let s = self.scale();
        // SAFETY: Cihaz, bağlam ve kapsayıcı bu yüzeye aittir.
        unsafe { self.decor.set_wave(&self.gpu.dcomp, &self.ctx, s, spec) }
    }

    /// İlerleme dolgusunu (ve düğmesini) kurar (`None` kaldırır); çalıyorsa sona kadar
    /// doğrusal ilerler (M-04). Uygulanması için `Gpu::commit`.
    pub fn set_progress(&mut self, spec: Option<crate::decor::ProgressSpec>) -> Result<()> {
        let s = self.scale();
        // Dalgalı biçim: bir dalga boyu fazla genişlikte sinüs yüzeyi; faz compositor'da akar.
        let wave = match spec.and_then(|p| p.wave.map(|w| (p, w))) {
            Some((p, w)) => {
                let h = w.surface_height();
                Some(
                    self.paint_surface(p.track.w + w.wavelength, h, (0.0, 0.0), |painter| {
                        painter.sine(
                            0.0,
                            p.track.w + w.wavelength,
                            h / 2.0,
                            w.amplitude,
                            w.wavelength,
                            0.0,
                            p.color,
                            w.stroke,
                        );
                    })?,
                )
            }
            None => None,
        };
        // SAFETY: Cihaz, bağlam, yüzey ve kapsayıcı bu yüzeye aittir.
        unsafe {
            self.decor
                .set_progress(&self.gpu.dcomp, &self.ctx, s, spec, wave.as_ref())
        }
    }

    /// Kayan içerik katmanını kurar (`None` kaldırır) ve `f` ile içine çizer (M-06 söz
    /// satırları). Katman süs kapsayıcısındadır: şekil animasyonunda dalga ve ilerlemeyle
    /// birlikte gizlenir. `slide_from` verilmişse içerik compositor'da yerine kayar; uygulama
    /// kare üretmez. Uygulanması için `Gpu::commit`.
    pub fn set_layer(
        &mut self,
        spec: Option<crate::decor::LayerSpec>,
        f: impl FnOnce(&mut Painter<'_>),
    ) -> Result<()> {
        let Some(l) = spec else {
            // SAFETY: Kapsayıcı bu yüzeye aittir.
            return unsafe { self.decor.replace_layer(None) };
        };
        let s = self.scale();
        // Yukarı kayan içeriğin üstü, aşağı kayanın altı da çizili olmalı.
        let over = l.slide_from.max(0.0);
        let extra = l.slide_from.abs();
        let surf = self.paint_surface(l.rect.w, l.rect.h + extra, (0.0, over), f)?;
        // SAFETY: Visual'lar ve animasyon bu cihazdan oluşturulur ve bu yüzeyin süs
        // kapsayıcısına bağlanır; yalnızca sayısal değerler yazılır.
        unsafe {
            // Kap: görünen alanı kırpar (taşma ve kayma dışarı sızmaz).
            let holder = self.gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            holder.SetOffsetX2(l.rect.x * s).map_err(e("offset"))?;
            holder.SetOffsetY2(l.rect.y * s).map_err(e("offset"))?;
            let clip = self
                .gpu
                .dcomp
                .CreateRectangleClip()
                .map_err(e("dcomp_clip"))?;
            clip.SetLeft2(0.0).map_err(e("clip"))?;
            clip.SetTop2(0.0).map_err(e("clip"))?;
            clip.SetRight2(l.rect.w * s).map_err(e("clip"))?;
            clip.SetBottom2(l.rect.h * s).map_err(e("clip"))?;
            holder.SetClip(&clip).map_err(e("clip"))?;
            holder
                .SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            let content = self.gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            content.SetContent(&surf).map_err(e("dcomp_content"))?;
            let rest = -over * s;
            if l.slide_from == 0.0 {
                content.SetOffsetY2(rest).map_err(e("offset"))?;
            } else {
                let c = crate::decor::ease_out(rest + l.slide_from * s, rest, l.duration);
                let a = self.gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
                a.AddCubic(0.0, c.c[0], c.c[1], c.c[2], c.c[3])
                    .map_err(e("dcomp_anim"))?;
                a.End(l.duration.max(1e-3), rest).map_err(e("dcomp_anim"))?;
                content.SetOffsetY(&a).map_err(e("offset"))?;
            }
            holder
                .AddVisual(&content, false, None)
                .map_err(e("dcomp_add"))?;
            self.decor.replace_layer(Some(holder))
        }
    }

    /// `w × h` DIP'lik bir DComp yüzeyi oluşturup `f` ile içine çizer (söz katmanı, dalgalı
    /// ilerleme). Çizim koordinatlarında `(0, origin_y)` yüzeyin sol üstüdür.
    fn paint_surface(
        &mut self,
        w: f32,
        h: f32,
        origin: (f32, f32),
        f: impl FnOnce(&mut Painter<'_>),
    ) -> Result<windows::Win32::Graphics::DirectComposition::IDCompositionSurface> {
        self.gpu.check()?;
        let s = self.scale();
        let (w_px, h_px) = (
            (w * s).ceil().max(1.0) as u32,
            (h * s).ceil().max(1.0) as u32,
        );
        let dpi = self.dpi as f32;
        // SAFETY: Yüzey bu cihazdan oluşturulur. BeginDraw/EndDraw eşlenir; çizimden sonra
        // bağlamın hedefi ve dönüşümü gövdeye geri döner.
        unsafe {
            let surf = self
                .gpu
                .dcomp
                .CreateSurface(
                    w_px,
                    h_px,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_PREMULTIPLIED,
                )
                .map_err(e("dcomp_surface"))?;
            let mut off = windows::Win32::Foundation::POINT::default();
            let dxgi: IDXGISurface = surf
                .BeginDraw(None, &mut off)
                .map_err(e("dcomp_surface_draw"))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let drawn = (|| -> Result<()> {
                let bmp = self
                    .ctx
                    .CreateBitmapFromDxgiSurface(&dxgi, Some(&props))
                    .map_err(e("d2d_target"))?;
                self.ctx.SetTarget(&bmp);
                self.ctx.BeginDraw();
                // Atlas bölgesi `off`'tan (piksel) başlar; çizim koordinatları DIP.
                let (ox, oy) = (off.x as f32 / s, off.y as f32 / s);
                self.ctx.PushAxisAlignedClip(
                    &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                        left: ox,
                        top: oy,
                        right: ox + w_px as f32 / s,
                        bottom: oy + h_px as f32 / s,
                    },
                    windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
                );
                self.ctx
                    .Clear(Some(&d2d_color(ng_theme::Color::rgba(0.0, 0.0, 0.0, 0.0))));
                self.ctx
                    .SetTransform(&windows_numerics::Matrix3x2::translation(
                        ox + origin.0,
                        oy + origin.1,
                    ));
                let mut p = Painter {
                    ctx: &self.ctx,
                    factory: &self.gpu.d2d_factory,
                    brush: &self.brush,
                    dwrite: &self.gpu.dwrite,
                    fonts: self.gpu.fonts.as_ref().map(|f| &f.collection),
                    grain: &self.grain.bmp,
                    svg: &self.svg,
                    err: None,
                    text_scale: self.gpu.text_scale(),
                };
                f(&mut p);
                let painted = p.err.take();
                self.ctx
                    .SetTransform(&windows_numerics::Matrix3x2::identity());
                self.ctx.PopAxisAlignedClip();
                let r = self.ctx.EndDraw(None, None).map_err(e("d2d_end_draw"));
                set_target(&self.ctx, self.bmp.as_ref());
                r?;
                painted.map_or(Ok(()), Err)
            })();
            let ended = surf.EndDraw().map_err(e("dcomp_surface_draw"));
            drawn?;
            ended?;
            Ok(surf)
        }
    }

    /// Ortak öğe geçişini başlatır: `old` ve `new` içerikleri pencere boyunda iki yüzeye
    /// çizilir, öğeler `elements`'e göre `params` yayıyla kayar, ölçeklenir, belirir ya da
    /// söner (ADR 0010 eki 3). Gövde içeriği geçiş boyunca gizlidir. Clip animasyonuyla aynı
    /// commit'te başlar; `Gpu::commit` çağrılmalıdır. Bitince [`Surface::end_transition`].
    pub fn begin_transition(
        &mut self,
        params: SpringParams,
        elements: &[crate::transition::Element],
        old: impl FnOnce(&mut Painter<'_>),
        new: impl FnOnce(&mut Painter<'_>),
    ) -> Result<()> {
        self.end_transition()?;
        let s = self.scale();
        let (w, h) = (self.size_px.0 as f32 / s, self.size_px.1 as f32 / s);
        let old = self.paint_surface(w, h, (0.0, 0.0), old)?;
        let new = self.paint_surface(w, h, (0.0, 0.0), new)?;
        // SAFETY: Visual'lar bu cihazdan oluşturulur ve bu yüzeyin köküne bağlanır; clip
        // gövdeninkiyle aynıdır.
        unsafe {
            let c = self.gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            c.SetClip(&self.clip).map_err(e("dcomp_clip"))?;
            c.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            crate::transition::build(&self.gpu.dcomp, &c, &old, &new, elements, params, s)?;
            self.root
                .AddVisual(&c, true, &self.body)
                .map_err(e("dcomp_add"))?;
            self.transition = Some(c);
        }
        self.set_content_opacity(0.0)
    }

    /// Geçiş katmanını bırakır ve gövde içeriğini gösterir.
    pub fn end_transition(&mut self) -> Result<()> {
        if let Some(c) = self.transition.take() {
            // SAFETY: Visual bu yüzeyin kökündedir.
            unsafe { self.root.RemoveVisual(&c) }.map_err(e("dcomp_remove"))?;
        }
        self.set_content_opacity(1.0)
    }

    /// Gövde dolgusunu kurar: `f` pencerenin tamamı boyunda (DIP) bir DComp yüzeyine çizer;
    /// görünen kısmı gövdenin clip'i seçer. Tema, ton ya da cam durumu değişince çağrılır.
    /// Uygulanması için `Gpu::commit`.
    pub fn set_fill(&mut self, f: impl FnOnce(&mut Painter<'_>)) -> Result<()> {
        let s = self.scale();
        let (w, h) = (self.size_px.0 as f32 / s, self.size_px.1 as f32 / s);
        let surf = self.paint_surface(w, h, (0.0, 0.0), f)?;
        // SAFETY: Visual bu cihazdan oluşturulur; clip bu yüzeyindir; eski dolgu çıkarılır.
        unsafe {
            let v = self.gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            v.SetContent(&surf).map_err(e("dcomp_content"))?;
            v.SetClip(&self.clip).map_err(e("dcomp_clip"))?;
            v.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            if let Some(old) = self.fill.take() {
                self.root.RemoveVisual(&old).map_err(e("dcomp_remove"))?;
            }
            // Gövdenin (içeriğin) altına.
            self.root
                .AddVisual(&v, false, &self.body)
                .map_err(e("dcomp_add"))?;
            self.fill = Some(v);
        }
        Ok(())
    }

    /// İçeriğin opaklığı (dolgu ve gölge etkilenmez). Uygulanması için `Gpu::commit`.
    pub fn set_content_opacity(&self, opacity: f32) -> Result<()> {
        set_opacity(&self.content_fx, opacity)
    }

    /// İçeriği compositor'da `from`'dan `to`'ya götürür (`delay` sonra, `duration`
    /// içinde); uygulama kare üretmez.
    pub fn fade_content(&self, from: f32, to: f32, delay: f64, duration: f64) -> Result<()> {
        fade(&self.gpu, &self.content_fx, from, to, delay, duration)
    }

    /// Süsleri (dalga, ilerleme, söz katmanı) `duration` içinde belirtir.
    pub fn fade_decor_in(&self, duration: f64) -> Result<()> {
        fade(&self.gpu, self.decor.fx(), 0.0, 1.0, 0.0, duration)
    }

    /// Süslerin (dalga, ilerleme) opaklığı: şekil animasyonunda 0, yerleşince 1.
    pub fn set_decor_opacity(&self, opacity: f32) -> Result<()> {
        set_opacity(self.decor.fx(), opacity)
    }

    /// Yüzeyin tamamının opaklığı (0–1). Uygulanması için `Gpu::commit`.
    pub fn set_opacity(&self, opacity: f32) -> Result<()> {
        set_opacity(&self.fx, opacity)
    }

    /// Opaklığı compositor'da `delay` boyunca 0'da tutar, sonra `duration` içinde doğrusal
    /// olarak 1'e çıkarır (gölgenin şekille akması, ADR 0010 eki). Uygulama kare üretmez;
    /// çağrıdan sonra `Gpu::commit` yapılır.
    pub fn fade_in(&self, delay: f64, duration: f64) -> Result<()> {
        fade(&self.gpu, &self.fx, 0.0, 1.0, delay, duration)
    }

    /// Opaklığı compositor'da `from`'dan 0'a indirir. Biten bir belirmeden sonra sabit
    /// `set_opacity(0.0)` kullanılmaz: DComp onu bazen yok sayıyor (önceki sabit değer de
    /// 0'dı) ve eski gölge küçülme boyunca ekranda kalıyordu (kare kaydı 2026-12-04).
    pub fn fade_out(&self, from: f32, duration: f64) -> Result<()> {
        fade(
            &self.gpu,
            &self.fx,
            from.clamp(0.0, 1.0),
            0.0,
            0.0,
            duration,
        )
    }

    /// Yüzeyin tamamını dikey kaydırır (DIP; negatif = yukarı). Uygulanması için
    /// `Gpu::commit`.
    pub fn set_offset_y(&self, y: f32) -> Result<()> {
        // SAFETY: Kök visual bu yüzeye aittir; yalnızca sayısal değer atanır.
        unsafe { self.root.SetOffsetY2(y * self.scale()) }.map_err(e("offset"))
    }

    /// Yüzeyin tamamını `from`'dan `to`'ya (DIP) yayla kaydırır; compositor yürütür,
    /// uygulama kare üretmez (notch yukarıdan iner / yukarı çekilir). Hareketin süresini
    /// döner; çağrıdan sonra `Gpu::commit`.
    pub fn slide(&self, from: f32, to: f32, params: SpringParams) -> Result<Duration> {
        let s = f64::from(self.scale());
        let spring = Spring::new(params, f64::from(from) * s, f64::from(to) * s);
        let segs = spring.cubic_segments(STEP, POS_EPS, VEL_EPS);
        // SAFETY: Animasyon bu cihazdan oluşturulur ve bu yüzeyin kök visual'ına bağlanır;
        // yalnızca sayısal değerler yazılır.
        unsafe {
            let a = self.gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
            for sg in &segs {
                a.AddCubic(
                    sg.begin,
                    sg.constant as f32,
                    sg.linear as f32,
                    sg.quadratic as f32,
                    sg.cubic as f32,
                )
                .map_err(e("dcomp_anim"))?;
            }
            let t_end = segs.last().map_or(0.0, |sg| sg.begin + STEP);
            a.End(t_end, (f64::from(to) * s) as f32)
                .map_err(e("dcomp_anim"))?;
            self.root.SetOffsetY(&a).map_err(e("offset"))?;
            Ok(Duration::from_secs_f64(t_end))
        }
    }

    /// Üst katmanın opaklığı.
    pub fn set_overlay_opacity(&self, opacity: f32) -> Result<()> {
        match &self.overlay {
            Some(o) => set_opacity(&o.fx, opacity),
            None => Ok(()),
        }
    }

    /// Üst katmanı `delay` sonra `duration` içinde belirtir (kenar ışığı yayın sonunda).
    pub fn overlay_fade_in(&self, delay: f64, duration: f64) -> Result<()> {
        match &self.overlay {
            Some(o) => fade(&self.gpu, &o.fx, 0.0, 1.0, delay, duration),
            None => Ok(()),
        }
    }

    /// Clip'i yayların hareketine bağlar (N-02, spike 01 mod C). Hareketi compositor
    /// yürütür; çağrıdan hemen sonra `Gpu::commit` yapılmalıdır, çünkü animasyon zamanı
    /// commit anında başlar ve `ShapeMotion`'ın çapası da o andır.
    pub fn animate_clip(&self, motion: &ShapeMotion) -> Result<()> {
        let s = f64::from(self.scale());
        let segs = motion.segments();
        let ends = motion.targets();
        // SAFETY: Animasyon nesneleri bu cihazdan oluşturulur ve clip'e bağlanır; clip bu
        // yüzeye aittir. Yalnızca sayısal değerler yazılır.
        unsafe {
            let build = |i: usize| -> Result<IDCompositionAnimation> {
                let anim = self.gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
                for sg in &segs[i] {
                    anim.AddCubic(
                        sg.begin,
                        (s * sg.constant) as f32,
                        (s * sg.linear) as f32,
                        (s * sg.quadratic) as f32,
                        (s * sg.cubic) as f32,
                    )
                    .map_err(e("dcomp_anim"))?;
                }
                let t_end = segs[i].last().map_or(0.0, |sg| sg.begin + STEP);
                anim.End(t_end, (s * ends[i].max(0.0)) as f32)
                    .map_err(e("dcomp_anim"))?;
                Ok(anim)
            };
            let c = &self.clip;
            c.SetLeft(&build(0)?).map_err(e("clip"))?;
            c.SetTop(&build(1)?).map_err(e("clip"))?;
            c.SetRight(&build(2)?).map_err(e("clip"))?;
            c.SetBottom(&build(3)?).map_err(e("clip"))?;
            let top = build(4)?;
            c.SetTopLeftRadiusX(&top).map_err(e("clip"))?;
            c.SetTopLeftRadiusY(&top).map_err(e("clip"))?;
            c.SetTopRightRadiusX(&top).map_err(e("clip"))?;
            c.SetTopRightRadiusY(&top).map_err(e("clip"))?;
            let bottom = build(5)?;
            c.SetBottomLeftRadiusX(&bottom).map_err(e("clip"))?;
            c.SetBottomLeftRadiusY(&bottom).map_err(e("clip"))?;
            c.SetBottomRightRadiusX(&bottom).map_err(e("clip"))?;
            c.SetBottomRightRadiusY(&bottom).map_err(e("clip"))?;
        }
        Ok(())
    }
}

pub(crate) fn create_swap(gpu: &Gpu, size_px: (u32, u32)) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: size_px.0.max(1),
        Height: size_px.1.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    };
    // SAFETY: Cihaz ve fabrika aynı GPU'ya aittir; açıklama yerel.
    unsafe {
        gpu.dxgi_factory
            .CreateSwapChainForComposition(&gpu.d3d, &desc, None)
            .map_err(e("swapchain"))
    }
}

/// # Safety
/// `swap` bu bağlamın cihazında oluşturulmuş olmalıdır.
pub(crate) unsafe fn target_bitmap(
    ctx: &ID2D1DeviceContext,
    swap: &IDXGISwapChain1,
    dpi: f32,
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        ..Default::default()
    };
    // SAFETY: Arabellek bu swapchain'e aittir; bitmap onu hedef olarak sarar (akış
    // modelinde 0 numaralı arabellek her zaman geçerli arka arabellektir).
    unsafe {
        let buf: IDXGISurface = swap.GetBuffer(0).map_err(e("swap_buffer"))?;
        ctx.CreateBitmapFromDxgiSurface(&buf, Some(&props))
            .map_err(e("d2d_target"))
    }
}

/// # Safety
/// `bmp` bu bağlamın cihazında oluşturulmuş olmalıdır.
pub(crate) unsafe fn set_target(ctx: &ID2D1DeviceContext, bmp: Option<&ID2D1Bitmap1>) {
    // SAFETY: Çağıranın sözleşmesi; `None` hedefi bırakır.
    unsafe {
        match bmp {
            Some(b) => ctx.SetTarget(b),
            None => ctx.SetTarget(None),
        }
    }
}

fn set_opacity(fx: &IDCompositionEffectGroup, opacity: f32) -> Result<()> {
    // SAFETY: Efekt grubu çağıranın yüzeyine aittir; yalnızca sayısal değer atanır.
    unsafe { fx.SetOpacity2(opacity.clamp(0.0, 1.0)) }.map_err(e("opacity"))
}

/// Opaklığı `delay` boyunca `from`'da tutar, sonra `duration` içinde doğrusal olarak `to`'ya
/// götürür (compositor'da).
fn fade(
    gpu: &Gpu,
    fx: &IDCompositionEffectGroup,
    from: f32,
    to: f32,
    delay: f64,
    duration: f64,
) -> Result<()> {
    let (delay, duration) = (delay.max(0.0), duration.max(1e-3));
    // SAFETY: Animasyon bu cihazdan oluşturulur ve çağıranın efekt grubuna bağlanır;
    // yalnızca sayısal değerler yazılır.
    unsafe {
        let a = gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
        a.AddCubic(0.0, from, 0.0, 0.0, 0.0)
            .map_err(e("dcomp_anim"))?;
        a.AddCubic(
            delay,
            from,
            ((to - from) as f64 / duration) as f32,
            0.0,
            0.0,
        )
        .map_err(e("dcomp_anim"))?;
        a.End(delay + duration, to).map_err(e("dcomp_anim"))?;
        fx.SetOpacity(&a).map_err(e("opacity"))
    }
}

/// PBGRA pikselleri bu bağlamın cihazında bir bitmap'e yükler.
fn upload_bitmap(
    ctx: &ID2D1DeviceContext,
    img: &crate::image::Decoded,
) -> Result<crate::painter::Image> {
    use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;

    use windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_NONE;
    let expected = (img.width as usize) * (img.height as usize) * 4;
    if img.width == 0 || img.height == 0 || img.pixels.len() != expected {
        return Err(crate::error::RenderError::new("image_bad_buffer", 0));
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        ..Default::default()
    };
    // SAFETY: Piksel tamponu boyutu yukarıda doğrulandı ve çağrı boyunca yaşar; bitmap
    // D2D tarafından kopyalanır.
    let bmp = unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U {
                width: img.width,
                height: img.height,
            },
            Some(img.pixels.as_ptr().cast()),
            img.width * 4,
            &props,
        )
        .map_err(e("d2d_bitmap"))?
    };
    Ok(crate::painter::Image {
        bmp,
        width: img.width,
        height: img.height,
    })
}
