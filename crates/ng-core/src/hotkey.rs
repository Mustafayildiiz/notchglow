// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Global kısayol yardımcıları (S-08): iki kısayol yuvası, metin karşılaştırma ve
//! "başka uygulama kullanıyor" durumu.

use std::sync::atomic::{AtomicU8, Ordering};

/// Ayarlanabilir global kısayollar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeySlot {
    /// Notch'u aç / kapat (N-04).
    Notch,
    /// Odak modu (F-06).
    Focus,
    /// Ekran görüntüsü al (X-10).
    Screenshot,
    /// Pencere yerleşimi menüsünü aç (T-18).
    SnapLayout,
}

impl HotkeySlot {
    pub const ALL: [HotkeySlot; 4] = [
        HotkeySlot::Notch,
        HotkeySlot::Focus,
        HotkeySlot::Screenshot,
        HotkeySlot::SnapLayout,
    ];

    const fn bit(self) -> u8 {
        match self {
            HotkeySlot::Notch => 1,
            HotkeySlot::Focus => 2,
            HotkeySlot::Screenshot => 4,
            HotkeySlot::SnapLayout => 8,
        }
    }

    pub const fn others(self) -> [HotkeySlot; 3] {
        match self {
            HotkeySlot::Notch => [
                HotkeySlot::Focus,
                HotkeySlot::Screenshot,
                HotkeySlot::SnapLayout,
            ],
            HotkeySlot::Focus => [
                HotkeySlot::Notch,
                HotkeySlot::Screenshot,
                HotkeySlot::SnapLayout,
            ],
            HotkeySlot::Screenshot => {
                [HotkeySlot::Notch, HotkeySlot::Focus, HotkeySlot::SnapLayout]
            }
            HotkeySlot::SnapLayout => {
                [HotkeySlot::Notch, HotkeySlot::Focus, HotkeySlot::Screenshot]
            }
        }
    }
}

/// Kaydı başarısız (başka uygulama ya da sistem tutuyor) olan kısayollar. Kayıt ve ayar
/// penceresi aynı iş parçacığında çalıştığından sıralama gevşek tutulur.
static BLOCKED: AtomicU8 = AtomicU8::new(0);

/// Kayıt sonucunu bildirir: `true` ise kısayol başka yerde kullanılıyor.
pub fn set_blocked(slot: HotkeySlot, blocked: bool) {
    if blocked {
        BLOCKED.fetch_or(slot.bit(), Ordering::Relaxed);
    } else {
        BLOCKED.fetch_and(!slot.bit(), Ordering::Relaxed);
    }
}

pub fn blocked(slot: HotkeySlot) -> bool {
    BLOCKED.load(Ordering::Relaxed) & slot.bit() != 0
}

/// İki kısayol metni aynı birleşimi mi (büyük/küçük harf, boşluk, sıra ve `Control`/`Ctrl`
/// farkı sayılmaz). İkisi de boş değilse anlamlıdır.
pub fn same(a: &str, b: &str) -> bool {
    fn key(s: &str) -> Vec<String> {
        let mut parts: Vec<String> = s
            .split('+')
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .map(|p| if p == "control" { "ctrl".to_owned() } else { p })
            .collect();
        parts.sort();
        parts
    }
    let (a, b) = (key(a), key(b));
    !a.is_empty() && a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_ignores_case_order_and_spacing() {
        assert!(same("Win+Alt+N", " alt + WIN + n "));
        assert!(same("Control+1", "Ctrl+1"));
        assert!(!same("Win+Alt+N", "Win+Alt+O"));
        assert!(!same("", ""), "boş kısayol çakışmaz");
    }

    #[test]
    fn blocked_flags_are_independent() {
        set_blocked(HotkeySlot::Notch, true);
        assert!(blocked(HotkeySlot::Notch));
        set_blocked(HotkeySlot::Notch, false);
        assert!(!blocked(HotkeySlot::Notch));
        assert_eq!(
            HotkeySlot::Notch.others(),
            [
                HotkeySlot::Focus,
                HotkeySlot::Screenshot,
                HotkeySlot::SnapLayout
            ]
        );
        set_blocked(HotkeySlot::SnapLayout, true);
        assert!(blocked(HotkeySlot::SnapLayout));
        set_blocked(HotkeySlot::SnapLayout, false);
        assert!(!blocked(HotkeySlot::SnapLayout));
    }
}
