// SPDX-License-Identifier: LicenseRef-NotchGlow
//! macOS dok benzeri kademeli ikon büyütme ve yay animasyonu (`T-07`).

use ng_anim::{Spring, SpringParams};
use ng_theme::tokens;

const POS_EPS: f64 = 0.002;
const VEL_EPS: f64 = 0.01;

/// `tokens::spring`: akıcı ikon büyütme yay sabiti.
const DOCK_SPRING: SpringParams = SpringParams {
    stiffness: 300.0,
    damping: 26.0,
    mass: 1.0,
};

/// İmlecin `cursor_x` konumuna göre `center_x` noktasındaki ikonun hedef büyüme katsayısı (`1.0..=max_scale`).
pub fn target_scale(cursor_x: Option<f32>, center_x: f32, max_scale: f32, radius: f32) -> f32 {
    let Some(cx) = cursor_x else {
        return 1.0;
    };
    if radius <= 0.0 || max_scale <= 1.0 {
        return 1.0;
    }
    let dist = (cx - center_x).abs();
    if dist >= radius {
        return 1.0;
    }
    let factor = (1.0 + (std::f32::consts::PI * dist / radius).cos()) * 0.5;
    1.0 + (max_scale - 1.0) * factor
}

/// Varsayılan token'larla hedef ölçekler dizisi üretir (`tokens::dock`).
pub fn targets_for(cursor_x: Option<f32>, centers: &[f32]) -> Vec<f32> {
    centers
        .iter()
        .map(|&cx| {
            target_scale(
                cursor_x,
                cx,
                tokens::dock::MAX_SCALE,
                tokens::dock::INFLUENCE_RADIUS,
            )
        })
        .collect()
}

/// Dok öğeleri için yay kümesi; hareketsizken sıfır kare (`step` = `false`).
pub struct DockSprings {
    springs: Vec<Spring>,
}

impl Default for DockSprings {
    fn default() -> Self {
        Self::new()
    }
}

impl DockSprings {
    pub fn new() -> Self {
        Self {
            springs: Vec::new(),
        }
    }

    pub fn sync_len(&mut self, len: usize) {
        if self.springs.len() < len {
            let add = len - self.springs.len();
            for _ in 0..add {
                self.springs.push(Spring::new(DOCK_SPRING, 1.0, 1.0));
            }
        } else if self.springs.len() > len {
            self.springs.truncate(len);
        }
    }

    pub fn set_targets(&mut self, targets: &[f32], reduce_motion: bool) {
        self.sync_len(targets.len());
        for (spring, &target) in self.springs.iter_mut().zip(targets) {
            let t = f64::from(target);
            if reduce_motion {
                *spring = Spring::new(DOCK_SPRING, t, t);
            } else if (spring.target() - t).abs() > 0.001 {
                spring.set_target(t);
            }
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        let dt = f64::from(dt);
        for spring in &mut self.springs {
            if !spring.is_settled(POS_EPS, VEL_EPS) {
                let _ = spring.advance(dt);
                if !spring.is_settled(POS_EPS, VEL_EPS) {
                    moving = true;
                }
            }
        }
        moving
    }

    pub fn is_moving(&self) -> bool {
        self.springs.iter().any(|s| !s.is_settled(POS_EPS, VEL_EPS))
    }

    pub fn scales(&self) -> Vec<f32> {
        self.springs
            .iter()
            .map(|s| (s.value() as f32).clamp(1.0, tokens::dock::MAX_SCALE))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_magnification_peaks_under_cursor_and_decays_smoothly() {
        assert!((target_scale(None, 100.0, 1.6, 120.0) - 1.0).abs() < 1e-4);
        assert!((target_scale(Some(100.0), 100.0, 1.6, 120.0) - 1.6).abs() < 1e-4);
        let near = target_scale(Some(100.0), 140.0, 1.6, 120.0);
        let mid = target_scale(Some(100.0), 180.0, 1.6, 120.0);
        let far = target_scale(Some(100.0), 230.0, 1.6, 120.0);
        assert!(near > mid && mid > 1.0);
        assert!((far - 1.0).abs() < 1e-4);

        let mut springs = DockSprings::new();
        springs.set_targets(&[1.6, 1.25], false);
        assert!(springs.is_moving());
        for _ in 0..80 {
            let _ = springs.step(1.0 / 60.0);
        }
        let scales = springs.scales();
        assert!((scales[0] - 1.6).abs() < 0.02);
        assert!((scales[1] - 1.25).abs() < 0.02);
    }
}
