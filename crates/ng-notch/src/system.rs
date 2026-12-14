// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem olaylarının kısa genişleme çizimi (E-01..E-12; ADR 0041; Figma `248:20573`).
//!
//! Düzen Figma "03 · Kısa genişleme — v2 biçimi"nden: yükseklik 40, yatay boşluk 16, solda
//! 20×20 ikon, ortada başlık (13/600) ve varsa alt satır (12/400, ikincil), sağda rozet ya
//! da 24×12 pil (`Bileşen/Pil`). Sırada olay varsa alt satır "Sırada: …" olur ve en sağda
//! kuyruk noktaları görünür (E-12).

use std::collections::VecDeque;

use ng_core::{ModuleId, NoticeTone, SystemGroup, SystemIcon, SystemNotice, ViewState};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, draw_battery_badge, rounded, style};
use crate::panel::Hit;
use crate::state::Phase;

/// Sistem olaylarını sunan modülün kimliği (`ng-mod-system`).
pub(crate) const ID: ModuleId = "system";

const PAD: f32 = 16.0;
const ICON: f32 = 20.0;
const GAP: f32 = 10.0;
const SLIDER_W: f32 = 150.0;
const SLIDER_MIN_W: f32 = 320.0;
/// Kuyruk noktası çapı, noktalar arası boşluk ve en çok nokta (Figma `Nokta Göstergesi`).
const DOT: f32 = 5.0;
const DOT_GAP: f32 = 4.0;
const MAX_DOTS: usize = 3;
/// Durum noktası çapı (Figma `248:21388` kamera bildirimi).
const STATUS_DOT: f32 = 8.0;
const MIN_W: f32 = 240.0;
const MAX_W: f32 = 400.0;

/// Sistem olayı HUD üzerinde fare isabet hedefi (E-03, E-09, X-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemHit {
    Icon,
    Slider(u8),
}

/// Kısa genişleme kuyruğunda aynı grup birleştirme sonucu (E-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coalesce {
    /// Etkin kısa genişlemedeki aynı grup olayı yerinde güncellendi.
    ReplaceActive,
    /// Kuyrukta bekleyen aynı grup olayı yerinde güncellendi.
    ReplacedQueued,
    /// Eşleşme yok: normal akışla gösterilir veya sıraya alınır.
    Enqueue,
}

/// Aynı `SystemGroup` içindeki art arda olayları (ör. Caps Lock aç/kapa veya ses/parlaklık
/// adımları) sıraya eklemek yerine yerinde günceller; farklı gruplar sıraya girer (E-12).
pub(crate) fn coalesce(
    phase: Phase,
    active: &mut Option<(ModuleId, ViewState)>,
    pulses: &mut VecDeque<(ModuleId, ViewState)>,
    showing_now: bool,
    module: ModuleId,
    view: &ViewState,
) -> Coalesce {
    if showing_now || module != ID {
        return Coalesce::Enqueue;
    }
    let Some(new_sys) = view.system() else {
        return Coalesce::Enqueue;
    };
    if phase == Phase::Short
        && let Some((cur_mod, cur_view)) = active.as_mut()
        && *cur_mod == ID
        && cur_view.system().is_some_and(|s| s.group == new_sys.group)
    {
        *cur_view = view.clone();
        return Coalesce::ReplaceActive;
    }
    if let Some((_, queued_view)) = pulses
        .iter_mut()
        .find(|(m, v)| *m == ID && v.system().is_some_and(|s| s.group == new_sys.group))
    {
        *queued_view = view.clone();
        return Coalesce::ReplacedQueued;
    }
    Coalesce::Enqueue
}

/// Yalnızca ikon gösterilen bildirim (ör. "Ekran takıldı", Figma `248:20843`).
fn icon_only(n: &SystemNotice) -> bool {
    n.title.is_empty()
        && n.badge.is_empty()
        && n.battery.is_none()
        && n.slider.is_none()
        && n.dot.is_none()
}

/// Kısa genişlemenin genişliği (DIP; `layout` en az 240, en çok açık genişlik ile kısar).
/// `measure`: yazı genişliği (metin, boyut, ağırlık); çizimdeki DirectWrite ölçümü.
pub(crate) fn width(
    n: &SystemNotice,
    queued: usize,
    next: Option<&str>,
    measure: impl Fn(&str, f32, u16) -> f32,
) -> f32 {
    if icon_only(n) {
        return MIN_W;
    }
    let dots = dots_width(queued);
    if n.slider.is_some() {
        let title_w = measure(&n.title, tokens::r#type::TYPE_13, 600).ceil();
        let right = measure(&n.badge, tokens::r#type::TYPE_13, 600)
            .max(24.0)
            .ceil();
        let w = PAD + ICON + GAP + title_w + GAP + SLIDER_W + GAP + right + dots + PAD;
        return w.clamp(SLIDER_MIN_W, MAX_W);
    }
    let small = |t: &str| measure(t, tokens::r#type::TYPE_12, 400);
    let below = if n.subtitle.is_empty() {
        // "Sırada: …" için önek payı (çeviriye göre değişir) ile birlikte.
        next.filter(|_| queued > 0).map_or(0.0, |t| small(t) + 54.0)
    } else {
        small(&n.subtitle)
    };
    let text = measure(&n.title, tokens::r#type::TYPE_13, 600).max(below);
    let right = if n.battery.is_some() {
        // Yüzde + 24×12 pil (+ şimşek).
        72.0
    } else if n.dot.is_some() && n.badge.is_empty() {
        STATUS_DOT + GAP
    } else {
        measure(&n.badge, tokens::r#type::TYPE_13, 600)
    };
    let w = PAD + ICON + GAP + text.ceil() + 16.0 + right.ceil() + dots + PAD;
    w.clamp(MIN_W, MAX_W)
}

fn dots_width(queued: usize) -> f32 {
    if queued == 0 {
        return 0.0;
    }
    let k = queued.min(MAX_DOTS) + 1;
    k as f32 * DOT + (k - 1) as f32 * DOT_GAP + GAP
}

/// Kaydırıcı HUD iz dikdörtgeni (şeklin sol üstüne göre DIP); çizim ve isabet ortak kullanır.
fn slider_track(
    w: f32,
    h: f32,
    n: &SystemNotice,
    queued: usize,
    measure: impl Fn(&str, f32, u16) -> f32,
) -> Option<RectDip> {
    n.slider?;
    let mut right = w - PAD - dots_width(queued);
    if !n.badge.is_empty() {
        let badge_w = measure(&n.badge, tokens::r#type::TYPE_13, 600).ceil();
        right -= badge_w + GAP;
    }
    let x = PAD + ICON + GAP;
    let room = (right - x).max(0.0);
    let title_w = measure(&n.title, tokens::r#type::TYPE_13, 600)
        .ceil()
        .min(room);
    let bar_x = x + title_w + GAP;
    let bar_w = (right - bar_x).max(0.0);
    (bar_w >= 16.0).then_some(RectDip::new(bar_x, (h - 4.0) / 2.0, bar_w, 4.0))
}

fn level_at(track: RectDip, dx: f32) -> u8 {
    (((dx - track.x) / track.w).clamp(0.0, 1.0) * 100.0).round() as u8
}

/// HUD kaydırıcısı sürüklenirken yatay konumdan 0..=100 yüzdesi üretir.
pub(crate) fn slider_level_at(
    w: f32,
    h: f32,
    n: &SystemNotice,
    queued: usize,
    dx: f32,
    measure: impl Fn(&str, f32, u16) -> f32,
) -> Option<u8> {
    let t = slider_track(w, h, n, queued, measure)?;
    Some(level_at(t, dx))
}

/// Ses / Parlaklık HUD kısa genişlemesi için fare isabet testi (DIP, şeklin sol üstüne göre).
pub(crate) fn hit(
    w: f32,
    h: f32,
    n: &SystemNotice,
    queued: usize,
    dx: f32,
    dy: f32,
    measure: impl Fn(&str, f32, u16) -> f32,
) -> Option<SystemHit> {
    if dx < 0.0 || dy < 0.0 || dx >= w || dy >= h {
        return None;
    }
    if n.group == SystemGroup::Volume && dx < PAD + ICON + GAP / 2.0 {
        return Some(SystemHit::Icon);
    }
    let track = slider_track(w, h, n, queued, measure)?;
    (dx >= track.x - 8.0 && dx <= track.x + track.w + 8.0)
        .then_some(SystemHit::Slider(level_at(track, dx)))
}

fn tone(c: &Ctx<'_>, t: NoticeTone, neutral: Color) -> Color {
    match t {
        NoticeTone::Neutral => neutral,
        NoticeTone::Accent => c.look.accent(),
        NoticeTone::Success => c.c(tokens::color::SUCCESS),
        NoticeTone::Warning => c.c(tokens::color::WARNING),
        NoticeTone::Danger => c.c(tokens::color::DANGER),
    }
}

fn icon_of(i: SystemIcon) -> Icon {
    match i {
        SystemIcon::Charge => Icon::Sarj,
        SystemIcon::Battery => Icon::Pil,
        SystemIcon::Warning => Icon::Uyari,
        SystemIcon::CapsLock => Icon::Caps,
        SystemIcon::NumLock => Icon::Num,
        SystemIcon::PowerSaver => Icon::Yaprak,
        SystemIcon::PowerBalanced => Icon::Denge,
        SystemIcon::PowerPerformance => Icon::Hiz,
        SystemIcon::Display => Icon::Ekran,
        SystemIcon::Volume => Icon::Ses,
        SystemIcon::VolumeMute => Icon::SesKapali,
        SystemIcon::Mic => Icon::Mikrofon,
        SystemIcon::MicMute => Icon::MikrofonKapali,
        SystemIcon::Brightness => Icon::Parlaklik,
        SystemIcon::Bluetooth => Icon::Bluetooth,
        SystemIcon::Headphones => Icon::Kulaklik,
        SystemIcon::HeadphonesOff => Icon::KulaklikKapali,
        SystemIcon::Wifi => Icon::Wifi,
        SystemIcon::WifiOff => Icon::WifiKapali,
        SystemIcon::Radio => Icon::Ucak,
        SystemIcon::Camera => Icon::Kamera,
        SystemIcon::Power => Icon::Guc,
    }
}

/// Sistem olayını kısa genişleme şekline çizer.
pub(crate) fn paint(p: &mut Painter<'_>, c: &Ctx<'_>, n: &SystemNotice) {
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let icon_color = tone(c, n.icon_tone, primary);
    if icon_only(n) {
        p.icon(
            icon_of(n.icon),
            c.at(RectDip::new((w - ICON) / 2.0, (h - ICON) / 2.0, ICON, ICON)),
            icon_color,
        );
        return;
    }
    if n.group == SystemGroup::Volume && c.ui.hover == Hit::System(SystemHit::Icon) {
        p.fill_shape(
            rounded(
                c.at(RectDip::new(
                    PAD + ICON / 2.0 - 14.0,
                    (h - 28.0) / 2.0,
                    28.0,
                    28.0,
                )),
                14.0,
            ),
            Color { a: 0.08, ..primary },
        );
    }
    p.icon(
        icon_of(n.icon),
        c.at(RectDip::new(PAD, (h - ICON) / 2.0, ICON, ICON)),
        icon_color,
    );

    // Sağdan sola: kuyruk noktaları, sonra pil ya da rozet.
    let mut right = w - PAD;
    if c.pulse_queued > 0 {
        let k = c.pulse_queued.min(MAX_DOTS) + 1;
        let total = k as f32 * DOT + (k - 1) as f32 * DOT_GAP;
        let x0 = right - total;
        for i in 0..k {
            let color = if i == 0 {
                primary
            } else {
                Color {
                    a: secondary.a * 0.5,
                    ..secondary
                }
            };
            let x = x0 + i as f32 * (DOT + DOT_GAP);
            p.fill_shape(
                rounded(c.at(RectDip::new(x, (h - DOT) / 2.0, DOT, DOT)), DOT / 2.0),
                color,
            );
        }
        right = x0 - GAP;
    }
    if let Some((pct, charging)) = n.battery {
        let cy = c.shape.rect.y + h / 2.0;
        let r = c.shape.rect.x + right;
        let left = draw_battery_badge(p, c, r, cy, pct, charging) - c.shape.rect.x;
        right = left - GAP;
    } else if let Some(dot_tone) = n.dot {
        let dot_x = right - STATUS_DOT;
        let dot_y = (h - STATUS_DOT) / 2.0;
        p.fill_shape(
            rounded(
                c.at(RectDip::new(dot_x, dot_y, STATUS_DOT, STATUS_DOT)),
                STATUS_DOT / 2.0,
            ),
            tone(c, dot_tone, primary),
        );
        right = dot_x - GAP;
    } else if !n.badge.is_empty() {
        let badge_w = p.text_width(&n.badge, tokens::r#type::TYPE_13, 600).ceil();
        let neutral = if n.slider.is_some() || n.group == SystemGroup::Welcome {
            primary
        } else {
            secondary
        };
        let ink = tone(c, n.badge_tone, neutral);
        p.text(
            &n.badge,
            c.at(RectDip::new(
                right - badge_w - 1.0,
                (h - 18.0) / 2.0,
                badge_w + 1.0,
                18.0,
            )),
            style(tokens::r#type::TYPE_13, 600, ink, Align::End),
        );
        right -= badge_w + GAP;
    }

    // Orta: kaydırıcı HUD (Ses / Parlaklık, Figma 248:20691 & 248:20817) ya da başlık + alt satır.
    let x = PAD + ICON + GAP;
    let room = (right - x).max(0.0);
    if let Some(pct) = n.slider {
        let title_w = p
            .text_width(&n.title, tokens::r#type::TYPE_13, 600)
            .ceil()
            .min(room);
        p.text(
            &n.title,
            c.at(RectDip::new(x, (h - 18.0) / 2.0, title_w, 18.0)),
            style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
        );
        let bar_x = x + title_w + GAP;
        let bar_w = (right - bar_x).max(0.0);
        if bar_w >= 16.0 {
            let active = c.ui.hud_drag == Some(n.group)
                || matches!(c.ui.hover, Hit::System(SystemHit::Slider(_)));
            let track_h = if active { 6.0 } else { 4.0 };
            let track_y = (h - track_h) / 2.0;
            let track_bg = Color {
                a: secondary.a * 0.28,
                ..secondary
            };
            p.fill_shape(
                rounded(
                    c.at(RectDip::new(bar_x, track_y, bar_w, track_h)),
                    track_h / 2.0,
                ),
                track_bg,
            );
            let frac = f32::from(pct.min(100)) / 100.0;
            let fill_w = bar_w * frac;
            if fill_w > 0.5 {
                p.fill_shape(
                    rounded(
                        c.at(RectDip::new(bar_x, track_y, fill_w, track_h)),
                        track_h / 2.0,
                    ),
                    c.look.accent(),
                );
            }
            let knob_d = if active { 14.0 } else { 12.0 };
            let knob_r = knob_d / 2.0;
            let knob_x = (bar_x + fill_w)
                .clamp(bar_x + knob_r, (bar_x + bar_w - knob_r).max(bar_x + knob_r));
            p.fill_shape(
                rounded(
                    c.at(RectDip::new(
                        knob_x - knob_r,
                        (h - knob_d) / 2.0,
                        knob_d,
                        knob_d,
                    )),
                    knob_r,
                ),
                primary,
            );
        }
        return;
    }
    let next = c
        .pulse_next
        .filter(|_| c.pulse_queued > 0 && n.subtitle.is_empty())
        .map(|t| c.texts.system_next.replace("{next}", t));
    let below = if n.subtitle.is_empty() {
        next.as_deref()
    } else {
        Some(n.subtitle.as_str())
    };
    match below {
        Some(b) => {
            p.text(
                &n.title,
                c.at(RectDip::new(x, 3.0, room, 18.0)),
                style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
            );
            p.text(
                b,
                c.at(RectDip::new(x, 20.0, room, 16.0)),
                style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
            );
        }
        None => p.text(
            &n.title,
            c.at(RectDip::new(x, (h - 18.0) / 2.0, room, 18.0)),
            style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{Detail, NoticeTone, SystemGroup, SystemIcon};

    fn notice(title: &str, subtitle: &str, badge: &str) -> SystemNotice {
        SystemNotice {
            group: SystemGroup::CapsLock,
            icon: SystemIcon::CapsLock,
            icon_tone: NoticeTone::Neutral,
            title: title.into(),
            subtitle: subtitle.into(),
            badge: badge.into(),
            badge_tone: NoticeTone::Neutral,
            battery: None,
            slider: None,
            dot: None,
        }
    }

    fn sys_view(group: SystemGroup, badge: &str) -> ViewState {
        ViewState {
            icon: ID,
            primary: "Caps Lock".into(),
            detail: Some(Box::new(Detail::System(SystemNotice {
                group,
                ..notice("Caps Lock", "", badge)
            }))),
            ..ViewState::default()
        }
    }

    #[test]
    fn coalesce_replaces_same_group_and_queues_distinct_groups() {
        let mut active = Some((ID, sys_view(SystemGroup::CapsLock, "Açık")));
        let mut q = VecDeque::new();
        // Etkinle aynı grup -> yerinde güncellenir, sıra oluşmaz.
        assert_eq!(
            coalesce(
                Phase::Short,
                &mut active,
                &mut q,
                false,
                ID,
                &sys_view(SystemGroup::CapsLock, "Kapalı"),
            ),
            Coalesce::ReplaceActive
        );
        assert!(q.is_empty());
        assert_eq!(active.as_ref().unwrap().1.system().unwrap().badge, "Kapalı");

        // Farklı grup -> sıraya girer.
        let num = sys_view(SystemGroup::NumLock, "Açık");
        assert_eq!(
            coalesce(Phase::Short, &mut active, &mut q, false, ID, &num),
            Coalesce::Enqueue
        );
        q.push_back((ID, num));

        // Kuyruktaki ile aynı grup -> kuyruktakini yerinde günceller.
        assert_eq!(
            coalesce(
                Phase::Short,
                &mut active,
                &mut q,
                false,
                ID,
                &sys_view(SystemGroup::NumLock, "Kapalı"),
            ),
            Coalesce::ReplacedQueued
        );
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].1.system().unwrap().badge, "Kapalı");
    }

    #[test]
    fn width_is_bounded_and_grows_with_content() {
        // Her karakter 7 DIP genişliğinde sahte ölçüm.
        let m = |t: &str, _: f32, _: u16| t.chars().count() as f32 * 7.0;
        let plain = notice("Caps Lock", "", "Açık");
        assert_eq!(width(&plain, 0, None, m), MIN_W);
        let long = notice(
            "Pil tasarrufu açıldı ve parlaklık otomatik olarak düşürüldü",
            "Kalan ≈ 3 sa 20 dk ve cihaz ayarlarıyla ilgili çok daha uzun bir açıklama metni",
            "",
        );
        assert_eq!(width(&long, 0, None, m), MAX_W);
        // Yalnız ikon en küçük genişlikte.
        assert_eq!(width(&notice("", "", ""), 0, None, m), MIN_W);
        // Kuyruk noktaları ve "Sırada" ipucu genişliği küçültmez.
        let mid = notice("Bluetooth bağlantısı", "", "Açık");
        assert!(width(&mid, 2, Some("Wi-Fi bağlandı"), m) >= width(&mid, 0, None, m));
    }

    #[test]
    fn slider_hit_tests_icon_and_track_and_clamps() {
        let m = |t: &str, _: f32, _: u16| t.chars().count() as f32 * 7.0;
        let vol = SystemNotice {
            group: SystemGroup::Volume,
            icon: SystemIcon::Volume,
            title: "Ses".into(),
            badge: "50".into(),
            slider: Some(50),
            ..notice("", "", "")
        };
        let w = width(&vol, 0, None, m);
        let t = slider_track(w, 40.0, &vol, 0, m).unwrap();
        assert_eq!(hit(w, 40.0, &vol, 0, 20.0, 20.0, m), Some(SystemHit::Icon));
        assert_eq!(
            hit(w, 40.0, &vol, 0, t.x + t.w / 2.0, 20.0, m),
            Some(SystemHit::Slider(50))
        );
        assert_eq!(
            hit(w, 40.0, &vol, 0, t.x - 4.0, 20.0, m),
            Some(SystemHit::Slider(0))
        );
        assert_eq!(
            hit(w, 40.0, &vol, 0, t.x + t.w + 4.0, 20.0, m),
            Some(SystemHit::Slider(100))
        );
        assert_eq!(slider_level_at(w, 40.0, &vol, 0, -100.0, m), Some(0));
        assert_eq!(slider_level_at(w, 40.0, &vol, 0, 999.0, m), Some(100));

        // Sessiz ses bildiriminde de ikon tıklanabilir; kaydırıcı yok.
        let muted = SystemNotice {
            group: SystemGroup::Volume,
            icon: SystemIcon::VolumeMute,
            title: "Sessiz".into(),
            badge: String::new(),
            slider: None,
            ..notice("", "", "")
        };
        assert_eq!(
            hit(240.0, 40.0, &muted, 0, 20.0, 20.0, m),
            Some(SystemHit::Icon)
        );
        assert_eq!(hit(240.0, 40.0, &muted, 0, 120.0, 20.0, m), None);
    }

    #[test]
    fn dot_notice_counts_as_rich_and_reserves_width() {
        let m = |t: &str, _: f32, _: u16| t.chars().count() as f32 * 7.0;
        let cam = SystemNotice {
            group: SystemGroup::Camera,
            icon: SystemIcon::Camera,
            title: "Kamera kullanılıyor".into(),
            subtitle: "Zoom".into(),
            dot: Some(NoticeTone::Success),
            ..notice("", "", "")
        };
        assert!(!icon_only(&cam));
        assert!(width(&cam, 0, None, m) >= MIN_W);

        let mut active = Some((ID, sys_view(SystemGroup::Welcome, "20:14")));
        let mut q = VecDeque::new();
        assert_eq!(
            coalesce(
                Phase::Short,
                &mut active,
                &mut q,
                false,
                ID,
                &sys_view(SystemGroup::Camera, ""),
            ),
            Coalesce::Enqueue
        );
    }
}
