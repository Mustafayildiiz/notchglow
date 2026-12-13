// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Takvim modülü: notch'a "sıradaki etkinlik" sunar (C-02, C-04, C-05; ADR 0029).
//!
//! `Feed` iş parçacığı takvimleri ortak bir yuvaya bırakır ve modüle `Event::Alarm` yollar;
//! modül UI iş parçacığında yuvayı okur. Aynı alarm olayı zaman sınırlarında da gelir
//! (etkinliğe 60 ve 5 dakika kala, başlangıç, bitiş, gece yarısı): tek bir duvar saati
//! alarmı, polling yok (NF-04). Geri sayımın dakika/saniye değişimini notch kendi çizer.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use ng_core::{
    CalendarCommand, CalendarDetail, CalendarEvent, CalendarSourceStatus, CalendarStatus, Command,
    Ctx, Detail, Event, Module, ModuleError, ModuleId, PriorityClass, ViewState, logging,
};
use ng_platform::alarm::Alarm;

use crate::feed::{Feed, Settings, Snapshot};
use crate::{Calendar, Occurrence};

pub const ID: ModuleId = "calendar";

/// Etkinliğe bu kadar kala kapalı notch'ta hap görünür (Figma "Toplantı — normal").
pub const PILL_WINDOW: Duration = Duration::from_secs(60 * 60);
/// Etkinliğe bu kadar kala öncelik "zamana bağlı kritik" olur (8.1 #11).
pub const CRITICAL_WINDOW: Duration = Duration::from_secs(5 * 60);
/// Kendiliğinden açma anları: etkinliğe kalan dakika (C-05).
pub const AUTO_OPEN_MINUTES: [i64; 2] = [10, 1];
/// Alarm bu kadar geç gelse de açma sayılır; sonrası (ör. yenileme) açmaz.
const AUTO_OPEN_GRACE: i64 = 5;
/// Bakılan ileri pencere: bugün ve yarın.
const LOOKAHEAD_HOURS: i64 = 48;
/// Sıradakinden sonra listelenen etkinlik sayısı.
const MAX_ITEMS: usize = 3;

/// Bir anın hesaplanmış sunumu.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub detail: CalendarDetail,
    pub class: PriorityClass,
    /// Sunumun yeniden hesaplanması gereken ilk an.
    pub wake: Option<Timestamp>,
}

fn hm(tz: &TimeZone, t: Timestamp) -> (u8, u8) {
    let dt = tz.to_datetime(t);
    (
        u8::try_from(dt.hour()).unwrap_or(0),
        u8::try_from(dt.minute()).unwrap_or(0),
    )
}

fn sys(t: Timestamp) -> SystemTime {
    let s = t.as_second();
    let d = Duration::from_secs(s.unsigned_abs());
    if s >= 0 {
        SystemTime::UNIX_EPOCH + d
    } else {
        SystemTime::UNIX_EPOCH - d
    }
}

fn event(o: &Occurrence, tz: &TimeZone, today: jiff::civil::Date) -> CalendarEvent {
    let day = tz.to_datetime(o.start).date();
    let offset = today.until(day).map_or(0, |s| s.get_days()).max(0);
    CalendarEvent {
        title: o.summary.clone(),
        place: o.location.clone(),
        tag: o.category.to_uppercase(),
        start: sys(o.start),
        end: sys(o.end),
        day_offset: u8::try_from(offset).unwrap_or(u8::MAX),
        start_hm: hm(tz, o.start),
        end_hm: hm(tz, o.end),
        all_day: o.all_day,
    }
}

/// `now` anında takvimlerden sunumu kurar. Tüm gün etkinlikleri (tatil, doğum günü) şimdilik
/// sıradaki sayılmaz. `None`: gösterilecek bir şey yok ve bilgi de yok (Offline dışında).
pub fn plan(
    cals: &[Calendar],
    failed: usize,
    updated: Option<(u8, u8)>,
    now: Timestamp,
    tz: &TimeZone,
) -> Plan {
    let to = now
        .checked_add(jiff::SignedDuration::from_hours(LOOKAHEAD_HOURS))
        .unwrap_or(now);
    let mut all: Vec<Occurrence> = cals
        .iter()
        .flat_map(|c| c.occurrences(now, to, tz))
        .filter(|o| !o.all_day && (o.end > now || o.start >= now))
        .collect();
    all.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then_with(|| a.summary.cmp(&b.summary))
    });
    let zdt = now.to_zoned(tz.clone());
    let today = zdt.date();
    let wd = zdt.weekday().to_monday_zero_offset();
    let next = all.first();
    let status = match (next.is_some(), cals.is_empty(), failed > 0) {
        (true, _, false) => CalendarStatus::Ready,
        (true, _, true) => CalendarStatus::Stale,
        (false, true, _) => CalendarStatus::Offline,
        (false, false, _) => CalendarStatus::Empty,
    };
    let until = next.map(|o| o.start.duration_since(now));
    let pill = until.is_some_and(|d| {
        d.is_positive() && d.as_secs() <= PILL_WINDOW.as_secs().try_into().unwrap_or(i64::MAX)
    });
    let critical = until.is_some_and(|d| {
        d.is_positive() && d.as_secs() <= CRITICAL_WINDOW.as_secs().try_into().unwrap_or(i64::MAX)
    });
    // Zaman sınırları: bir sonraki değişiklik anı.
    let mut marks: Vec<Timestamp> = Vec::new();
    if let Some(o) = next {
        for before in [60, 10, 5, 1] {
            if let Ok(t) = o.start.checked_sub(before.minutes()) {
                marks.push(t);
            }
        }
        marks.push(o.start);
        marks.push(o.end);
    }
    // Gün başlığı gece yarısı değişir.
    if let Ok(t) = today
        .checked_add(1.day())
        .map(|d| d.to_datetime(jiff::civil::Time::midnight()))
        .and_then(|dt| tz.to_zoned(dt))
        .map(|z| z.timestamp())
    {
        marks.push(t);
    }
    let wake = marks.into_iter().filter(|t| *t > now).min();
    Plan {
        detail: CalendarDetail {
            today: (
                u8::try_from(wd).unwrap_or(0),
                u8::try_from(today.day()).unwrap_or(1),
                u8::try_from(today.month()).unwrap_or(1),
            ),
            updated,
            next: next.map(|o| event(o, tz, today)),
            items: all
                .iter()
                .skip(1)
                .take(MAX_ITEMS)
                .map(|o| event(o, tz, today))
                .collect(),
            status,
            pill,
        },
        class: if critical {
            PriorityClass::CriticalTime
        } else {
            PriorityClass::Info
        },
        wake,
    }
}

/// `now` etkinliğin 10 ya da 1 dk öncesine denk geliyorsa o dakikayı döner (C-05). Tam
/// anı kaçıranlar (uyku, geç alarm) beş saniye içinde yakalanır; sonrası açmaz.
pub fn auto_open_mark(start: Timestamp, now: Timestamp) -> Option<i64> {
    let left = start.as_second() - now.as_second();
    AUTO_OPEN_MINUTES
        .into_iter()
        .find(|m| left <= m * 60 && left > m * 60 - AUTO_OPEN_GRACE)
}

/// Feed'den modüle ortak yuva.
#[derive(Default)]
struct Slot {
    snapshot: Option<Snapshot>,
    /// Yeni anlık görüntü henüz işlenmedi.
    dirty: bool,
}

pub struct CalendarModule {
    settings: Settings,
    slot: Arc<Mutex<Slot>>,
    feed: Option<Feed>,
    alarm: Option<Alarm>,
    snapshot: Snapshot,
    updated: Option<(u8, u8)>,
    shown: bool,
    /// Son kendiliğinden açılan (başlangıç, dakika): aynı an iki kez açmaz.
    last_pulse: Option<(Timestamp, i64)>,
    /// Etkinliğe 10 ve 1 dk kala notch kısa süre genişlesin (C-05).
    auto_open: bool,
}

impl CalendarModule {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            slot: Arc::new(Mutex::new(Slot::default())),
            feed: None,
            alarm: None,
            snapshot: Snapshot::default(),
            updated: None,
            shown: false,
            last_pulse: None,
            auto_open: true,
        }
    }

    /// Kaynakları (yeniden) kurar: eski iş parçacığı durur, yenisi ayarla başlar. Kaynak yoksa
    /// ağ açılmaz; yalnızca "bağlı değil" durumu sunulur.
    fn restart(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        self.feed = None;
        self.slot = Arc::new(Mutex::new(Slot::default()));
        if self.settings.sources.iter().all(|s| s.trim().is_empty()) {
            if let Some(a) = &self.alarm {
                a.clear();
            }
            let mut p = plan(&[], 0, None, Timestamp::now(), &TimeZone::system());
            p.detail.status = CalendarStatus::NoSource;
            let _ = ctx.events.send(Event::CalendarStatus(Vec::new()));
            let _ = ctx.events.send(Event::Present {
                module: ID,
                class: p.class,
                view: Box::new(ViewState {
                    icon: ID,
                    detail: Some(Box::new(Detail::Calendar(p.detail))),
                    ..ViewState::default()
                }),
            });
            return Ok(());
        }
        let events = ctx.events.clone();
        let slot = Arc::clone(&self.slot);
        self.feed = Feed::spawn(self.settings.clone(), move |snap| {
            if let Ok(mut s) = slot.lock() {
                s.snapshot = Some(snap);
                s.dirty = true;
            }
            let _ = events.send(Event::Alarm { module: ID });
        });
        if self.feed.is_none() {
            return Err(ModuleError::new("feed_failed"));
        }
        Ok(())
    }

    fn present(&mut self, ctx: &mut Ctx<'_>) {
        let tz = TimeZone::system();
        let now = Timestamp::now();
        let p = plan(
            &self.snapshot.calendars,
            self.snapshot.failed,
            self.updated,
            now,
            &tz,
        );
        if let Some(a) = &self.alarm {
            match p.wake {
                Some(t) => {
                    if !a.set(sys(t)) {
                        logging::warn(ID, "alarm_set_failed");
                    }
                }
                None => a.clear(),
            }
        }
        self.shown = true;
        let pulse = self.auto_open.then(|| self.due_pulse(&p, now)).flatten();
        let view = ViewState {
            icon: ID,
            detail: Some(Box::new(Detail::Calendar(p.detail))),
            ..ViewState::default()
        };
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class: p.class,
            view: Box::new(view.clone()),
        });
        if pulse.is_some() {
            let _ = ctx.events.send(Event::Pulse {
                module: ID,
                view: Box::new(view),
            });
        }
    }

    /// Şimdi kendiliğinden açılma zamanıysa işaretler ve dakikayı döner.
    fn due_pulse(&mut self, p: &Plan, now: Timestamp) -> Option<i64> {
        let e = p.detail.next.as_ref()?;
        let start = Timestamp::try_from(e.start).ok()?;
        let mark = auto_open_mark(start, now)?;
        if self.last_pulse == Some((start, mark)) {
            return None;
        }
        self.last_pulse = Some((start, mark));
        Some(mark)
    }
}

impl Module for CalendarModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        let events = ctx.events.clone();
        self.alarm = Some(
            Alarm::new({
                let events = events.clone();
                move || {
                    let _ = events.send(Event::Alarm { module: ID });
                }
            })
            .ok_or(ModuleError::new("alarm_failed"))?,
        );
        self.restart(ctx)
    }

    fn on_event(&mut self, ev: &Event, ctx: &mut Ctx<'_>) {
        match ev {
            Event::Alarm { module } if *module == ID => {
                let fresh = self.slot.lock().ok().and_then(|mut s| {
                    s.dirty = false;
                    s.snapshot.take()
                });
                if let Some(snap) = fresh {
                    if snap.fresh {
                        let tz = TimeZone::system();
                        self.updated = Some(hm(&tz, Timestamp::now()));
                    }
                    let tz = TimeZone::system();
                    let status = snap
                        .sources
                        .iter()
                        .map(|s| CalendarSourceStatus {
                            ok: s.ok,
                            updated: s.updated.map(|t| {
                                let ts = Timestamp::try_from(t).unwrap_or(Timestamp::UNIX_EPOCH);
                                hm(&tz, ts)
                            }),
                        })
                        .collect();
                    let _ = ctx.events.send(Event::CalendarStatus(status));
                    self.snapshot = snap;
                }
                self.present(ctx);
            }
            Event::CalendarSetup(s) => {
                self.auto_open = s.auto_open;
                // Yalnızca adresler ya da aralık değiştiyse yeniden kurulur ve indirilir.
                if self.settings.sources != s.urls || self.settings.interval != s.refresh {
                    self.settings.sources.clone_from(&s.urls);
                    self.settings.interval = s.refresh;
                    self.snapshot = Snapshot::default();
                    self.updated = None;
                    if self.restart(ctx).is_err() {
                        logging::warn(ID, "feed_failed");
                    }
                }
            }
            Event::Command {
                module,
                command: Command::Calendar(CalendarCommand::Refresh),
            } if *module == ID => {
                if let Some(f) = &self.feed {
                    f.refresh();
                }
            }
            _ => {}
        }
    }

    fn shutdown(&mut self) {
        self.feed = None;
        self.alarm = None;
    }
}
