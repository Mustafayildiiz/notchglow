// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güvenli çizim arayüzü. `Surface::draw` içinde verilir; koordinatlar DIP'tir.
//!
//! Hatalar çağıranı bölmez: ilk hata saklanır, sonraki çizimler atlanır ve
//! `Surface::draw` sonunda hata döner.

use ng_theme::Color;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, CLSID_D2D1Shadow, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_PRIMITIVE_BLEND_COPY, D2D1_PRIMITIVE_BLEND_SOURCE_OVER,
    D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_VECTOR4, D2D1_ROUNDED_RECT,
    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION, D2D1_SHADOW_PROP_COLOR,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1DeviceContext,
    ID2D1Effect, ID2D1Factory1, ID2D1Image, ID2D1PathGeometry1, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_WRAP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Bitmap1, ID2D1Brush,
    ID2D1Geometry, ID2D1RenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
};
use windows::core::{GUID, Interface, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::error::{RenderError, e};
use crate::geom::{Radii, RectDip, ShapeDip};

/// Yatay hizalama.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// Metin biçimi: boyut (DIP, Figma `type/*`), kalınlık (400 normal, 600 yarı kalın), renk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    pub align: Align,
}

/// GPU'ya yüklenmiş görsel (`Surface::upload`). Aynı `Gpu`'daki bütün yüzeylerde çizilir.
#[derive(Clone)]
pub struct Image {
    pub(crate) bmp: ID2D1Bitmap1,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Image {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

pub(crate) fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub struct Painter<'a> {
    pub(crate) ctx: &'a ID2D1DeviceContext,
    pub(crate) factory: &'a ID2D1Factory1,
    pub(crate) brush: &'a ID2D1SolidColorBrush,
    pub(crate) dwrite: &'a IDWriteFactory,
    /// Gömülü yazı tipi koleksiyonu (ADR 0014); yoksa sistem yazı tipi.
    pub(crate) fonts: Option<&'a windows::Win32::Graphics::DirectWrite::IDWriteFontCollection>,
    pub(crate) grain: &'a ID2D1Bitmap1,
    pub(crate) svg: &'a crate::icon::SvgCache,
    pub(crate) err: Option<RenderError>,
    /// Yazı ölçeği (V-06).
    pub(crate) text_scale: f32,
}

/// Gren dokusunun kenarı (piksel). Döşenerek kullanılır.
pub(crate) const GRAIN_SIZE: u32 = 64;

/// Deterministik gren dokusu (önceden çarpılmış BGRA): her piksel düşük alfalı siyah ya
/// da beyaz. Aynı çekirdek her çalıştırmada aynı dokuyu verir (görsel karşılaştırma).
pub(crate) fn grain_pixels() -> Vec<u8> {
    // Figma'da gren bu ölçekte zor seçilir; `fx/grain-opacity` ile çarpılır.
    const ALPHA: u8 = 10;
    let mut state: u32 = 0x9E37_79B9;
    let n = (GRAIN_SIZE * GRAIN_SIZE) as usize;
    let mut px = Vec::with_capacity(n * 4);
    for _ in 0..n {
        // xorshift32
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let v = if state & 1 == 0 { ALPHA } else { 0 };
        px.extend_from_slice(&[v, v, v, ALPHA]);
    }
    px
}

impl Painter<'_> {
    fn record(&mut self, r: Result<(), RenderError>) {
        if let Err(err) = r
            && self.err.is_none()
        {
            self.err = Some(err);
        }
    }

    fn set_color(&self, c: Color) {
        // SAFETY: Fırça bu çizim bağlamına aittir.
        unsafe { self.brush.SetColor(&d2d_color(c)) };
    }

    /// Bütün yüzeyi tek renkle doldurur (saydam için `Color::rgba(0,0,0,0)`).
    pub fn clear(&mut self, c: Color) {
        // SAFETY: BeginDraw/EndDraw arasında çağrılır (`Surface::draw`).
        unsafe { self.ctx.Clear(Some(&d2d_color(c))) };
    }

    /// Şekli doldurur. Üst ve alt yarıçap farklıysa yol geometrisi kullanılır.
    pub fn fill_shape(&mut self, s: ShapeDip, c: Color) {
        if self.err.is_some() || c.a <= 0.0 {
            return;
        }
        self.set_color(c);
        let radii = s.radii.clamp_to(&s.rect);
        if (radii.top - radii.bottom).abs() < f32::EPSILON {
            // SAFETY: BeginDraw/EndDraw arasında; yapılar yerel.
            unsafe {
                self.ctx
                    .FillRoundedRectangle(&rounded(s.rect, radii.top), self.brush);
            }
            return;
        }
        let g = path(self.factory, s.rect, radii);
        let r = g.map(|g| {
            // SAFETY: Geometri bu fabrikadan; BeginDraw/EndDraw arasında.
            unsafe { self.ctx.FillGeometry(&g, self.brush, None) }
        });
        self.record(r);
    }

    /// Şeklin kenarını içeriden `width` DIP kalınlıkla çizer.
    pub fn stroke_shape(&mut self, s: ShapeDip, c: Color, width: f32) {
        if self.err.is_some() || c.a <= 0.0 || width <= 0.0 {
            return;
        }
        self.set_color(c);
        let brush: ID2D1Brush = self.brush.clone().into();
        self.stroke_with(s, &brush, width);
    }

    /// `rect`'in sol üstünü başlangıç kabul edip `rect`'e kırparak çizer (ör. söz katmanının
    /// içeriğini geçiş yüzeyine çizmek için).
    pub fn clipped(&mut self, rect: RectDip, f: impl FnOnce(&mut Painter<'_>)) {
        if self.err.is_some() {
            return;
        }
        let mut old = Matrix3x2::default();
        // SAFETY: BeginDraw/EndDraw arasında; dönüşüm ve kırpma eşlenip geri alınır.
        unsafe {
            self.ctx.GetTransform(&mut old);
            self.ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.right(),
                    bottom: rect.bottom(),
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            self.ctx
                .SetTransform(&(Matrix3x2::translation(rect.x, rect.y) * old));
        }
        f(self);
        // SAFETY: Yukarıdakinin eşi.
        unsafe {
            self.ctx.SetTransform(&old);
            self.ctx.PopAxisAlignedClip();
        }
    }

    /// Yatay sinüs çizgisi, yuvarlak uçlu (dalgalı ilerleme çubuğu, M-04). `x0..x1` arası,
    /// merkez `cy`; `phase` DIP cinsinden kayma (dalga sağa akar).
    #[allow(clippy::too_many_arguments)]
    pub fn sine(
        &mut self,
        x0: f32,
        x1: f32,
        cy: f32,
        amplitude: f32,
        wavelength: f32,
        phase: f32,
        c: Color,
        width: f32,
    ) {
        if self.err.is_some() || c.a <= 0.0 || x1 <= x0 || wavelength <= 0.0 {
            return;
        }
        self.set_color(c);
        let k = std::f32::consts::TAU / wavelength;
        let y = |x: f32| cy - amplitude * ((x - phase) * k).sin();
        // SAFETY: Geometri, sink ve çizgi biçimi bu fabrikadan oluşturulur; sink kapatılır;
        // çizim BeginDraw/EndDraw arasında.
        let r = unsafe {
            (|| -> Result<(), RenderError> {
                let g = self.factory.CreatePathGeometry().map_err(e("d2d_path"))?;
                let sink = g.Open().map_err(e("d2d_path_open"))?;
                sink.BeginFigure(Vector2 { X: x0, Y: y(x0) }, D2D1_FIGURE_BEGIN_HOLLOW);
                let mut x = x0;
                while x < x1 {
                    x = (x + 0.75).min(x1);
                    sink.AddLine(Vector2 { X: x, Y: y(x) });
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close().map_err(e("d2d_path_close"))?;
                let round = windows::Win32::Graphics::Direct2D::D2D1_CAP_STYLE_ROUND;
                let style = self
                    .factory
                    .CreateStrokeStyle(
                        &windows::Win32::Graphics::Direct2D::D2D1_STROKE_STYLE_PROPERTIES1 {
                            startCap: round,
                            endCap: round,
                            dashCap: round,
                            lineJoin: windows::Win32::Graphics::Direct2D::D2D1_LINE_JOIN_ROUND,
                            ..Default::default()
                        },
                        None,
                    )
                    .map_err(e("d2d_stroke_style"))?;
                let brush: ID2D1Brush = self.brush.clone().into();
                self.ctx.DrawGeometry(&g, &brush, width, &style);
                Ok(())
            })()
        };
        self.record(r);
    }

    /// Dikey doğrusal gradyanla kenar (Figma "Kenar ışığı": üst parlak, alt sönük).
    /// `stops`: (0 = üst, 1 = alt; renk).
    pub fn stroke_gradient(&mut self, s: ShapeDip, stops: &[(f32, Color)], width: f32) {
        if self.err.is_some() || stops.is_empty() || width <= 0.0 {
            return;
        }
        let raw: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|(p, c)| D2D1_GRADIENT_STOP {
                position: *p,
                color: d2d_color(*c),
            })
            .collect();
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: v(s.rect.x, s.rect.y),
            endPoint: v(s.rect.x, s.rect.bottom()),
        };
        // SAFETY: Duraklar yerel; fırça bu çizimde kullanılıp bırakılır.
        let brush = unsafe {
            let rt: &ID2D1RenderTarget = self.ctx;
            rt.CreateGradientStopCollection(&raw, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|coll| rt.CreateLinearGradientBrush(&props, None, &coll))
                .map_err(e("d2d_gradient"))
        };
        match brush {
            Ok(b) => {
                let b: ID2D1Brush = b.into();
                self.stroke_with(s, &b, width);
            }
            Err(err) => self.record(Err(err)),
        }
    }

    /// Şekli sol üstten sağ alta doğrusal gradyanla doldurur (ayarlarda tema önizlemesinin
    /// duvar kağıdı). `stops`: (0..1; renk).
    pub fn fill_gradient(&mut self, s: ShapeDip, stops: &[(f32, Color)]) {
        if self.err.is_some() || stops.is_empty() {
            return;
        }
        let raw: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|(p, c)| D2D1_GRADIENT_STOP {
                position: *p,
                color: d2d_color(*c),
            })
            .collect();
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: v(s.rect.x, s.rect.y),
            endPoint: v(s.rect.right(), s.rect.bottom()),
        };
        let radius = s.radii.clamp_to(&s.rect).top;
        // SAFETY: Duraklar ve yapılar yerel; fırça bu çizimde kullanılıp bırakılır.
        let r = unsafe {
            let rt: &ID2D1RenderTarget = self.ctx;
            rt.CreateGradientStopCollection(&raw, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|coll| rt.CreateLinearGradientBrush(&props, None, &coll))
                .map(|b| {
                    self.ctx.FillRoundedRectangle(&rounded(s.rect, radius), &b);
                })
                .map_err(e("d2d_gradient"))
        };
        self.record(r);
    }

    /// İç gölge (Figma INNER_SHADOW): şeklin dışı `c` renginde, `radius` (σ = r/2) ile
    /// bulanıklaştırılıp `offset_y` kaydırılır ve şeklin içine kırpılır.
    pub fn inner_shadow(&mut self, s: ShapeDip, c: Color, radius: f32, offset_y: f32) {
        if self.err.is_some() || c.a <= 0.0 {
            return;
        }
        let r = self.inner_shadow_raw(s, c, radius / 2.0, offset_y);
        self.record(r);
    }

    fn inner_shadow_raw(
        &mut self,
        s: ShapeDip,
        c: Color,
        sigma: f32,
        offset_y: f32,
    ) -> Result<(), RenderError> {
        let mask = geometry(self.factory, s)?;
        let pad = (sigma * 3.0 + offset_y.abs() + 2.0).max(4.0);
        let outer = ShapeDip {
            rect: s.rect.inflate(pad),
            radii: Radii::default(),
        };
        // SAFETY: Hedef geçici olarak komut listesine alınır ve geri verilir; katman
        // maskesi bu fabrikanın geometrisi; Push/PopLayer eşlenir; BeginDraw/EndDraw arasında.
        unsafe {
            let target: ID2D1Image = self.ctx.GetTarget().map_err(e("d2d_target"))?;
            let list = self.ctx.CreateCommandList().map_err(e("d2d_cmdlist"))?;
            self.ctx.SetTarget(&list);
            self.fill_raw(outer, c);
            self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.fill_raw(s, Color::rgba(0.0, 0.0, 0.0, 0.0));
            self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            self.ctx.SetTarget(&target);
            list.Close().map_err(e("d2d_cmdlist"))?;

            let fx: ID2D1Effect = self
                .ctx
                .CreateEffect(&CLSID_D2D1GaussianBlur)
                .map_err(e("d2d_effect"))?;
            fx.SetInput(
                0,
                &list.cast::<ID2D1Image>().map_err(e("d2d_effect"))?,
                true,
            );
            fx.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &sigma.max(0.0).to_ne_bytes(),
            )
            .map_err(e("d2d_effect"))?;
            let out = fx.GetOutput().map_err(e("d2d_effect"))?;

            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: D2D_RECT_F {
                    left: f32::MIN,
                    top: f32::MIN,
                    right: f32::MAX,
                    bottom: f32::MAX,
                },
                geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&params, None);
            self.ctx.DrawImage(
                &out,
                Some(&v(0.0, offset_y)),
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            self.ctx.PopLayer();
            // Katman parametrelerindeki geometri referansı bırakılır.
            let D2D1_LAYER_PARAMETERS1 {
                geometricMask,
                opacityBrush,
                ..
            } = params;
            drop(std::mem::ManuallyDrop::into_inner(geometricMask));
            drop(std::mem::ManuallyDrop::into_inner(opacityBrush));
        }
        Ok(())
    }

    fn stroke_with(&mut self, s: ShapeDip, brush: &ID2D1Brush, width: f32) {
        let half = width / 2.0;
        let rect = s.rect.inflate(-half);
        let radii = Radii::new(
            (s.radii.top - half).max(0.0),
            (s.radii.bottom - half).max(0.0),
        )
        .clamp_to(&rect);
        if (radii.top - radii.bottom).abs() < f32::EPSILON {
            // SAFETY: BeginDraw/EndDraw arasında; yapılar yerel.
            unsafe {
                self.ctx
                    .DrawRoundedRectangle(&rounded(rect, radii.top), brush, width, None);
            }
            return;
        }
        let g = path(self.factory, rect, radii);
        let r = g.map(|g| {
            // SAFETY: Geometri bu fabrikadan; BeginDraw/EndDraw arasında.
            unsafe { self.ctx.DrawGeometry(&g, brush, width, None) }
        });
        self.record(r);
    }

    /// Şeklin alanını saydam yapar (alttaki katmanları siler). Gölgenin saydam dolgunun
    /// arkasında görünmemesi için kullanılır (Figma varsayılanı).
    pub fn cut_out(&mut self, s: ShapeDip) {
        if self.err.is_some() {
            return;
        }
        // SAFETY: Karışım kipi yalnızca bu dolgu için değişir ve geri alınır.
        unsafe { self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY) };
        self.fill_raw(s, Color::rgba(0.0, 0.0, 0.0, 0.0));
        // SAFETY: Varsayılan karışım kipine dönüş.
        unsafe { self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER) };
    }

    /// Notch'un üst kenara bağlandığı iç bükey "kulaklar" (tasarım v2): gövdenin sol ve sağ
    /// üst köşesinin dışında, `r` boyunda kare eksi çeyrek daire. Gövde ekranın üst
    /// kenarına yapışık olmalıdır (`body.y` üst kenar).
    pub fn notch_ears(&mut self, body: RectDip, r: f32, c: Color) {
        if self.err.is_some() || c.a <= 0.0 || r <= 0.0 {
            return;
        }
        let (l, rt, t) = (body.x, body.right(), body.y);
        let arc = |x: f32, y: f32, dir| D2D1_ARC_SEGMENT {
            point: v(x, y),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: dir,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        self.set_color(c);
        let brush: ID2D1Brush = self.brush.clone().into();
        // SAFETY: Geometriler bu fabrikadan oluşturulur, sink'ler kapatılır; BeginDraw/
        // EndDraw arasında çizilir.
        let res = unsafe {
            (|| -> Result<(), RenderError> {
                for left in [true, false] {
                    let g = self.factory.CreatePathGeometry().map_err(e("d2d_path"))?;
                    let sink = g.Open().map_err(e("d2d_path_open"))?;
                    if left {
                        // Kare [l-r, l] × [t, t+r] eksi (l-r, t+r) merkezli daire.
                        sink.BeginFigure(v(l - r, t), D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLine(v(l, t));
                        sink.AddLine(v(l, t + r));
                        sink.AddArc(&arc(l - r, t, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE));
                    } else {
                        sink.BeginFigure(v(rt + r, t), D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLine(v(rt, t));
                        sink.AddLine(v(rt, t + r));
                        sink.AddArc(&arc(rt + r, t, D2D1_SWEEP_DIRECTION_CLOCKWISE));
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close().map_err(e("d2d_path_close"))?;
                    self.ctx.FillGeometry(&g, &brush, None);
                }
                Ok(())
            })()
        };
        self.record(res);
    }

    /// Kulakların kenar çizgisi: gövdenin içeri çizilen `width` kalınlığındaki yan çizgisi
    /// kulağın yayıyla ekranın üst kenarına döner (Yüksek Kontrast).
    pub fn notch_ear_lines(&mut self, body: RectDip, r: f32, c: Color, width: f32) {
        if self.err.is_some() || c.a <= 0.0 || r <= 0.0 || width <= 0.0 {
            return;
        }
        let (l, rt, t) = (body.x, body.right(), body.y);
        let (half, outer) = (width / 2.0, r + width / 2.0);
        self.set_color(c);
        let brush: ID2D1Brush = self.brush.clone().into();
        // SAFETY: Geometriler bu fabrikadan oluşturulur, sink'ler kapatılır; BeginDraw/
        // EndDraw arasında çizilir.
        let res = unsafe {
            (|| -> Result<(), RenderError> {
                for (from, to, dir) in [
                    (
                        v(l - r, t - half),
                        v(l + half, t + r),
                        D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    ),
                    (
                        v(rt + r, t - half),
                        v(rt - half, t + r),
                        D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    ),
                ] {
                    let g = self.factory.CreatePathGeometry().map_err(e("d2d_path"))?;
                    let sink = g.Open().map_err(e("d2d_path_open"))?;
                    sink.BeginFigure(from, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: to,
                        size: D2D_SIZE_F {
                            width: outer,
                            height: outer,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: dir,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close().map_err(e("d2d_path_close"))?;
                    self.ctx.DrawGeometry(&g, &brush, width, None);
                }
                Ok(())
            })()
        };
        self.record(res);
    }

    /// Dış gölge (Figma DROP_SHADOW): `radius` Figma bulanıklık yarıçapıdır (σ = r/2),
    /// `offset_y` aşağı kayma (DIP). Renk alfası gölgenin opaklığıdır.
    pub fn drop_shadow(&mut self, s: ShapeDip, c: Color, radius: f32, offset_y: f32) {
        if self.err.is_some() || c.a <= 0.0 {
            return;
        }
        let r = self.blurred(s, Some(c), radius / 2.0, offset_y);
        self.record(r);
    }

    /// Bulanık parıltı katmanı (Figma LAYER_BLUR uygulanmış dolgu): `radius` Figma
    /// bulanıklık yarıçapı (σ = r/2). X-01 albüm rengi parıltısı bunu kullanır.
    pub fn glow(&mut self, s: ShapeDip, c: Color, radius: f32) {
        if self.err.is_some() || c.a <= 0.0 {
            return;
        }
        self.set_color(c);
        let r = self.blurred(s, None, radius / 2.0, 0.0);
        self.record(r);
    }

    fn fill_raw(&mut self, s: ShapeDip, c: Color) {
        self.set_color(c);
        let brush: ID2D1Brush = self.brush.clone().into();
        self.fill_with(s, &brush);
    }

    fn fill_with(&mut self, s: ShapeDip, brush: &ID2D1Brush) {
        let radii = s.radii.clamp_to(&s.rect);
        if (radii.top - radii.bottom).abs() < f32::EPSILON {
            // SAFETY: BeginDraw/EndDraw arasında; yapılar yerel.
            unsafe {
                self.ctx
                    .FillRoundedRectangle(&rounded(s.rect, radii.top), brush);
            }
            return;
        }
        let g = path(self.factory, s.rect, radii);
        let r = g.map(|g| {
            // SAFETY: Geometri bu fabrikadan; BeginDraw/EndDraw arasında.
            unsafe { self.ctx.FillGeometry(&g, brush, None) }
        });
        self.record(r);
    }

    /// Şekli gren dokusuyla kaplar (Figma `fx/grain`, opaklık 0–1). Buzlu Cam'da ve cam
    /// temalarının ton yedeğinde kullanılır (ADR 0006).
    pub fn grain(&mut self, s: ShapeDip, opacity: f32) {
        if self.err.is_some() || opacity <= 0.0 {
            return;
        }
        let props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_WRAP,
            extendModeY: D2D1_EXTEND_MODE_WRAP,
            interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
        };
        // SAFETY: Doku aynı cihazdan; fırça bu çizimde kullanılıp bırakılır.
        let brush = unsafe {
            self.ctx
                .CreateBitmapBrush(self.grain, Some(&props), None)
                .map_err(e("d2d_bitmap_brush"))
        };
        match brush {
            Ok(b) => {
                // SAFETY: Yalnızca opaklık atanır.
                unsafe { b.SetOpacity(opacity.clamp(0.0, 1.0)) };
                let b: ID2D1Brush = b.into();
                self.fill_with(s, &b);
            }
            Err(err) => self.record(Err(err)),
        }
    }

    /// Görseli yüksek kaliteli bikübik süzgeçle şeklin içine çizer ve köşelere kırpar.
    pub fn image(&mut self, img: &Image, s: ShapeDip) {
        if self.err.is_some()
            || img.width == 0
            || img.height == 0
            || s.rect.w <= 0.0
            || s.rect.h <= 0.0
        {
            return;
        }
        let dst = D2D_RECT_F {
            left: s.rect.x,
            top: s.rect.y,
            right: s.rect.right(),
            bottom: s.rect.bottom(),
        };
        let radii = s.radii.clamp_to(&s.rect);
        if radii.top <= f32::EPSILON && radii.bottom <= f32::EPSILON {
            // SAFETY: Bitmap aynı D2D cihazından; hedef dikdörtgen geçerlidir.
            unsafe {
                self.ctx.DrawBitmap(
                    &img.bmp,
                    Some(&dst),
                    1.0,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
            return;
        }
        let mask = match path(self.factory, s.rect, radii) {
            Ok(g) => g,
            Err(err) => return self.record(Err(err)),
        };
        let mask_geom: ID2D1Geometry = mask.into();
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: dst,
            geometricMask: std::mem::ManuallyDrop::new(Some(mask_geom)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        // SAFETY: Katman bu çizimde açılıp kapatılır ve `ManuallyDrop` alanları aşağıda serbest bırakılır.
        unsafe {
            self.ctx.PushLayer(&params, None);
            self.ctx.DrawBitmap(
                &img.bmp,
                Some(&dst),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            self.ctx.PopLayer();
            let D2D1_LAYER_PARAMETERS1 {
                geometricMask,
                opacityBrush,
                ..
            } = params;
            drop(std::mem::ManuallyDrop::into_inner(geometricMask));
            drop(std::mem::ManuallyDrop::into_inner(opacityBrush));
        }
    }

    /// Çizgi ikonu (Figma `İkon/*`, 20×20 ızgara) dikdörtgene gerilerek çizilir.
    pub fn icon(&mut self, icon: crate::icon::Icon, rect: RectDip, color: Color) {
        if self.err.is_some() || color.a <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (ctx5, doc) = match self.svg.get(icon, color) {
            Ok(v) => v,
            Err(err) => return self.record(Err(err)),
        };
        let grid = crate::icon::GRID;
        let m = Matrix3x2 {
            M11: rect.w / grid,
            M12: 0.0,
            M21: 0.0,
            M22: rect.h / grid,
            M31: rect.x,
            M32: rect.y,
        };
        let mut old = Matrix3x2::default();
        // SAFETY: BeginDraw/EndDraw arasında; dönüşüm çizimden sonra geri yüklenir. D2D
        // satır vektörü kullanır: önce ikon ölçeği, sonra mevcut dönüşüm.
        unsafe {
            self.ctx.GetTransform(&mut old);
            self.ctx.SetTransform(&(m * old));
            ctx5.DrawSvgDocument(&doc);
            self.ctx.SetTransform(&old);
        }
    }

    /// Tek satır metnin genişliği (DIP); [`crate::Gpu::text_width`] ile aynı ölçü.
    pub fn text_width(&self, text: &str, size: f32, weight: u16) -> f32 {
        crate::gpu::measure(
            self.dwrite,
            self.fonts,
            text,
            size * self.text_scale,
            weight,
        )
    }

    /// [`Painter::text_wrapped`] ile çizilecek metnin kaplayacağı yükseklik (DIP).
    pub fn wrapped_height(&self, text: &str, width: f32, size: f32, weight: u16) -> f32 {
        crate::gpu::wrapped_height(
            self.dwrite,
            self.fonts,
            text,
            width,
            size * self.text_scale,
            weight,
        )
    }

    /// Tek satır metin; sığmazsa üç noktayla kısaltılır, dikeyde ortalanır.
    pub fn text(&mut self, text: &str, rect: RectDip, style: TextStyle) {
        if self.err.is_some() || text.is_empty() || style.color.a <= 0.0 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let align: DWRITE_TEXT_ALIGNMENT = match style.align {
            Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        self.set_color(style.color);
        let r = self.draw_text(&wide, rect, style, align);
        self.record(r);
    }

    /// Satır kaydırmalı metin (ör. iki satırlık açıklama); sığmayan kısım kırpılır.
    pub fn text_wrapped(&mut self, text: &str, rect: RectDip, style: TextStyle) {
        if self.err.is_some() || text.is_empty() || style.color.a <= 0.0 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let align: DWRITE_TEXT_ALIGNMENT = match style.align {
            Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        self.set_color(style.color);
        let r = self.draw_text_with(&wide, rect, style, align, true);
        self.record(r);
    }

    fn draw_text(
        &self,
        wide: &[u16],
        rect: RectDip,
        style: TextStyle,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<(), RenderError> {
        self.draw_text_with(wide, rect, style, align, false)
    }

    fn draw_text_with(
        &self,
        wide: &[u16],
        rect: RectDip,
        style: TextStyle,
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> Result<(), RenderError> {
        // SAFETY: Biçim ve kısaltma işareti bu çağrıda oluşturulur; metin tamponu çağrı
        // boyunca yaşar; BeginDraw/EndDraw arasında.
        unsafe {
            let fmt = text_format(
                self.dwrite,
                self.fonts,
                style.size * self.text_scale,
                style.weight,
            )?;
            fmt.SetTextAlignment(align).map_err(e("dwrite_format"))?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)
                .map_err(e("dwrite_format"))?;
            fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })
            .map_err(e("dwrite_format"))?;
            let sign = self
                .dwrite
                .CreateEllipsisTrimmingSign(&fmt)
                .map_err(e("dwrite_trim"))?;
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            fmt.SetTrimming(&trim, &sign).map_err(e("dwrite_trim"))?;
            self.ctx.DrawText(
                wide,
                &fmt,
                &D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.right(),
                    bottom: rect.bottom(),
                },
                self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }

    /// Şekli bir komut listesine çizer, gölge (renkli) ya da Gauss bulanıklığı (fırça
    /// rengiyle) uygular ve hedefe bırakır.
    fn blurred(
        &mut self,
        s: ShapeDip,
        shadow: Option<Color>,
        sigma: f32,
        offset_y: f32,
    ) -> Result<(), RenderError> {
        // SAFETY: Hedef geçici olarak komut listesine alınır ve her yolda geri verilir;
        // efekt ve liste bu bağlamdan oluşturulur. BeginDraw/EndDraw arasında.
        unsafe {
            let target: ID2D1Image = self.ctx.GetTarget().map_err(e("d2d_target"))?;
            let list = self.ctx.CreateCommandList().map_err(e("d2d_cmdlist"))?;
            self.ctx.SetTarget(&list);
            let fill = if shadow.is_some() {
                Color::rgba(0.0, 0.0, 0.0, 1.0)
            } else {
                // `glow` fırça rengini önceden ayarladı.
                let c = self.brush.GetColor();
                Color::rgba(c.r, c.g, c.b, c.a)
            };
            self.fill_raw(s, fill);
            self.ctx.SetTarget(&target);
            list.Close().map_err(e("d2d_cmdlist"))?;

            let (clsid, prop): (GUID, u32) = match shadow {
                Some(_) => (
                    CLSID_D2D1Shadow,
                    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32,
                ),
                None => (
                    CLSID_D2D1GaussianBlur,
                    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                ),
            };
            let fx: ID2D1Effect = self.ctx.CreateEffect(&clsid).map_err(e("d2d_effect"))?;
            fx.SetInput(
                0,
                &list.cast::<ID2D1Image>().map_err(e("d2d_effect"))?,
                true,
            );
            fx.SetValue(
                prop,
                D2D1_PROPERTY_TYPE_FLOAT,
                &sigma.max(0.0).to_ne_bytes(),
            )
            .map_err(e("d2d_effect"))?;
            if let Some(c) = shadow {
                let mut v = [0u8; 16];
                for (i, x) in [c.r, c.g, c.b, c.a].iter().enumerate() {
                    v[i * 4..i * 4 + 4].copy_from_slice(&x.to_ne_bytes());
                }
                fx.SetValue(
                    D2D1_SHADOW_PROP_COLOR.0 as u32,
                    D2D1_PROPERTY_TYPE_VECTOR4,
                    &v,
                )
                .map_err(e("d2d_effect"))?;
            }
            let out = fx.GetOutput().map_err(e("d2d_effect"))?;
            self.ctx.DrawImage(
                &out,
                Some(&v(0.0, offset_y)),
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        }
        Ok(())
    }
}

fn rounded(r: RectDip, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.x,
            top: r.y,
            right: r.right(),
            bottom: r.bottom(),
        },
        radiusX: radius,
        radiusY: radius,
    }
}

/// Şeklin D2D geometrisi (katman maskesi için).
fn geometry(factory: &ID2D1Factory1, s: ShapeDip) -> Result<ID2D1Geometry, RenderError> {
    let radii = s.radii.clamp_to(&s.rect);
    if (radii.top - radii.bottom).abs() < f32::EPSILON {
        // SAFETY: Yalnızca yapı parametreli geometri oluşturma.
        let g = unsafe { factory.CreateRoundedRectangleGeometry(&rounded(s.rect, radii.top)) }
            .map_err(e("d2d_geometry"))?;
        return g.cast().map_err(e("d2d_geometry"));
    }
    path(factory, s.rect, radii)?
        .cast()
        .map_err(e("d2d_geometry"))
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Üst ve alt yarıçapı farklı yuvarlak dikdörtgen yolu (saat yönünde).
fn path(
    factory: &ID2D1Factory1,
    r: RectDip,
    radii: Radii,
) -> Result<ID2D1PathGeometry1, RenderError> {
    let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
    let (a, c) = (radii.top, radii.bottom);
    let arc = |x: f32, y: f32, rad: f32| D2D1_ARC_SEGMENT {
        point: v(x, y),
        size: D2D_SIZE_F {
            width: rad,
            height: rad,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    // SAFETY: Geometri ve sink bu fabrikadan oluşturulur; sink kapatılır.
    unsafe {
        let g = factory.CreatePathGeometry().map_err(e("d2d_path"))?;
        let sink = g.Open().map_err(e("d2d_path_open"))?;
        sink.BeginFigure(v(l + a, t), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(v(rt - a, t));
        if a > 0.0 {
            sink.AddArc(&arc(rt, t + a, a));
        }
        sink.AddLine(v(rt, b - c));
        if c > 0.0 {
            sink.AddArc(&arc(rt - c, b, c));
        }
        sink.AddLine(v(l + c, b));
        if c > 0.0 {
            sink.AddArc(&arc(l, b - c, c));
        }
        sink.AddLine(v(l, t + a));
        if a > 0.0 {
            sink.AddArc(&arc(l + a, t, a));
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().map_err(e("d2d_path_close"))?;
        Ok(g)
    }
}

/// Gömülü yazı tipiyle (yoksa yedekle) metin biçimi.
pub(crate) fn text_format(
    dwrite: &IDWriteFactory,
    fonts: Option<&IDWriteFontCollection>,
    size: f32,
    weight: u16,
) -> Result<IDWriteTextFormat, RenderError> {
    // SAFETY: Fabrika ve (varsa) koleksiyon geçerli; aile ve dil adları `'static`.
    unsafe {
        dwrite
            .CreateTextFormat(
                if fonts.is_some() {
                    crate::font::FAMILY
                } else {
                    crate::font::FALLBACK
                },
                fonts,
                DWRITE_FONT_WEIGHT(i32::from(weight)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("tr-tr"),
            )
            .map_err(e("dwrite_format"))
    }
}
