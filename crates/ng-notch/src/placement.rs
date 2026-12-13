// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Monitör modu (N-05) ve açılış ekranı (N-11).

use ng_core::ModuleId;
use ng_core::config::{MonitorMode, OpenScreen};
use ng_platform::monitor::MonitorInfo;

/// Ana monitör: sanal masaüstünde sol üst köşesi (0, 0) olan monitördür.
pub fn primary_index(monitors: &[MonitorInfo]) -> Option<usize> {
    monitors
        .iter()
        .position(|m| m.rect.left == 0 && m.rect.top == 0)
        .or(if monitors.is_empty() { None } else { Some(0) })
}

/// Notch hangi monitörlerde olacak (dizinler). `active`: ön plandaki pencerenin
/// monitörü (bilinmiyorsa ana monitör). `fixed`: Sabit modda seçilen ekranın aygıt adı
/// (boş veya bağlı değilse ana monitör).
pub fn monitors_for(
    mode: MonitorMode,
    monitors: &[MonitorInfo],
    active: Option<usize>,
    fixed: &str,
) -> Vec<usize> {
    let primary = primary_index(monitors);
    match mode {
        MonitorMode::Fixed => monitors
            .iter()
            .position(|m| !fixed.is_empty() && m.device_name().eq_ignore_ascii_case(fixed))
            .or(primary)
            .into_iter()
            .collect(),
        MonitorMode::Active => active
            .filter(|i| *i < monitors.len())
            .or(primary)
            .into_iter()
            .collect(),
        MonitorMode::Each => (0..monitors.len()).collect(),
    }
}

/// Notch açılınca gösterilecek modül (N-11).
///
/// - Akıllı: o an öncelik sırasıyla seçilen ana öğe, yoksa son açılan.
/// - Son açılan: hâlâ sunuluyorsa son açılan, değilse Akıllı.
/// - Sabit modül: o modül sunuluyorsa o, değilse Akıllı.
pub fn open_screen(
    mode: OpenScreen,
    fixed: &str,
    selected: Option<ModuleId>,
    last: Option<ModuleId>,
    available: &[ModuleId],
) -> Option<ModuleId> {
    let has = |m: &ModuleId| available.contains(m);
    let smart = selected.or(last.filter(has));
    match mode {
        OpenScreen::Smart => smart,
        OpenScreen::Last => last.filter(has).or(smart),
        OpenScreen::Fixed => available.iter().copied().find(|m| *m == fixed).or(smart),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_platform::geom::RectPx;

    fn m(left: i32, top: i32) -> MonitorInfo {
        let r = RectPx::new(left, top, left + 1920, top + 1080);
        let mut device = [0u16; 32];
        let name: Vec<u16> = format!(r"\\.\DISPLAY{}", left / 1920 + 2)
            .encode_utf16()
            .collect();
        device[..name.len()].copy_from_slice(&name);
        MonitorInfo {
            rect: r,
            work: r,
            dpi: 96,
            device,
        }
    }

    #[test]
    fn primary_is_origin_monitor() {
        // Ana monitör listede ilk olmak zorunda değil; ikincil solda olabilir.
        let mons = [m(-1920, 0), m(0, 0), m(1920, -200)];
        assert_eq!(primary_index(&mons), Some(1));
        assert_eq!(primary_index(&[]), None);
    }

    #[test]
    fn modes() {
        let mons = [m(-1920, 0), m(0, 0), m(1920, 0)];
        // Aygıt adları: -1920 → DISPLAY1, 0 → DISPLAY2, 1920 → DISPLAY3.
        assert_eq!(monitors_for(MonitorMode::Fixed, &mons, Some(2), ""), [1]);
        assert_eq!(
            monitors_for(MonitorMode::Fixed, &mons, None, r"\\.\DISPLAY3"),
            [2]
        );
        assert_eq!(
            monitors_for(MonitorMode::Fixed, &mons, None, r"\\.\display1"),
            [0]
        );
        assert_eq!(
            monitors_for(MonitorMode::Fixed, &mons, None, r"\\.\DISPLAY9"),
            [1]
        );
        assert_eq!(monitors_for(MonitorMode::Active, &mons, Some(2), ""), [2]);
        assert_eq!(monitors_for(MonitorMode::Active, &mons, None, ""), [1]);
        assert_eq!(monitors_for(MonitorMode::Active, &mons, Some(9), ""), [1]);
        assert_eq!(monitors_for(MonitorMode::Each, &mons, None, ""), [0, 1, 2]);
        assert!(monitors_for(MonitorMode::Each, &[], None, "").is_empty());
    }

    #[test]
    fn open_screen_modes() {
        let avail = ["media", "pomodoro"];
        // Akıllı: seçilen ana öğe; yoksa hâlâ sunulan son açılan.
        assert_eq!(
            open_screen(
                OpenScreen::Smart,
                "media",
                Some("pomodoro"),
                Some("media"),
                &avail
            ),
            Some("pomodoro")
        );
        assert_eq!(
            open_screen(OpenScreen::Smart, "media", None, Some("media"), &avail),
            Some("media")
        );
        assert_eq!(
            open_screen(OpenScreen::Smart, "media", None, Some("agent"), &avail),
            None
        );
        // Son açılan.
        assert_eq!(
            open_screen(
                OpenScreen::Last,
                "media",
                Some("pomodoro"),
                Some("media"),
                &avail
            ),
            Some("media")
        );
        assert_eq!(
            open_screen(
                OpenScreen::Last,
                "media",
                Some("pomodoro"),
                Some("agent"),
                &avail
            ),
            Some("pomodoro")
        );
        // Sabit modül.
        assert_eq!(
            open_screen(OpenScreen::Fixed, "media", Some("pomodoro"), None, &avail),
            Some("media")
        );
        assert_eq!(
            open_screen(
                OpenScreen::Fixed,
                "calendar",
                Some("pomodoro"),
                None,
                &avail
            ),
            Some("pomodoro")
        );
    }
}
