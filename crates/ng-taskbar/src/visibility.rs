// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar görünürlük kuralları (`T-10`, `N-07`).

use ng_core::config::Visibility;
use ng_platform::geom::RectPx;

/// Tam ekranda gizlenir (`N-07`); Sabit her zaman görünür; Göz atma yalnıza alt kenarda;
/// Akıllı altta pencere yaklaşmadıkça görünür.
pub fn decide(
    mode: Visibility,
    fullscreen: bool,
    covered_bottom: bool,
    peeking: bool,
    pointer_in: bool,
) -> bool {
    if fullscreen {
        return false;
    }
    match mode {
        Visibility::Fixed => true,
        Visibility::Peek => peeking || pointer_in,
        Visibility::Smart => !covered_bottom || peeking || pointer_in,
    }
}

/// Ön plan penceresi monitörün alt `reserve_px` şeridine iniyor mu (`T-10`).
pub fn bottom_covered(mon: RectPx, fg_rect: Option<RectPx>, reserve_px: i32) -> bool {
    let Some(fg) = fg_rect else {
        return false;
    };
    let horiz = fg.right > mon.left && fg.left < mon.right;
    horiz && fg.bottom >= mon.bottom - reserve_px.max(1) && fg.top < mon.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_respects_fullscreen_smart_peek_and_fixed() {
        assert!(!decide(Visibility::Fixed, true, false, true, true));
        assert!(decide(Visibility::Fixed, false, true, false, false));
        assert!(!decide(Visibility::Peek, false, false, false, false));
        assert!(decide(Visibility::Peek, false, true, true, false));
        assert!(decide(Visibility::Smart, false, false, false, false));
        assert!(!decide(Visibility::Smart, false, true, false, false));
        assert!(decide(Visibility::Smart, false, true, false, true));

        let mon = RectPx::new(0, 0, 1920, 1080);
        assert!(bottom_covered(mon, Some(RectPx::new(0, 0, 1920, 1080)), 64));
        assert!(!bottom_covered(mon, Some(RectPx::new(0, 0, 1920, 900)), 64));
        assert!(!bottom_covered(
            mon,
            Some(RectPx::new(1920, 0, 3840, 1080)),
            64
        ));
    }
}
