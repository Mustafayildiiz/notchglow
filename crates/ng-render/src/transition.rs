// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ortak öğe geçişi (kullanıcı denemesi 2026-11-29: "düğmeler ışınlanıyor"; ADR 0010 eki 3).
//!
//! Geçişin başında eski ve yeni içerik birer kez, pencere boyunda iki DComp yüzeyine
//! çizilir. Her öğe bu yüzeylerden birinin kendi dikdörtgenine kırpılmış bir visual'ıdır:
//! - **Taşınan** öğe (iki sahnede de var): eski dikdörtgeninden yenisine yayla kayar ve
//!   ölçeklenir (ör. kapak 22 → 64, kontroller aşağı).
//! - **Biçim değiştiren** öğe (metin): eski hali kayarak söner, yeni hali kayarak belirir.
//! - **Giren** öğe belirir, **çıkan** öğe söner.
//!
//! Hepsini compositor yürütür; uygulama yalnızca başta iki kez çizer.

use ng_anim::{Spring, SpringParams};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BORDER_MODE_SOFT, IDCompositionAnimation, IDCompositionDevice,
    IDCompositionEffectGroup, IDCompositionSurface, IDCompositionVisual,
};

use crate::error::{Result, e};
use crate::geom::RectDip;
use crate::motion::{POS_EPS, STEP, VEL_EPS};

/// Öğenin geçişteki rolü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// İki sahnede de var, görünüşü aynı: kayar ve ölçeklenir.
    Move,
    /// İki sahnede de var ama biçimi değişiyor (metin): eski söner, yeni belirir; ikisi de kayar.
    Morph,
    /// Yalnız yeni sahnede: belirir.
    Enter,
    /// Yalnız eski sahnede: söner.
    Exit,
}

/// Bir öğe: eski ve yeni dikdörtgeni (pencereye göre DIP) ve rolü. `Enter`'da `from` ve
/// `start`, `Exit`'te `to` kullanılmaz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Element {
    /// Eski sahne yüzeyindeki yeri.
    pub from: RectDip,
    /// Ekranda harekete başladığı yer: `from`; yarıda kesilen geçişte o an durduğu yer.
    pub start: RectDip,
    pub to: RectDip,
    pub role: Role,
}

/// Zamanlama (saniye). Kullanıcı şartı 2026-11-30 (kesintisiz açılış, arayuz.md §5): içerik
/// geçiş boyunca hiç kaybolmaz. Giren öğeler yayın başında hemen belirir (büyüyen clip
/// onları zaten kademeli açar); metinlerde yeni hal eskisi sönmeden gelir, böylece
/// görünürlük hiçbir anda düşmez. Eski zamanlama girenleri 350 ms gizli tutuyordu:
/// açılırken önce yalnızca zemin görünüyor, içerik sonra geliyordu.
const EXIT: f64 = 0.10;
const MORPH_IN: f64 = 0.10;
const MORPH_OUT_DELAY: f64 = 0.02;
const MORPH_OUT: f64 = 0.08;
const ENTER: f64 = 0.12;

/// Yay animasyonu `from` → `to` (piksel); compositor yürütür.
///
/// # Safety
/// `dcomp` geçerli bir cihazdır.
unsafe fn spring_anim(
    dcomp: &IDCompositionDevice,
    params: SpringParams,
    from: f32,
    to: f32,
) -> Result<IDCompositionAnimation> {
    let spring = Spring::new(params, f64::from(from), f64::from(to));
    let segs = spring.cubic_segments(STEP, POS_EPS, VEL_EPS);
    // SAFETY: Animasyon bu cihazdan; yalnızca sayısal değerler yazılır.
    unsafe {
        let a = dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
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
        a.End(t_end, to).map_err(e("dcomp_anim"))?;
        Ok(a)
    }
}

/// Opaklık: `delay` boyunca `from`, sonra `duration` içinde doğrusal `to`.
///
/// # Safety
/// `dcomp` geçerli bir cihazdır.
unsafe fn opacity(
    dcomp: &IDCompositionDevice,
    fx: &IDCompositionEffectGroup,
    from: f32,
    to: f32,
    delay: f64,
    duration: f64,
) -> Result<()> {
    let duration = duration.max(1e-3);
    // SAFETY: Animasyon bu cihazdan; efekt grubu çağıranın visual'ına bağlı.
    unsafe {
        let a = dcomp.CreateAnimation().map_err(e("dcomp_anim"))?;
        a.AddCubic(0.0, from, 0.0, 0.0, 0.0)
            .map_err(e("dcomp_anim"))?;
        a.AddCubic(
            delay.max(0.0),
            from,
            ((to - from) as f64 / duration) as f32,
            0.0,
            0.0,
        )
        .map_err(e("dcomp_anim"))?;
        a.End(delay.max(0.0) + duration, to)
            .map_err(e("dcomp_anim"))?;
        fx.SetOpacity(&a).map_err(e("opacity"))
    }
}

/// Bir öğe visual'ı: `surf`'ün `clip` dikdörtgeni (piksel), başlangıçta `from`'a oturacak
/// biçimde ölçek ve kayma; `moves` ise yayla `clip`'e döner, değilse yerinde kalır.
///
/// # Safety
/// Nesneler aynı cihazdandır.
#[allow(clippy::too_many_arguments)]
unsafe fn piece(
    dcomp: &IDCompositionDevice,
    parent: &IDCompositionVisual,
    surf: &IDCompositionSurface,
    clip: RectDip,
    start: RectDip,
    end: RectDip,
    scale: f32,
    params: SpringParams,
) -> Result<IDCompositionEffectGroup> {
    let px = |r: RectDip| RectDip::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale);
    let (c, a, b) = (px(clip), px(start), px(end));
    // SAFETY: Çağıranın sözleşmesi; yalnızca sayısal değerler ve bu cihazın nesneleri.
    unsafe {
        let holder = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
        let inner = dcomp.CreateVisual().map_err(e("dcomp_visual"))?;
        inner.SetContent(surf).map_err(e("dcomp_content"))?;
        let rc = dcomp.CreateRectangleClip().map_err(e("dcomp_clip"))?;
        rc.SetLeft2(c.x).map_err(e("clip"))?;
        rc.SetTop2(c.y).map_err(e("clip"))?;
        rc.SetRight2(c.x + c.w).map_err(e("clip"))?;
        rc.SetBottom2(c.y + c.h).map_err(e("clip"))?;
        inner.SetClip(&rc).map_err(e("clip"))?;
        inner
            .SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)
            .map_err(e("dcomp_border"))?;
        // Ölçek kırpılan dikdörtgenin sol üstü çevresinde: `clip` → genişlik oranı.
        let k = |r: RectDip| if c.w > 0.0 { r.w / c.w } else { 1.0 };
        let (k0, k1) = (k(a), k(b));
        if (k0 - 1.0).abs() > 1e-3 || (k1 - 1.0).abs() > 1e-3 {
            let st = dcomp.CreateScaleTransform().map_err(e("dcomp_transform"))?;
            st.SetCenterX2(c.x).map_err(e("dcomp_transform"))?;
            st.SetCenterY2(c.y).map_err(e("dcomp_transform"))?;
            if (k0 - k1).abs() > 1e-3 {
                let anim = spring_anim(dcomp, params, k0, k1)?;
                st.SetScaleX(&anim).map_err(e("dcomp_transform"))?;
                st.SetScaleY(&anim).map_err(e("dcomp_transform"))?;
            } else {
                st.SetScaleX2(k0).map_err(e("dcomp_transform"))?;
                st.SetScaleY2(k0).map_err(e("dcomp_transform"))?;
            }
            inner.SetTransform(&st).map_err(e("dcomp_transform"))?;
        }
        // Kayma dış visual'da (ölçekten bağımsız).
        let (dx0, dy0, dx1, dy1) = (a.x - c.x, a.y - c.y, b.x - c.x, b.y - c.y);
        if (dx0 - dx1).abs() > 0.01 {
            holder
                .SetOffsetX(&spring_anim(dcomp, params, dx0, dx1)?)
                .map_err(e("offset"))?;
        } else {
            holder.SetOffsetX2(dx0).map_err(e("offset"))?;
        }
        if (dy0 - dy1).abs() > 0.01 {
            holder
                .SetOffsetY(&spring_anim(dcomp, params, dy0, dy1)?)
                .map_err(e("offset"))?;
        } else {
            holder.SetOffsetY2(dy0).map_err(e("offset"))?;
        }
        let fx = dcomp.CreateEffectGroup().map_err(e("dcomp_effect"))?;
        holder.SetEffect(&fx).map_err(e("dcomp_effect"))?;
        holder
            .AddVisual(&inner, false, None)
            .map_err(e("dcomp_add"))?;
        parent
            .AddVisual(&holder, true, None)
            .map_err(e("dcomp_add"))?;
        Ok(fx)
    }
}

/// Geçiş katmanını kurar: `container`'ın çocukları olarak öğe visual'ları. `scale` DIP →
/// piksel.
///
/// # Safety
/// Nesneler aynı cihazdandır.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn build(
    dcomp: &IDCompositionDevice,
    container: &IDCompositionVisual,
    old: &IDCompositionSurface,
    new: &IDCompositionSurface,
    elements: &[Element],
    params: SpringParams,
    scale: f32,
) -> Result<()> {
    // SAFETY: Çağıranın sözleşmesi.
    unsafe {
        for el in elements {
            match el.role {
                Role::Move => {
                    piece(dcomp, container, new, el.to, el.start, el.to, scale, params)?;
                }
                Role::Morph => {
                    // Metin ölçeklenmez, yalnızca kayar: eski hal kendi boyunda yeni yere
                    // doğru kayarken söner, yeni hal kendi boyunda eski yerden gelir.
                    // Ölçeklenen metin bulanık, iki boyutta üst üste görünüyordu.
                    let (f, s, t) = (el.from, el.start, el.to);
                    let old_start = RectDip::new(s.x, s.y, f.w, f.h);
                    let old_end = RectDip::new(t.x, t.y, f.w, f.h);
                    let fx = piece(dcomp, container, old, f, old_start, old_end, scale, params)?;
                    opacity(dcomp, &fx, 1.0, 0.0, MORPH_OUT_DELAY, MORPH_OUT)?;
                    let new_start = RectDip::new(s.x, s.y, t.w, t.h);
                    let fx = piece(dcomp, container, new, t, new_start, t, scale, params)?;
                    opacity(dcomp, &fx, 0.0, 1.0, 0.0, MORPH_IN)?;
                }
                Role::Enter => {
                    let fx = piece(dcomp, container, new, el.to, el.to, el.to, scale, params)?;
                    opacity(dcomp, &fx, 0.0, 1.0, 0.0, ENTER)?;
                }
                Role::Exit => {
                    let fx = piece(
                        dcomp, container, old, el.from, el.start, el.start, scale, params,
                    )?;
                    opacity(dcomp, &fx, 1.0, 0.0, 0.0, EXIT)?;
                }
            }
        }
    }
    Ok(())
}
