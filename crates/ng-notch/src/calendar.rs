// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Takvim panelinin ve hapının yerleşimi ve çizimi (C-02, C-04; ADR 0029). Ölçüler Figma v2
//! "Toplantı — normal / 10 dk altı / 1 dk altı" (`248:20037`, `248:20059`, `248:20081`) ve
//! "Toplantı — bugünkü etkinlikler" (`246:2201`). Geri sayım saf koddur: test edilir.

use std::time::{Duration, SystemTime};

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{CalendarDetail, CalendarEvent, CalendarStatus, ModuleId, ViewState};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, rounded, style};
use crate::state::Phase;

pub(crate) const ID: ModuleId = "calendar";

/// Hero kartın altı; satırlar ondan sonra gelir.
const HERO_BOTTOM: f32 = 158.0;
const ROW_Y: f32 = 170.0;
const ROW_STEP: f32 = 30.0;
const ROW_H: f32 = 18.0;
const FOOT: f32 = 16.0;
const CARD_RADIUS: f32 = 14.0;
const BADGE_H: f32 = 16.0;
const BADGE_PAD: f32 = 6.0;

/// Açık panelin yüksekliği: ana kart + sıradaki satırlar; veri yoksa boş durum.
pub(crate) fn open_height(d: &CalendarDetail) -> f32 {
    if d.next.is_none() {
        return crate::panel::OPEN_EMPTY_H;
    }
    if d.items.is_empty() {
        return HERO_BOTTOM + FOOT;
    }
    ROW_Y + ROW_STEP * (d.items.len() as f32 - 1.0) + ROW_H + FOOT
}

/// Geri sayımın rengi (Figma: normal beyaz, 10 dk altı sarı, 1 dk altı kırmızı).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Normal,
    Soon,
    Imminent,
    /// Etkinlik sürüyor: kalan süre.
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Sec,
    Min,
    Hour,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Countdown {
    pub value: u64,
    pub unit: Unit,
    pub tone: Tone,
}

/// `now` anında gösterilecek geri sayım; etkinlik bitmişse `None`. Başlamamışsa başlangıca,
/// sürüyorsa bitişe kalan süre. Dakika ve saat aşağı yuvarlanır ("8 dk" 8:59'dan 8:00'a kadar).
pub(crate) fn countdown(e: &CalendarEvent, now: SystemTime) -> Option<Countdown> {
    let (left, running) = if now < e.start {
        (e.start.duration_since(now).ok()?, false)
    } else if now < e.end {
        (e.end.duration_since(now).ok()?, true)
    } else {
        return None;
    };
    let s = left.as_secs();
    let (value, unit) = if s < 60 {
        // Saniye yukarı yuvarlanır: 45,3 sn kala "46 sn", sonra "1 sn", sonra başlar.
        (u64::from(left.subsec_nanos() > 0) + s, Unit::Sec)
    } else if s < 3600 {
        (s / 60, Unit::Min)
    } else {
        (s / 3600, Unit::Hour)
    };
    let tone = if running {
        Tone::Running
    } else if s < 60 {
        Tone::Imminent
    } else if s < 600 {
        Tone::Soon
    } else {
        Tone::Normal
    };
    Some(Countdown { value, unit, tone })
}

/// Gösterilen değerin değişeceği ana kalan süre (NF-04: tek atımlık zamanlayıcı).
pub(crate) fn tick_wait(e: &CalendarEvent, now: SystemTime) -> Option<Duration> {
    const SLACK: Duration = Duration::from_millis(10);
    let left = if now < e.start {
        e.start.duration_since(now).ok()?
    } else if now < e.end {
        e.end.duration_since(now).ok()?
    } else {
        return None;
    };
    let ms = left.as_millis();
    let s = left.as_secs();
    let unit_ms: u128 = if s < 60 {
        1000
    } else if s < 3600 {
        60_000
    } else {
        3_600_000
    };
    // Değer, kalan süre birimin katının altına inince değişir.
    let part = if s < 60 {
        // Yukarı yuvarlama: bir sonraki tam saniyede değişir.
        (ms.saturating_sub(1)) % 1000 + 1
    } else {
        let floor = ms / unit_ms * unit_ms;
        (ms - floor).max(1)
    };
    Some(Duration::from_millis(u64::try_from(part).ok()?) + SLACK)
}

/// Arayüz metinleri; `{…}` yer tutucuları çizimde doldurulur.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub today: String,
    pub updated: String,
    pub tomorrow: String,
    pub sec: String,
    pub min: String,
    pub hour: String,
    pub weekdays: [String; 7],
    pub months: [String; 12],
    pub offline_title: String,
    pub offline_body: String,
    pub nosource_title: String,
    pub nosource_body: String,
    pub empty_title: String,
    pub empty_body: String,
    pub stale: String,
    pub in_days: String,
}

impl Texts {
    pub(crate) fn from_i18n(i: &I18n) -> Self {
        let mut args = FluentArgs::new();
        for name in ["date", "time", "n"] {
            args.set(name, format!("{{{name}}}"));
        }
        let t = |key: &str| i.t_args(key, Some(&args));
        Self {
            today: t("calendar-today"),
            updated: t("calendar-updated"),
            tomorrow: t("calendar-tomorrow"),
            sec: t("calendar-sec"),
            min: t("calendar-min"),
            hour: t("calendar-hour"),
            weekdays: std::array::from_fn(|k| t(&format!("calendar-wd-{k}"))),
            months: std::array::from_fn(|k| t(&format!("calendar-mo-{}", k + 1))),
            offline_title: t("calendar-offline-title"),
            offline_body: t("calendar-offline-body"),
            nosource_title: t("calendar-nosource-title"),
            nosource_body: t("calendar-nosource-body"),
            empty_title: t("calendar-empty-title"),
            empty_body: t("calendar-empty-body"),
            stale: t("calendar-stale"),
            in_days: t("calendar-in-days"),
        }
    }

    fn unit(&self, u: Unit) -> &str {
        match u {
            Unit::Sec => &self.sec,
            Unit::Min => &self.min,
            Unit::Hour => &self.hour,
        }
    }
}

fn hm((h, m): (u8, u8)) -> String {
    format!("{h:02}:{m:02}")
}

/// "20:30–22:00" ya da başka günse "Yarın 09:30–10:00".
fn when(t: &Texts, e: &CalendarEvent) -> String {
    let range = format!("{}\u{2013}{}", hm(e.start_hm), hm(e.end_hm));
    match e.day_offset {
        0 => range,
        1 => format!("{} {range}", t.tomorrow),
        n => format!("{} {range}", t.in_days.replace("{n}", &n.to_string())),
    }
}

fn tone_color(c: &Ctx<'_>, tone: Tone) -> Color {
    match tone {
        Tone::Normal => c.c(tokens::color::TEXT_PRIMARY),
        Tone::Soon => c.c(tokens::color::WARNING),
        Tone::Imminent => c.c(tokens::color::DANGER),
        Tone::Running => c.c(tokens::color::SUCCESS),
    }
}

/// Rozet renkleri (Figma `Bileşen/Rozet`): DERS açık gri, diğerleri yeşil (türetildi).
fn badge_colors(tag: &str) -> (Color, Color) {
    let ink = Color::rgba(28.0 / 255.0, 28.0 / 255.0, 30.0 / 255.0, 1.0);
    let fill = if tag == "DERS" {
        Color::rgba(229.0 / 255.0, 229.0 / 255.0, 234.0 / 255.0, 1.0)
    } else {
        Color::rgba(77.0 / 255.0, 217.0 / 255.0, 115.0 / 255.0, 1.0)
    };
    (fill, ink)
}

/// Rozeti `x, y`'ye çizer; genişliği döner.
fn badge(p: &mut Painter<'_>, c: &Ctx<'_>, tag: &str, x: f32, y: f32) -> f32 {
    let w = p.text_width(tag, 11.0, 500).ceil() + 2.0 * BADGE_PAD;
    let (fill, ink) = badge_colors(tag);
    p.fill_shape(
        rounded(c.at(RectDip::new(x, y, w, BADGE_H)), BADGE_H / 2.0),
        fill,
    );
    p.text(
        tag,
        c.at(RectDip::new(x, y + 1.0, w, 14.0)),
        style(11.0, 500, ink, Align::Center),
    );
    w
}

/// İçeriği çizer; sekmeleri çağıran çizer.
pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, d: &CalendarDetail) {
    match c.phase {
        Phase::Closed | Phase::Hover | Phase::Short => pill(p, c, d),
        Phase::Open => panel(p, c, v, d),
    }
}

/// Kapalı ve hover hap (Figma `248:20037`): solda ikon ve ad, sağda geri sayım.
fn pill(p: &mut Painter<'_>, c: &Ctx<'_>, d: &CalendarDetail) {
    let Some(e) = &d.next else { return };
    let Some(cd) = countdown(e, SystemTime::now()) else {
        return;
    };
    let t = &c.texts.calendar;
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    const INSET: f32 = 16.0;
    let color = tone_color(c, cd.tone);
    let icon_color = if cd.tone == Tone::Normal {
        c.c(tokens::color::TEXT_PRIMARY)
    } else {
        color
    };
    p.icon(
        Icon::Takvim,
        c.at(RectDip::new(INSET, (h - 16.0) / 2.0, 16.0, 16.0)),
        icon_color,
    );
    let time = format!("{} {}", cd.value, t.unit(cd.unit));
    let tw = p.text_width(&time, 13.0, 600).ceil() + 2.0;
    let line = |x: f32, width: f32, hh: f32| c.at(RectDip::new(x, (h - hh) / 2.0, width, hh));
    p.text(
        &e.title,
        line(
            INSET + 22.0,
            (w - 2.0 * INSET - 22.0 - tw - 8.0).max(0.0),
            16.0,
        ),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    p.text(
        &time,
        line(w - INSET - tw, tw, 18.0),
        style(13.0, 600, color, Align::End),
    );
}

/// "Cuma 27 Kasım".
fn date_text(t: &Texts, d: &CalendarDetail) -> String {
    let (wd, day, mo) = d.today;
    let wd = t.weekdays.get(usize::from(wd)).map_or("", String::as_str);
    let mo = t
        .months
        .get(usize::from(mo).wrapping_sub(1))
        .map_or("", String::as_str);
    format!("{wd} {day} {mo}")
}

fn panel(p: &mut Painter<'_>, c: &Ctx<'_>, _v: &ViewState, d: &CalendarDetail) {
    let t = &c.texts.calendar;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    p.text(
        &t.today.replace("{date}", &date_text(t, d)),
        c.at(RectDip::new(20.0, 56.0, 260.0, 18.0)),
        style(13.0, 600, primary, Align::Start),
    );
    let right = match (d.status, d.updated) {
        (CalendarStatus::Stale, _) => Some(t.stale.clone()),
        (_, Some(u)) => Some(t.updated.replace("{time}", &hm(u))),
        _ => None,
    };
    if let Some(r) = right {
        p.text(
            &r,
            c.at(RectDip::new(240.0, 58.0, 140.0, 14.0)),
            style(11.0, 500, secondary, Align::End),
        );
    }
    let Some(next) = &d.next else {
        empty(p, c, d);
        return;
    };
    hero(p, c, next);
    for (k, e) in d.items.iter().enumerate() {
        row(p, c, e, ROW_Y + ROW_STEP * k as f32);
    }
}

fn hero(p: &mut Painter<'_>, c: &Ctx<'_>, e: &CalendarEvent) {
    let t = &c.texts.calendar;
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    p.fill_shape(
        rounded(c.at(RectDip::new(20.0, 86.0, 360.0, 72.0)), CARD_RADIUS),
        c.c(tokens::color::SURFACE_RAISED),
    );
    if let Some(cd) = countdown(e, SystemTime::now()) {
        let color = tone_color(c, cd.tone);
        p.text(
            &cd.value.to_string(),
            c.at(RectDip::new(21.5, 98.0, 40.0, 34.0)),
            style(28.0, 600, color, Align::Center),
        );
        p.text(
            t.unit(cd.unit),
            c.at(RectDip::new(21.5, 132.0, 40.0, 14.0)),
            style(11.0, 500, color, Align::Center),
        );
    }
    p.text(
        &e.title,
        c.at(RectDip::new(63.0, 102.0, 305.0, 20.0)),
        style(
            tokens::r#type::TYPE_15,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    let mut x = 63.0;
    if !e.tag.is_empty() {
        x += badge(p, c, &e.tag, x, 126.0) + 6.0;
    }
    let meta = if e.place.is_empty() {
        when(t, e)
    } else {
        format!("{} \u{b7} {}", when(t, e), e.place)
    };
    p.text(
        &meta,
        c.at(RectDip::new(x, 126.0, (368.0 - x).max(0.0), 16.0)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
    );
}

fn row(p: &mut Painter<'_>, c: &Ctx<'_>, e: &CalendarEvent, y: f32) {
    let t = &c.texts.calendar;
    p.icon(
        Icon::Takvim,
        c.at(RectDip::new(32.0, y + 1.0, 16.0, 16.0)),
        c.c(tokens::color::TEXT_PRIMARY),
    );
    let time = when(t, e);
    let tw = p.text_width(&time, 12.0, 400).ceil() + 2.0;
    let right = 368.0 - tw;
    let title_w = p.text_width(&e.title, 13.0, 400).ceil() + 2.0;
    let tag_w = if e.tag.is_empty() {
        0.0
    } else {
        p.text_width(&e.tag, 11.0, 500).ceil() + 2.0 * BADGE_PAD + 10.0
    };
    // Başlık, rozet ve saat sığmazsa başlık kısalır (yazı çizimde kırpılır).
    let title_w = title_w.min((right - 58.0 - tag_w - 10.0).max(0.0));
    p.text(
        &e.title,
        c.at(RectDip::new(58.0, y, title_w, ROW_H)),
        style(
            tokens::r#type::TYPE_13,
            400,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    if !e.tag.is_empty() {
        badge(p, c, &e.tag, 58.0 + title_w + 10.0, y + 1.0);
    }
    p.text(
        &time,
        c.at(RectDip::new(right, y + 1.0, tw, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::End,
        ),
    );
}

/// Boş ve hata durumları (Figma'da çizilmedi; `empty()` desenine göre türetildi).
fn empty(p: &mut Painter<'_>, c: &Ctx<'_>, d: &CalendarDetail) {
    let t = &c.texts.calendar;
    let (title, body) = match d.status {
        CalendarStatus::Offline => (&t.offline_title, &t.offline_body),
        CalendarStatus::NoSource => (&t.nosource_title, &t.nosource_body),
        _ => (&t.empty_title, &t.empty_body),
    };
    p.text(
        title,
        c.at(RectDip::new(20.0, 96.0, 360.0, 20.0)),
        style(
            tokens::r#type::TYPE_15,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text(
        body,
        c.at(RectDip::new(20.0, 120.0, 360.0, 32.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(start: u64, end: u64) -> CalendarEvent {
        let at = |s| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        CalendarEvent {
            title: String::new(),
            place: String::new(),
            tag: String::new(),
            start: at(start),
            end: at(end),
            day_offset: 0,
            start_hm: (0, 0),
            end_hm: (0, 0),
            all_day: false,
        }
    }

    fn at(s: f64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs_f64(s)
    }

    #[test]
    fn countdown_units_and_tones() {
        let e = ev(10_000, 20_000);
        let cd = |left: f64| countdown(&e, at(10_000.0 - left)).unwrap();
        assert_eq!(
            (cd(24.0 * 60.0 + 30.0).value, cd(1470.0).unit),
            (24, Unit::Min)
        );
        assert_eq!(cd(1470.0).tone, Tone::Normal);
        assert_eq!(cd(8.0 * 60.0 + 59.0).value, 8);
        assert_eq!(cd(8.0 * 60.0 + 59.0).tone, Tone::Soon);
        assert_eq!(cd(600.0).tone, Tone::Normal, "tam 10 dk hâlâ normal");
        assert_eq!(cd(599.0).tone, Tone::Soon);
        assert_eq!((cd(45.2).value, cd(45.2).unit), (46, Unit::Sec));
        assert_eq!(cd(45.0).value, 45);
        assert_eq!(cd(45.0).tone, Tone::Imminent);
        assert_eq!((cd(7200.0).value, cd(7200.0).unit), (2, Unit::Hour));
        // Sürüyor: bitişe kalan.
        let r = countdown(&e, at(20_000.0 - 1_500.0)).unwrap();
        assert_eq!((r.value, r.unit, r.tone), (25, Unit::Min, Tone::Running));
        assert!(countdown(&e, at(20_000.0)).is_none(), "bitti");
    }

    #[test]
    fn tick_wait_lands_on_the_next_display_change() {
        let e = ev(10_000, 20_000);
        let w = |left: f64| tick_wait(&e, at(10_000.0 - left)).unwrap().as_secs_f64();
        // 24 dk 30 sn kala: 24 → 23 geçişi 30 sn sonra.
        assert!((w(1470.0) - 30.0).abs() < 0.05);
        // 45,5 sn kala: 46 → 45 geçişi 0,5 sn sonra.
        assert!((w(45.5) - 0.5).abs() < 0.05);
        // Tam dakikada bir sonraki dakikaya değil, saniye gösterimine geçişe bakar.
        assert!(w(60.0) < 0.1);
        assert!(tick_wait(&e, at(30_000.0)).is_none());
    }

    #[test]
    fn open_height_follows_rows() {
        let mut d = CalendarDetail {
            today: (4, 27, 11),
            updated: None,
            next: None,
            items: Vec::new(),
            status: CalendarStatus::Empty,
            pill: false,
        };
        assert_eq!(open_height(&d), crate::panel::OPEN_EMPTY_H);
        d.next = Some(ev(1, 2));
        assert_eq!(open_height(&d), 174.0);
        d.items = vec![ev(1, 2), ev(3, 4)];
        assert_eq!(open_height(&d), 234.0, "Figma 246:2201");
        d.items.push(ev(5, 6));
        assert_eq!(open_height(&d), 264.0);
    }

    #[test]
    fn date_text_uses_names() {
        let mut t = Texts::default();
        t.weekdays[4] = "Cuma".into();
        t.months[10] = "Kasım".into();
        let d = CalendarDetail {
            today: (4, 27, 11),
            updated: None,
            next: None,
            items: Vec::new(),
            status: CalendarStatus::Empty,
            pill: false,
        };
        assert_eq!(date_text(&t, &d), "Cuma 27 Kasım");
    }
}
