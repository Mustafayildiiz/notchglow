// SPDX-License-Identifier: LicenseRef-NotchGlow
//! ICS (RFC 5545) satırları ve etkinlik alanları. Saf kod: ağ ve dosya yok.
//!
//! Yalnızca `VEVENT` okunur. Bilinmeyen alanlar yok sayılır; bozuk bir etkinlik bütün
//! takvimi düşürmez, yalnızca kendisi atlanır (NF-06).

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;

use crate::zone;

/// Bir içerik satırı: `AD;PARAM=DEĞER:değer`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Line {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// Katlanmış satırları açar: CRLF (ya da LF) ve ardından boşluk/sekme ile başlayan satır
/// öncekinin devamıdır.
pub(crate) fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
            }
        } else if !raw.is_empty() {
            out.push(raw.to_owned());
        }
    }
    out
}

/// Satırı ad, parametreler ve değere böler (tırnak içindeki `:` `;` `,` bölmez).
pub(crate) fn parse_line(s: &str) -> Option<Line> {
    let mut in_quote = false;
    let mut split = None;
    for (i, c) in s.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ':' if !in_quote => {
                split = Some(i);
                break;
            }
            _ => {}
        }
    }
    let i = split?;
    let (head, value) = (&s[..i], &s[i + 1..]);
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in head.chars() {
        match c {
            '"' => {
                q = !q;
                cur.push(c);
            }
            ';' if !q => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    let name = parts.remove(0).to_ascii_uppercase();
    let params = parts
        .into_iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.to_ascii_uppercase(), v.trim_matches('"').to_owned()))
        })
        .collect();
    Some(Line {
        name,
        params,
        value: value.to_owned(),
    })
}

/// TEXT değerindeki kaçışları açar (`\n`, `\,`, `\;`, `\\`).
pub(crate) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// Tarih ya da tarih-saat değeri.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DtValue {
    /// Tüm gün (`VALUE=DATE`).
    Date(Date),
    /// Saat dilimsiz yerel saat.
    Floating(DateTime),
    Utc(DateTime),
    Zoned(DateTime, TimeZone),
}

/// `20261127`, `20261127T203000`, `20261127T203000Z`.
pub(crate) fn parse_dt(line: &Line) -> Option<DtValue> {
    let v = line.value.trim();
    let is_date = line
        .param("VALUE")
        .is_some_and(|x| x.eq_ignore_ascii_case("DATE"))
        || v.len() == 8;
    if is_date {
        return parse_date(v).map(DtValue::Date);
    }
    let (body, utc) = match v.strip_suffix(['Z', 'z']) {
        Some(b) => (b, true),
        None => (v, false),
    };
    let (d, t) = body.split_once(['T', 't'])?;
    let dt = DateTime::from_parts(parse_date(d)?, parse_time(t)?);
    if utc {
        return Some(DtValue::Utc(dt));
    }
    match line.param("TZID") {
        Some(id) => match zone::resolve(id) {
            Some(tz) => Some(DtValue::Zoned(dt, tz)),
            // Bilinmeyen dilim: yerel saat sayılır (yanlış gösterim, ama etkinlik kaybolmaz).
            None => Some(DtValue::Floating(dt)),
        },
        None => Some(DtValue::Floating(dt)),
    }
}

pub(crate) fn parse_date(s: &str) -> Option<Date> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y: i16 = s[0..4].parse().ok()?;
    let m: i8 = s[4..6].parse().ok()?;
    let d: i8 = s[6..8].parse().ok()?;
    Date::new(y, m, d).ok()
}

fn parse_time(s: &str) -> Option<Time> {
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h: i8 = s[0..2].parse().ok()?;
    let m: i8 = s[2..4].parse().ok()?;
    let sec: i8 = s[4..6].parse().ok()?;
    // 60: artık saniye, 59 sayılır.
    Time::new(h, m, sec.min(59), 0).ok()
}

/// `P1DT2H30M`, `PT45M`, `P1W` (saniye cinsinden; işaretli).
pub(crate) fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut total: i64 = 0;
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += n * match (c, in_time) {
                    ('W', _) => 7 * 86_400,
                    ('D', _) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    num.is_empty().then_some(if neg { -total } else { total })
}

/// Ham `VEVENT`.
#[derive(Debug, Clone, Default)]
pub(crate) struct RawEvent {
    pub uid: String,
    pub summary: String,
    pub location: String,
    /// İlk kategori (`CATEGORIES`); yoksa boş.
    pub category: String,
    pub start: Option<DtValue>,
    pub end: Option<DtValue>,
    pub duration: Option<i64>,
    pub rrule: Option<String>,
    pub exdates: Vec<DtValue>,
    pub recurrence_id: Option<DtValue>,
    pub cancelled: bool,
}

/// Metindeki bütün `VEVENT`'ler. Bozuk ya da `DTSTART`'sız etkinlik atlanır.
pub(crate) fn parse_events(text: &str) -> Vec<RawEvent> {
    let mut out = Vec::new();
    let mut cur: Option<RawEvent> = None;
    // İç içe bileşenler (VALARM) etkinliğin alanlarını ezmesin.
    let mut depth = 0u32;
    for l in unfold(text) {
        let Some(line) = parse_line(&l) else { continue };
        match (line.name.as_str(), line.value.as_str()) {
            ("BEGIN", "VEVENT") => {
                cur = Some(RawEvent::default());
                depth = 0;
            }
            ("END", "VEVENT") => {
                if let Some(e) = cur.take()
                    && e.start.is_some()
                    && !e.cancelled
                {
                    out.push(e);
                }
            }
            ("BEGIN", _) if cur.is_some() => depth += 1,
            ("END", _) if cur.is_some() => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            _ => {
                let Some(e) = cur.as_mut() else { continue };
                match line.name.as_str() {
                    "UID" => e.uid = line.value.clone(),
                    "SUMMARY" => e.summary = unescape(&line.value),
                    "LOCATION" => e.location = unescape(&line.value),
                    "CATEGORIES" => {
                        e.category = unescape(line.value.split(',').next().unwrap_or_default())
                            .trim()
                            .to_owned();
                    }
                    "DTSTART" => e.start = parse_dt(&line),
                    "DTEND" => e.end = parse_dt(&line),
                    "DURATION" => e.duration = parse_duration(&line.value),
                    "RRULE" => e.rrule = Some(line.value.clone()),
                    "RECURRENCE-ID" => e.recurrence_id = parse_dt(&line),
                    "STATUS" => e.cancelled = line.value.eq_ignore_ascii_case("CANCELLED"),
                    "EXDATE" => {
                        // Virgülle ayrılmış birden çok değer olabilir.
                        for v in line.value.split(',') {
                            let one = Line {
                                value: v.to_owned(),
                                ..line.clone()
                            };
                            if let Some(d) = parse_dt(&one) {
                                e.exdates.push(d);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_lines_are_joined() {
        let t = "SUMMARY:Yazılım\r\n  Mühendisliği\r\nUID:1\r\n";
        assert_eq!(unfold(t), ["SUMMARY:Yazılım Mühendisliği", "UID:1"]);
    }

    #[test]
    fn line_parts_respect_quotes() {
        let l = parse_line("DTSTART;TZID=\"Turkey: Standard\";VALUE=DATE-TIME:20261127T203000")
            .unwrap();
        assert_eq!(l.name, "DTSTART");
        assert_eq!(l.param("tzid"), Some("Turkey: Standard"));
        assert_eq!(l.value, "20261127T203000");
    }

    #[test]
    fn text_escapes() {
        assert_eq!(
            unescape(r"B-204\, kat 2\nSalon\;A\\"),
            "B-204, kat 2\nSalon;A\\"
        );
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(5_400));
        assert_eq!(parse_duration("P1DT2H"), Some(93_600));
        assert_eq!(parse_duration("P1W"), Some(604_800));
        assert_eq!(parse_duration("-PT15M"), Some(-900));
        assert_eq!(parse_duration("PT"), Some(0));
        assert_eq!(parse_duration("1H"), None);
        assert_eq!(parse_duration("P1H"), None, "saat T'siz olmaz");
    }

    #[test]
    fn four_time_forms() {
        let line = |s: &str| parse_line(s).unwrap();
        assert!(matches!(
            parse_dt(&line("DTSTART;VALUE=DATE:20261127")),
            Some(DtValue::Date(_))
        ));
        assert!(matches!(
            parse_dt(&line("DTSTART:20261127T203000Z")),
            Some(DtValue::Utc(_))
        ));
        assert!(matches!(
            parse_dt(&line("DTSTART:20261127T203000")),
            Some(DtValue::Floating(_))
        ));
        assert!(matches!(
            parse_dt(&line("DTSTART;TZID=Europe/Istanbul:20261127T203000")),
            Some(DtValue::Zoned(..))
        ));
        assert!(parse_dt(&line("DTSTART:garbage")).is_none());
        assert!(parse_dt(&line("DTSTART:20261340T203000")).is_none());
    }

    #[test]
    fn events_skip_alarms_cancelled_and_broken() {
        let t = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Ders\nDTSTART:20261127T170000Z\n\
                 BEGIN:VALARM\nSUMMARY:uyarı\nEND:VALARM\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:b\nDTSTART:20261127T170000Z\nSTATUS:CANCELLED\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:c\nSUMMARY:Başlangıçsız\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:d\nDTSTART:bozuk\nEND:VEVENT\nEND:VCALENDAR\n";
        let ev = parse_events(t);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].summary, "Ders", "VALARM özeti etkinliği ezmez");
    }

    #[test]
    fn exdate_lists_split() {
        let t = "BEGIN:VEVENT\nUID:a\nDTSTART:20261127T170000Z\n\
                 EXDATE:20261204T170000Z,20261211T170000Z\nEND:VEVENT\n";
        assert_eq!(parse_events(t)[0].exdates.len(), 2);
    }
}
