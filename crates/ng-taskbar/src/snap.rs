// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Pencere yerleşim şablonları (6 düzen: `2/2`, `2/1`, `3`, `1+2`, `4`, `1/2/1`) ve
//! küçük resim oran sığdırma matematiği (`T-05`, `T-18`).

use ng_platform::geom::RectPx;

/// Altı yerleşik pencere düzeni (`T-18`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapLayout {
    /// 2/2: iki eşit dikey yarı.
    HalfHalf,
    /// 2/1: sol üçte iki, sağ üçte bir.
    TwoThirdsOneThird,
    /// 3: üç eşit sütun.
    ThreeColumns,
    /// 1+2: sol yarı tam yükseklik, sağ yarı üst/alt çeyrek.
    LeftHalfTwoRight,
    /// 4: dört çeyrek ızgara.
    FourGrid,
    /// 1/2/1: yanlarda ince çubuklar (%25 + %25), ortada geniş odak (%50).
    CenterFocus,
}

impl SnapLayout {
    pub const ALL: [SnapLayout; 6] = [
        SnapLayout::HalfHalf,
        SnapLayout::TwoThirdsOneThird,
        SnapLayout::ThreeColumns,
        SnapLayout::LeftHalfTwoRight,
        SnapLayout::FourGrid,
        SnapLayout::CenterFocus,
    ];
}

/// Çalışma alanına göre `[0.0, 1.0]` aralığında normalize bölge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapZone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

const HALF_HALF: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 1.0,
    },
    SnapZone {
        x: 0.5,
        y: 0.0,
        w: 0.5,
        h: 1.0,
    },
];

const TWO_ONE: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 2.0 / 3.0,
        h: 1.0,
    },
    SnapZone {
        x: 2.0 / 3.0,
        y: 0.0,
        w: 1.0 / 3.0,
        h: 1.0,
    },
];

const THREE_COLS: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 1.0 / 3.0,
        h: 1.0,
    },
    SnapZone {
        x: 1.0 / 3.0,
        y: 0.0,
        w: 1.0 / 3.0,
        h: 1.0,
    },
    SnapZone {
        x: 2.0 / 3.0,
        y: 0.0,
        w: 1.0 / 3.0,
        h: 1.0,
    },
];

const ONE_PLUS_TWO: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 1.0,
    },
    SnapZone {
        x: 0.5,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    },
    SnapZone {
        x: 0.5,
        y: 0.5,
        w: 0.5,
        h: 0.5,
    },
];

const FOUR_GRID: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    },
    SnapZone {
        x: 0.5,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    },
    SnapZone {
        x: 0.0,
        y: 0.5,
        w: 0.5,
        h: 0.5,
    },
    SnapZone {
        x: 0.5,
        y: 0.5,
        w: 0.5,
        h: 0.5,
    },
];

const CENTER_FOCUS: &[SnapZone] = &[
    SnapZone {
        x: 0.0,
        y: 0.0,
        w: 0.25,
        h: 1.0,
    },
    SnapZone {
        x: 0.25,
        y: 0.0,
        w: 0.5,
        h: 1.0,
    },
    SnapZone {
        x: 0.75,
        y: 0.0,
        w: 0.25,
        h: 1.0,
    },
];

/// Verilen düzenin normalize bölgelerini döner (`T-18`).
pub fn zones(layout: SnapLayout) -> &'static [SnapZone] {
    match layout {
        SnapLayout::HalfHalf => HALF_HALF,
        SnapLayout::TwoThirdsOneThird => TWO_ONE,
        SnapLayout::ThreeColumns => THREE_COLS,
        SnapLayout::LeftHalfTwoRight => ONE_PLUS_TWO,
        SnapLayout::FourGrid => FOUR_GRID,
        SnapLayout::CenterFocus => CENTER_FOCUS,
    }
}

/// Normalize bölgeyi çalışma alanına göre fiziksel piksel dikdörtgenine çevirir (`T-18`).
pub fn zone_rect_px(work: RectPx, z: SnapZone) -> RectPx {
    let w = work.width() as f32;
    let h = work.height() as f32;
    let left = work.left + (z.x * w).round() as i32;
    let top = work.top + (z.y * h).round() as i32;
    let right = work.left + ((z.x + z.w) * w).round() as i32;
    let bottom = work.top + ((z.y + z.h) * h).round() as i32;
    RectPx::new(left, top, right.max(left + 1), bottom.max(top + 1))
}

/// DWM kaynak boyutunu en-boy oranını koruyarak `box_px` kutusunun ortasına sığdırır (`T-05`).
pub fn fit_thumbnail_rect(box_px: RectPx, src_w: u32, src_h: u32) -> RectPx {
    let bw = box_px.width().max(1);
    let bh = box_px.height().max(1);
    if src_w == 0 || src_h == 0 {
        return box_px;
    }
    let scale = (bw as f32 / src_w as f32).min(bh as f32 / src_h as f32);
    let dw = ((src_w as f32 * scale).round() as i32).clamp(1, bw);
    let dh = ((src_h as f32 * scale).round() as i32).clamp(1, bh);
    let left = box_px.left + (bw - dw) / 2;
    let top = box_px.top + (bh - dh) / 2;
    RectPx::new(left, top, left + dw, top + dh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_layouts_tile_unit_square_without_overlap() {
        let expected_counts = [2, 2, 3, 3, 4, 3];
        for (layout, count) in SnapLayout::ALL.into_iter().zip(expected_counts) {
            let zs = zones(layout);
            assert_eq!(zs.len(), count);
            let total_area: f32 = zs.iter().map(|z| z.w * z.h).sum();
            assert!((total_area - 1.0).abs() < 1e-4, "alan toplamı {layout:?}");
            for (i, a) in zs.iter().enumerate() {
                for b in &zs[i + 1..] {
                    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    assert!(ox <= 1e-4 || oy <= 1e-4, "çakışma {layout:?}");
                }
            }
        }
    }

    #[test]
    fn zone_rect_px_covers_work_area_accurately() {
        let work = RectPx::new(0, 0, 1920, 1020);
        let zs = zones(SnapLayout::TwoThirdsOneThird);
        let left = zone_rect_px(work, zs[0]);
        let right = zone_rect_px(work, zs[1]);
        assert_eq!(left.left, 0);
        assert_eq!(left.right, right.left);
        assert_eq!(right.right, 1920);
        assert_eq!(left.height(), 1020);
    }

    #[test]
    fn fit_thumbnail_rect_preserves_aspect_and_centers() {
        let box_px = RectPx::new(10, 20, 266, 156);
        let wide = fit_thumbnail_rect(box_px, 1920, 1080);
        assert!(wide.left >= 10 && wide.right <= 266);
        assert_eq!(wide.top, 20);
        assert_eq!(wide.bottom, 156);

        let tall = fit_thumbnail_rect(box_px, 600, 1200);
        assert_eq!(tall.height(), 136);
        assert_eq!(tall.width(), 68);
        assert_eq!(tall.left - 10, 266 - tall.right);
    }
}
