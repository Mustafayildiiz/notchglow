// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Yerel saat (kapalı notch'taki saat; tasarım v2, docs/tasarim/arayuz.md).
//!
//! Saat dilimi ve yaz saati Windows'tan gelir (`GetLocalTime`); ek crate yok.

use std::time::Duration;

use windows::Win32::System::SystemInformation::GetLocalTime;

/// Yerel saatin bir anı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub day: u8,
    pub month: u8,
    /// 0 = Pazar .. 6 = Cumartesi (`SYSTEMTIME::wDayOfWeek`).
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
}

impl LocalTime {
    /// "SS:DD" (24 saat).
    pub fn hm(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// Bir sonraki dakika başına kalan süre (en az 1 ms).
    pub fn until_next_minute(self) -> Duration {
        let elapsed = u64::from(self.second) * 1000 + u64::from(self.millis);
        Duration::from_millis(60_000u64.saturating_sub(elapsed).max(1))
    }

    /// Gece yarısına (bir sonraki güne) kalan süre (en az 1 ms).
    pub fn until_next_day(self) -> Duration {
        let secs =
            u64::from(self.hour) * 3600 + u64::from(self.minute) * 60 + u64::from(self.second);
        let elapsed = secs * 1000 + u64::from(self.millis);
        Duration::from_millis(86_400_000u64.saturating_sub(elapsed).max(1))
    }
}

/// Şimdiki yerel saat.
pub fn now() -> LocalTime {
    // SAFETY: Belgelenmiş, yan etkisiz çağrı; dönen yapı yereldir.
    let t = unsafe { GetLocalTime() };
    LocalTime {
        day: t.wDay as u8,
        month: t.wMonth as u8,
        weekday: t.wDayOfWeek as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
        millis: t.wMilliseconds,
    }
}

/// Dosya adları için yerel zaman damgası (`YYYYAAGG_SSDDss`).
pub fn local_stamp() -> String {
    // SAFETY: Belgelenmiş, yan etkisiz çağrı; dönen yapı yereldir.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_counts_to_next_minute() {
        let t = LocalTime {
            day: 27,
            month: 11,
            weekday: 5,
            hour: 9,
            minute: 5,
            second: 59,
            millis: 500,
        };
        assert_eq!(t.hm(), "09:05");
        assert_eq!(t.until_next_minute(), Duration::from_millis(500));
        let end_of_day = LocalTime {
            hour: 23,
            minute: 59,
            second: 58,
            millis: 250,
            ..t
        };
        assert_eq!(end_of_day.until_next_day(), Duration::from_millis(1750));
        let n = now();
        assert!(
            (1..=31).contains(&n.day)
                && (1..=12).contains(&n.month)
                && n.weekday < 7
                && n.hour < 24
                && n.minute < 60
                && n.second < 61
        );
    }
}
