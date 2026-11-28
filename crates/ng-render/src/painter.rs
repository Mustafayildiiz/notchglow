// SPDX-License-Identifier: MIT
//! Güvenli çizim arayüzü. `Surface::draw` içinde verilir; koordinatlar DIP'tir.
//!
//! Hatalar çağıranı bölmez: ilk hata saklanır, sonraki çizimler atlanır ve
//! `Surface::draw` sonunda hata döner.

use ng_theme::Color;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry1, ID2D1SolidColorBrush,
};
use windows_numerics::Vector2;

use crate::error::{RenderError, e};
use crate::geom::{Radii, RectDip, ShapeDip};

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
    pub(crate) err: Option<RenderError>,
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
                    .DrawRoundedRectangle(&rounded(rect, radii.top), self.brush, width, None);
            }
            return;
        }
        let g = path(self.factory, rect, radii);
        let r = g.map(|g| {
            // SAFETY: Geometri bu fabrikadan; BeginDraw/EndDraw arasında.
            unsafe { self.ctx.DrawGeometry(&g, self.brush, width, None) }
        });
        self.record(r);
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
