// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Odak modunun saf kuralları (F-03, F-04, F-05): beyaz listedeki pencerelerin delikleri,
//! karartma geçişinin eğrisi ve Pomodoro'ya göre otomatik açma/kapama.

use std::time::Duration;

use ng_core::i18n::I18n;
use ng_core::{ModuleId, PomodoroDetail, PomodoroPhase};
use ng_platform::desktop::Window;
use ng_platform::geom::RectPx;

/// Kısa genişlemedeki öğenin kimliği.
pub(crate) const ID: ModuleId = "focus";

/// Odak modunun metinleri (F-06). Pomodoro panelindeki düğmeninkiler
/// [`crate::pomodoro::Texts`]'tedir.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub name: String,
    /// Tepsi menüsünde açıkken sağdaki değer.
    pub menu_on: String,
    pub toast_on: String,
    pub toast_off: String,
}

impl Texts {
    pub(crate) fn from_i18n(i: &I18n) -> Self {
        Self {
            name: i.t("focus-name"),
            menu_on: i.t("focus-menu-on"),
            toast_on: i.t("focus-toast-on"),
            toast_off: i.t("focus-toast-off"),
        }
    }
}

/// Karartmanın belirme, sönme ve pencere değiştirme süresi (F-04).
pub const FADE: Duration = Duration::from_millis(240);
/// Çapraz geçiş eğrisinin parça sayısı.
const STEPS: u32 = 4;

/// Süreç adı beyaz listede mi. Girdiler küçük harftir; `.exe` yazılmayabilir.
pub fn allowed(exe: &str, allow: &[String]) -> bool {
    !exe.is_empty()
        && allow
            .iter()
            .any(|a| a == exe || exe.strip_suffix(".exe") == Some(a.as_str()))
}

/// `a`dan `b` çıkarılınca kalan parçalar (en çok dört).
fn subtract(a: RectPx, b: RectPx) -> Vec<RectPx> {
    if !a.intersects(&b) {
        return vec![a];
    }
    let (top, bottom) = (a.top.max(b.top), a.bottom.min(b.bottom));
    [
        RectPx::new(a.left, a.top, a.right, b.top),
        RectPx::new(a.left, b.bottom, a.right, a.bottom),
        RectPx::new(a.left, top, b.left, bottom),
        RectPx::new(b.right, top, a.right, bottom),
    ]
    .into_iter()
    .filter(|r| r.width() > 0 && r.height() > 0)
    .collect()
}

/// `monitor` karartmasının delikleri, monitöre göre koordinatlarla (F-03): beyaz listedeki
/// her pencerenin, üstünde duran listede olmayan pencerelerin örtmediği kısmı. `stack`
/// karartmanın altındaki pencerelerdir, üstten alta.
pub fn holes(stack: &[Window], allow: &[String], monitor: RectPx) -> Vec<RectPx> {
    let mut covers: Vec<RectPx> = Vec::new();
    let mut out = Vec::new();
    for w in stack {
        if !allowed(&w.exe, allow) {
            covers.push(w.rect);
            continue;
        }
        let Some(r) = clip(w.rect, monitor) else {
            continue;
        };
        let mut pieces = vec![r];
        for c in &covers {
            pieces = pieces.into_iter().flat_map(|p| subtract(p, *c)).collect();
        }
        out.extend(pieces.into_iter().map(|p| local(p, monitor)));
    }
    out
}

/// Altına yerleşilemeyen aktif pencerenin delikleri, monitöre göre (F-01): karartma o
/// durumda pencerenin üstünde durur.
pub fn window_holes(frames: &[RectPx], monitor: RectPx) -> Vec<RectPx> {
    frames
        .iter()
        .filter_map(|r| clip(*r, monitor))
        .map(|r| local(r, monitor))
        .collect()
}

fn clip(r: RectPx, monitor: RectPx) -> Option<RectPx> {
    let r = RectPx::new(
        r.left.max(monitor.left),
        r.top.max(monitor.top),
        r.right.min(monitor.right),
        r.bottom.min(monitor.bottom),
    );
    (r.width() > 0 && r.height() > 0).then_some(r)
}

fn local(r: RectPx, monitor: RectPx) -> RectPx {
    RectPx::new(
        r.left - monitor.left,
        r.top - monitor.top,
        r.right - monitor.left,
        r.bottom - monitor.top,
    )
}

fn secs(t: f32) -> f64 {
    FADE.as_secs_f64() * f64::from(t)
}

/// Beliren karartma: `(saniye, opaklık)`.
pub fn fade_in() -> Vec<(f64, f32)> {
    vec![(0.0, 0.0), (secs(1.0), 1.0)]
}

/// Karşılığı olmadan sönen karartma (odak kapanırken). `from`: o anki opaklık.
pub fn fade_out(from: f32) -> Vec<(f64, f32)> {
    vec![(0.0, from), (secs(1.0), 0.0)]
}

/// Yenisi belirirken sönen karartma (F-04). İki katman üst üste olduğu için doğrusal
/// sönme ortada ekranı aydınlatır; bu eğri toplam karanlığı sabit tutar:
/// `o = (1 − t) / (1 − α·t)`. `alpha`: karartma renginin alfası.
pub fn cross_out(alpha: f32, from: f32) -> Vec<(f64, f32)> {
    (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let o = if i == STEPS {
                0.0
            } else {
                (1.0 - t) / (1.0 - alpha.clamp(0.0, 0.99) * t)
            };
            (secs(t), (from * o).clamp(0.0, 1.0))
        })
        .collect()
}

/// Pomodoro'nun odak modunu ilgilendiren hali.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// Seans yok ya da devam sorusu bekliyor.
    #[default]
    Idle,
    /// Seans numarasıyla odak evresi; duraklatma evreyi değiştirmez.
    Focus(u8),
    Break,
}

impl Stage {
    pub fn of(detail: Option<PomodoroDetail>) -> Self {
        match detail {
            Some(PomodoroDetail::Session {
                phase: PomodoroPhase::Focus,
                session,
                ..
            }) => Stage::Focus(session),
            Some(PomodoroDetail::Session { .. }) => Stage::Break,
            _ => Stage::Idle,
        }
    }
}

/// F-05: odak evresi başlayınca aç, molada kapat.
#[derive(Debug, Clone, Copy, Default)]
pub struct Auto {
    stage: Stage,
    /// Açık olan odak modunu Pomodoro açtı.
    opened: bool,
}

impl Auto {
    /// Evre bildirimi. `on`: odak modu şu an açık mı; `enabled`: otomatik geçiş seçili mi.
    /// Dönüş: yapılacak değişiklik.
    pub fn stage(&mut self, stage: Stage, on: bool, enabled: bool) -> Option<bool> {
        if stage == self.stage {
            return None;
        }
        self.stage = stage;
        if !enabled {
            self.opened = false;
            return None;
        }
        match stage {
            Stage::Focus(_) if !on => {
                self.opened = true;
                Some(true)
            }
            Stage::Break if on => {
                self.opened = false;
                Some(false)
            }
            // Sıfırlama ya da seans sonu elle açılanı kapatmaz.
            Stage::Idle if on && self.opened => {
                self.opened = false;
                Some(false)
            }
            _ => None,
        }
    }

    /// Kullanıcı elle açtı ya da kapattı.
    pub fn manual(&mut self) {
        self.opened = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(exe: &str, rect: RectPx) -> Window {
        Window {
            rect,
            pid: 1,
            exe: exe.into(),
        }
    }

    fn area(r: &[RectPx]) -> i64 {
        r.iter()
            .map(|r| i64::from(r.width()) * i64::from(r.height()))
            .sum()
    }

    #[test]
    fn covered_window_holes_are_clipped_to_the_monitor() {
        let monitor = RectPx::new(1920, 0, 3840, 1080);
        let frames = [
            RectPx::new(1800, 100, 2020, 300),
            RectPx::new(0, 0, 400, 400),
        ];
        assert_eq!(
            window_holes(&frames, monitor),
            vec![RectPx::new(0, 100, 100, 300)]
        );
    }

    #[test]
    fn allow_list_matches_with_or_without_extension() {
        let allow = vec!["code.exe".to_string(), "spotify".to_string()];
        assert!(allowed("code.exe", &allow));
        assert!(allowed("spotify.exe", &allow));
        assert!(!allowed("chrome.exe", &allow));
        assert!(!allowed("", &allow));
    }

    #[test]
    fn only_visible_part_of_allowed_window_is_a_hole() {
        let monitor = RectPx::new(1920, 0, 3840, 1080);
        let allow = vec!["spotify".to_string()];
        // Üstteki pencere beyaz listedekinin sağ yarısını örter.
        let stack = [
            win("chrome.exe", RectPx::new(2220, 0, 2620, 1080)),
            win("spotify.exe", RectPx::new(2020, 100, 2420, 300)),
        ];
        assert_eq!(
            holes(&stack, &allow, monitor),
            vec![RectPx::new(100, 100, 300, 300)]
        );
        // Altındaki pencere deliği küçültmez; başka monitördeki delik açmaz.
        let stack = [
            win("spotify.exe", RectPx::new(2020, 100, 2420, 300)),
            win("chrome.exe", RectPx::new(1920, 0, 3840, 1080)),
            win("spotify.exe", RectPx::new(0, 0, 400, 400)),
        ];
        assert_eq!(area(&holes(&stack, &allow, monitor)), 400 * 200);
    }

    #[test]
    fn subtraction_keeps_area_outside_the_cover() {
        let a = RectPx::new(0, 0, 100, 100);
        let parts = subtract(a, RectPx::new(25, 25, 75, 75));
        assert_eq!(parts.len(), 4);
        assert_eq!(area(&parts), 100 * 100 - 50 * 50);
        assert!(subtract(a, RectPx::new(-5, -5, 105, 105)).is_empty());
        assert_eq!(subtract(a, RectPx::new(100, 0, 200, 100)), vec![a]);
    }

    #[test]
    fn cross_fade_keeps_combined_darkness() {
        let alpha = 0.55;
        let out = cross_out(alpha, 1.0);
        assert_eq!(out.first(), Some(&(0.0, 1.0)));
        assert_eq!(out.last(), Some(&(FADE.as_secs_f64(), 0.0)));
        for (at, o) in &out[..out.len() - 1] {
            let t = (at / FADE.as_secs_f64()) as f32;
            let seen = (1.0 - alpha * t) * (1.0 - alpha * o);
            assert!((seen - (1.0 - alpha)).abs() < 1e-4, "t={t} seen={seen}");
        }
    }

    #[test]
    fn auto_follows_pomodoro_stages() {
        let mut a = Auto::default();
        assert_eq!(a.stage(Stage::Idle, false, true), None, "açılış");
        assert_eq!(a.stage(Stage::Focus(1), false, true), Some(true));
        assert_eq!(a.stage(Stage::Focus(1), true, true), None, "duraklatma");
        assert_eq!(a.stage(Stage::Break, true, true), Some(false));
        // Elle kapatılırsa sonraki odak evresi yine açar.
        assert_eq!(a.stage(Stage::Focus(2), false, true), Some(true));
        a.manual();
        assert_eq!(a.stage(Stage::Idle, false, true), None);
        assert_eq!(a.stage(Stage::Focus(1), false, true), Some(true));
        assert_eq!(a.stage(Stage::Idle, true, true), Some(false), "sıfırla");
        // Elle açılanı sıfırlama kapatmaz, mola kapatır.
        assert_eq!(a.stage(Stage::Focus(1), true, true), None);
        assert_eq!(a.stage(Stage::Idle, true, true), None);
        assert_eq!(a.stage(Stage::Break, true, true), Some(false));
        // Seçenek kapalıysa dokunulmaz.
        assert_eq!(a.stage(Stage::Focus(3), false, false), None);
    }
}
