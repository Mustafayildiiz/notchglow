// SPDX-License-Identifier: MIT
//! Geçici notch kabuğu (Faz 1 adım 2): ana monitörde statik kapalı hap.
//!
//! Amaç, çizim yığınını ürün exe'sinde ölçmektir (NF-01, NF-02). Durum makinesi, tetikler
//! ve modül içeriği adım 3'te `ng-notch`'a gelir; bu dosya o zaman kaldırılır.

use std::rc::Rc;

use ng_platform::geom::RectPx;
use ng_platform::monitor;
use ng_platform::window::PopupWindow;
use ng_render::{Gpu, Radii, RectDip, ShapeDip, Surface};
use ng_theme::{Look, tokens};

/// Açık şekil çevresindeki pay (DIP; spike 03: açık bölge +8).
const OPEN_MARGIN: f32 = 8.0;
/// Kapalı şeklin isabet payı (DIP; spike 03).
const CLOSED_MARGIN: f32 = 2.0;
/// Kenar çizgisi kalınlığı (DIP; Figma `stroke/hairline`).
const HAIRLINE: f32 = tokens::stroke::HAIRLINE;

pub struct Shell {
    _gpu: Rc<Gpu>,
    _surface: Surface,
    _window: PopupWindow,
}

impl Shell {
    pub fn new(look: Look) -> Result<Self, &'static str> {
        let mon = monitor::primary().ok_or("monitor_query_failed")?;
        let scale = mon.scale();
        let open_w = tokens::shape::OPEN_WIDTH.at(look);
        let open_h = tokens::shape::OPEN_HEIGHT.at(look);
        let top = tokens::shape::MARGIN_TOP.at(look);
        let win_w = open_w + 2.0 * OPEN_MARGIN;
        let win_h = top + open_h + OPEN_MARGIN;
        let w_px = (win_w * scale).round() as i32;
        let h_px = (win_h * scale).round() as i32;
        let x = mon.rect.left + (mon.rect.width() - w_px) / 2;
        let bounds = RectPx::new(x, mon.rect.top, x + w_px, mon.rect.top + h_px);

        let closed_w = tokens::shape::CLOSED_WIDTH.at(look);
        let closed = ShapeDip {
            rect: RectDip::new(
                (win_w - closed_w) / 2.0,
                top,
                closed_w,
                tokens::shape::CLOSED_HEIGHT.at(look),
            ),
            radii: Radii::new(
                tokens::shape::CLOSED_RADIUS_TOP.at(look),
                tokens::shape::CLOSED_RADIUS_BOTTOM.at(look),
            ),
        };

        let window = PopupWindow::new("NotchGlow.Notch", bounds, |_| {})
            .map_err(|_| "notch_window_failed")?;
        let gpu = Gpu::new().map_err(|e| e.kind)?;
        let mut surface = Surface::new(&gpu, window.hwnd(), (w_px as u32, h_px as u32), mon.dpi)
            .map_err(|e| e.kind)?;
        let fill = tokens::color::SURFACE.at(look);
        let stroke = tokens::color::STROKE.at(look);
        surface
            .draw(|p| {
                p.fill_shape(closed, fill);
                p.stroke_shape(closed, stroke, HAIRLINE);
            })
            .map_err(|e| e.kind)?;
        surface.set_clip(closed).map_err(|e| e.kind)?;
        gpu.commit().map_err(|e| e.kind)?;
        window.set_region(closed.region(CLOSED_MARGIN, scale));
        window.show();
        Ok(Self {
            _gpu: gpu,
            _surface: surface,
            _window: window,
        })
    }
}
