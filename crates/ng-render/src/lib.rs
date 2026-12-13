// SPDX-License-Identifier: LicenseRef-NotchGlow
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
pub mod decor;
pub mod error;
mod font;
pub mod geom;
pub mod gpu;
pub mod icon;
pub mod image;
pub mod motion;
pub mod painter;
pub mod scrim;
pub mod surface;
pub mod transition;

pub use decor::{LayerSpec, ProgressSpec, ProgressWave, WaveSpec};
pub use error::{RenderError, Result};
pub use geom::{Radii, RectDip, ShapeDip};
pub use gpu::{Backend, Gpu};
pub use icon::Icon;
pub use motion::ShapeMotion;
pub use painter::{Align, Image, Painter, TextStyle};
pub use scrim::Scrim;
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

    /// Figma'dan dışa aktarılan bütün SVG'ler D2D SVG belgesine ayrıştırılıp çizilir
    /// (ADR 0012 uyumluluk denetimi).
    #[test]
    #[ignore = "masaüstü oturumu ve DComp hedefi gerekir"]
    fn every_icon_draws() {
        use ng_platform::geom::RectPx;
        use ng_platform::window::PopupWindow;
        use ng_theme::Color;
        let win = PopupWindow::new(
            "NgIconTest",
            RectPx::new(-3000, -3000, -2600, -2800),
            |_| {},
        )
        .expect("pencere");
        let gpu = Gpu::new().expect("gpu");
        let mut s = Surface::new(&gpu, win.hwnd(), (400, 40), 144).expect("yüzey");
        for c in [
            Color::rgba(1.0, 1.0, 1.0, 1.0),
            Color::rgba(1.0, 1.0, 1.0, 0.4),
        ] {
            s.draw(|p| {
                for (i, icon) in Icon::ALL.iter().enumerate() {
                    p.icon(*icon, RectDip::new(i as f32 * 22.0, 2.0, 20.0, 20.0), c);
                }
            })
            .expect("bütün ikonlar çizilmeli");
        }
    }

    /// Ses dalgası ve ilerleme süsleri kurulur, değiştirilir ve kaldırılır (M-03, M-04).
    #[test]
    #[ignore = "masaüstü oturumu ve DComp hedefi gerekir"]
    fn decor_builds_and_rebuilds() {
        use ng_platform::geom::RectPx;
        use ng_platform::window::PopupWindow;
        use ng_theme::Color;
        let win = PopupWindow::new(
            "NgDecorTest",
            RectPx::new(-3000, -3000, -2400, -2600),
            |_| {},
        )
        .expect("pencere");
        let gpu = Gpu::new().expect("gpu");
        let mut s = Surface::new(&gpu, win.hwnd(), (600, 400), 144).expect("yüzey");
        let color = Color::rgba(0.48, 0.72, 1.0, 1.0);
        for live in [true, false, true] {
            s.set_wave(Some(WaveSpec {
                rect: RectDip::new(350.0, 77.0, 30.0, 22.0),
                color,
                live,
            }))
            .expect("dalga");
            gpu.commit().expect("commit");
        }
        for (per_sec, knob, wave) in [
            (0.004, None, false),
            (0.0, Some(12.0), false),
            (0.01, Some(12.0), false),
            (0.004, None, true),
            (0.0, None, true),
        ] {
            s.set_progress(Some(ProgressSpec {
                track: RectDip::new(51.0, 140.0, 314.0, 4.0),
                color: Color::rgba(1.0, 1.0, 1.0, 1.0),
                ratio: 0.6,
                per_sec,
                knob: knob.map(|d| (d, Color::rgba(1.0, 1.0, 1.0, 1.0))),
                wave: wave.then_some(ProgressWave::DEFAULT),
                rest: wave.then_some(Color::rgba(1.0, 1.0, 1.0, 0.2)),
            }))
            .expect("ilerleme");
            gpu.commit().expect("commit");
        }
        // Söz katmanı: sabit, kayarak ve kaldırma; içine metin ve ikon çizilir.
        for slide_from in [0.0, 24.0, -24.0] {
            s.set_layer(
                Some(LayerSpec {
                    rect: RectDip::new(20.0, 108.0, 380.0, 114.0),
                    slide_from,
                    duration: 0.24,
                }),
                |p| {
                    p.text(
                        "Son vagonda bir şarkı kaldı",
                        RectDip::new(0.0, 40.0, 380.0, 20.0),
                        TextStyle {
                            size: 15.0,
                            weight: 600,
                            color,
                            align: Align::Center,
                        },
                    );
                    p.icon(Icon::Soz, RectDip::new(0.0, -20.0, 16.0, 16.0), color);
                },
            )
            .expect("katman");
            gpu.commit().expect("commit");
        }
        s.set_layer(None, |_| {}).expect("katman kaldır");
        // Dolgu katmanı (içeriğin altında) ve içerik solması/belirmesi.
        for c in [color, Color::rgba(0.04, 0.04, 0.05, 0.55)] {
            s.set_fill(|p| {
                p.fill_shape(
                    ShapeDip {
                        rect: RectDip::new(0.0, 0.0, 400.0, 260.0),
                        radii: Radii::default(),
                    },
                    c,
                )
            })
            .expect("dolgu");
            gpu.commit().expect("commit");
        }
        // Ortak öğe geçişi: taşınan, birbirine geçen, giren ve çıkan öğeler.
        {
            use crate::transition::{Element, Role};
            let r = |x: f32, y: f32, w: f32| RectDip::new(x, y, w, w);
            let els = [
                Element {
                    from: r(10.0, 10.0, 22.0),
                    start: r(10.0, 10.0, 22.0),
                    to: r(20.0, 56.0, 64.0),
                    role: Role::Move,
                },
                Element {
                    from: r(40.0, 10.0, 60.0),
                    start: r(40.0, 10.0, 60.0),
                    to: r(98.0, 69.0, 120.0),
                    role: Role::Morph,
                },
                Element {
                    from: r(0.0, 0.0, 10.0),
                    start: r(0.0, 0.0, 10.0),
                    to: r(40.0, 16.0, 30.0),
                    role: Role::Enter,
                },
                Element {
                    from: r(150.0, 10.0, 30.0),
                    start: r(150.0, 10.0, 30.0),
                    to: r(150.0, 10.0, 30.0),
                    role: Role::Exit,
                },
            ];
            s.begin_transition(
                ng_anim::SpringParams::DEFAULT,
                &els,
                |p| {
                    p.fill_shape(
                        ShapeDip {
                            rect: r(10.0, 10.0, 22.0),
                            radii: Radii::default(),
                        },
                        color,
                    )
                },
                |p| {
                    p.fill_shape(
                        ShapeDip {
                            rect: r(20.0, 56.0, 64.0),
                            radii: Radii::default(),
                        },
                        color,
                    )
                },
            )
            .expect("geçiş");
            gpu.commit().expect("commit");
            s.end_transition().expect("geçiş bitti");
            gpu.commit().expect("commit");
        }
        s.fade_content(1.0, 0.0, 0.0, 0.09).expect("söndür");
        s.fade_content(0.0, 1.0, 0.0, 0.18).expect("belirt");
        s.set_content_opacity(1.0).expect("opaklık");
        s.fade_decor_in(0.12).expect("süs belir");
        gpu.commit().expect("commit");
        s.set_decor_opacity(0.0).expect("opaklık");
        s.set_wave(None).expect("dalga kaldır");
        s.set_progress(None).expect("ilerleme kaldır");
        gpu.commit().expect("commit");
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
