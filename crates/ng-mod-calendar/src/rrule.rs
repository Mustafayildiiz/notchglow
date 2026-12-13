// SPDX-License-Identifier: LicenseRef-NotchGlow
//! RRULE (RFC 5545 §3.3.10) alt kümesi: `FREQ=DAILY|WEEKLY|MONTHLY|YEARLY`, `INTERVAL`,
//! `COUNT`, `UNTIL`, `BYDAY` (aylıkta sıra numarasıyla), `BYMONTHDAY`, `BYMONTH`, `WKST`.
//!
//! Desteklenmeyen kural (`BYSETPOS`, `BYWEEKNO`, saatlik sıklık vb.) ayrıştırılamaz; çağıran
//! etkinliği yinelenmeyen sayar, böylece ilk ders yine görünür.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Weekday};

use crate::ics::{DtValue, Line, parse_dt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    pub until: Option<DtValue>,
    /// (sıra, gün): sıra yalnızca aylıkta (`1MO`, `-1FR`).
    pub by_day: Vec<(Option<i8>, Weekday)>,
    pub by_month_day: Vec<i8>,
    pub by_month: Vec<i8>,
    pub wkst: Weekday,
}

/// Güvenlik sınırı: bir kural en çok bu kadar dönem gezilir.
const MAX_PERIODS: i64 = 200_000;

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

pub(crate) fn parse(text: &str) -> Option<Rule> {
    let mut r = Rule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        by_month: Vec::new(),
        wkst: Weekday::Monday,
    };
    let mut freq = None;
    for part in text.split(';') {
        let (k, v) = part.split_once('=')?;
        let v = v.trim();
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match v.to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                });
            }
            "INTERVAL" => r.interval = v.parse::<u32>().ok().filter(|n| *n > 0)?,
            "COUNT" => r.count = Some(v.parse().ok()?),
            "UNTIL" => {
                let line = Line {
                    name: "UNTIL".into(),
                    params: Vec::new(),
                    value: v.to_owned(),
                };
                r.until = Some(parse_dt(&line)?);
            }
            "BYDAY" => {
                for d in v.split(',') {
                    let d = d.trim().to_ascii_uppercase();
                    let (num, name) = d.split_at(d.len().checked_sub(2)?);
                    let ord = match num {
                        "" => None,
                        n => Some(n.parse::<i8>().ok().filter(|o| *o != 0 && o.abs() <= 5)?),
                    };
                    r.by_day.push((ord, weekday(name)?));
                }
            }
            "BYMONTHDAY" => {
                for d in v.split(',') {
                    let n: i8 = d.trim().parse().ok()?;
                    if n == 0 || n.abs() > 31 {
                        return None;
                    }
                    r.by_month_day.push(n);
                }
            }
            "BYMONTH" => {
                for d in v.split(',') {
                    let n: i8 = d.trim().parse().ok()?;
                    if !(1..=12).contains(&n) {
                        return None;
                    }
                    r.by_month.push(n);
                }
            }
            "WKST" => r.wkst = weekday(&v.to_ascii_uppercase())?,
            // Desteklenmeyen kısıt: kuralı yanlış genişletmektense reddet.
            _ => return None,
        }
    }
    r.freq = freq?;
    if r.by_day.iter().any(|(o, _)| o.is_some()) && matches!(r.freq, Freq::Daily | Freq::Weekly) {
        return None;
    }
    // Yıllıkta BYDAY yalnızca BYMONTH ile anlamlı (haftanın yılın içindeki sırası yok).
    if r.freq == Freq::Yearly && !r.by_day.is_empty() && r.by_month.is_empty() {
        return None;
    }
    Some(r)
}

fn add_days(d: Date, n: i64) -> Option<Date> {
    d.checked_add(n.days()).ok()
}

fn add_months(y: i16, m: i8, n: i64) -> Option<(i16, i8)> {
    let idx = i64::from(y) * 12 + i64::from(m) - 1 + n;
    Some((
        i16::try_from(idx.div_euclid(12)).ok()?,
        (idx.rem_euclid(12) + 1) as i8,
    ))
}

fn month_ok(rule: &Rule, d: Date) -> bool {
    rule.by_month.is_empty() || rule.by_month.contains(&d.month())
}

/// Ayın kuralın istediği günleri (sırasız).
fn month_dates(rule: &Rule, y: i16, m: i8, start: Date) -> Vec<Date> {
    let Ok(first) = Date::new(y, m, 1) else {
        return Vec::new();
    };
    let dim = first.days_in_month();
    let mut out = Vec::new();
    if !rule.by_month_day.is_empty() {
        for &md in &rule.by_month_day {
            let day = if md > 0 { md } else { dim + md + 1 };
            if (1..=dim).contains(&day)
                && let Ok(d) = Date::new(y, m, day)
                && (rule.by_day.is_empty() || rule.by_day.iter().any(|(_, w)| *w == d.weekday()))
            {
                out.push(d);
            }
        }
    } else if !rule.by_day.is_empty() {
        for &(ord, wd) in &rule.by_day {
            match ord {
                Some(n) => out.extend(first.nth_weekday_of_month(n, wd).ok()),
                None => {
                    for day in 1..=dim {
                        if let Ok(d) = Date::new(y, m, day)
                            && d.weekday() == wd
                        {
                            out.push(d);
                        }
                    }
                }
            }
        }
    } else if start.day() <= dim {
        out.extend(Date::new(y, m, start.day()).ok());
    }
    out
}

/// `start`'tan başlayarak kuralın günlerini artan sırada üretir; `emit` `false` verince durur.
/// `start` her zaman ilk gündür (RFC: DTSTART kurala uymasa da ilk örnektir).
pub(crate) fn generate(rule: &Rule, start: Date, mut emit: impl FnMut(Date) -> bool) {
    let step = i64::from(rule.interval.max(1));
    if !emit(start) {
        return;
    }
    let mut last = start;
    // Tekrarı ve geriye gideni süz.
    let mut push = |d: Date, emit: &mut dyn FnMut(Date) -> bool| -> bool {
        if d <= last {
            return true;
        }
        last = d;
        emit(d)
    };
    match rule.freq {
        Freq::Daily => {
            for k in 1..MAX_PERIODS {
                let Some(d) = add_days(start, k * step) else {
                    return;
                };
                let by_day_ok =
                    rule.by_day.is_empty() || rule.by_day.iter().any(|(_, w)| *w == d.weekday());
                let md_ok = rule.by_month_day.is_empty() || {
                    let dim = d.days_in_month();
                    rule.by_month_day.iter().any(|&m| {
                        if m > 0 {
                            m == d.day()
                        } else {
                            dim + m + 1 == d.day()
                        }
                    })
                };
                if month_ok(rule, d) && by_day_ok && md_ok && !push(d, &mut emit) {
                    return;
                }
            }
        }
        Freq::Weekly => {
            let off = |d: Date| {
                (i64::from(d.weekday().to_monday_zero_offset())
                    - i64::from(rule.wkst.to_monday_zero_offset())
                    + 7)
                    % 7
            };
            let Some(first_week) = add_days(start, -off(start)) else {
                return;
            };
            let days: Vec<Weekday> = if rule.by_day.is_empty() {
                vec![start.weekday()]
            } else {
                rule.by_day.iter().map(|(_, w)| *w).collect()
            };
            for k in 0..MAX_PERIODS {
                let Some(ws) = add_days(first_week, k * step * 7) else {
                    return;
                };
                let mut v: Vec<Date> = days
                    .iter()
                    .filter_map(|w| {
                        let o = (i64::from(w.to_monday_zero_offset())
                            - i64::from(rule.wkst.to_monday_zero_offset())
                            + 7)
                            % 7;
                        add_days(ws, o)
                    })
                    .collect();
                v.sort_unstable();
                for d in v {
                    if month_ok(rule, d) && !push(d, &mut emit) {
                        return;
                    }
                }
            }
        }
        Freq::Monthly => {
            for k in 0..MAX_PERIODS {
                let Some((y, m)) = add_months(start.year(), start.month(), k * step) else {
                    return;
                };
                let mut v = month_dates(rule, y, m, start);
                v.sort_unstable();
                for d in v {
                    if month_ok(rule, d) && !push(d, &mut emit) {
                        return;
                    }
                }
            }
        }
        Freq::Yearly => {
            let months: Vec<i8> = if rule.by_month.is_empty() {
                vec![start.month()]
            } else {
                let mut m = rule.by_month.clone();
                m.sort_unstable();
                m
            };
            for k in 0..MAX_PERIODS {
                let Some((y, _)) = add_months(start.year(), 1, k * step * 12) else {
                    return;
                };
                for &m in &months {
                    let mut v = month_dates(rule, y, m, start);
                    v.sort_unstable();
                    for d in v {
                        if !push(d, &mut emit) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// `until` sınırı için gün/saat karşılaştırması `lib.rs`'dedir; burada yalnızca tür.
#[allow(dead_code)]
pub(crate) fn until_datetime(r: &Rule) -> Option<DateTime> {
    match &r.until {
        Some(DtValue::Utc(d) | DtValue::Floating(d) | DtValue::Zoned(d, _)) => Some(*d),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i16, m: i8, day: i8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    fn take(rule: &str, start: Date, n: usize) -> Vec<Date> {
        let r = parse(rule).expect("kural");
        let mut out = Vec::new();
        generate(&r, start, |x| {
            out.push(x);
            out.len() < n
        });
        out
    }

    #[test]
    fn weekly_timetable_with_two_days() {
        // Pazartesi ve Çarşamba dersi, iki haftada bir.
        let v = take("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE", d(2026, 11, 23), 5);
        assert_eq!(
            v,
            [
                d(2026, 11, 23),
                d(2026, 11, 25),
                d(2026, 12, 7),
                d(2026, 12, 9),
                d(2026, 12, 21)
            ]
        );
    }

    #[test]
    fn weekly_default_day_is_dtstart_weekday() {
        let v = take("FREQ=WEEKLY", d(2026, 11, 27), 3);
        assert_eq!(v, [d(2026, 11, 27), d(2026, 12, 4), d(2026, 12, 11)]);
    }

    #[test]
    fn daily_with_interval() {
        let v = take("FREQ=DAILY;INTERVAL=3", d(2026, 12, 30), 3);
        assert_eq!(v, [d(2026, 12, 30), d(2027, 1, 2), d(2027, 1, 5)]);
    }

    #[test]
    fn monthly_by_day_number_and_ordinal() {
        let v = take("FREQ=MONTHLY;BYMONTHDAY=31", d(2026, 1, 31), 4);
        assert_eq!(
            v,
            [
                d(2026, 1, 31),
                d(2026, 3, 31),
                d(2026, 5, 31),
                d(2026, 7, 31)
            ],
            "30 çeken aylar atlanır"
        );
        let v = take("FREQ=MONTHLY;BYDAY=-1FR", d(2026, 1, 30), 3);
        assert_eq!(v, [d(2026, 1, 30), d(2026, 2, 27), d(2026, 3, 27)]);
        let v = take("FREQ=MONTHLY;BYDAY=2TU", d(2026, 11, 10), 2);
        assert_eq!(v, [d(2026, 11, 10), d(2026, 12, 8)]);
        let v = take("FREQ=MONTHLY;BYMONTHDAY=-1", d(2026, 1, 31), 3);
        assert_eq!(v, [d(2026, 1, 31), d(2026, 2, 28), d(2026, 3, 31)]);
    }

    #[test]
    fn monthly_default_day_skips_short_months() {
        let v = take("FREQ=MONTHLY", d(2026, 1, 31), 3);
        assert_eq!(v, [d(2026, 1, 31), d(2026, 3, 31), d(2026, 5, 31)]);
    }

    #[test]
    fn yearly_leap_day_and_months() {
        let v = take("FREQ=YEARLY", d(2024, 2, 29), 3);
        assert_eq!(v, [d(2024, 2, 29), d(2028, 2, 29), d(2032, 2, 29)]);
        let v = take("FREQ=YEARLY;BYMONTH=3,9;BYMONTHDAY=1", d(2026, 3, 1), 4);
        assert_eq!(
            v,
            [d(2026, 3, 1), d(2026, 9, 1), d(2027, 3, 1), d(2027, 9, 1)]
        );
    }

    #[test]
    fn week_start_changes_biweekly_grouping() {
        // Pazar başlangıçlı haftada 2026-11-29 (Pzr) ile 11-30 (Pzt) aynı haftadır.
        let su = take(
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO;WKST=SU",
            d(2026, 11, 29),
            3,
        );
        assert_eq!(su, [d(2026, 11, 29), d(2026, 11, 30), d(2026, 12, 13)]);
        let mo = take(
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO;WKST=MO",
            d(2026, 11, 29),
            3,
        );
        assert_eq!(mo, [d(2026, 11, 29), d(2026, 12, 7), d(2026, 12, 13)]);
    }

    #[test]
    fn unsupported_rules_are_rejected() {
        for r in [
            "FREQ=HOURLY",
            "FREQ=MONTHLY;BYSETPOS=1;BYDAY=MO",
            "FREQ=WEEKLY;BYDAY=1MO",
            "FREQ=YEARLY;BYDAY=MO",
            "FREQ=DAILY;INTERVAL=0",
            "INTERVAL=2",
            "FREQ=DAILY;BYMONTHDAY=0",
            "bozuk",
        ] {
            assert!(parse(r).is_none(), "{r}");
        }
    }

    #[test]
    fn open_ended_rule_stops_when_the_consumer_stops() {
        let v = take("FREQ=DAILY", d(2026, 1, 1), 1000);
        assert_eq!(v.len(), 1000);
    }
}
