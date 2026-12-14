// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow sistem olayları (E-01, E-02, E-04, E-06, E-09, E-10, E-11; ADR 0041).
//!
//! Saf durum izleyici: platform olaylarını ([`Battery`], kilit tuşları, güç modu, monitör
//! sayısı) kısa genişleme görünümlerine ([`ViewState`]) çevirir. Ağ, dosya ve log yok;
//! hiçbir tuş vuruşu ya da kişisel veri taşınmaz (E-11). Her olay türü ayarlardan ayrı ayrı
//! kapatılabilir (E-10); ilk gelen değer yalnızca başlangıç değeridir, olay üretmez.
#![forbid(unsafe_code)]

use ng_core::config::SystemEvents;
use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{Detail, ModuleId, NoticeTone, SystemIcon, SystemNotice, ViewState};
use ng_platform::locks::LockKey;
use ng_platform::power::{Battery, PowerMode};

/// Notch'a sunum yapan modülün kimliği.
pub const ID: ModuleId = "system";

/// Düşük pil eşiği (uyarı) ve kritik pil eşiği, yüzde.
const LOW: u8 = 20;
const CRITICAL: u8 = 10;

/// Arayüz metinleri; `{h}` ve `{m}` kullanımda doldurulur.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub on: String,
    pub off: String,
    pub on_battery: String,
    pub remaining_hm: String,
    pub remaining_m: String,
    pub low_battery: String,
    pub low_battery_hint: String,
    pub critical_battery: String,
    pub critical_battery_hint: String,
    pub caps_lock: String,
    pub num_lock: String,
    pub power_mode: String,
    pub power_saver: String,
    pub power_balanced: String,
    pub power_performance: String,
    pub display_removed: String,
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        let mut args = FluentArgs::new();
        args.set("h", "{h}".to_owned());
        args.set("m", "{m}".to_owned());
        let t = |key: &str| i.t_args(key, Some(&args));
        Self {
            on: t("system-on"),
            off: t("system-off"),
            on_battery: t("system-on-battery"),
            remaining_hm: t("system-remaining-hm"),
            remaining_m: t("system-remaining-m"),
            low_battery: t("system-low-battery"),
            low_battery_hint: t("system-low-battery-hint"),
            critical_battery: t("system-critical-battery"),
            critical_battery_hint: t("system-critical-battery-hint"),
            caps_lock: t("system-caps-lock"),
            num_lock: t("system-num-lock"),
            power_mode: t("system-power-mode"),
            power_saver: t("system-power-saver"),
            power_balanced: t("system-power-balanced"),
            power_performance: t("system-power-performance"),
            display_removed: t("system-display-removed"),
        }
    }

    /// "Kalan ≈ 3 sa 20 dk"; süre bilinmiyorsa boş.
    fn remaining(&self, secs: Option<u32>) -> String {
        let Some(s) = secs else { return String::new() };
        let (h, m) = (s / 3600, s % 3600 / 60);
        if h > 0 {
            self.remaining_hm
                .replace("{h}", &h.to_string())
                .replace("{m}", &m.to_string())
        } else {
            self.remaining_m.replace("{m}", &m.max(1).to_string())
        }
    }
}

/// Sistem olaylarını izler ve kısa genişleme görünümleri üretir.
#[derive(Debug)]
pub struct SystemTracker {
    cfg: SystemEvents,
    texts: Texts,
    battery: Option<Battery>,
    warned_low: bool,
    warned_critical: bool,
    mode: Option<PowerMode>,
    monitors: Option<usize>,
}

fn view(n: SystemNotice) -> ViewState {
    ViewState {
        icon: ID,
        // Sıradaki olay ipucu için kısa başlık (E-12: "Sırada: …").
        primary: if n.title.is_empty() {
            n.badge.clone()
        } else {
            n.title.clone()
        },
        detail: Some(Box::new(Detail::System(n))),
        ..ViewState::default()
    }
}

fn notice(icon: SystemIcon) -> SystemNotice {
    SystemNotice {
        icon,
        icon_tone: NoticeTone::Neutral,
        title: String::new(),
        subtitle: String::new(),
        badge: String::new(),
        badge_tone: NoticeTone::Neutral,
        battery: None,
    }
}

impl SystemTracker {
    pub fn new(cfg: SystemEvents, texts: Texts) -> Self {
        Self {
            cfg,
            texts,
            battery: None,
            warned_low: false,
            warned_critical: false,
            mode: None,
            monitors: None,
        }
    }

    pub fn set_config(&mut self, cfg: SystemEvents) {
        self.cfg = cfg;
    }

    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
    }

    /// Pil ya da güç kaynağı değişti (E-02). İlk çağrı başlangıç değeridir.
    pub fn on_battery(&mut self, b: Battery) -> Vec<ViewState> {
        let before = self.battery.replace(b);
        let Some(before) = before else {
            self.sync_warnings(b);
            return Vec::new();
        };
        if !self.cfg.power || b.percent.is_none() {
            self.sync_warnings(b);
            return Vec::new();
        }
        let mut out = Vec::new();
        if b.charging && !before.charging {
            self.warned_low = false;
            self.warned_critical = false;
            out.push(view(SystemNotice {
                icon_tone: NoticeTone::Success,
                battery: b.percent.map(|p| (p, true)),
                ..notice(SystemIcon::Charge)
            }));
            return out;
        }
        if !b.charging && before.charging {
            out.push(view(SystemNotice {
                title: self.texts.on_battery.clone(),
                subtitle: self.texts.remaining(b.life_secs),
                battery: b.percent.map(|p| (p, false)),
                ..notice(SystemIcon::Battery)
            }));
        }
        let pct = b.percent.unwrap_or(100);
        if !b.charging {
            if pct <= CRITICAL && !self.warned_critical {
                self.warned_critical = true;
                self.warned_low = true;
                out.clear();
                out.push(view(SystemNotice {
                    icon_tone: NoticeTone::Danger,
                    title: self.texts.critical_battery.clone(),
                    subtitle: self.texts.critical_battery_hint.clone(),
                    battery: Some((pct, false)),
                    ..notice(SystemIcon::Warning)
                }));
            } else if pct <= LOW && pct > CRITICAL && !self.warned_low {
                self.warned_low = true;
                out.clear();
                out.push(view(SystemNotice {
                    icon_tone: NoticeTone::Warning,
                    title: self.texts.low_battery.clone(),
                    subtitle: self.texts.low_battery_hint.clone(),
                    battery: Some((pct, false)),
                    ..notice(SystemIcon::Battery)
                }));
            }
        }
        self.sync_warnings(b);
        out
    }

    /// Eşiğin üstüne çıkınca uyarılar yeniden kurulur.
    fn sync_warnings(&mut self, b: Battery) {
        let pct = b.percent.unwrap_or(100);
        if pct > LOW {
            self.warned_low = false;
            self.warned_critical = false;
        } else if pct > CRITICAL {
            self.warned_critical = false;
        }
    }

    /// Caps Lock ya da Num Lock değişti (E-04). Tuş değeri hiçbir yerde saklanmaz (E-11).
    pub fn on_lock(&self, key: LockKey, on: bool) -> Option<ViewState> {
        if !self.cfg.locks {
            return None;
        }
        let (icon, name) = match key {
            LockKey::Caps => (SystemIcon::CapsLock, &self.texts.caps_lock),
            LockKey::Num => (SystemIcon::NumLock, &self.texts.num_lock),
        };
        Some(view(SystemNotice {
            title: name.clone(),
            badge: if on {
                self.texts.on.clone()
            } else {
                self.texts.off.clone()
            },
            badge_tone: if on {
                NoticeTone::Accent
            } else {
                NoticeTone::Neutral
            },
            ..notice(icon)
        }))
    }

    /// Güç modu değişti (E-06). İlk değer başlangıçtır.
    pub fn on_power_mode(&mut self, mode: PowerMode) -> Option<ViewState> {
        let before = self.mode.replace(mode);
        if before.is_none() || before == Some(mode) || !self.cfg.power_mode {
            return None;
        }
        let (icon, tone, text) = match mode {
            PowerMode::Saver => (
                SystemIcon::PowerSaver,
                NoticeTone::Success,
                &self.texts.power_saver,
            ),
            PowerMode::Balanced => (
                SystemIcon::PowerBalanced,
                NoticeTone::Neutral,
                &self.texts.power_balanced,
            ),
            PowerMode::Performance => (
                SystemIcon::PowerPerformance,
                NoticeTone::Warning,
                &self.texts.power_performance,
            ),
        };
        Some(view(SystemNotice {
            icon_tone: tone,
            title: self.texts.power_mode.clone(),
            badge: text.clone(),
            badge_tone: tone,
            ..notice(icon)
        }))
    }

    /// Bağlı monitör sayısı (E-09). Yalnızca takma ve çıkarma olay olur; çözünürlük
    /// değişimi aynı sayıyı verdiği için görmezden gelinir. İlk çağrı başlangıçtır.
    pub fn on_monitors(&mut self, count: usize) -> Option<ViewState> {
        let before = self.monitors.replace(count)?;
        if !self.cfg.display || count == before {
            return None;
        }
        Some(view(if count > before {
            // Ekran takıldı: yalnızca ikon (Figma `248:20843`).
            notice(SystemIcon::Display)
        } else {
            SystemNotice {
                title: self.texts.display_removed.clone(),
                ..notice(SystemIcon::Display)
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            on: "Açık".into(),
            off: "Kapalı".into(),
            on_battery: "Pilde".into(),
            remaining_hm: "Kalan ≈ {h} sa {m} dk".into(),
            remaining_m: "Kalan ≈ {m} dk".into(),
            low_battery: "Pil azalıyor".into(),
            critical_battery: "Pil kritik".into(),
            caps_lock: "Caps Lock".into(),
            num_lock: "Num Lock".into(),
            power_mode: "Güç modu".into(),
            power_saver: "Pil tasarrufu".into(),
            display_removed: "Ekran ayrıldı".into(),
            ..Texts::default()
        }
    }

    fn batt(percent: u8, charging: bool) -> Battery {
        Battery {
            percent: Some(percent),
            charging,
            life_secs: Some(3 * 3600 + 20 * 60),
        }
    }

    fn only(v: &[ViewState]) -> &SystemNotice {
        assert_eq!(v.len(), 1, "{v:?}");
        v[0].system().unwrap()
    }

    #[test]
    fn battery_plug_unplug_and_thresholds() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        // İlk değer başlangıçtır: olay yok.
        assert!(t.on_battery(batt(64, false)).is_empty());
        // Şarja takıldı.
        let v = t.on_battery(batt(64, true));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Charge);
        assert_eq!(n.battery, Some((64, true)));
        // Şarjdan çıkarıldı: kalan süre alt satırda.
        let v = t.on_battery(batt(64, false));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Battery);
        assert_eq!(n.subtitle, "Kalan ≈ 3 sa 20 dk");
        // Yüzde değişimi tek başına olay değildir.
        assert!(t.on_battery(batt(63, false)).is_empty());
        // %20: düşük pil, bir kez.
        let v = t.on_battery(batt(20, false));
        let n = only(&v);
        assert_eq!(n.icon_tone, NoticeTone::Warning);
        assert!(t.on_battery(batt(19, false)).is_empty());
        // %10: kritik, bir kez.
        let v = t.on_battery(batt(10, false));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Warning);
        assert_eq!(n.icon_tone, NoticeTone::Danger);
        assert!(t.on_battery(batt(9, false)).is_empty());
        // Şarj olup eşiğin üstüne çıkınca uyarılar yeniden kurulur.
        assert!(!t.on_battery(batt(40, true)).is_empty());
        assert!(!t.on_battery(batt(40, false)).is_empty());
        let v = t.on_battery(batt(20, false));
        assert_eq!(only(&v).icon_tone, NoticeTone::Warning);
    }

    #[test]
    fn battery_events_respect_the_toggle_and_missing_battery() {
        let off = SystemEvents {
            power: false,
            ..SystemEvents::default()
        };
        let mut t = SystemTracker::new(off, texts());
        t.on_battery(batt(50, false));
        assert!(t.on_battery(batt(50, true)).is_empty());
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        t.on_battery(Battery::default());
        assert!(t.on_battery(Battery::default()).is_empty());
    }

    #[test]
    fn locks_respect_toggle() {
        let t = SystemTracker::new(SystemEvents::default(), texts());
        let v = t.on_lock(LockKey::Caps, true).unwrap();
        let n = v.system().unwrap();
        assert_eq!((n.icon, n.badge.as_str()), (SystemIcon::CapsLock, "Açık"));
        assert_eq!(n.badge_tone, NoticeTone::Accent);
        let v = t.on_lock(LockKey::Num, false).unwrap();
        let n = v.system().unwrap();
        assert_eq!((n.icon, n.badge.as_str()), (SystemIcon::NumLock, "Kapalı"));
        let off = SystemEvents {
            locks: false,
            ..SystemEvents::default()
        };
        assert!(
            SystemTracker::new(off, texts())
                .on_lock(LockKey::Caps, true)
                .is_none()
        );
    }

    #[test]
    fn power_mode_skips_baseline_and_emits_changes() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        assert!(t.on_power_mode(PowerMode::Balanced).is_none());
        assert!(t.on_power_mode(PowerMode::Balanced).is_none());
        let v = t.on_power_mode(PowerMode::Saver).unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.icon, SystemIcon::PowerSaver);
        assert_eq!(n.badge, "Pil tasarrufu");
        assert_eq!(n.badge_tone, NoticeTone::Success);
    }

    #[test]
    fn monitors_ignore_resolution_changes() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        assert!(t.on_monitors(1).is_none());
        // Aynı sayı (çözünürlük değişimi): olay yok.
        assert!(t.on_monitors(1).is_none());
        let v = t.on_monitors(2).unwrap();
        let n = v.system().unwrap();
        assert!(n.title.is_empty() && n.badge.is_empty(), "yalnız ikon");
        let v = t.on_monitors(1).unwrap();
        assert_eq!(v.system().unwrap().title, "Ekran ayrıldı");
    }

    #[test]
    fn remaining_formats_hours_and_minutes() {
        let x = texts();
        assert_eq!(x.remaining(Some(3 * 3600 + 20 * 60)), "Kalan ≈ 3 sa 20 dk");
        assert_eq!(x.remaining(Some(45 * 60)), "Kalan ≈ 45 dk");
        assert_eq!(x.remaining(Some(10)), "Kalan ≈ 1 dk");
        assert_eq!(x.remaining(None), "");
    }
}
