// SPDX-License-Identifier: LicenseRef-NotchGlow
use super::*;

fn tz(name: &str) -> TimeZone {
    TimeZone::get(name).unwrap()
}

fn ist() -> TimeZone {
    tz("Europe/Istanbul")
}

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn cal(events: &str) -> Calendar {
    Calendar::parse(&format!("BEGIN:VCALENDAR\r\n{events}END:VCALENDAR\r\n"))
}

fn titles(v: &[Occurrence]) -> Vec<&str> {
    v.iter().map(|o| o.summary.as_str()).collect()
}

#[test]
fn single_event_and_window_overlap() {
    let c = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:Ders\nDTSTART:20261127T170000Z\nDTEND:20261127T190000Z\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-27T00:00:00Z"),
        ts("2026-11-28T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].start, ts("2026-11-27T17:00:00Z"));
    assert_eq!(o[0].end, ts("2026-11-27T19:00:00Z"));
    // Süren etkinlik pencereyle kesişir; bitmiş olan kesişmez.
    assert_eq!(
        c.occurrences(
            ts("2026-11-27T18:00:00Z"),
            ts("2026-11-27T18:30:00Z"),
            &ist()
        )
        .len(),
        1
    );
    assert!(
        c.occurrences(
            ts("2026-11-27T19:00:00Z"),
            ts("2026-11-28T00:00:00Z"),
            &ist()
        )
        .is_empty()
    );
}

#[test]
fn weekly_timetable_keeps_wall_clock_across_dst() {
    // Berlin: son pazar 2026-10-25'te yaz saati biter. Salı 10:00 dersi hep 10:00 kalır.
    let c = cal(
        "BEGIN:VEVENT\nUID:t\nSUMMARY:Ders\nDTSTART;TZID=Europe/Berlin:20261020T100000\nDTEND;TZID=Europe/Berlin:20261020T113000\nRRULE:FREQ=WEEKLY\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-10-19T00:00:00Z"),
        ts("2026-11-04T00:00:00Z"),
        &ist(),
    );
    let starts: Vec<_> = o.iter().map(|x| x.start.to_string()).collect();
    assert_eq!(
        starts,
        [
            "2026-10-20T08:00:00Z",
            "2026-10-27T09:00:00Z",
            "2026-11-03T09:00:00Z"
        ],
        "geçişten sonra UTC saati bir saat kayar, duvar saati sabit"
    );
    assert_eq!(o[0].end.as_second() - o[0].start.as_second(), 5_400);
}

#[test]
fn event_in_a_dst_gap_still_exists() {
    // İstanbul sabit +03; New York'ta 2026-03-08 02:30 yoktur: bir saat ileri alınır.
    let c = cal(
        "BEGIN:VEVENT\nUID:g\nSUMMARY:Gap\nDTSTART;TZID=America/New_York:20260308T023000\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-03-08T00:00:00Z"),
        ts("2026-03-09T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o.len(), 1);
}

#[test]
fn count_until_and_exdate() {
    let base = "BEGIN:VEVENT\nUID:r\nSUMMARY:R\nDTSTART:20261102T100000Z\n";
    let win = (ts("2026-11-01T00:00:00Z"), ts("2027-03-01T00:00:00Z"));
    let c = cal(&format!("{base}RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n"));
    assert_eq!(c.occurrences(win.0, win.1, &ist()).len(), 4);
    let c = cal(&format!(
        "{base}RRULE:FREQ=WEEKLY;UNTIL=20261116T100000Z\nEND:VEVENT\n"
    ));
    assert_eq!(c.occurrences(win.0, win.1, &ist()).len(), 3, "UNTIL dahil");
    let c = cal(&format!(
        "{base}RRULE:FREQ=WEEKLY;UNTIL=20261116\nEND:VEVENT\n"
    ));
    assert_eq!(
        c.occurrences(win.0, win.1, &ist()).len(),
        3,
        "UNTIL tarihi o günü kapsar"
    );
    // EXDATE sayıyı azaltmaz: COUNT=4, biri hariç → 3 görünür.
    let c = cal(&format!(
        "{base}RRULE:FREQ=WEEKLY;COUNT=4\nEXDATE:20261109T100000Z\nEND:VEVENT\n"
    ));
    let o = c.occurrences(win.0, win.1, &ist());
    assert_eq!(o.len(), 3);
    assert!(o.iter().all(|x| x.start != ts("2026-11-09T10:00:00Z")));
}

#[test]
fn open_ended_rule_expands_only_the_window() {
    let c = cal(
        "BEGIN:VEVENT\nUID:o\nSUMMARY:Her gün\nDTSTART:20200101T080000Z\nRRULE:FREQ=DAILY\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-12-06T00:00:00Z"),
        ts("2026-12-08T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o.len(), 2);
    // Pencereden çok önce biten kural bir şey üretmez ve takılmaz.
    let c = cal(
        "BEGIN:VEVENT\nUID:p\nSUMMARY:Eski\nDTSTART:20200101T080000Z\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n",
    );
    assert!(
        c.occurrences(
            ts("2026-12-06T00:00:00Z"),
            ts("2026-12-08T00:00:00Z"),
            &ist()
        )
        .is_empty()
    );
}

#[test]
fn moved_lecture_replaces_the_original() {
    // Salı dersi bir hafta Çarşamba'ya alındı (RECURRENCE-ID), bir başkası iptal (EXDATE).
    let c = cal(
        "BEGIN:VEVENT\nUID:m\nSUMMARY:Ders\nDTSTART:20261103T100000Z\nDTEND:20261103T113000Z\n\
         RRULE:FREQ=WEEKLY;COUNT=4\nEXDATE:20261124T100000Z\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:m\nSUMMARY:Ders (taşındı)\nRECURRENCE-ID:20261110T100000Z\n\
         DTSTART:20261111T130000Z\nDTEND:20261111T143000Z\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-01T00:00:00Z"),
        ts("2026-12-31T00:00:00Z"),
        &ist(),
    );
    let v: Vec<_> = o
        .iter()
        .map(|x| (x.summary.as_str(), x.start.to_string()))
        .collect();
    assert_eq!(
        v,
        [
            ("Ders", "2026-11-03T10:00:00Z".to_owned()),
            ("Ders (taşındı)", "2026-11-11T13:00:00Z".to_owned()),
            ("Ders", "2026-11-17T10:00:00Z".to_owned()),
        ]
    );
}

#[test]
fn override_outside_the_window_while_original_inside() {
    // Asıl 10 Kasım pencerede, taşınan gün pencere dışı: asıl görünmez.
    let c = cal(
        "BEGIN:VEVENT\nUID:m\nSUMMARY:Ders\nDTSTART:20261103T100000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:m\nSUMMARY:Taşındı\nRECURRENCE-ID:20261110T100000Z\nDTSTART:20261201T100000Z\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-10T00:00:00Z"),
        ts("2026-11-11T00:00:00Z"),
        &ist(),
    );
    assert!(o.is_empty());
    let o = c.occurrences(
        ts("2026-12-01T00:00:00Z"),
        ts("2026-12-02T00:00:00Z"),
        &ist(),
    );
    assert_eq!(titles(&o), ["Taşındı"]);
}

#[test]
fn all_day_events_use_local_midnight() {
    let c = cal(
        "BEGIN:VEVENT\nUID:d\nSUMMARY:Tatil\nDTSTART;VALUE=DATE:20261127\nDTEND;VALUE=DATE:20261129\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-20T00:00:00Z"),
        ts("2026-12-05T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o.len(), 1);
    assert!(o[0].all_day);
    assert_eq!(
        o[0].start,
        ts("2026-11-26T21:00:00Z"),
        "İstanbul gece yarısı"
    );
    assert_eq!(o[0].end, ts("2026-11-28T21:00:00Z"), "iki gün");
}

#[test]
fn floating_time_follows_the_local_zone() {
    let c = cal("BEGIN:VEVENT\nUID:f\nSUMMARY:Yerel\nDTSTART:20261127T093000\nEND:VEVENT\n");
    let w = (ts("2026-11-27T00:00:00Z"), ts("2026-11-28T00:00:00Z"));
    assert_eq!(
        c.occurrences(w.0, w.1, &ist())[0].start,
        ts("2026-11-27T06:30:00Z")
    );
    assert_eq!(
        c.occurrences(w.0, w.1, &tz("UTC"))[0].start,
        ts("2026-11-27T09:30:00Z")
    );
}

#[test]
fn windows_zone_names_work() {
    let c = cal(
        "BEGIN:VEVENT\nUID:w\nSUMMARY:Outlook\nDTSTART;TZID=Turkey Standard Time:20261127T203000\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-27T00:00:00Z"),
        ts("2026-11-28T00:00:00Z"),
        &tz("UTC"),
    );
    assert_eq!(o[0].start, ts("2026-11-27T17:30:00Z"));
}

#[test]
fn duration_property_and_default_length() {
    let c = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:A\nDTSTART:20261127T100000Z\nDURATION:PT45M\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:b\nSUMMARY:B\nDTSTART:20261127T120000Z\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-27T00:00:00Z"),
        ts("2026-11-28T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o[0].end.as_second() - o[0].start.as_second(), 2_700);
    assert_eq!(o[1].end, o[1].start, "süresiz etkinlik anlıktır");
}

#[test]
fn next_event_skips_the_finished_and_includes_the_running() {
    let c = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:Biten\nDTSTART:20261127T080000Z\nDTEND:20261127T090000Z\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:b\nSUMMARY:Süren\nDTSTART:20261127T095000Z\nDTEND:20261127T110000Z\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:c\nSUMMARY:Sonraki\nDTSTART:20261127T130000Z\nEND:VEVENT\n",
    );
    let h = SignedDuration::from_hours(48);
    let now = ts("2026-11-27T10:00:00Z");
    assert_eq!(c.next(now, h, &ist()).unwrap().summary, "Süren");
    assert_eq!(
        c.next(ts("2026-11-27T11:00:00Z"), h, &ist())
            .unwrap()
            .summary,
        "Sonraki"
    );
    assert!(c.next(ts("2026-11-27T14:00:00Z"), h, &ist()).is_none());
}

#[test]
fn garbage_input_never_panics() {
    for t in [
        "",
        "BEGIN:VEVENT",
        "\u{0}\u{1}",
        "BEGIN:VEVENT\nDTSTART:\nEND:VEVENT",
        ":::\n;;;\n",
    ] {
        let c = Calendar::parse(t);
        let _ = c.occurrences(
            ts("2026-01-01T00:00:00Z"),
            ts("2026-02-01T00:00:00Z"),
            &ist(),
        );
    }
    // Aşırı uzak tarihler taşmaz.
    let c = cal(
        "BEGIN:VEVENT\nUID:x\nSUMMARY:X\nDTSTART:99991231T235959Z\nRRULE:FREQ=DAILY\nEND:VEVENT\n",
    );
    let _ = c.occurrences(
        ts("2026-01-01T00:00:00Z"),
        ts("2026-02-01T00:00:00Z"),
        &ist(),
    );
}

#[test]
fn unsupported_rule_still_shows_the_first_occurrence() {
    let c = cal(
        "BEGIN:VEVENT\nUID:u\nSUMMARY:U\nDTSTART:20261127T100000Z\nRRULE:FREQ=MONTHLY;BYSETPOS=1;BYDAY=MO\nEND:VEVENT\n",
    );
    let o = c.occurrences(
        ts("2026-11-27T00:00:00Z"),
        ts("2026-11-28T00:00:00Z"),
        &ist(),
    );
    assert_eq!(o.len(), 1);
}

mod plan_tests {
    use super::*;
    use crate::plan;
    use ng_core::{CalendarStatus, PriorityClass};

    fn cal_one(start: &str, end: &str) -> Calendar {
        cal(&format!(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Yazılım Mühendisliği\nLOCATION:B-204\nCATEGORIES:Ders\nDTSTART:{start}\nDTEND:{end}\nEND:VEVENT\n"
        ))
    }

    #[test]
    fn pill_window_and_priority_follow_distance() {
        let c = cal_one("20261127T170000Z", "20261127T183000Z");
        let tz = ist();
        let at = |s: &str| plan(std::slice::from_ref(&c), 0, None, ts(s), &tz);
        let far = at("2026-11-27T14:00:00Z");
        assert!(!far.detail.pill, "3 saat kala hap yok");
        assert_eq!(far.class, PriorityClass::Info);
        assert_eq!(far.detail.status, CalendarStatus::Ready);
        let near = at("2026-11-27T16:10:00Z");
        assert!(near.detail.pill, "50 dk kala hap");
        assert_eq!(near.class, PriorityClass::Info);
        let soon = at("2026-11-27T16:56:00Z");
        assert!(soon.detail.pill);
        assert_eq!(soon.class, PriorityClass::CriticalTime, "5 dk altı kritik");
        let running = at("2026-11-27T17:10:00Z");
        assert!(!running.detail.pill, "başlayınca hap kapanır");
        assert_eq!(running.detail.next.as_ref().unwrap().tag, "DERS");
    }

    #[test]
    fn wake_is_the_next_boundary() {
        let c = cal_one("20261127T170000Z", "20261127T183000Z");
        let tz = ist();
        let p = plan(
            std::slice::from_ref(&c),
            0,
            None,
            ts("2026-11-27T14:00:00Z"),
            &tz,
        );
        assert_eq!(p.wake, Some(ts("2026-11-27T16:00:00Z")), "60 dk öncesi");
        let p = plan(
            std::slice::from_ref(&c),
            0,
            None,
            ts("2026-11-27T16:30:00Z"),
            &tz,
        );
        assert_eq!(p.wake, Some(ts("2026-11-27T16:50:00Z")), "10 dk öncesi");
        for (now, wake, what) in [
            (
                "2026-11-27T16:50:00Z",
                "2026-11-27T16:55:00Z",
                "5 dk öncesi",
            ),
            (
                "2026-11-27T16:55:00Z",
                "2026-11-27T16:59:00Z",
                "1 dk öncesi",
            ),
            ("2026-11-27T16:59:00Z", "2026-11-27T17:00:00Z", "başlangıç"),
        ] {
            let p = plan(std::slice::from_ref(&c), 0, None, ts(now), &tz);
            assert_eq!(p.wake, Some(ts(wake)), "{what}");
        }
        let p = plan(
            std::slice::from_ref(&c),
            0,
            None,
            ts("2026-11-27T17:30:00Z"),
            &tz,
        );
        assert_eq!(p.wake, Some(ts("2026-11-27T18:30:00Z")), "bitiş");
    }

    #[test]
    fn auto_open_fires_at_ten_and_one_minute_only() {
        let start = ts("2026-11-27T17:00:00Z");
        let mark = |now: &str| crate::module::auto_open_mark(start, ts(now));
        assert_eq!(mark("2026-11-27T16:50:00Z"), Some(10));
        assert_eq!(mark("2026-11-27T16:50:02Z"), Some(10), "geç alarm");
        assert_eq!(mark("2026-11-27T16:50:06Z"), None, "yenileme açmaz");
        assert_eq!(mark("2026-11-27T16:45:00Z"), None);
        assert_eq!(mark("2026-11-27T16:59:00Z"), Some(1));
        assert_eq!(mark("2026-11-27T17:00:00Z"), None, "başladı");
    }

    #[test]
    fn local_times_days_and_following_items() {
        let c = cal(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:A\nDTSTART:20261127T170000Z\nDTEND:20261127T190000Z\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:b\nSUMMARY:B\nDTSTART:20261128T063000Z\nDTEND:20261128T070000Z\nEND:VEVENT\n",
        );
        let p = plan(&[c], 0, None, ts("2026-11-27T10:00:00Z"), &ist());
        assert_eq!(p.detail.today, (4, 27, 11), "cuma 27 Kasım");
        let n = p.detail.next.unwrap();
        assert_eq!((n.start_hm, n.end_hm, n.day_offset), ((20, 0), (22, 0), 0));
        assert_eq!(p.detail.items.len(), 1);
        let b = &p.detail.items[0];
        assert_eq!((b.start_hm, b.day_offset), ((9, 30), 1), "yarın 09:30");
    }

    #[test]
    fn empty_offline_and_stale_states() {
        let tz = ist();
        let now = ts("2026-11-27T10:00:00Z");
        assert_eq!(
            plan(&[], 1, None, now, &tz).detail.status,
            CalendarStatus::Offline
        );
        let empty = cal("");
        assert_eq!(
            plan(&[empty], 0, None, now, &tz).detail.status,
            CalendarStatus::Empty
        );
        let c = cal_one("20261127T170000Z", "20261127T183000Z");
        assert_eq!(
            plan(&[c], 1, None, now, &tz).detail.status,
            CalendarStatus::Stale
        );
    }

    #[test]
    fn all_day_events_are_not_next() {
        let c = cal(
            "BEGIN:VEVENT\nUID:h\nSUMMARY:Tatil\nDTSTART;VALUE=DATE:20261127\nDTEND;VALUE=DATE:20261128\nEND:VEVENT\n",
        );
        let p = plan(&[c], 0, None, ts("2026-11-27T10:00:00Z"), &ist());
        assert!(p.detail.next.is_none());
    }
}
