// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow takvim modülü (C-01..C-05, ADR 0029).
//!
//! - [`Calendar::parse`]: ICS metninden etkinlikler
//! - [`Calendar::occurrences`]: bir zaman penceresindeki gerçekleşmeler (RRULE, EXDATE,
//!   RECURRENCE-ID istisnaları, saat dilimleri)
//!
//! Saf kütüphane: ağ, dosya ve günlük yok. Etkinlik başlıkları ve adresler hiçbir yere
//! yazılmaz. Sınırsız yinelenen kural yalnızca istenen pencere kadar açılır.
#![forbid(unsafe_code)]

mod feed;
mod ics;
mod module;
mod rrule;
mod source;
mod zone;

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

use ics::{DtValue, RawEvent};

pub use feed::{Feed, Settings, Snapshot, SourceInfo};
pub use module::{CalendarModule, ID, plan};

/// Bir takvimden en çok bu kadar etkinlik okunur (bozuk ya da kötü niyetli dosyaya karşı).
const MAX_EVENTS: usize = 20_000;
/// Bir pencerede en çok bu kadar gerçekleşme döner.
const MAX_OCCURRENCES: usize = 5_000;

/// Takvimde bir etkinliğin tek bir gerçekleşmesi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub uid: String,
    pub summary: String,
    pub location: String,
    /// İlk kategori (ör. DERS); yoksa boş.
    pub category: String,
    pub start: Timestamp,
    /// Bitiş (dışarıda). Süresiz etkinlikte başlangıca eşit.
    pub end: Timestamp,
    /// Tüm gün etkinliği (saati yok; yerel gün sınırları).
    pub all_day: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Calendar {
    events: Vec<RawEvent>,
}

impl Calendar {
    /// ICS metnini okur. Bozuk etkinlikler atlanır; hata dönmez (NF-06).
    pub fn parse(text: &str) -> Self {
        let mut events = ics::parse_events(text);
        events.truncate(MAX_EVENTS);
        Self { events }
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// `[from, to)` ile kesişen gerçekleşmeler, başlangıca göre sıralı. `local`: saat dilimsiz
    /// ve tüm gün etkinliklerinin yorumlandığı dilim (kullanıcının dilimi).
    pub fn occurrences(&self, from: Timestamp, to: Timestamp, local: &TimeZone) -> Vec<Occurrence> {
        let mut out = Vec::new();
        // Yinelemeli etkinliğin dilimi: istisna anahtarı (RECURRENCE-ID) bununla çözülür.
        let zones: HashMap<&str, TimeZone> = self
            .events
            .iter()
            .filter(|e| e.recurrence_id.is_none())
            .filter_map(|e| Some((e.uid.as_str(), rec_zone(e.start.as_ref()?, local))))
            .collect();
        // Yerine geçen istisnalar: (uid, asıl başlangıç).
        let mut replaced: HashSet<(&str, i64)> = HashSet::new();
        for e in self.events.iter().filter(|e| e.recurrence_id.is_some()) {
            let (Some(rid), Some(z)) = (&e.recurrence_id, zones.get(e.uid.as_str())) else {
                continue;
            };
            if let Some(ts) = to_ts(rid, z, local) {
                replaced.insert((e.uid.as_str(), ts.as_second()));
            }
        }
        for e in &self.events {
            if out.len() >= MAX_OCCURRENCES {
                break;
            }
            if e.recurrence_id.is_some() {
                // Taşınan ders: kendi yeni saatiyle tek gerçekleşme.
                if let Some(o) = single(e, local)
                    && overlaps(&o, from, to)
                {
                    out.push(o);
                }
            } else {
                expand(e, from, to, local, &replaced, &mut out);
            }
        }
        out.sort_by(|a, b| {
            a.start
                .cmp(&b.start)
                .then_with(|| a.summary.cmp(&b.summary))
        });
        out.truncate(MAX_OCCURRENCES);
        out
    }

    /// `now`'dan sonra (ya da şu an süren) ilk etkinlik; yoksa `None`. Arama `horizon` kadar
    /// ileriye bakar.
    pub fn next(
        &self,
        now: Timestamp,
        horizon: SignedDuration,
        local: &TimeZone,
    ) -> Option<Occurrence> {
        let to = now.checked_add(horizon).ok()?;
        self.occurrences(now, to, local)
            .into_iter()
            .find(|o| o.end > now || o.start >= now)
    }
}

fn overlaps(o: &Occurrence, from: Timestamp, to: Timestamp) -> bool {
    o.start < to && (o.end > from || o.start >= from)
}

/// Yineleme hesabının yapıldığı dilim: etkinliğin kendi dilimi (yaz saati geçişinde duvar
/// saati korunur); dilimsiz ve tüm gün için kullanıcının dilimi.
fn rec_zone(v: &DtValue, local: &TimeZone) -> TimeZone {
    match v {
        DtValue::Zoned(_, tz) => tz.clone(),
        DtValue::Utc(_) => TimeZone::UTC,
        DtValue::Date(_) | DtValue::Floating(_) => local.clone(),
    }
}

fn at(tz: &TimeZone, dt: DateTime) -> Option<Timestamp> {
    tz.to_zoned(dt).ok().map(|z| z.timestamp())
}

/// Değerin an karşılığı; dilimsiz değerler `default` diliminde yorumlanır.
fn to_ts(v: &DtValue, default: &TimeZone, local: &TimeZone) -> Option<Timestamp> {
    match v {
        DtValue::Date(d) => at(local, d.to_datetime(Time::midnight())),
        DtValue::Floating(dt) => at(default, *dt),
        DtValue::Utc(dt) => at(&TimeZone::UTC, *dt),
        DtValue::Zoned(dt, tz) => at(tz, *dt),
    }
}

/// Etkinliğin süresi: tüm gün için gün sayısı, saatli için saniye.
#[derive(Clone, Copy)]
enum Length {
    Days(i64),
    Secs(i64),
}

fn length(e: &RawEvent, local: &TimeZone) -> Length {
    let start = e.start.as_ref();
    let all_day = matches!(start, Some(DtValue::Date(_)));
    if let (Some(s), Some(en)) = (start, e.end.as_ref()) {
        match (s, en) {
            (DtValue::Date(a), DtValue::Date(b)) => {
                return Length::Days(i64::from(a.until(*b).map_or(1, |sp| sp.get_days())).max(1));
            }
            _ => {
                let z = rec_zone(s, local);
                if let (Some(a), Some(b)) = (to_ts(s, &z, local), to_ts(en, &z, local)) {
                    return Length::Secs((b.as_second() - a.as_second()).max(0));
                }
            }
        }
    }
    match (e.duration, all_day) {
        (Some(secs), true) => Length::Days((secs / 86_400).max(1)),
        (Some(secs), false) => Length::Secs(secs.max(0)),
        (None, true) => Length::Days(1),
        (None, false) => Length::Secs(0),
    }
}

/// Bir yerel başlangıç anından gerçekleşme (başlangıç, bitiş).
fn place(
    e: &RawEvent,
    zone: &TimeZone,
    local: &TimeZone,
    date: Date,
    time: Time,
    len: Length,
) -> Option<Occurrence> {
    let (start, end, all_day) = match len {
        Length::Days(n) => {
            let s = at(local, date.to_datetime(Time::midnight()))?;
            let end_date = date.checked_add(n.days()).ok()?;
            (s, at(local, end_date.to_datetime(Time::midnight()))?, true)
        }
        Length::Secs(secs) => {
            let s = at(zone, date.to_datetime(time))?;
            let all_day = matches!(e.start, Some(DtValue::Date(_)));
            (
                s,
                s.checked_add(SignedDuration::from_secs(secs)).ok()?,
                all_day,
            )
        }
    };
    Some(Occurrence {
        uid: e.uid.clone(),
        summary: e.summary.clone(),
        location: e.location.clone(),
        category: e.category.clone(),
        start,
        end,
        all_day,
    })
}

fn start_parts(e: &RawEvent) -> Option<(Date, Time)> {
    Some(match e.start.as_ref()? {
        DtValue::Date(d) => (*d, Time::midnight()),
        DtValue::Floating(dt) | DtValue::Utc(dt) | DtValue::Zoned(dt, _) => (dt.date(), dt.time()),
    })
}

fn single(e: &RawEvent, local: &TimeZone) -> Option<Occurrence> {
    let zone = rec_zone(e.start.as_ref()?, local);
    let (date, time) = start_parts(e)?;
    place(e, &zone, local, date, time, length(e, local))
}

fn expand(
    e: &RawEvent,
    from: Timestamp,
    to: Timestamp,
    local: &TimeZone,
    replaced: &HashSet<(&str, i64)>,
    out: &mut Vec<Occurrence>,
) {
    let Some(start_v) = e.start.as_ref() else {
        return;
    };
    let zone = rec_zone(start_v, local);
    let Some((date0, time)) = start_parts(e) else {
        return;
    };
    let len = length(e, local);
    let rule = e.rrule.as_deref().and_then(rrule::parse);
    let Some(rule) = rule else {
        if let Some(o) = single(e, local)
            && overlaps(&o, from, to)
            && !replaced.contains(&(e.uid.as_str(), o.start.as_second()))
        {
            out.push(o);
        }
        return;
    };
    let exdates: HashSet<i64> = e
        .exdates
        .iter()
        .filter_map(|x| to_ts(x, &zone, local))
        .map(|t| t.as_second())
        .collect();
    // Pencerenin bitişi etkinliğin diliminde; bir gün pay (dilim farkı, gece yarısı sınırı).
    let limit = zone
        .to_datetime(to)
        .date()
        .checked_add(1.day())
        .unwrap_or(Date::MAX);
    let until = rule.until.as_ref();
    let mut n = 0u32;
    rrule::generate(&rule, date0, |d| {
        if d > limit {
            return false;
        }
        n += 1;
        if rule.count.is_some_and(|c| n > c) {
            return false;
        }
        if let Some(u) = until {
            let past = match u {
                DtValue::Date(ud) => d > *ud,
                DtValue::Floating(udt) | DtValue::Zoned(udt, _) => d.to_datetime(time) > *udt,
                DtValue::Utc(udt) => {
                    match (at(&zone, d.to_datetime(time)), at(&TimeZone::UTC, *udt)) {
                        (Some(a), Some(b)) => a > b,
                        _ => false,
                    }
                }
            };
            if past {
                return false;
            }
        }
        if let Some(o) = place(e, &zone, local, d, time, len) {
            let key = o.start.as_second();
            if !exdates.contains(&key)
                && !replaced.contains(&(e.uid.as_str(), key))
                && overlaps(&o, from, to)
            {
                out.push(o);
            }
        }
        out.len() < MAX_OCCURRENCES
    });
}

#[cfg(test)]
mod tests;
