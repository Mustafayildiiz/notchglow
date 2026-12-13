// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Şekil geçişi (N-02, N-03, spike 01 mod C): her kenar ve köşe yarıçapı ayrı bir yaydır.
//!
//! Hareketi uygulama değil compositor yürütür: [`ShapeMotion::retarget`] yayları o ana
//! ilerletip yeni hedefi verir; `Surface::animate_clip` yayları kübik parçalara çevirip
//! clip'e bağlar. Uygulama animasyon boyunca hiç kare üretmez; yerleşme anı
//! [`ShapeMotion::settle_after`] ile bir kez zamanlanır.

use std::time::{Duration, Instant};

use ng_anim::{CubicSegment, Spring, SpringParams};

use crate::geom::{Radii, RectDip, ShapeDip};

/// Konum eşiği (DIP) ve hız eşiği (DIP/s): bunun altında yay yerleşmiş sayılır.
pub(crate) const POS_EPS: f64 = 0.25;
pub(crate) const VEL_EPS: f64 = 2.0;
/// Kübik parça uzunluğu (s). 60 Hz'de bir kare; compositor ara değerleri kendisi üretir.
pub(crate) const STEP: f64 = 1.0 / 60.0;

/// Sırasıyla: sol, üst, sağ, alt, üst yarıçap, alt yarıçap.
const N: usize = 6;

fn parts(s: &ShapeDip) -> [f64; N] {
    let r = s.rect;
    [
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.right()),
        f64::from(r.bottom()),
        f64::from(s.radii.top),
        f64::from(s.radii.bottom),
    ]
}

fn from_parts(p: [f64; N]) -> ShapeDip {
    let (l, t, r, b) = (p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32);
    ShapeDip {
        rect: RectDip::new(l, t, (r - l).max(0.0), (b - t).max(0.0)),
        radii: Radii::new(p[4].max(0.0) as f32, p[5].max(0.0) as f32),
    }
}

#[derive(Debug, Clone)]
pub struct ShapeMotion {
    springs: [Spring; N],
    /// Yayların çapalandığı an (compositor animasyonunun başladığı commit).
    anchor: Instant,
}

impl ShapeMotion {
    /// `shape` konumunda, hareketsiz.
    pub fn new(params: SpringParams, shape: ShapeDip, now: Instant) -> Self {
        let p = parts(&shape);
        Self {
            springs: std::array::from_fn(|i| Spring::new(params, p[i], p[i])),
            anchor: now,
        }
    }

    /// Yayları `now` anına ilerletir (o anki konum ve hız korunur) ve yeni hedefi verir.
    /// Animasyon ortasında çağrılabilir; hareket kesintisiz devam eder.
    pub fn retarget(&mut self, target: ShapeDip, now: Instant) {
        let dt = now.saturating_duration_since(self.anchor).as_secs_f64();
        let t = parts(&target);
        for (s, v) in self.springs.iter_mut().zip(t) {
            s.advance(dt);
            s.set_target(v);
        }
        self.anchor = now;
    }

    /// [`ShapeMotion::retarget`] gibi, ama geçişin yayı da değişir (Figma Hareket: açılış,
    /// kapanış ve kısa genişleme ayrı yaylardır). O anki konum ve hız korunur.
    pub fn retarget_with(&mut self, params: SpringParams, target: ShapeDip, now: Instant) {
        let dt = now.saturating_duration_since(self.anchor).as_secs_f64();
        let t = parts(&target);
        for (s, v) in self.springs.iter_mut().zip(t) {
            s.advance(dt);
            *s = Spring::with_velocity(params, s.value(), s.velocity(), v);
        }
        self.anchor = now;
    }

    /// `now` anındaki şekil (compositor'un gösterdiğiyle aynı eğri).
    pub fn current(&self, now: Instant) -> ShapeDip {
        let dt = now.saturating_duration_since(self.anchor).as_secs_f64();
        from_parts(std::array::from_fn(|i| self.springs[i].sample(dt).0))
    }

    pub fn target(&self) -> ShapeDip {
        from_parts(std::array::from_fn(|i| self.springs[i].target()))
    }

    /// Çapadan `dt` saniye sonraki şekil (cam katmanının anahtar kareleri için).
    pub(crate) fn at(&self, dt: f64) -> ShapeDip {
        from_parts(std::array::from_fn(|i| self.springs[i].sample(dt).0))
    }

    /// Çapadan kaç süre sonra bütün yaylar yerleşir.
    pub fn settle_after(&self) -> Duration {
        let n = self.segments().iter().map(Vec::len).max().unwrap_or(0);
        Duration::from_secs_f64(n as f64 * STEP)
    }

    /// Çapadan itibaren her yayın kübik parçaları (DIP).
    pub(crate) fn segments(&self) -> [Vec<CubicSegment>; N] {
        std::array::from_fn(|i| self.springs[i].cubic_segments(STEP, POS_EPS, VEL_EPS))
    }

    pub(crate) fn targets(&self) -> [f64; N] {
        std::array::from_fn(|i| self.springs[i].target())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed() -> ShapeDip {
        ShapeDip {
            rect: RectDip::new(115.0, 14.0, 190.0, 34.0),
            radii: Radii::new(17.0, 17.0),
        }
    }

    fn open() -> ShapeDip {
        ShapeDip {
            rect: RectDip::new(0.0, 14.0, 420.0, 168.0),
            radii: Radii::new(32.0, 32.0),
        }
    }

    #[test]
    fn at_rest_has_no_motion() {
        let t0 = Instant::now();
        let m = ShapeMotion::new(SpringParams::DEFAULT, closed(), t0);
        assert_eq!(m.settle_after(), Duration::ZERO);
        assert_eq!(m.current(t0), closed());
    }

    #[test]
    fn open_settles_within_a_second() {
        let t0 = Instant::now();
        let mut m = ShapeMotion::new(SpringParams::DEFAULT, closed(), t0);
        m.retarget(open(), t0);
        let d = m.settle_after();
        // 300/26/1: ζ ≈ 0,75; yerleşme ~0,4–0,6 s.
        assert!(
            d > Duration::from_millis(200) && d < Duration::from_secs(1),
            "{d:?}"
        );
        let end = m.current(t0 + d + Duration::from_millis(50));
        assert!((end.rect.w - 420.0).abs() < 0.5 && (end.rect.h - 168.0).abs() < 0.5);
        assert_eq!(m.target(), open());
    }

    #[test]
    fn retarget_mid_flight_is_continuous() {
        let t0 = Instant::now();
        let mut m = ShapeMotion::new(SpringParams::DEFAULT, closed(), t0);
        m.retarget(open(), t0);
        let mid = t0 + Duration::from_millis(120);
        let before = m.current(mid);
        m.retarget(closed(), mid);
        let after = m.current(mid);
        assert!((before.rect.w - after.rect.w).abs() < 1e-3);
        assert!(before.rect.w > 190.0 && before.rect.w < 420.0 + 40.0);
    }

    #[test]
    fn retarget_with_switches_spring_continuously() {
        // Belirgin biçimde sert bir yay daha çabuk oturur: `retarget_with` verilen yayı kullanır.
        let close = SpringParams {
            stiffness: 600.0,
            damping: 49.0,
            mass: 1.0,
        };
        let t0 = Instant::now();
        let mut a = ShapeMotion::new(SpringParams::DEFAULT, open(), t0);
        let mut b = a.clone();
        a.retarget(closed(), t0);
        b.retarget_with(close, closed(), t0);
        assert!(
            b.settle_after() < a.settle_after(),
            "{:?} {:?}",
            b.settle_after(),
            a.settle_after()
        );
        // Uçuş ortasında yay değişse de şekil sıçramaz.
        let mid = t0 + Duration::from_millis(100);
        let before = b.current(mid);
        b.retarget_with(SpringParams::DEFAULT, open(), mid);
        assert!((before.rect.w - b.current(mid).rect.w).abs() < 1e-3);
    }
}
