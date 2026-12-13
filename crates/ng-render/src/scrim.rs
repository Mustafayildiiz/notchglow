// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Odak modunun karartma yüzeyi (F-01, F-04). Ekran boyunda arabellek ayrılmaz: tek
//! renkli küçük bir swapchain compositor'da pencere boyuna büyütülür. Geçişler efekt
//! grubunun opaklık animasyonudur; uygulama kare üretmez (N-03).

use std::rc::Rc;

use ng_platform::window::Hwnd;
use ng_theme::Color;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::D2D1_DEVICE_CONTEXT_OPTIONS_NONE;
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, DCOMPOSITION_BORDER_MODE_HARD,
    IDCompositionEffectGroup, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::{DXGI_PRESENT, IDXGISwapChain1};
use windows_numerics::Matrix3x2;

use crate::error::{Result, e};
use crate::gpu::Gpu;
use crate::painter::d2d_color;
use crate::surface::{create_swap, set_target, target_bitmap};

/// Büyütülen arabelleğin kenarı (piksel).
const CELL: u32 = 8;

pub struct Scrim {
    gpu: Rc<Gpu>,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    fx: IDCompositionEffectGroup,
    _swap: IDXGISwapChain1,
}

impl Scrim {
    /// `size_px`: pencerenin piksel boyutu. Başlangıçta görünmezdir (opaklık 0); pencere
    /// gösterildikten sonra [`Self::animate`] ve [`Gpu::commit`] çağrılır.
    pub fn new(gpu: &Rc<Gpu>, hwnd: Hwnd, size_px: (u32, u32), color: Color) -> Result<Self> {
        gpu.check()?;
        let hwnd = HWND(hwnd.raw() as *mut _);
        let swap = create_swap(gpu, (CELL, CELL))?;
        // SAFETY: Bütün COM nesneleri bu iş parçacığında, aynı cihazdan oluşturulur ve
        // `Scrim` içinde yaşar. Pencere çağıranın sahipliğindedir ve yüzeyden uzun yaşar.
        unsafe {
            let ctx = gpu
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(e("d2d_context"))?;
            let bmp = target_bitmap(&ctx, &swap, 96.0)?;
            set_target(&ctx, Some(&bmp));
            ctx.BeginDraw();
            ctx.Clear(Some(&d2d_color(color)));
            let ended = ctx.EndDraw(None, None).map_err(e("d2d_end_draw"));
            set_target(&ctx, None);
            ended?;
            swap.Present(1, DXGI_PRESENT(0))
                .ok()
                .map_err(e("present"))?;

            let target = gpu
                .dcomp
                .CreateTargetForHwnd(hwnd, true)
                .map_err(e("dcomp_target"))?;
            let visual = gpu.dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            visual.SetContent(&swap).map_err(e("dcomp_content"))?;
            visual
                .SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)
                .map_err(e("dcomp_interpolation"))?;
            visual
                .SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)
                .map_err(e("dcomp_border"))?;
            let scale = Matrix3x2 {
                M11: size_px.0 as f32 / CELL as f32,
                M12: 0.0,
                M21: 0.0,
                M22: size_px.1 as f32 / CELL as f32,
                M31: 0.0,
                M32: 0.0,
            };
            visual.SetTransform2(&scale).map_err(e("dcomp_transform"))?;
            let fx = gpu.dcomp.CreateEffectGroup().map_err(e("dcomp_effect"))?;
            fx.SetOpacity2(0.0).map_err(e("opacity"))?;
            visual.SetEffect(&fx).map_err(e("dcomp_effect"))?;
            target.SetRoot(&visual).map_err(e("dcomp_root"))?;
            Ok(Self {
                gpu: Rc::clone(gpu),
                _target: target,
                _visual: visual,
                fx,
                _swap: swap,
            })
        }
    }

    /// Opaklığı `points` boyunca doğrusal parçalarla yürütür: `(saniye, opaklık)`, zamana
    /// göre artan. Son noktada kalır. Uygulanması için [`Gpu::commit`].
    pub fn animate(&self, points: &[(f64, f32)]) -> Result<()> {
        let Some((&(end, last), _)) = points.split_last() else {
            return Ok(());
        };
        // SAFETY: Animasyon bu cihazdan oluşturulur ve bu yüzeyin efekt grubuna bağlanır;
        // yalnızca sayısal değerler yazılır.
        unsafe {
            if points.len() == 1 {
                return self.fx.SetOpacity2(last).map_err(e("opacity"));
            }
            let a = self.gpu.dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
            for pair in points.windows(2) {
                let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
                let slope = f64::from(v1 - v0) / (t1 - t0).max(1e-4);
                a.AddCubic(t0, v0, slope as f32, 0.0, 0.0)
                    .map_err(e("dcomp_anim"))?;
            }
            a.End(end, last).map_err(e("dcomp_anim"))?;
            self.fx.SetOpacity(&a).map_err(e("opacity"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_platform::geom::RectPx;
    use ng_platform::window::PopupWindow;

    #[test]
    #[ignore = "masaüstü oturumu ve GPU gerekir"]
    fn scrim_draws_and_fades_on_a_dim_window() {
        let gpu = Gpu::new().expect("gpu");
        let w = PopupWindow::new_dim("NgScrimTest", RectPx::new(-2000, -2000, -1800, -1900))
            .expect("pencere");
        let s = Scrim::new(&gpu, w.hwnd(), (200, 100), Color::rgba(0.0, 0.0, 0.0, 0.55))
            .expect("karartma");
        w.show();
        s.animate(&[(0.0, 0.0), (0.24, 1.0)]).expect("belirme");
        s.animate(&[(0.0, 1.0), (0.12, 0.7), (0.24, 0.0)])
            .expect("sönme");
        gpu.commit().expect("commit");
    }
}
