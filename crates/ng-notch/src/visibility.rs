// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Görünürlük kararı (N-07, N-10).
//!
//! - Tam ekran uygulama veya oyun çalışırken notch her modda gizlenir; isabet şeridi de
//!   yoktur (N-07).
//! - Sabit: her zaman görünür.
//! - Göz atma: yalnızca fare üst kenardaki şeride gelince veya kullanıcı notch'la
//!   ilgilenirken görünür; aksi halde gizli ve şerit bekler.
//! - Akıllı (varsayılan): bir pencere notch alanını örtmüyorsa görünür; örtüyorsa Göz
//!   atma gibi davranır.

use ng_core::config::Visibility;

/// Kararın girdileri; hepsi olaylardan gelir (polling yok).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Env {
    /// Tam ekran uygulama, oyun veya sunum (`SHQueryUserNotificationState`, `ABN_FULLSCREENAPP`).
    pub fullscreen: bool,
    /// Ön plandaki pencere notch alanını örtüyor.
    pub covered: bool,
    /// Fare şeride geldi (gizliyken göz atma isteği).
    pub peeking: bool,
    /// Kullanıcı notch'la ilgileniyor (fare üstünde veya notch kapalı değil).
    pub engaged: bool,
    /// Kullanıcı tepsi simgesinden gizledi (T-24): her modda gizli, şerit de yok.
    pub dismissed: bool,
    /// Notch'tan yanıt bekleyen soru var (ADR 0034, 0035).
    pub asked: bool,
    /// Kamera veya mikrofon kullanımda (gizlilik noktası gizlenemez; N-12).
    pub privacy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Shown,
    /// Gizli. `strip`: üst kenarda göz atma şeridi bekler.
    Hidden {
        strip: bool,
    },
}

pub fn decide(mode: Visibility, env: Env) -> Show {
    if env.fullscreen || env.dismissed {
        return Show::Hidden { strip: false };
    }
    // Soru görünmezse agent boşuna bekler: örtülme ve göz atma modu onu gizlemez.
    if env.asked {
        return Show::Shown;
    }
    // Gizlilik noktası (N-12): kamera veya mikrofon kullanılırken Sabit/Akıllı modda gizlenmez.
    if env.privacy && mode != Visibility::Peek {
        return Show::Shown;
    }
    let peek = || {
        if env.peeking || env.engaged {
            Show::Shown
        } else {
            Show::Hidden { strip: true }
        }
    };
    match mode {
        Visibility::Fixed => Show::Shown,
        Visibility::Peek => peek(),
        Visibility::Smart if !env.covered => Show::Shown,
        Visibility::Smart => peek(),
    }
}

/// Akıllı modda örtülme yüzünden gizliyken gelen kısa genişleme (Pulse) notch'u üst
/// kenardan indirip gösterir; tam ekran (N-07), kullanıcı gizlemesi (T-24) ve Göz atma
/// modu hariçtir.
pub fn pulse_reveals(mode: Visibility, env: Env) -> bool {
    mode == Visibility::Smart && !env.fullscreen && !env.dismissed
}

/// Ekran görüntüsü bildirimi (`X-10`): kullanıcı çekiminin doğrudan sonucu olduğundan
/// tam ekran (`N-07`) ve kullanıcı gizlemesi (`T-24`) dışında Göz atma ve Akıllı
/// modlarında da notch'u indirip gösterir.
pub fn capture_toast_reveals(env: Env) -> bool {
    !env.fullscreen && !env.dismissed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bütün kombinasyonlar tablo halinde.
    #[test]
    fn decision_table() {
        let hidden = Show::Hidden { strip: true };
        let none = Show::Hidden { strip: false };
        let s = Show::Shown;
        // (fullscreen, covered, peeking, engaged) → (Fixed, Peek, Smart)
        #[rustfmt::skip]
        let table = [
            ((false, false, false, false), (s, hidden, s)),
            ((false, false, true,  false), (s, s,      s)),
            ((false, false, false, true ), (s, s,      s)),
            ((false, true,  false, false), (s, hidden, hidden)),
            ((false, true,  true,  false), (s, s,      s)),
            ((false, true,  false, true ), (s, s,      s)),
            ((true,  false, false, false), (none, none, none)),
            ((true,  true,  true,  true ), (none, none, none)),
        ];
        for ((fullscreen, covered, peeking, engaged), (fixed, peek, smart)) in table {
            let env = Env {
                fullscreen,
                covered,
                peeking,
                engaged,
                dismissed: false,
                asked: false,
                privacy: false,
            };
            assert_eq!(decide(Visibility::Fixed, env), fixed, "{env:?}");
            assert_eq!(decide(Visibility::Peek, env), peek, "{env:?}");
            assert_eq!(decide(Visibility::Smart, env), smart, "{env:?}");
            // Gizlilik noktası: Sabit ve Akıllı modda örtülme gizleyemez (tam ekran/kullanıcı hariç).
            let priv_env = Env {
                privacy: true,
                ..env
            };
            for m in [Visibility::Fixed, Visibility::Smart] {
                let want = if fullscreen { none } else { s };
                assert_eq!(decide(m, priv_env), want, "{priv_env:?}");
            }
            // Bekleyen soru: tam ekran dışında her modda görünür.
            let ask = Env { asked: true, ..env };
            for m in [Visibility::Fixed, Visibility::Peek, Visibility::Smart] {
                let want = if fullscreen { none } else { s };
                assert_eq!(decide(m, ask), want, "{ask:?}");
            }
            let env = Env {
                dismissed: true,
                asked: true,
                ..env
            };
            for m in [Visibility::Fixed, Visibility::Peek, Visibility::Smart] {
                assert_eq!(decide(m, env), none, "{env:?}");
            }
        }
    }

    #[test]
    fn pulse_reveals_only_in_smart_outside_fullscreen_and_dismissed() {
        let base = Env {
            covered: true,
            ..Env::default()
        };
        assert!(pulse_reveals(Visibility::Smart, base));
        assert!(pulse_reveals(
            Visibility::Smart,
            Env {
                covered: false,
                ..base
            }
        ));
        assert!(!pulse_reveals(
            Visibility::Smart,
            Env {
                fullscreen: true,
                ..base
            }
        ));
        assert!(!pulse_reveals(
            Visibility::Smart,
            Env {
                dismissed: true,
                ..base
            }
        ));
        assert!(!pulse_reveals(Visibility::Fixed, base));
        assert!(!pulse_reveals(Visibility::Peek, base));
    }

    #[test]
    fn capture_toast_reveals_whenever_not_fullscreen_or_dismissed() {
        let base = Env {
            covered: true,
            ..Env::default()
        };
        assert!(capture_toast_reveals(base));
        assert!(capture_toast_reveals(Env::default()));
        assert!(!capture_toast_reveals(Env {
            fullscreen: true,
            ..base
        }));
        assert!(!capture_toast_reveals(Env {
            dismissed: true,
            ..base
        }));
    }
}
