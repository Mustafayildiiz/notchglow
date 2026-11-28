// SPDX-License-Identifier: MIT
//! Fiziksel piksel geometrisi (N-06). DIP → piksel dönüşümü çağıranın işidir.

/// Fiziksel piksel dikdörtgeni; `right` ve `bottom` dahil değildir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectPx {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Pencere bölgesi şekli (pencereye göre koordinatlar, piksel). Üst ve alt köşe
/// yarıçapları ayrıdır: notch şekli üstte düz, altta yuvarlaktır (V-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionShape {
    pub rect: RectPx,
    pub radius_top: i32,
    pub radius_bottom: i32,
}
