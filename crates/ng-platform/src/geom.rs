// SPDX-License-Identifier: LicenseRef-NotchGlow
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

    /// `o` tamamen bu dikdörtgenin içinde mi (kenarlar dahil).
    pub const fn contains(&self, o: &RectPx) -> bool {
        self.left <= o.left && self.top <= o.top && self.right >= o.right && self.bottom >= o.bottom
    }

    /// İki dikdörtgen kesişiyor mu (boş alanlı kesişim sayılmaz).
    pub const fn intersects(&self, o: &RectPx) -> bool {
        self.left < o.right && o.left < self.right && self.top < o.bottom && o.top < self.bottom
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersects_excludes_touching_edges() {
        let a = RectPx::new(0, 0, 100, 40);
        assert!(a.intersects(&RectPx::new(50, 30, 200, 300)));
        assert!(
            !a.intersects(&RectPx::new(100, 0, 200, 40)),
            "yalnızca kenar teması"
        );
        assert!(!a.intersects(&RectPx::new(0, 40, 100, 80)));
        // Ekranı kaplayan pencere notch'u örter.
        assert!(a.intersects(&RectPx::new(-8, -8, 1928, 1048)));
    }

    #[test]
    fn contains_tells_fullscreen_from_maximized() {
        let monitor = RectPx::new(0, 0, 1920, 1080);
        // Tam ekran pencere monitörü kaplar; ekranı kaplayan pencere çalışma alanında kalır.
        assert!(RectPx::new(0, 0, 1920, 1080).contains(&monitor));
        assert!(!RectPx::new(0, 0, 1920, 1032).contains(&monitor));
        assert!(RectPx::new(-1, -1, 1921, 1081).contains(&monitor));
    }
}
