// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar Saat/Tarih tıkında açılan birleşik Bildirimler + Ay Takvimi + ICS
//! Etkinlikleri paneli (`T-12`).

use ng_core::i18n::I18n;
use ng_core::present::{CalendarEvent, NotifyItem};
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

const PAD: f32 = 12.0;
pub const PANEL_W: f32 = 332.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarPanelTexts {
    pub notifications: String,
    pub clear: String,
    pub notify_empty: String,
    pub today_events: String,
    pub events_empty: String,
    pub all_day: String,
    pub months: [String; 12],
    pub weekdays: [String; 7],
}

impl Default for CalendarPanelTexts {
    fn default() -> Self {
        Self {
            notifications: "Bildirimler".into(),
            clear: "Temizle".into(),
            notify_empty: "Açık oturum bildirimi yok".into(),
            today_events: "Bugünkü etkinlikler".into(),
            events_empty: "Bugün planlanmış etkinlik yok".into(),
            all_day: "Tüm gün".into(),
            months: [
                "Ocak".into(),
                "Şubat".into(),
                "Mart".into(),
                "Nisan".into(),
                "Mayıs".into(),
                "Haziran".into(),
                "Temmuz".into(),
                "Ağustos".into(),
                "Eylül".into(),
                "Ekim".into(),
                "Kasım".into(),
                "Aralık".into(),
            ],
            weekdays: [
                "Pt".into(),
                "Sa".into(),
                "Ça".into(),
                "Pe".into(),
                "Cu".into(),
                "Ct".into(),
                "Pz".into(),
            ],
        }
    }
}

impl CalendarPanelTexts {
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            notifications: i18n.t("taskbar-cal-notifications"),
            clear: i18n.t("taskbar-cal-clear"),
            notify_empty: i18n.t("taskbar-cal-notify-empty"),
            today_events: i18n.t("taskbar-cal-today"),
            events_empty: i18n.t("taskbar-cal-events-empty"),
            all_day: i18n.t("taskbar-cal-all-day"),
            months: std::array::from_fn(|i| i18n.t(&format!("calendar-mo-{}", i + 1))),
            weekdays: std::array::from_fn(|i| {
                i18n.t(&format!("calendar-wd-{i}"))
                    .chars()
                    .take(2)
                    .collect()
            }),
        }
    }
}

/// Verilen `year` ve `month` (`1..=12`) için `(ilk_gün_pzts_0, ay_gün_sayısı)` döner.
pub fn month_grid(year: i32, month: u8) -> (usize, u8) {
    let m = month.clamp(1, 12);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        _ => 28,
    };
    // Sakamoto: 0 = Pazar .. 6 = Cumartesi → Pazartesi = 0'a çevrilir.
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = year - i32::from(m < 3);
    let sunday0 = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + 1).rem_euclid(7);
    let monday0 = ((sunday0 + 6) % 7) as usize;
    (monday0, days)
}

pub fn step_month(year: i32, month: u8, delta: i32) -> (i32, u8) {
    let total = year * 12 + i32::from(month.clamp(1, 12)) - 1 + delta;
    let ny = total.div_euclid(12);
    let nm = (total.rem_euclid(12) + 1) as u8;
    (ny, nm)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarHit {
    NotifyClearAll,
    NotifyDismiss(u32),
    PrevMonth,
    NextMonth,
}

#[derive(Debug, Clone)]
pub struct CalendarPanelLayout {
    pub win_w: f32,
    pub win_h: f32,
    pub card: ShapeDip,
    pub clear_btn: Option<RectDip>,
    pub dismiss_btns: Vec<(u32, RectDip)>,
    pub prev_btn: RectDip,
    pub next_btn: RectDip,
    pub cal_top_y: f32,
    pub events_top_y: f32,
}

fn contains(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

pub fn compute_layout(
    notifies: &[NotifyItem],
    today_events: &[CalendarEvent],
) -> CalendarPanelLayout {
    let mut y = PAD;
    let clear_btn =
        (!notifies.is_empty()).then_some(RectDip::new(PANEL_W - PAD - 68.0, y, 68.0, 22.0));
    y += 28.0;

    let mut dismiss_btns = Vec::new();
    let shown_notifies = notifies.len().min(3);
    if shown_notifies == 0 {
        y += 26.0;
    } else {
        for item in notifies.iter().take(3) {
            dismiss_btns.push((
                item.id,
                RectDip::new(PANEL_W - PAD - 24.0, y + 6.0, 20.0, 20.0),
            ));
            y += 38.0;
        }
    }

    y += 10.0;
    let prev_btn = RectDip::new(PANEL_W - PAD - 52.0, y, 22.0, 22.0);
    let next_btn = RectDip::new(PANEL_W - PAD - 24.0, y, 22.0, 22.0);
    let cal_top_y = y;
    // Başlık (26) + hafta başlıkları (18) + 6 satır × 24 = 188 px.
    y += 188.0;

    let events_top_y = y;
    y += 22.0;
    let shown_events = today_events.len().min(3);
    y += if shown_events == 0 {
        24.0
    } else {
        shown_events as f32 * 26.0
    };
    y += PAD;

    CalendarPanelLayout {
        win_w: PANEL_W,
        win_h: y,
        card: ShapeDip {
            rect: RectDip::new(0.0, 0.0, PANEL_W, y),
            radii: Radii::new(14.0, 14.0),
        },
        clear_btn,
        dismiss_btns,
        prev_btn,
        next_btn,
        cal_top_y,
        events_top_y,
    }
}

pub fn hit_test(l: &CalendarPanelLayout, x: f32, y: f32) -> Option<CalendarHit> {
    if let Some(r) = l.clear_btn
        && contains(r, x, y)
    {
        return Some(CalendarHit::NotifyClearAll);
    }
    for (id, r) in &l.dismiss_btns {
        if contains(*r, x, y) {
            return Some(CalendarHit::NotifyDismiss(*id));
        }
    }
    if contains(l.prev_btn, x, y) {
        return Some(CalendarHit::PrevMonth);
    }
    if contains(l.next_btn, x, y) {
        return Some(CalendarHit::NextMonth);
    }
    None
}

pub struct CalendarPaintCtx<'a> {
    pub year: i32,
    pub month: u8,
    pub today_ymd: (i32, u8, u8),
    pub notifies: &'a [NotifyItem],
    pub today_events: &'a [CalendarEvent],
    pub layout: &'a CalendarPanelLayout,
    pub look: Look,
    pub texts: &'a CalendarPanelTexts,
    pub hovered: Option<CalendarHit>,
}

pub fn paint(p: &mut Painter<'_>, c: &CalendarPaintCtx<'_>) {
    let l = c.layout;
    let look = c.look;
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let accent = look.accent();

    p.fill_shape(l.card, look.surface());
    let grain = look.grain();
    if grain > 0.0 {
        p.grain(l.card, grain);
    }
    p.stroke_shape(
        l.card,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );

    // Bildirimler başlığı + Temizle.
    p.text(
        &c.texts.notifications,
        RectDip::new(PAD, PAD, 180.0, 22.0),
        TextStyle {
            size: tokens::r#type::TYPE_12,
            weight: 600,
            color: primary,
            align: Align::Start,
        },
    );
    if let Some(cr) = l.clear_btn {
        let shape = ShapeDip {
            rect: cr,
            radii: Radii::new(6.0, 6.0),
        };
        p.fill_shape(
            shape,
            if c.hovered == Some(CalendarHit::NotifyClearAll) {
                Color { a: 0.16, ..primary }
            } else {
                tokens::color::SURFACE_RAISED.at(look)
            },
        );
        p.text(
            &c.texts.clear,
            cr,
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 500,
                color: primary,
                align: Align::Center,
            },
        );
    }

    let mut ny = PAD + 28.0;
    if c.notifies.is_empty() {
        p.text(
            &c.texts.notify_empty,
            RectDip::new(PAD, ny, l.win_w - PAD * 2.0, 22.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 400,
                color: secondary,
                align: Align::Start,
            },
        );
    } else {
        for item in c.notifies.iter().take(3) {
            let row = RectDip::new(PAD, ny, l.win_w - PAD * 2.0, 34.0);
            let shape = ShapeDip {
                rect: row,
                radii: Radii::new(8.0, 8.0),
            };
            p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
            p.text(
                &format!("{} · {}", item.app_name, item.title),
                RectDip::new(row.x + 8.0, row.y + 3.0, row.w - 34.0, 15.0),
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            p.text(
                &item.body,
                RectDip::new(row.x + 8.0, row.y + 18.0, row.w - 34.0, 13.0),
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 400,
                    color: secondary,
                    align: Align::Start,
                },
            );
            if let Some((_, dr)) = l.dismiss_btns.iter().find(|(id, _)| *id == item.id) {
                p.icon(
                    Icon::Kapat,
                    RectDip::new(dr.x + 4.0, dr.y + 4.0, 12.0, 12.0),
                    if c.hovered == Some(CalendarHit::NotifyDismiss(item.id)) {
                        accent
                    } else {
                        secondary
                    },
                );
            }
            ny += 38.0;
        }
    }

    // Ay takvimi.
    let m_idx = usize::from(c.month.clamp(1, 12) - 1);
    let mo_title = format!("{} {}", c.texts.months[m_idx], c.year);
    p.text(
        &mo_title,
        RectDip::new(PAD, l.cal_top_y, 200.0, 22.0),
        TextStyle {
            size: tokens::r#type::TYPE_12,
            weight: 600,
            color: primary,
            align: Align::Start,
        },
    );
    for (hit, r, ic) in [
        (CalendarHit::PrevMonth, l.prev_btn, Icon::Sol),
        (CalendarHit::NextMonth, l.next_btn, Icon::Sag),
    ] {
        if c.hovered == Some(hit) {
            p.fill_shape(
                ShapeDip {
                    rect: r,
                    radii: Radii::new(6.0, 6.0),
                },
                Color { a: 0.14, ..primary },
            );
        }
        p.icon(ic, RectDip::new(r.x + 4.0, r.y + 4.0, 14.0, 14.0), primary);
    }

    let cell_w = (l.win_w - PAD * 2.0) / 7.0;
    let wd_y = l.cal_top_y + 26.0;
    for (col, wd) in c.texts.weekdays.iter().enumerate() {
        p.text(
            wd,
            RectDip::new(PAD + col as f32 * cell_w, wd_y, cell_w, 16.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 600,
                color: secondary,
                align: Align::Center,
            },
        );
    }

    let (start_wd, days) = month_grid(c.year, c.month);
    let grid_y = wd_y + 18.0;
    for d in 1..=days {
        let cell = start_wd + usize::from(d - 1);
        let col = (cell % 7) as f32;
        let row = (cell / 7) as f32;
        let cr = RectDip::new(
            PAD + col * cell_w + 4.0,
            grid_y + row * 24.0,
            cell_w - 8.0,
            22.0,
        );
        let is_today = c.today_ymd == (c.year, c.month, d);
        if is_today {
            p.fill_shape(
                ShapeDip {
                    rect: cr,
                    radii: Radii::new(6.0, 6.0),
                },
                accent,
            );
        }
        p.text(
            &d.to_string(),
            cr,
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: if is_today { 700 } else { 400 },
                color: primary,
                align: Align::Center,
            },
        );
    }

    // Bugünün ICS etkinlikleri.
    p.text(
        &c.texts.today_events,
        RectDip::new(PAD, l.events_top_y, l.win_w - PAD * 2.0, 18.0),
        TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 600,
            color: secondary,
            align: Align::Start,
        },
    );
    let mut ey = l.events_top_y + 22.0;
    if c.today_events.is_empty() {
        p.text(
            &c.texts.events_empty,
            RectDip::new(PAD, ey, l.win_w - PAD * 2.0, 20.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 400,
                color: secondary,
                align: Align::Start,
            },
        );
    } else {
        for ev in c.today_events.iter().take(3) {
            let when = if ev.all_day {
                c.texts.all_day.clone()
            } else {
                format!("{:02}:{:02}", ev.start_hm.0, ev.start_hm.1)
            };
            p.text(
                &format!("{when} · {}", ev.title),
                RectDip::new(PAD, ey, l.win_w - PAD * 2.0, 22.0),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 500,
                    color: primary,
                    align: Align::Start,
                },
            );
            ey += 26.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_grid_computes_leap_years_and_weekdays() {
        // 2024-02: artık yıl (29 gün, Perşembe=3).
        assert_eq!(month_grid(2024, 2), (3, 29));
        // 2026-12: 1 Aralık 2026 Salı (=1), 31 gün.
        assert_eq!(month_grid(2026, 12), (1, 31));
        assert_eq!(step_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_month(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn calendar_layout_hit_tests_navigation_and_clear() {
        let notifies = vec![NotifyItem {
            id: 7,
            app_id: "app".into(),
            app_name: "Posta".into(),
            title: "Yeni ileti".into(),
            body: "Merhaba".into(),
            at_secs: 0,
            icon: None,
        }];
        let l = compute_layout(&notifies, &[]);
        let clear = l.clear_btn.expect("clear");
        assert_eq!(
            hit_test(&l, clear.x + 4.0, clear.y + 4.0),
            Some(CalendarHit::NotifyClearAll)
        );
        let (_, dr) = l.dismiss_btns[0];
        assert_eq!(
            hit_test(&l, dr.x + 4.0, dr.y + 4.0),
            Some(CalendarHit::NotifyDismiss(7))
        );
        assert_eq!(
            hit_test(&l, l.prev_btn.x + 4.0, l.prev_btn.y + 4.0),
            Some(CalendarHit::PrevMonth)
        );
    }
}
