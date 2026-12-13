// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Albüm kapağının baskın rengi (X-01). Kapak arka plan iş parçacığında çözüldükten hemen
//! sonra, aynı iş parçacığında hesaplanır; UI iş parçacığı yalnızca sonucu kullanır.
//!
//! Yöntem: seyrek örnekleme, ton (hue) kovalarına doygunluk × parlaklık ağırlığıyla
//! oylama; kazanan kovanın ağırlıklı ortalaması. Gri, çok koyu ve saydam pikseller oy
//! vermez: parıltı renksiz kapakta gösterilmez.

/// Örneklenecek en fazla piksel (128×128 kapakta her piksel; daha büyükte atlamalı).
const MAX_SAMPLES: usize = 16_384;
/// Bu alfanın altındaki pikseller sayılmaz (önceden çarpılmış değerler güvenilmez).
const MIN_ALPHA: u8 = 128;
/// Renk sayılması için en az doygunluk ve parlaklık.
const MIN_SATURATION: f32 = 0.12;
const MIN_VALUE: f32 = 0.15;
/// Kazanan kova örneklerin en az bu kadarını (ağırlıkça değil, sayıca) almalı.
const MIN_SHARE: f32 = 0.02;
const BINS: usize = 12;

/// PBGRA (önceden çarpılmış BGRA, satır adımı = genişlik × 4) piksellerden baskın renk:
/// sRGB RGBA 0–1 (`ng_theme::Color` ile aynı uzay), alfa 1. Renk yoksa `None`.
pub fn dominant(pixels: &[u8], width: u32, height: u32) -> Option<[f32; 4]> {
    let n = (width as usize) * (height as usize);
    if n == 0 || pixels.len() < n * 4 {
        return None;
    }
    let step = n.div_ceil(MAX_SAMPLES).max(1);
    let mut weight = [0f32; BINS];
    let mut count = [0u32; BINS];
    let mut sum = [[0f32; 3]; BINS];
    let mut samples = 0u32;
    for i in (0..n).step_by(step) {
        let px = &pixels[i * 4..i * 4 + 4];
        let a = px[3];
        if a < MIN_ALPHA {
            continue;
        }
        samples += 1;
        // Çarpımı geri al.
        let k = 1.0 / f32::from(a);
        let (b, g, r) = (
            (f32::from(px[0]) * k).min(1.0),
            (f32::from(px[1]) * k).min(1.0),
            (f32::from(px[2]) * k).min(1.0),
        );
        let (h, s, v) = hsv(r, g, b);
        if s < MIN_SATURATION || v < MIN_VALUE {
            continue;
        }
        let bin = ((h * BINS as f32) as usize).min(BINS - 1);
        let w = s * v;
        weight[bin] += w;
        count[bin] += 1;
        sum[bin][0] += r * w;
        sum[bin][1] += g * w;
        sum[bin][2] += b * w;
    }
    let (best, &w) = weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    if samples == 0 || w <= 0.0 || (count[best] as f32) < MIN_SHARE * samples as f32 {
        return None;
    }
    let s = sum[best];
    Some([s[0] / w, s[1] / w, s[2] / w, 1.0])
}

/// RGB (0–1) → (ton 0–1, doygunluk, parlaklık).
fn hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max > 0.0 { d / max } else { 0.0 };
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Düz renkli (alfa 255) PBGRA görsel; `split` kadarı `a`, kalanı `b`.
    fn image(n: usize, split: usize, a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
        (0..n)
            .flat_map(|i| {
                let [r, g, bl] = if i < split { a } else { b };
                [bl, g, r, 255]
            })
            .collect()
    }

    fn close(c: [f32; 4], rgb: [f32; 3]) -> bool {
        (0..3).all(|i| (c[i] - rgb[i]).abs() < 0.02)
    }

    #[test]
    fn solid_color_is_dominant() {
        let px = image(64 * 64, 64 * 64, [200, 40, 120], [0, 0, 0]);
        let c = dominant(&px, 64, 64).unwrap();
        assert!(
            close(c, [200.0 / 255.0, 40.0 / 255.0, 120.0 / 255.0]),
            "{c:?}"
        );
        assert_eq!(c[3], 1.0);
    }

    #[test]
    fn gray_or_dark_cover_has_no_glow() {
        let gray = image(32 * 32, 32 * 32, [128, 128, 128], [0, 0, 0]);
        assert_eq!(dominant(&gray, 32, 32), None);
        let dark = image(32 * 32, 32 * 32, [20, 10, 30], [0, 0, 0]);
        assert_eq!(dominant(&dark, 32, 32), None);
    }

    #[test]
    fn muted_cover_still_has_a_color() {
        // Az doygun (S ≈ 0,2) soluk mavi-gri kapak: eski eşikler (0,25) renk bulamıyordu
        // (kullanıcı denemesi 2026-11-29: dalga hep varsayılan mavideydi).
        let px = image(32 * 32, 32 * 32, [140, 160, 175], [0, 0, 0]);
        let c = dominant(&px, 32, 32).expect("soluk renk de renktir");
        assert!(c[2] > c[0], "{c:?}");
    }

    #[test]
    fn majority_hue_wins() {
        // %70 mavi, %30 kırmızı.
        let n = 100 * 100;
        let px = image(n, n * 7 / 10, [30, 60, 220], [220, 30, 30]);
        let c = dominant(&px, 100, 100).unwrap();
        assert!(c[2] > c[0], "mavi kazanmalı: {c:?}");
    }

    #[test]
    fn premultiplied_pixels_are_unpremultiplied_and_transparent_skipped() {
        // Yarı saydam saf kırmızı: PBGRA (0, 0, 128, 128) → çarpımı geri alınca (1, 0, 0).
        let half: Vec<u8> = (0..16 * 16).flat_map(|_| [0u8, 0, 128, 128]).collect();
        let c = dominant(&half, 16, 16).unwrap();
        assert!(close(c, [1.0, 0.0, 0.0]), "{c:?}");
        let clear: Vec<u8> = vec![0; 16 * 16 * 4];
        assert_eq!(dominant(&clear, 16, 16), None);
    }

    #[test]
    fn bad_sizes_are_rejected() {
        assert_eq!(dominant(&[], 0, 0), None);
        assert_eq!(dominant(&[0; 8], 4, 4), None);
    }
}
