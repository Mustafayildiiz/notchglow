// SPDX-License-Identifier: MIT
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
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1DeviceContext, ID2D1SolidColorBrush,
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
use crate::motion::{STEP, ShapeMotion};
use crate::painter::{Painter, d2d_color};

pub struct Surface {
    gpu: Rc<Gpu>,
    _target: IDCompositionTarget,
    _root: IDCompositionVisual,
    _body: IDCompositionVisual,
    /// Kök visual'ın opaklığı (gölge akışı, ADR 0010 eki).
    fx: IDCompositionEffectGroup,
    clip: IDCompositionRectangleClip,
    swap: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    grain: crate::painter::Image,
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
            let swap = gpu
                .dxgi_factory
                .CreateSwapChainForComposition(&gpu.d3d, &desc, None)
                .map_err(e("swapchain"))?;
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
            let mut s = Self {
                gpu: Rc::clone(gpu),
                _target: target,
                _root: root,
                _body: body,
                fx,
                clip,
                swap,
                ctx,
                brush,
                grain,
                size_px,
                dpi,
            };
            s.bind_target()?;
            Ok(s)
        }
    }

    fn bind_target(&mut self) -> Result<()> {
        let dpi = self.dpi as f32;
        // SAFETY: Swapchain arabelleği bu yüzeye ait; bitmap bağlama hedefi olur.
        unsafe {
            self.ctx.SetTarget(None);
            let buf: IDXGISurface = self.swap.GetBuffer(0).map_err(e("swap_buffer"))?;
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
            let bmp = self
                .ctx
                .CreateBitmapFromDxgiSurface(&buf, Some(&props))
                .map_err(e("d2d_target"))?;
            self.ctx.SetTarget(&bmp);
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
        // SAFETY: Hedef bitmap bırakıldıktan sonra arabellekler yeniden boyutlanır.
        unsafe {
            self.ctx.SetTarget(None);
            self.swap
                .ResizeBuffers(
                    0,
                    size_px.0.max(1),
                    size_px.1.max(1),
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    Default::default(),
                )
                .map_err(e("swap_resize"))?;
        }
        self.size_px = size_px;
        self.dpi = dpi;
        self.bind_target()
    }

    /// İçeriği yeniden çizer ve sunar. Yalnızca durum veya veri değişince çağrılır.
    pub fn draw(&mut self, f: impl FnOnce(&mut Painter<'_>)) -> Result<()> {
        self.gpu.check()?;
        let mut p = Painter {
            ctx: &self.ctx,
            factory: &self.gpu.d2d_factory,
            brush: &self.brush,
            dwrite: &self.gpu.dwrite,
            grain: &self.grain.bmp,
            err: None,
        };
        // SAFETY: BeginDraw/EndDraw eşlenir; Present aynı iş parçacığında.
        unsafe {
            self.ctx.BeginDraw();
            self.ctx
                .Clear(Some(&d2d_color(ng_theme::Color::rgba(0.0, 0.0, 0.0, 0.0))));
            f(&mut p);
            let painted = p.err.take();
            self.ctx.EndDraw(None, None).map_err(e("d2d_end_draw"))?;
            self.swap
                .Present(1, DXGI_PRESENT(0))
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

    /// Yüzeyin tamamının opaklığı (0–1). Uygulanması için `Gpu::commit`.
    pub fn set_opacity(&self, opacity: f32) -> Result<()> {
        // SAFETY: Efekt grubu bu yüzeye aittir; yalnızca sayısal değer atanır.
        unsafe { self.fx.SetOpacity2(opacity.clamp(0.0, 1.0)) }.map_err(e("opacity"))
    }

    /// Opaklığı compositor'da `delay` boyunca 0'da tutar, sonra `duration` içinde doğrusal
    /// olarak 1'e çıkarır (gölgenin şekille akması, ADR 0010 eki). Uygulama kare üretmez;
    /// çağrıdan sonra `Gpu::commit` yapılır.
    pub fn fade_in(&self, delay: f64, duration: f64) -> Result<()> {
        let (delay, duration) = (delay.max(0.0), duration.max(1e-3));
        // SAFETY: Animasyon bu cihazdan oluşturulur ve bu yüzeyin efekt grubuna bağlanır;
        // yalnızca sayısal değerler yazılır.
        unsafe {
            let a = self.gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
            a.AddCubic(0.0, 0.0, 0.0, 0.0, 0.0)
                .map_err(e("dcomp_anim"))?;
            a.AddCubic(delay, 0.0, (1.0 / duration) as f32, 0.0, 0.0)
                .map_err(e("dcomp_anim"))?;
            a.End(delay + duration, 1.0).map_err(e("dcomp_anim"))?;
            self.fx.SetOpacity(&a).map_err(e("opacity"))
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
