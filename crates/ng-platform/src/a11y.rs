// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows erişilebilirlik ayarları (V-08): Yüksek Kontrast ve pencere içi animasyonlar.
//! Yalnızca okunur; değişim `WM_SETTINGCHANGE` ile bildirilir (olay güdümlü, polling yok).

use std::mem::size_of;

use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_SETCLIENTAREAANIMATION,
    SPI_SETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

/// Windows Yüksek Kontrast teması açık mı.
pub fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: `hc` yereldir, `cbSize` doğru verilir; sistem yalnızca bu yapıyı doldurur.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(std::ptr::from_mut(&mut hc).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && hc.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
}

/// Windows "Animasyon efektleri" açık mı. Okunamazsa açık sayılır.
pub fn animations() -> bool {
    let mut on = windows::core::BOOL(1);
    // SAFETY: `on` yereldir ve BOOL boyutundadır; sistem yalnızca onu yazar.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_err() || on.as_bool()
}

/// `WM_SETTINGCHANGE`'in `wparam`'ı bu ayarlardan birini mi bildiriyor.
pub(crate) fn is_change(wparam: usize) -> bool {
    wparam == SPI_SETHIGHCONTRAST.0 as usize || wparam == SPI_SETCLIENTAREAANIMATION.0 as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_settings_count() {
        assert!(is_change(SPI_SETHIGHCONTRAST.0 as usize));
        assert!(is_change(SPI_SETCLIENTAREAANIMATION.0 as usize));
        assert!(!is_change(0));
        assert!(!is_change(0x2A));
    }

    /// Okuma çökmez ve tutarlı bir değer verir.
    #[test]
    fn reads_without_failing() {
        let _ = (high_contrast(), animations());
    }
}
