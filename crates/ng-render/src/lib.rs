// SPDX-License-Identifier: MIT
//! NotchGlow çizim katmanı (N-01..N-03, N-06, V-05).
//!
//! Çizim yalnızca D3D11 + Direct2D + DirectWrite + DirectComposition ile yapılır; cam
//! temaların bulanık arka planı için tek istisna Windows.UI.Composition'dır (ADR 0006).
//! `unsafe` bu crate'te ve `ng-platform`'da toplanır; dışarıya güvenli bir arayüz verilir:
//!
//! - [`Gpu`]: paylaşılan cihazlar (en az güç bağdaştırıcısı, spike 01)
//! - [`Surface`]: pencere başına DComp ağacı + swapchain + şekil clip'i
//! - [`Painter`]: `Surface::draw` içinde DIP koordinatlı çizim
//!
//! Cihaz kaybında ([`RenderError::is_device_lost`]) `Gpu` ve bütün `Surface`'lar atılır ve
//! sahibi olan durumdan yeniden kurulur.

pub mod backdrop;
pub mod error;
pub mod geom;
pub mod gpu;
pub mod image;
pub mod motion;
pub mod painter;
pub mod surface;

pub use error::{RenderError, Result};
pub use geom::{Radii, RectDip, ShapeDip};
pub use gpu::{Backend, Gpu};
pub use motion::ShapeMotion;
pub use painter::{Align, Image, Painter, TextStyle};
pub use surface::Surface;

#[cfg(test)]
mod tests {
    use super::*;

    /// CI'da (barındırılan çalıştırıcılar) WARP'a düşebilir; yalnızca cihaz kurulur.
    #[test]
    fn gpu_device_smoke() {
        let gpu = Gpu::new().expect("D3D11/D2D/DComp cihazı");
        gpu.check().expect("cihaz sağlam");
        gpu.commit().expect("boş commit");
        gpu.simulate_device_lost();
        assert!(gpu.check().unwrap_err().is_device_lost());
    }

    /// Pencere + DComp hedefi + çizim. Yerelde: `cargo test -p ng-render -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu ve DComp hedefi gerekir"]
    fn surface_draws_pill() {
        use ng_platform::geom::RectPx;
        use ng_platform::window::PopupWindow;
        use ng_theme::Color;
        let win = PopupWindow::new(
            "NgRenderTest",
            RectPx::new(-3000, -3000, -2600, -2800),
            |_| {},
        )
        .expect("pencere");
        let gpu = Gpu::new().expect("gpu");
        let mut s = Surface::new(&gpu, win.hwnd(), (400, 200), 96).expect("yüzey");
        let pill = ShapeDip {
            rect: RectDip::new(105.0, 0.0, 190.0, 34.0),
            radii: Radii::new(0.0, 14.0),
        };
        let decoded = crate::image::Decoded {
            width: 2,
            height: 2,
            pixels: vec![255; 16],
        };
        let img = s.upload(&decoded).expect("görsel yükleme");
        s.draw(|p| {
            p.fill_shape(pill, Color::rgba(0.1, 0.1, 0.14, 0.9));
            p.stroke_shape(pill, Color::rgba(1.0, 1.0, 1.0, 0.35), 1.0);
            p.image(&img, pill);
            p.text(
                "Şarkı adı — çok uzun bir başlık kısaltılır",
                pill.rect,
                TextStyle {
                    size: 13.0,
                    weight: 600,
                    color: Color::rgba(1.0, 1.0, 1.0, 1.0),
                    align: Align::Center,
                },
            );
        })
        .expect("çizim");
        s.set_clip(pill).expect("clip");
        gpu.commit().expect("commit");
        s.resize((420, 200), 120).expect("yeniden boyut");
        gpu.simulate_device_lost();
        assert!(s.draw(|_| {}).unwrap_err().is_device_lost());
    }
}
