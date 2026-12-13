// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Saat dilimi adlarının çözülmesi.
//!
//! IANA adları (`Europe/Istanbul`) paketli veritabanından gelir (Windows'ta sistem
//! tzdb'si yoktur). Outlook ve üniversite dışa aktarımları sık sık Windows adı kullanır
//! (`Turkey Standard Time`); yaygın olanlar aşağıdaki tabloyla IANA'ya çevrilir.

use jiff::tz::TimeZone;

/// (Windows adı, IANA adı); CLDR `windowsZones` tablosunun yaygın satırları.
const WINDOWS: &[(&str, &str)] = &[
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("FLE Standard Time", "Europe/Kyiv"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Romance Standard Time", "Europe/Paris"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("Eastern Standard Time", "America/New_York"),
    ("Central Standard Time", "America/Chicago"),
    ("Mountain Standard Time", "America/Denver"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("India Standard Time", "Asia/Kolkata"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("UTC", "UTC"),
];

/// Ad IANA ya da bilinen bir Windows adıysa dilimi verir.
pub(crate) fn resolve(name: &str) -> Option<TimeZone> {
    let name = name.trim().trim_start_matches('/');
    if let Ok(tz) = TimeZone::get(name) {
        return Some(tz);
    }
    let (_, iana) = WINDOWS.iter().find(|(w, _)| w.eq_ignore_ascii_case(name))?;
    TimeZone::get(iana).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iana_and_windows_names_resolve() {
        assert!(resolve("Europe/Istanbul").is_some());
        assert!(resolve("Turkey Standard Time").is_some());
        assert!(resolve("turkey standard time").is_some());
        assert!(resolve("Mars/Olympus").is_none());
    }

    #[test]
    fn bundled_database_knows_istanbul_is_utc_plus_three() {
        let tz = resolve("Europe/Istanbul").unwrap();
        let ts = jiff::Timestamp::from_second(1_800_000_000).unwrap();
        assert_eq!(tz.to_offset(ts).seconds(), 3 * 3600);
    }
}
