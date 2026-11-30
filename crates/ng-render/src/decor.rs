// SPDX-License-Identifier: MIT
//! Gövdenin üstündeki compositor süsleri: ses dalgası (M-03) ve ilerleme dolgusu + düğmesi
//! (M-04). İkisi de uygulama kare üretmeden compositor'da oynar (ADR 0008):
//! - dalga çubukları tekrarlayan yükseklik animasyonudur (`AddRepeat`);
//! - ilerleme dolgusu tek bir doğrusal parçayla sona kadar ilerler.
//!
//! Her öğe düz renkli bir DComp yüzeyi ve yuvarlak köşeli bir dikdörtgen clip'tir; şekli
//! clip verir. Süs visual'ları gövde visual'ının çocuğudur: gövde clip'i ve kayması onları
//! da etkiler. Şekil animasyonu sırasında kapsayıcının opaklığı 0'dır (`set_decor_opacity`).

use ng_theme::Color;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, ID2D1DeviceContext,
};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BORDER_MODE_SOFT, IDCompositionAnimation, IDCompositionDevice,
    IDCompositionEffectGroup, IDCompositionRectangleClip, IDCompositionSurface,
    IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::IDXGISurface;

use crate::error::{Result, e};
use crate::geom::RectDip;
use crate::painter::d2d_color;

/// Figma "Bileşen/Ses Dalgası": 7 çubuk, genişlik 2,5, adım 4,5; yükseklikler kutunun
/// oranı olarak (30×22 kutuda 8,8 / 19,8 / 13,2 / 22 / 11 / 17,6 / 7,7).
pub const WAVE_BARS: [f32; 7] = [0.4, 0.9, 0.6, 1.0, 0.5, 0.8, 0.35];
pub const WAVE_BAR_W: f32 = 2.5;
pub const WAVE_STEP: f32 = 4.5;
/// Bileşenin doğal genişliği (7 çubuk). Daha geniş kutuda çubuk ve adım aynı oranda büyür
/// (yeni tasarım ×1,6: 48 genişlikte 4 / 7,2).
pub const WAVE_NATIVE_W: f32 = WAVE_STEP * 6.0 + WAVE_BAR_W;

/// Kutu genişliğine göre çubuk genişliği ve adımı (DIP).
pub fn wave_metrics(box_w: f32) -> (f32, f32) {
    let k = (box_w / WAVE_NATIVE_W).max(1.0);
    (WAVE_BAR_W * k, WAVE_STEP * k)
}

/// Kayan içerik katmanı (M-06 söz satırları): `rect` görünen alan (DIP, gövdeye göre).
/// Katman yüzeyi `overscan` kadar yukarı taşar; çizim koordinatlarında görünen alan
/// `(0, 0)`'dan başlar, `y < 0` taşma bölgesidir. `slide_from` sıfır değilse içerik o kadar
/// aşağıdan başlayıp `duration` saniyede yerine kayar (yavaşlayan kübik, compositor'da).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerSpec {
    pub rect: RectDip,
    pub overscan: f32,
    pub slide_from: f32,
    pub duration: f64,
}

/// Yavaşlayan kübik (`1 − (1 − u)³`) ile `from`'dan `to`'ya: `t` saniye cinsinden
/// katsayılar.
pub(crate) fn ease_out(from: f32, to: f32, duration: f64) -> Cubic {
    let d = to - from;
    let t = duration.max(1e-3) as f32;
    Cubic {
        begin: 0.0,
        c: [from, 3.0 * d / t, -3.0 * d / (t * t), d / (t * t * t)],
    }
}

/// Ses dalgası: kutu (DIP), renk ve canlı mı (canlıysa oynar, değilse Figma'daki sabit
/// yükseklikler).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveSpec {
    pub rect: RectDip,
    pub color: Color,
    pub live: bool,
}

/// İlerleme dolgusu: iz dikdörtgeni (DIP), dolgu rengi, şimdiki oran ve saniyedeki oran
/// artışı (0 = duraklatılmış). `knob`: düğme çapı (DIP); `None` ise düğme yok.
/// `wave`: dalgalı biçim (çalınan kısım sinüs çizgisi, kalan kısım `rest` renginde düz iz).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressSpec {
    pub track: RectDip,
    pub color: Color,
    pub ratio: f32,
    pub per_sec: f32,
    pub knob: Option<(f32, Color)>,
    pub wave: Option<ProgressWave>,
    /// Kalan kısmın rengi (dalgalı biçimde iz süstür, içerik yüzeyine çizilmez).
    pub rest: Option<Color>,
}

/// Dalgalı ilerleme (kullanıcı isteği 2026-11-29; Figma "Bileşen/İlerleme" Biçim=Dalga).
/// Çalarken dalga `period` saniyede bir dalga boyu sağa akar (compositor, `AddRepeat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressWave {
    pub amplitude: f32,
    pub wavelength: f32,
    pub stroke: f32,
    pub period: f64,
}

impl ProgressWave {
    pub const DEFAULT: Self = Self {
        amplitude: 2.5,
        wavelength: 16.0,
        stroke: 3.0,
        period: 1.2,
    };

    /// Sinüs yüzeyinin yüksekliği (DIP): iki genlik + çizgi + kenar payı.
    pub fn surface_height(&self) -> f32 {
        2.0 * self.amplitude + self.stroke + 2.0
    }
}

/// Kübik parça: `begin` anından itibaren `c0 + c1·t + c2·t² + c3·t³` (t saniye).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cubic {
    pub begin: f64,
    pub c: [f32; 4],
}

/// Bir dalga çubuğunun yükseklik oranı anahtarları ve periyodu. Çubuklar farklı periyot
/// ve sırayla oynar; altın oran kaydırmasıyla deterministik "rastgele" yükseklikler.
pub(crate) fn wave_keys(i: usize) -> (Vec<f32>, f64) {
    let frac = |x: f32| x - x.floor();
    let base = WAVE_BARS[i % WAVE_BARS.len()];
    let fi = i as f32;
    let a = 0.25 + 0.75 * frac(fi * 0.618 + 0.31);
    let b = 0.25 + 0.75 * frac(fi * 0.382 + 0.77);
    let period = 0.9 + 0.15 * (i % 3) as f64;
    (vec![base, a, b, base], period)
}

/// Anahtarlar arasında eğimi uçlarda 0 olan (yumuşak) kübik parçalar: her anahtar aralığı
/// `period / (n-1)` sürer. Değerler `scale` ile çarpılır ve `offset` eklenir.
pub(crate) fn hermite(keys: &[f32], period: f64, scale: f32, offset: f32) -> Vec<Cubic> {
    let n = keys.len().saturating_sub(1).max(1);
    let t = (period / n as f64) as f32;
    keys.windows(2)
        .enumerate()
        .map(|(i, w)| {
            let d = (w[1] - w[0]) * scale;
            Cubic {
                begin: f64::from(t) * i as f64,
                c: [
                    w[0] * scale + offset,
                    0.0,
                    3.0 * d / (t * t),
                    -2.0 * d / (t * t * t),
                ],
            }
        })
        .collect()
}

/// Değerlendirme (testler için): parçalardan `t` anındaki değer.
#[cfg(test)]
pub(crate) fn eval(segs: &[Cubic], t: f64) -> f32 {
    let s = segs.iter().rev().find(|s| s.begin <= t).unwrap_or(&segs[0]);
    let x = (t - s.begin) as f32;
    s.c[0] + s.c[1] * x + s.c[2] * x * x + s.c[3] * x * x * x
}

/// Gövde visual'ına bağlı süs kapsayıcısı.
pub(crate) struct Decor {
    root: IDCompositionVisual,
    fx: IDCompositionEffectGroup,
    wave: Option<IDCompositionVisual>,
    progress: Option<IDCompositionVisual>,
    layer: Option<IDCompositionVisual>,
}

impl Decor {
    /// # Safety
    /// `body` ve `dcomp` aynı cihazdan olmalıdır.
    pub(crate) unsafe fn new(
        dcomp: &IDCompositionDevice,
        body: &IDCompositionVisual,
    ) -> Result<Self> {
        // SAFETY: Nesneler bu cihazdan oluşturulup çağıranın gövde visual'ına eklenir.
        unsafe {
            let root = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            let fx = dcomp.CreateEffectGroup().map_err(e("dcomp_effect"))?;
            root.SetEffect(&fx).map_err(e("dcomp_effect"))?;
            body.AddVisual(&root, false, None).map_err(e("dcomp_add"))?;
            Ok(Self {
                root,
                fx,
                wave: None,
                progress: None,
                layer: None,
            })
        }
    }

    pub(crate) fn fx(&self) -> &IDCompositionEffectGroup {
        &self.fx
    }

    /// Kayan katmanı değiştirir (`None` kaldırır).
    ///
    /// # Safety
    /// `v` bu kapsayıcının cihazından olmalıdır.
    pub(crate) unsafe fn replace_layer(&mut self, v: Option<IDCompositionVisual>) -> Result<()> {
        // SAFETY: Çağıranın sözleşmesi; visual'lar bu kapsayıcının köküne eklenir/çıkarılır.
        unsafe {
            if let Some(old) = self.layer.take() {
                self.root.RemoveVisual(&old).map_err(e("dcomp_remove"))?;
            }
            if let Some(v) = v {
                self.root
                    .AddVisual(&v, false, None)
                    .map_err(e("dcomp_add"))?;
                self.layer = Some(v);
            }
        }
        Ok(())
    }

    /// # Safety
    /// `dcomp` ve `ctx` bu kapsayıcının cihazından olmalıdır.
    pub(crate) unsafe fn set_wave(
        &mut self,
        dcomp: &IDCompositionDevice,
        ctx: &ID2D1DeviceContext,
        scale: f32,
        spec: Option<WaveSpec>,
    ) -> Result<()> {
        // SAFETY: Çağıranın sözleşmesi.
        unsafe {
            if let Some(old) = self.wave.take() {
                self.root.RemoveVisual(&old).map_err(e("dcomp_remove"))?;
            }
            let Some(w) = spec else {
                return Ok(());
            };
            let group = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            let (bar_dip, step) = wave_metrics(w.rect.w);
            let bar_w = (bar_dip * scale).max(1.0);
            let h = w.rect.h * scale;
            let solid = solid_surface(
                dcomp,
                ctx,
                bar_w.ceil() as u32,
                h.ceil().max(1.0) as u32,
                w.color,
            )?;
            let cy = h / 2.0;
            for (i, &base) in WAVE_BARS.iter().enumerate() {
                let v = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
                v.SetContent(&solid).map_err(e("dcomp_content"))?;
                v.SetOffsetX2((w.rect.x + step * i as f32) * scale)
                    .map_err(e("offset"))?;
                v.SetOffsetY2(w.rect.y * scale).map_err(e("offset"))?;
                let clip = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
                clip.SetLeft2(0.0).map_err(e("clip"))?;
                clip.SetRight2(bar_w).map_err(e("clip"))?;
                round(&clip, bar_w / 2.0)?;
                if w.live {
                    let (keys, period) = wave_keys(i);
                    // Üst kenar = merkez − yükseklik/2, alt kenar = merkez + yükseklik/2.
                    let top = anim(dcomp, &hermite(&keys, period, -h / 2.0, cy), period)?;
                    let bottom = anim(dcomp, &hermite(&keys, period, h / 2.0, cy), period)?;
                    clip.SetTop(&top).map_err(e("clip"))?;
                    clip.SetBottom(&bottom).map_err(e("clip"))?;
                } else {
                    clip.SetTop2(cy - base * h / 2.0).map_err(e("clip"))?;
                    clip.SetBottom2(cy + base * h / 2.0).map_err(e("clip"))?;
                }
                v.SetClip(&clip).map_err(e("clip"))?;
                v.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                    .map_err(e("dcomp_border"))?;
                group.AddVisual(&v, false, None).map_err(e("dcomp_add"))?;
            }
            self.root
                .AddVisual(&group, false, None)
                .map_err(e("dcomp_add"))?;
            self.wave = Some(group);
            Ok(())
        }
    }

    /// # Safety
    /// `dcomp` ve `ctx` bu kapsayıcının cihazından olmalıdır.
    pub(crate) unsafe fn set_progress(
        &mut self,
        dcomp: &IDCompositionDevice,
        ctx: &ID2D1DeviceContext,
        scale: f32,
        spec: Option<ProgressSpec>,
        wave: Option<&IDCompositionSurface>,
    ) -> Result<()> {
        // SAFETY: Çağıranın sözleşmesi.
        unsafe {
            if let Some(old) = self.progress.take() {
                self.root.RemoveVisual(&old).map_err(e("dcomp_remove"))?;
            }
            let Some(p) = spec else {
                return Ok(());
            };
            let group = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            let r = p.track;
            let (x0, w, y, h) = (r.x * scale, r.w * scale, r.y * scale, r.h * scale);
            let ratio = p.ratio.clamp(0.0, 1.0);
            // Kalan süre (saniye) ve px/s eğim; duraklatılmışsa sabit.
            let remain = if p.per_sec > 0.0 {
                f64::from((1.0 - ratio) / p.per_sec)
            } else {
                0.0
            };
            let slope = p.per_sec * w;
            let edge = |at: f32| -> Result<Option<IDCompositionAnimation>> {
                if remain <= 0.0 {
                    return Ok(None);
                }
                let a = dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
                a.AddCubic(0.0, at + ratio * w, slope, 0.0, 0.0)
                    .map_err(e("dcomp_anim"))?;
                a.End(remain, at + w).map_err(e("dcomp_anim"))?;
                Ok(Some(a))
            };

            // Dalgalı biçim: kalan kısım (sol kenarı dolgunun ucunu izler) ve akan sinüs.
            if let (Some(wv), Some(surf)) = (p.wave, wave) {
                if let Some(rest) = p.rest {
                    let solid = solid_surface(
                        dcomp,
                        ctx,
                        w.ceil().max(1.0) as u32,
                        h.ceil().max(1.0) as u32,
                        rest,
                    )?;
                    let rv = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
                    rv.SetContent(&solid).map_err(e("dcomp_content"))?;
                    rv.SetOffsetX2(x0).map_err(e("offset"))?;
                    rv.SetOffsetY2(y).map_err(e("offset"))?;
                    let clip = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
                    clip.SetTop2(0.0).map_err(e("clip"))?;
                    clip.SetBottom2(h).map_err(e("clip"))?;
                    clip.SetRight2(w).map_err(e("clip"))?;
                    round(&clip, h / 2.0)?;
                    match edge(0.0)? {
                        Some(a) => clip.SetLeft(&a).map_err(e("clip"))?,
                        None => clip.SetLeft2(ratio * w).map_err(e("clip"))?,
                    }
                    rv.SetClip(&clip).map_err(e("clip"))?;
                    rv.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                        .map_err(e("dcomp_border"))?;
                    group.AddVisual(&rv, false, None).map_err(e("dcomp_add"))?;
                }
                let wh = wv.surface_height() * scale;
                let wl = wv.wavelength * scale;
                let holder = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
                holder.SetOffsetX2(x0).map_err(e("offset"))?;
                holder
                    .SetOffsetY2(y + h / 2.0 - wh / 2.0)
                    .map_err(e("offset"))?;
                let clip = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
                clip.SetLeft2(0.0).map_err(e("clip"))?;
                clip.SetTop2(0.0).map_err(e("clip"))?;
                clip.SetBottom2(wh).map_err(e("clip"))?;
                match edge(0.0)? {
                    Some(a) => clip.SetRight(&a).map_err(e("clip"))?,
                    None => clip.SetRight2(ratio * w).map_err(e("clip"))?,
                }
                holder.SetClip(&clip).map_err(e("clip"))?;
                holder
                    .SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                    .map_err(e("dcomp_border"))?;
                let content = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
                content.SetContent(surf).map_err(e("dcomp_content"))?;
                if p.per_sec > 0.0 {
                    // Faz akışı: −dalga boyu → 0, sonsuz (çalarken; DWM kare üretir).
                    let a = anim(
                        dcomp,
                        &[Cubic {
                            begin: 0.0,
                            c: [-wl, wl / wv.period as f32, 0.0, 0.0],
                        }],
                        wv.period,
                    )?;
                    content.SetOffsetX(&a).map_err(e("offset"))?;
                } else {
                    content.SetOffsetX2(-wl / 2.0).map_err(e("offset"))?;
                }
                holder
                    .AddVisual(&content, false, None)
                    .map_err(e("dcomp_add"))?;
                group
                    .AddVisual(&holder, false, None)
                    .map_err(e("dcomp_add"))?;
                self.root
                    .AddVisual(&group, false, None)
                    .map_err(e("dcomp_add"))?;
                self.progress = Some(group);
                return Ok(());
            }

            // Dolgu: iz genişliğinde düz yüzey; sağ clip kenarı ilerler.
            let solid = solid_surface(
                dcomp,
                ctx,
                w.ceil().max(1.0) as u32,
                h.ceil().max(1.0) as u32,
                p.color,
            )?;
            let fill = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
            fill.SetContent(&solid).map_err(e("dcomp_content"))?;
            fill.SetOffsetX2(x0).map_err(e("offset"))?;
            fill.SetOffsetY2(y).map_err(e("offset"))?;
            let clip = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
            clip.SetLeft2(0.0).map_err(e("clip"))?;
            clip.SetTop2(0.0).map_err(e("clip"))?;
            clip.SetBottom2(h).map_err(e("clip"))?;
            round(&clip, h / 2.0)?;
            match edge(0.0)? {
                Some(a) => clip.SetRight(&a).map_err(e("clip"))?,
                None => clip.SetRight2(ratio * w).map_err(e("clip"))?,
            }
            fill.SetClip(&clip).map_err(e("clip"))?;
            fill.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                .map_err(e("dcomp_border"))?;
            group
                .AddVisual(&fill, false, None)
                .map_err(e("dcomp_add"))?;

            // Düğme: daire (kare yüzey + yarıçapı yarı kenar olan clip); merkezi dolgu
            // ucunu izler.
            if let Some((d, color)) = p.knob {
                let d = d * scale;
                let solid = solid_surface(dcomp, ctx, d.ceil() as u32, d.ceil() as u32, color)?;
                let knob = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
                knob.SetContent(&solid).map_err(e("dcomp_content"))?;
                knob.SetOffsetY2(y + h / 2.0 - d / 2.0)
                    .map_err(e("offset"))?;
                match edge(x0 - d / 2.0)? {
                    Some(a) => knob.SetOffsetX(&a).map_err(e("offset"))?,
                    None => knob
                        .SetOffsetX2(x0 - d / 2.0 + ratio * w)
                        .map_err(e("offset"))?,
                }
                let kc = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
                kc.SetLeft2(0.0).map_err(e("clip"))?;
                kc.SetTop2(0.0).map_err(e("clip"))?;
                kc.SetRight2(d).map_err(e("clip"))?;
                kc.SetBottom2(d).map_err(e("clip"))?;
                round(&kc, d / 2.0)?;
                knob.SetClip(&kc).map_err(e("clip"))?;
                knob.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
                    .map_err(e("dcomp_border"))?;
                group
                    .AddVisual(&knob, false, None)
                    .map_err(e("dcomp_add"))?;
            }
            self.root
                .AddVisual(&group, false, None)
                .map_err(e("dcomp_add"))?;
            self.progress = Some(group);
            Ok(())
        }
    }
}

/// # Safety
/// `clip` geçerli bir DComp clip'idir.
unsafe fn round(clip: &IDCompositionRectangleClip, r: f32) -> Result<()> {
    // SAFETY: Yalnızca sayısal değerler atanır.
    unsafe {
        clip.SetTopLeftRadiusX2(r).map_err(e("clip"))?;
        clip.SetTopLeftRadiusY2(r).map_err(e("clip"))?;
        clip.SetTopRightRadiusX2(r).map_err(e("clip"))?;
        clip.SetTopRightRadiusY2(r).map_err(e("clip"))?;
        clip.SetBottomLeftRadiusX2(r).map_err(e("clip"))?;
        clip.SetBottomLeftRadiusY2(r).map_err(e("clip"))?;
        clip.SetBottomRightRadiusX2(r).map_err(e("clip"))?;
        clip.SetBottomRightRadiusY2(r).map_err(e("clip"))?;
    }
    Ok(())
}

/// Tekrarlayan animasyon: parçalar bir periyodu kaplar, sonra sonsuza dek yinelenir.
///
/// # Safety
/// `dcomp` geçerli bir cihazdır.
unsafe fn anim(
    dcomp: &IDCompositionDevice,
    segs: &[Cubic],
    period: f64,
) -> Result<IDCompositionAnimation> {
    // SAFETY: Animasyon bu cihazdan oluşturulur; yalnızca sayısal değerler yazılır.
    unsafe {
        let a = dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
        for s in segs {
            a.AddCubic(s.begin, s.c[0], s.c[1], s.c[2], s.c[3])
                .map_err(e("dcomp_anim"))?;
        }
        a.AddRepeat(period, period).map_err(e("dcomp_anim"))?;
        Ok(a)
    }
}

/// Tek renkle dolu DComp yüzeyi (önceden çarpılmış BGRA).
///
/// # Safety
/// `ctx` ve `dcomp` aynı D3D cihazının üstündedir; `ctx`'in hedefi çağıranda geri yüklenir.
unsafe fn solid_surface(
    dcomp: &IDCompositionDevice,
    ctx: &ID2D1DeviceContext,
    w: u32,
    h: u32,
    color: Color,
) -> Result<IDCompositionSurface> {
    // SAFETY: Yüzey bu cihazdan oluşturulur; BeginDraw/EndDraw eşlenir ve D2D hedefi
    // çizimden sonra eski hedefe döner.
    unsafe {
        let s = dcomp
            .CreateSurface(
                w.max(1),
                h.max(1),
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )
            .map_err(e("dcomp_surface"))?;
        let mut off = POINT::default();
        let dxgi: IDXGISurface = s
            .BeginDraw(None, &mut off)
            .map_err(e("dcomp_surface_draw"))?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let drawn = (|| -> Result<()> {
            let bmp = ctx
                .CreateBitmapFromDxgiSurface(&dxgi, Some(&props))
                .map_err(e("d2d_target"))?;
            ctx.SetTarget(&bmp);
            // Bağlamın DPI'ı pencereninkidir (ör. 120); burada koordinatlar piksel olmalı,
            // yoksa boyanan bölge atlas ofsetiyle birlikte kayar. Çizimden sonra geri alınır.
            let (mut dx, mut dy) = (0.0f32, 0.0f32);
            ctx.GetDpi(&mut dx, &mut dy);
            ctx.SetDpi(96.0, 96.0);
            ctx.BeginDraw();
            // Güncelleme dikdörtgeni yüzey atlasında `off`'tan başlar; yalnızca o bölge
            // boyanır (atlas başka yüzeylerle paylaşılabilir).
            let (x, y) = (off.x as f32, off.y as f32);
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w.max(1) as f32,
                    bottom: y + h.max(1) as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            ctx.Clear(Some(&d2d_color(color)));
            ctx.PopAxisAlignedClip();
            let r = ctx.EndDraw(None, None).map_err(e("d2d_end_draw"));
            ctx.SetDpi(dx, dy);
            // `Surface::draw` hedefi her çizimde yeniden atar.
            ctx.SetTarget(None);
            r
        })();
        let ended = s.EndDraw().map_err(e("dcomp_surface_draw"));
        drawn?;
        ended?;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hermite_hits_keys_with_flat_ends() {
        let keys = [0.4, 1.0, 0.3, 0.4];
        let segs = hermite(&keys, 0.9, 10.0, 2.0);
        assert_eq!(segs.len(), 3);
        for (i, k) in keys.iter().enumerate() {
            let v = eval(&segs, 0.3 * i as f64 - if i == 3 { 1e-9 } else { 0.0 });
            assert!((v - (k * 10.0 + 2.0)).abs() < 1e-3, "{i}: {v}");
        }
        // Periyodun başı ve sonu aynı: tekrar dikişsiz.
        assert!((eval(&segs, 0.0) - eval(&segs, 0.9 - 1e-9)).abs() < 1e-3);
    }

    #[test]
    fn ease_out_starts_ends_and_decelerates() {
        let c = ease_out(30.0, 0.0, 0.24);
        let at = |t: f64| eval(&[c], t);
        assert!((at(0.0) - 30.0).abs() < 1e-3);
        assert!(at(0.24).abs() < 1e-3);
        // İlk yarıda yolun çoğu alınır (yavaşlayan).
        assert!(at(0.12) < 10.0, "{}", at(0.12));
        // Son anda hız ~0: sıçrama olmadan oturur.
        assert!((at(0.239) - at(0.24)).abs() < 1e-2);
    }

    #[test]
    fn wave_keys_stay_in_box_and_loop() {
        for i in 0..WAVE_BARS.len() {
            let (k, period) = wave_keys(i);
            assert_eq!(k.first(), k.last(), "döngü dikişsiz");
            assert!(k.iter().all(|h| (0.2..=1.0).contains(h)), "{k:?}");
            assert!((0.9..=1.2).contains(&period));
        }
        // Çubuklar aynı hareket etmiyor.
        assert_ne!(wave_keys(0).0, wave_keys(1).0);
    }
}
