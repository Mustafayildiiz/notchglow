// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem olaylarının kısa genişleme çizimi (E-01..E-12; ADR 0041; Figma `248:20573`).
//!
//! Düzen Figma "03 · Kısa genişleme — v2 biçimi"nden: yükseklik 40, yatay boşluk 16, solda
//! 20×20 ikon, ortada başlık (13/600) ve varsa alt satır (12/400, ikincil), sağda rozet ya
//! da 24×12 pil (`Bileşen/Pil`). Sırada olay varsa alt satır "Sırada: …" olur ve en sağda
//! kuyruk noktaları görünür (E-12).

use ng_core::{ModuleId, NoticeTone, SystemIcon, SystemNotice};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, draw_battery_badge, rounded, style};

/// Sistem olaylarını sunan modülün kimliği (`ng-mod-system`).
pub(crate) const ID: ModuleId = "system";

const PAD: f32 = 16.0;
const ICON: f32 = 20.0;
const GAP: f32 = 10.0;
/// Kuyruk noktası çapı, noktalar arası boşluk ve en çok nokta (Figma `Nokta Göstergesi`).
const DOT: f32 = 5.0;
const DOT_GAP: f32 = 4.0;
const MAX_DOTS: usize = 3;
const MIN_W: f32 = 240.0;
const MAX_W: f32 = 400.0;

/// Yalnızca ikon gösterilen bildirim (ör. "Ekran takıldı", Figma `248:20843`).
fn icon_only(n: &SystemNotice) -> bool {
    n.title.is_empty() && n.badge.is_empty() && n.battery.is_none()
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
    } else {
        measure(&n.badge, tokens::r#type::TYPE_13, 600)
    };
    let dots = if queued > 0 {
        let k = queued.min(MAX_DOTS) + 1;
        k as f32 * DOT + (k - 1) as f32 * DOT_GAP + GAP
    } else {
        0.0
    };
    let w = PAD + ICON + GAP + text.ceil() + 16.0 + right.ceil() + dots + PAD;
    w.clamp(MIN_W, MAX_W)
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
    } else if !n.badge.is_empty() {
        let badge_w = p.text_width(&n.badge, tokens::r#type::TYPE_13, 600).ceil();
        let ink = tone(c, n.badge_tone, secondary);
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

    // Orta: başlık ve alt satır.
    let x = PAD + ICON + GAP;
    let room = (right - x).max(0.0);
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
    use ng_core::{NoticeTone, SystemIcon};

    fn notice(title: &str, subtitle: &str, badge: &str) -> SystemNotice {
        SystemNotice {
            icon: SystemIcon::CapsLock,
            icon_tone: NoticeTone::Neutral,
            title: title.into(),
            subtitle: subtitle.into(),
            badge: badge.into(),
            badge_tone: NoticeTone::Neutral,
            battery: None,
        }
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
}
