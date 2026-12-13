// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Analitik spring çözücü.
//!
//! Hareket denklemi, hedefe göre yer değiştirme `d = x - hedef` için:
//! `m·d'' + c·d' + k·d = 0`, ω₀ = √(k/m), ζ = c / (2√(km)).
//! Animasyon bir "çapa" durumundan (d₀, v₀) itibaren kapalı biçimde çözülür. Hedef
//! değişince o anki konum ve hız yeni çapa olur; böylece hareket kesintisiz sürer.

/// Yay parametreleri. Figma "Hareket" koleksiyonu: stiffness 300, damping 26, mass 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
}

impl SpringParams {
    /// Açılış yayı (Figma `spring/stiffness`, `spring/damping`): 260/30, ζ ≈ 0,93, görünür
    /// aşım yok (kullanıcı isteği 2026-11-29: "gidip gelmesin"; önceki 300/26 ζ ≈ 0,75).
    pub const DEFAULT: Self = Self {
        stiffness: 260.0,
        damping: 30.0,
        mass: 1.0,
    };

    /// Doğal açısal frekans ω₀ (rad/s).
    pub fn omega0(&self) -> f64 {
        (self.stiffness / self.mass).sqrt()
    }

    /// Sönüm oranı ζ.
    pub fn zeta(&self) -> f64 {
        self.damping / (2.0 * (self.stiffness * self.mass).sqrt())
    }
}

impl Default for SpringParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Çözümün biçimi; çapada bir kez hesaplanır.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    /// ζ < 1: d = e^(-ζω₀t)(A cos ω_d t + B sin ω_d t)
    Under { a: f64, b: f64, decay: f64, wd: f64 },
    /// ζ = 1: d = (A + B t) e^(-ω₀t)
    Critical { a: f64, b: f64, w0: f64 },
    /// ζ > 1: d = C₁ e^(r₁t) + C₂ e^(r₂t)
    Over { c1: f64, c2: f64, r1: f64, r2: f64 },
}

const CRITICAL_EPS: f64 = 1e-6;

fn solve(p: &SpringParams, d0: f64, v0: f64) -> Mode {
    let w0 = p.omega0();
    let z = p.zeta();
    if (z - 1.0).abs() < CRITICAL_EPS {
        Mode::Critical {
            a: d0,
            b: v0 + w0 * d0,
            w0,
        }
    } else if z < 1.0 {
        let wd = w0 * (1.0 - z * z).sqrt();
        let decay = z * w0;
        Mode::Under {
            a: d0,
            b: (v0 + decay * d0) / wd,
            decay,
            wd,
        }
    } else {
        let s = (z * z - 1.0).sqrt();
        let r1 = -w0 * (z - s);
        let r2 = -w0 * (z + s);
        let c2 = (v0 - r1 * d0) / (r2 - r1);
        Mode::Over {
            c1: d0 - c2,
            c2,
            r1,
            r2,
        }
    }
}

/// (yer değiştirme, hız) — çapadan `t` saniye sonra.
fn eval(m: &Mode, t: f64) -> (f64, f64) {
    match *m {
        Mode::Under { a, b, decay, wd } => {
            let e = (-decay * t).exp();
            let (s, c) = (wd * t).sin_cos();
            let d = e * (a * c + b * s);
            let v = e * ((-decay * a + wd * b) * c + (-decay * b - wd * a) * s);
            (d, v)
        }
        Mode::Critical { a, b, w0 } => {
            let e = (-w0 * t).exp();
            ((a + b * t) * e, (b - w0 * (a + b * t)) * e)
        }
        Mode::Over { c1, c2, r1, r2 } => {
            let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
            (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        }
    }
}

/// `IDCompositionAnimation::AddCubic` parçası: `begin` anından itibaren
/// `value(s) = constant + linear·s + quadratic·s² + cubic·s³` (s = t - begin, saniye).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicSegment {
    pub begin: f64,
    pub constant: f64,
    pub linear: f64,
    pub quadratic: f64,
    pub cubic: f64,
}

impl CubicSegment {
    pub fn value_at(&self, t: f64) -> f64 {
        let s = t - self.begin;
        self.constant + s * (self.linear + s * (self.quadratic + s * self.cubic))
    }
}

/// Tek boyutlu yay animasyonu.
#[derive(Debug, Clone, PartialEq)]
pub struct Spring {
    params: SpringParams,
    target: f64,
    elapsed: f64,
    mode: Mode,
}

impl Spring {
    /// `value` konumunda, hareketsiz, hedefi `target` olan bir yay.
    pub fn new(params: SpringParams, value: f64, target: f64) -> Self {
        Self::with_velocity(params, value, 0.0, target)
    }

    pub fn with_velocity(params: SpringParams, value: f64, velocity: f64, target: f64) -> Self {
        Self {
            params,
            target,
            elapsed: 0.0,
            mode: solve(&params, value - target, velocity),
        }
    }

    pub fn params(&self) -> SpringParams {
        self.params
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    /// Çapadan bu yana geçen süre (s).
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Çapadan `t` saniye sonraki (konum, hız). Durumu değiştirmez.
    pub fn sample(&self, t: f64) -> (f64, f64) {
        let (d, v) = eval(&self.mode, t);
        (self.target + d, v)
    }

    pub fn value(&self) -> f64 {
        self.sample(self.elapsed).0
    }

    pub fn velocity(&self) -> f64 {
        self.sample(self.elapsed).1
    }

    /// Zamanı `dt` saniye ilerletir ve yeni konumu döner. Analitik olduğu için `dt`
    /// büyüklüğünden bağımsız olarak doğrudur.
    pub fn advance(&mut self, dt: f64) -> f64 {
        self.elapsed += dt.max(0.0);
        self.value()
    }

    /// Hedefi animasyon ortasında değiştirir; o anki konum ve hız korunur.
    pub fn set_target(&mut self, target: f64) {
        let (x, v) = self.sample(self.elapsed);
        *self = Self::with_velocity(self.params, x, v, target);
    }

    /// Yay yerleşti mi? `true` olunca kare üretimi durdurulur (N-03).
    pub fn is_settled(&self, pos_eps: f64, vel_eps: f64) -> bool {
        let (x, v) = self.sample(self.elapsed);
        (x - self.target).abs() <= pos_eps && v.abs() <= vel_eps
    }

    /// O anki durumdan yerleşene kadar olan hareketi `step` saniyelik kübik Hermite
    /// parçalarına böler (DirectComposition `AddCubic` + son değerde `End`).
    /// Dönen parçaların `begin` değerleri o andan itibaren ölçülür.
    pub fn cubic_segments(&self, step: f64, pos_eps: f64, vel_eps: f64) -> Vec<CubicSegment> {
        const MAX_SECONDS: f64 = 10.0;
        let h = step.max(1e-3);
        let mut out = Vec::new();
        let mut t = 0.0;
        let (mut x0, mut v0) = self.sample(self.elapsed);
        while t < MAX_SECONDS {
            if (x0 - self.target).abs() <= pos_eps && v0.abs() <= vel_eps {
                break;
            }
            let (x1, v1) = self.sample(self.elapsed + t + h);
            let q = (3.0 * (x1 - x0) / h - 2.0 * v0 - v1) / h;
            let c = (2.0 * (x0 - x1) / h + v0 + v1) / (h * h);
            out.push(CubicSegment {
                begin: t,
                constant: x0,
                linear: v0,
                quadratic: q,
                cubic: c,
            });
            t += h;
            (x0, v0) = (x1, v1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Çözücü doğrulaması için sabit referans: Figma 09'un ilk yayı (300/26), spike 01'de
    /// Figma kesitleriyle karşılaştırıldı. Ürün varsayılanından bağımsızdır.
    const P: SpringParams = SpringParams {
        stiffness: 300.0,
        damping: 26.0,
        mass: 1.0,
    };

    /// 0 → 1 basamak yanıtını ince adımla tarar.
    fn step_response() -> (Spring, Vec<(f64, f64, f64)>) {
        let s = Spring::new(P, 0.0, 1.0);
        let dt = 1e-5;
        let pts = (0..=200_000)
            .map(|i| {
                let t = i as f64 * dt;
                let (x, v) = s.sample(t);
                (t, x, v)
            })
            .collect();
        (s, pts)
    }

    fn settle_time(pts: &[(f64, f64, f64)], band: f64) -> f64 {
        pts.iter()
            .filter(|(_, x, _)| (x - 1.0).abs() > band)
            .map(|(t, _, _)| *t)
            .fold(0.0, f64::max)
    }

    #[test]
    fn reference_params() {
        assert!((P.omega0() - 17.3205).abs() < 1e-3);
        assert!((P.zeta() - 0.75056).abs() < 1e-4);
    }

    #[test]
    fn overshoot_is_2_82_percent() {
        let (_, pts) = step_response();
        let peak = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let overshoot = (peak - 1.0) * 100.0;
        assert!((overshoot - 2.82).abs() < 0.05, "aşma = %{overshoot:.4}");
    }

    #[test]
    fn peak_time_is_0_274s() {
        let (_, pts) = step_response();
        let (t_peak, _, _) = pts
            .iter()
            .copied()
            .fold((0.0, f64::MIN, 0.0), |a, p| if p.1 > a.1 { p } else { a });
        assert!((t_peak - 0.274).abs() < 0.005, "tepe = {t_peak:.4} s");
    }

    #[test]
    fn settles_into_2_percent_band_at_0_331s() {
        let (_, pts) = step_response();
        let ts = settle_time(&pts, 0.02);
        assert!((ts - 0.331).abs() < 0.01, "yerleşme %2 = {ts:.4} s");
    }

    #[test]
    fn settles_into_0_1_percent_band_at_0_462s() {
        let (_, pts) = step_response();
        let ts = settle_time(&pts, 0.001);
        assert!((ts - 0.462).abs() < 0.01, "yerleşme %0,1 = {ts:.4} s");
    }

    #[test]
    fn energy_never_increases() {
        let (_, pts) = step_response();
        let energy = |x: f64, v: f64| 0.5 * P.mass * v * v + 0.5 * P.stiffness * (x - 1.0).powi(2);
        let mut prev = f64::MAX;
        for &(_, x, v) in &pts {
            let e = energy(x, v);
            assert!(e <= prev + 1e-12, "enerji arttı: {prev} → {e}");
            prev = e;
        }
    }

    #[test]
    fn large_steps_are_exact_and_stable() {
        let mut coarse = Spring::new(P, 0.0, 1.0);
        let fine = Spring::new(P, 0.0, 1.0);
        for i in 1..=20 {
            let x = coarse.advance(0.1);
            let (expect, _) = fine.sample(i as f64 * 0.1);
            assert!((x - expect).abs() < 1e-12);
            assert!(x.is_finite() && x.abs() < 2.0);
        }
        assert!(coarse.is_settled(1e-3, 1e-2));
    }

    #[test]
    fn retarget_preserves_position_and_velocity() {
        let mut s = Spring::new(P, 0.0, 1.0);
        s.advance(0.1);
        let (x, v) = (s.value(), s.velocity());
        s.set_target(-0.5);
        assert!((s.value() - x).abs() < 1e-12);
        assert!((s.velocity() - v).abs() < 1e-9);
        assert_eq!(s.target(), -0.5);
        s.advance(5.0);
        assert!(s.is_settled(1e-6, 1e-6));
    }

    #[test]
    fn critical_and_over_damped_do_not_overshoot() {
        for damping in [2.0 * 300f64.sqrt(), 60.0] {
            let p = SpringParams { damping, ..P };
            let s = Spring::new(p, 0.0, 1.0);
            for i in 0..2_000 {
                let (x, _) = s.sample(i as f64 * 1e-3);
                assert!(x <= 1.0 + 1e-9, "ζ={} aştı: {x}", p.zeta());
            }
            assert!((s.sample(3.0).0 - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn velocity_matches_numeric_derivative() {
        for damping in [10.0, 26.0, 2.0 * 300f64.sqrt(), 60.0] {
            let p = SpringParams { damping, ..P };
            let s = Spring::with_velocity(p, 0.3, -2.0, 1.0);
            let h = 1e-6;
            for t in [0.0, 0.05, 0.2, 0.5] {
                let num = (s.sample(t + h).0 - s.sample(t).0) / h;
                assert!((num - s.sample(t).1).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn cubic_segments_track_exact_curve() {
        let s = Spring::new(P, 190.0, 420.0); // kapalı → açık genişlik (px)
        let segs = s.cubic_segments(1.0 / 60.0, 0.25, 1.0);
        assert!(!segs.is_empty() && segs.len() < 60);
        for w in segs.windows(2) {
            let mid = (w[0].begin + w[1].begin) / 2.0;
            let err = (w[0].value_at(mid) - s.sample(mid).0).abs();
            assert!(err < 0.05, "kübik hata {err} px @ {mid}");
        }
        let last = segs.last().unwrap();
        let end = last.value_at(last.begin + 1.0 / 60.0);
        assert!((end - 420.0).abs() < 0.5);
    }
}
