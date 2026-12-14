// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem pil durumu (B-01): `GetSystemPowerStatus` ile anlık pil yüzdesi ve şarj bilgisi.

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

/// Bilgisayarın pil durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    /// 0..=100; masaüstünde pil yoksa ya da okunamazsa `None`.
    pub percent: Option<u8>,
    pub charging: bool,
}

/// Windows güç durumunu okur (polling yok; değişim `PBT_APMPOWERSTATUSCHANGE` ile gelir).
pub fn battery() -> Battery {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: Belgelenmiş, yan etkisiz sorgu; çıktı yapısı yereldir.
    let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    if !ok || (s.BatteryFlag & 128) != 0 || s.BatteryLifePercent > 100 {
        return Battery::default();
    }
    Battery {
        percent: Some(s.BatteryLifePercent),
        charging: s.ACLineStatus == 1 || (s.BatteryFlag & 8) != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_percent_is_bounded_or_absent() {
        let b = battery();
        assert!(b.percent.is_none_or(|p| p <= 100));
    }
}
