// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow sistem olayları (E-01..E-12, X-04; ADR 0041).
//!
//! Saf durum izleyici: platform olaylarını ([`Battery`], ses/mikrofon, parlaklık, kilit
//! tuşları, güç modu, monitör sayısı, Wi-Fi ve kablosuz radyolar) kısa genişleme
//! görünümlerine ([`ViewState`]) çevirir. Ağ, dosya ve log yok; hiçbir tuş vuruşu ya da
//! ağ adı kalıcı saklanmaz veya loglanmaz (E-11). Her olay türü ayarlardan ayrı ayrı
//! kapatılabilir (E-10).
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use ng_core::config::SystemEvents;
use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{
    Detail, ModuleId, NoticeTone, PrivacyState, SystemGroup, SystemIcon, SystemNotice,
    SystemSignal, ViewState,
};
use ng_platform::locks::LockKey;
use ng_platform::power::{Battery, PowerMode};

/// Notch'a sunum yapan modülün kimliği.
pub const ID: ModuleId = "system";

/// Düşük pil eşiği (uyarı) ve kritik pil eşiği, yüzde.
const LOW: u8 = 20;
const CRITICAL: u8 = 10;
/// Uyku dönüşü + hemen ardından kilit açma ikilisinde çift karşılamayı önler (E-13).
const WELCOME_COOLDOWN: Duration = Duration::from_secs(10);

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
    pub volume: String,
    pub volume_muted: String,
    pub mic_on: String,
    pub mic_off: String,
    pub brightness: String,
    pub bluetooth: String,
    pub bt_disconnected: String,
    pub wifi_connected: String,
    pub wifi_disconnected: String,
    pub radios: String,
    pub audio_output: String,
    pub camera_in_use: String,
    pub unknown_app: String,
    pub welcome_back: String,
    pub asleep_hm: String,
    pub asleep_m: String,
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
            volume: t("system-volume"),
            volume_muted: t("system-volume-muted"),
            mic_on: t("system-mic-on"),
            mic_off: t("system-mic-off"),
            brightness: t("system-brightness"),
            bluetooth: t("system-bluetooth"),
            bt_disconnected: t("system-bt-disconnected"),
            wifi_connected: t("system-wifi-connected"),
            wifi_disconnected: t("system-wifi-disconnected"),
            radios: t("system-radios"),
            audio_output: t("system-audio-output"),
            camera_in_use: t("system-camera-in-use"),
            unknown_app: t("privacy-unknown-app"),
            welcome_back: t("system-welcome-back"),
            asleep_hm: t("system-asleep-hm"),
            asleep_m: t("system-asleep-m"),
        }
    }

    fn asleep(&self, elapsed: Duration) -> String {
        let mins = elapsed.as_secs() / 60;
        if mins == 0 {
            return String::new();
        }
        let (h, m) = (mins / 60, mins % 60);
        if h > 0 {
            self.asleep_hm
                .replace("{h}", &h.to_string())
                .replace("{m}", &m.to_string())
        } else {
            self.asleep_m.replace("{m}", &mins.to_string())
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
    volume: Option<(u8, bool)>,
    mic_muted: Option<bool>,
    brightness: Option<u8>,
    wifi: Option<bool>,
    bt_batteries: Vec<(String, u8)>,
    camera_seen: bool,
    camera_active: bool,
    away_since: Option<Instant>,
    last_welcome: Option<Instant>,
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

fn notice(group: SystemGroup, icon: SystemIcon) -> SystemNotice {
    SystemNotice {
        group,
        icon,
        icon_tone: NoticeTone::Neutral,
        title: String::new(),
        subtitle: String::new(),
        badge: String::new(),
        badge_tone: NoticeTone::Neutral,
        battery: None,
        slider: None,
        dot: None,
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
            volume: None,
            mic_muted: None,
            brightness: None,
            wifi: None,
            bt_batteries: Vec::new(),
            camera_seen: false,
            camera_active: false,
            away_since: None,
            last_welcome: None,
        }
    }

    pub fn set_config(&mut self, cfg: SystemEvents) {
        self.cfg = cfg;
    }

    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
    }

    /// Arka plan kaynaklarından gelen tipli sistem sinyalini görünüm durumuna çevirir.
    pub fn on_signal(&mut self, sig: &SystemSignal) -> Option<ViewState> {
        match sig {
            SystemSignal::Volume { percent, muted } => self.on_volume(*percent, *muted),
            SystemSignal::Mic { muted } => self.on_mic(*muted),
            SystemSignal::OutputDevice { name } => self.on_audio_output(name),
            SystemSignal::Wifi { connected, ssid } => self.on_wifi(*connected, ssid),
            SystemSignal::BluetoothRadio(on) => self.on_bluetooth_radio(*on),
            SystemSignal::BluetoothDevice {
                name,
                audio,
                connected,
                battery,
            } => self.on_bluetooth_device(name, *audio, *connected, *battery),
            SystemSignal::RadiosOff(off) => self.on_radios_off(*off),
        }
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
                ..notice(SystemGroup::Power, SystemIcon::Charge)
            }));
            return out;
        }
        if !b.charging && before.charging {
            out.push(view(SystemNotice {
                title: self.texts.on_battery.clone(),
                subtitle: self.texts.remaining(b.life_secs),
                battery: b.percent.map(|p| (p, false)),
                ..notice(SystemGroup::Power, SystemIcon::Battery)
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
                    ..notice(SystemGroup::Power, SystemIcon::Warning)
                }));
            } else if pct <= LOW && pct > CRITICAL && !self.warned_low {
                self.warned_low = true;
                out.clear();
                out.push(view(SystemNotice {
                    icon_tone: NoticeTone::Warning,
                    title: self.texts.low_battery.clone(),
                    subtitle: self.texts.low_battery_hint.clone(),
                    battery: Some((pct, false)),
                    ..notice(SystemGroup::Power, SystemIcon::Battery)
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
        let (group, icon, name) = match key {
            LockKey::Caps => (
                SystemGroup::CapsLock,
                SystemIcon::CapsLock,
                &self.texts.caps_lock,
            ),
            LockKey::Num => (
                SystemGroup::NumLock,
                SystemIcon::NumLock,
                &self.texts.num_lock,
            ),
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
            ..notice(group, icon)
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
            ..notice(SystemGroup::PowerMode, icon)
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
            notice(SystemGroup::Display, SystemIcon::Display)
        } else {
            SystemNotice {
                title: self.texts.display_removed.clone(),
                ..notice(SystemGroup::Display, SystemIcon::Display)
            }
        }))
    }

    /// Ses düzeyi veya sessize alma değişti (E-03, X-04). İlk çağrı başlangıçtır.
    pub fn on_volume(&mut self, percent: u8, muted: bool) -> Option<ViewState> {
        let pct = percent.min(100);
        let before = self.volume.replace((pct, muted));
        if before.is_none() || before == Some((pct, muted)) || !self.cfg.audio {
            return None;
        }
        if muted || pct == 0 {
            Some(view(SystemNotice {
                title: self.texts.volume_muted.clone(),
                badge: if muted { String::new() } else { "0".to_owned() },
                slider: if muted { None } else { Some(0) },
                ..notice(SystemGroup::Volume, SystemIcon::VolumeMute)
            }))
        } else {
            Some(view(SystemNotice {
                title: self.texts.volume.clone(),
                badge: pct.to_string(),
                slider: Some(pct),
                ..notice(SystemGroup::Volume, SystemIcon::Volume)
            }))
        }
    }

    /// Mikrofon sessize alma değişti (E-03). İlk çağrı başlangıçtır.
    pub fn on_mic(&mut self, muted: bool) -> Option<ViewState> {
        let before = self.mic_muted.replace(muted);
        if before.is_none() || before == Some(muted) || !self.cfg.audio {
            return None;
        }
        if muted {
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Danger,
                title: self.texts.mic_off.clone(),
                badge: self.texts.off.clone(),
                badge_tone: NoticeTone::Danger,
                ..notice(SystemGroup::Mic, SystemIcon::MicMute)
            }))
        } else {
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Success,
                title: self.texts.mic_on.clone(),
                badge: self.texts.on.clone(),
                badge_tone: NoticeTone::Success,
                ..notice(SystemGroup::Mic, SystemIcon::Mic)
            }))
        }
    }

    /// Ekran parlaklığı değişti (E-09, X-04). İlk çağrı başlangıçtır.
    pub fn on_brightness(&mut self, percent: u8) -> Option<ViewState> {
        let pct = percent.min(100);
        let before = self.brightness.replace(pct);
        if before.is_none() || before == Some(pct) || !self.cfg.display {
            return None;
        }
        Some(view(SystemNotice {
            title: self.texts.brightness.clone(),
            badge: pct.to_string(),
            slider: Some(pct),
            ..notice(SystemGroup::Brightness, SystemIcon::Brightness)
        }))
    }

    /// Wi-Fi bağlantısı kuruldu veya koptu (E-07). SSID hiçbir yerde saklanmaz (E-11).
    pub fn on_wifi(&mut self, connected: bool, ssid: &str) -> Option<ViewState> {
        let before = self.wifi.replace(connected);
        if !connected && before == Some(false) {
            return None;
        }
        if !self.cfg.wifi {
            return None;
        }
        if connected {
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Success,
                title: self.texts.wifi_connected.clone(),
                subtitle: ssid.to_owned(),
                ..notice(SystemGroup::Wifi, SystemIcon::Wifi)
            }))
        } else {
            Some(view(SystemNotice {
                title: self.texts.wifi_disconnected.clone(),
                badge: self.texts.off.clone(),
                ..notice(SystemGroup::Wifi, SystemIcon::WifiOff)
            }))
        }
    }

    /// Bluetooth radyo açıldı veya kapandı (E-05). Başlangıç süzmesi `RadioWatch` içindedir.
    pub fn on_bluetooth_radio(&self, on: bool) -> Option<ViewState> {
        if !self.cfg.bluetooth {
            return None;
        }
        let (icon_tone, badge, badge_tone) = if on {
            (
                NoticeTone::Accent,
                self.texts.on.clone(),
                NoticeTone::Accent,
            )
        } else {
            (
                NoticeTone::Neutral,
                self.texts.off.clone(),
                NoticeTone::Neutral,
            )
        };
        Some(view(SystemNotice {
            icon_tone,
            title: self.texts.bluetooth.clone(),
            badge,
            badge_tone,
            ..notice(SystemGroup::Bluetooth, SystemIcon::Bluetooth)
        }))
    }

    /// Bluetooth aygıt bağlandı veya ayrıldı (E-05, X-07; Figma `248:21022` & `248:21052`).
    /// Aygıt adı yalnızca ekranda göstermek için geçicidir; saklanmaz veya loglanmaz (NF-09).
    pub fn on_bluetooth_device(
        &mut self,
        name: &str,
        audio: bool,
        connected: bool,
        battery: Option<u8>,
    ) -> Option<ViewState> {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            self.bt_batteries
                .retain(|(n, _)| !n.eq_ignore_ascii_case(trimmed));
            if connected && let Some(pct) = battery {
                self.bt_batteries.push((trimmed.to_owned(), pct.min(100)));
            }
        }
        if !self.cfg.bluetooth {
            return None;
        }
        if connected {
            let title = if trimmed.is_empty() {
                self.texts.bluetooth.clone()
            } else {
                trimmed.to_owned()
            };
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Accent,
                title,
                battery: battery.map(|p| (p.min(100), false)),
                ..notice(
                    SystemGroup::BluetoothDevice,
                    if audio {
                        SystemIcon::Headphones
                    } else {
                        SystemIcon::Bluetooth
                    },
                )
            }))
        } else if audio {
            // Ses aygıtı ayrıldı: yalnızca kırmızı üstü çizili kulaklık ikonu (Figma `248:21052`).
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Danger,
                ..notice(SystemGroup::BluetoothDevice, SystemIcon::HeadphonesOff)
            }))
        } else {
            let title = if trimmed.is_empty() {
                self.texts.bluetooth.clone()
            } else {
                trimmed.to_owned()
            };
            Some(view(SystemNotice {
                icon_tone: NoticeTone::Danger,
                title,
                badge: self.texts.bt_disconnected.clone(),
                badge_tone: NoticeTone::Danger,
                ..notice(SystemGroup::BluetoothDevice, SystemIcon::Bluetooth)
            }))
        }
    }

    /// Varsayılan ses çıkış aygıtı değişti (E-13; Figma `248:21358`).
    /// Aygıt pil düzeyi bilinen eşli Bluetooth kulaklıksa sağda gösterilir.
    pub fn on_audio_output(&self, name: &str) -> Option<ViewState> {
        let trimmed = name.trim();
        if !self.cfg.audio || trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_lowercase();
        let battery = self
            .bt_batteries
            .iter()
            .find(|(n, _)| {
                let nl = n.to_lowercase();
                nl == lower || (nl.chars().count() >= 3 && lower.contains(&nl))
            })
            .map(|(_, p)| (*p, false));
        Some(view(SystemNotice {
            title: self.texts.audio_output.clone(),
            subtitle: trimmed.to_owned(),
            battery,
            ..notice(SystemGroup::AudioOutput, SystemIcon::Headphones)
        }))
    }

    /// Kamera etkinleşti kısa bildirimi (E-13, N-12; Figma `248:21388`).
    /// İlk anlık görüntü başlangıç sayılır; açılışta çalışan kamera gürültü çıkarmaz.
    pub fn on_privacy(&mut self, state: &PrivacyState) -> Option<ViewState> {
        let now_active = !state.camera.is_empty();
        let was_active = self.camera_active;
        self.camera_active = now_active;
        if !self.camera_seen {
            self.camera_seen = true;
            return None;
        }
        if !self.cfg.camera || was_active || !now_active {
            return None;
        }
        let app = state
            .camera
            .first()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.texts.unknown_app);
        Some(view(SystemNotice {
            title: self.texts.camera_in_use.clone(),
            subtitle: app.to_owned(),
            dot: Some(NoticeTone::Success),
            ..notice(SystemGroup::Camera, SystemIcon::Camera)
        }))
    }

    /// Bilgisayar uykuya geçti veya oturum kilitlendi (E-13). İlk zaman damgasını korur.
    pub fn on_away(&mut self, now: Instant) {
        self.away_since.get_or_insert(now);
    }

    /// Uykudan uyanma veya kilit açılışı karşılaması (E-13, NF-05; Figma `248:21449`).
    /// Hızlı ardışık `Resume` + `SessionUnlock` akışında 10 sn içinde tekrarlanmaz.
    pub fn on_welcome(&mut self, now: Instant, clock: &str) -> Option<ViewState> {
        let elapsed = self
            .away_since
            .take()
            .map(|t| now.saturating_duration_since(t));
        if !self.cfg.welcome {
            return None;
        }
        if self
            .last_welcome
            .is_some_and(|prev| now.saturating_duration_since(prev) < WELCOME_COOLDOWN)
        {
            return None;
        }
        self.last_welcome = Some(now);
        Some(view(SystemNotice {
            title: self.texts.welcome_back.clone(),
            subtitle: elapsed.map(|d| self.texts.asleep(d)).unwrap_or_default(),
            badge: clock.to_owned(),
            ..notice(SystemGroup::Welcome, SystemIcon::Power)
        }))
    }

    /// Kablosuz radyoların tümü kapatıldı veya yeniden açıldı (E-08).
    pub fn on_radios_off(&self, off: bool) -> Option<ViewState> {
        if !self.cfg.radios {
            return None;
        }
        let (icon_tone, badge, badge_tone) = if off {
            (
                NoticeTone::Warning,
                self.texts.off.clone(),
                NoticeTone::Warning,
            )
        } else {
            (
                NoticeTone::Accent,
                self.texts.on.clone(),
                NoticeTone::Accent,
            )
        };
        Some(view(SystemNotice {
            icon_tone,
            title: self.texts.radios.clone(),
            badge,
            badge_tone,
            ..notice(SystemGroup::Radio, SystemIcon::Radio)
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
            volume: "Ses".into(),
            volume_muted: "Sessiz".into(),
            mic_on: "Mikrofon açık".into(),
            mic_off: "Mikrofon kapalı".into(),
            brightness: "Parlaklık".into(),
            bluetooth: "Bluetooth".into(),
            bt_disconnected: "Ayrıldı".into(),
            wifi_connected: "Wi-Fi bağlandı".into(),
            wifi_disconnected: "Wi-Fi ayrıldı".into(),
            radios: "Kablosuz radyolar".into(),
            audio_output: "Ses çıkışı".into(),
            camera_in_use: "Kamera kullanılıyor".into(),
            unknown_app: "Uygulama".into(),
            welcome_back: "Tekrar hoş geldin".into(),
            asleep_hm: "{h} sa {m} dk uykuda".into(),
            asleep_m: "{m} dk uykuda".into(),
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
        assert!(t.on_battery(batt(64, false)).is_empty());
        let v = t.on_battery(batt(64, true));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Charge);
        assert_eq!(n.battery, Some((64, true)));
        let v = t.on_battery(batt(64, false));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Battery);
        assert_eq!(n.subtitle, "Kalan ≈ 3 sa 20 dk");
        assert!(t.on_battery(batt(63, false)).is_empty());
        let v = t.on_battery(batt(20, false));
        let n = only(&v);
        assert_eq!(n.icon_tone, NoticeTone::Warning);
        assert!(t.on_battery(batt(19, false)).is_empty());
        let v = t.on_battery(batt(10, false));
        let n = only(&v);
        assert_eq!(n.icon, SystemIcon::Warning);
        assert_eq!(n.icon_tone, NoticeTone::Danger);
        assert!(t.on_battery(batt(9, false)).is_empty());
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
        assert_eq!(n.group, SystemGroup::CapsLock);
        assert_eq!(n.badge_tone, NoticeTone::Accent);
        let v = t.on_lock(LockKey::Num, false).unwrap();
        let n = v.system().unwrap();
        assert_eq!((n.icon, n.badge.as_str()), (SystemIcon::NumLock, "Kapalı"));
        assert_eq!(n.group, SystemGroup::NumLock);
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
        assert!(t.on_monitors(1).is_none());
        let v = t.on_monitors(2).unwrap();
        let n = v.system().unwrap();
        assert!(n.title.is_empty() && n.badge.is_empty(), "yalnız ikon");
        let v = t.on_monitors(1).unwrap();
        assert_eq!(v.system().unwrap().title, "Ekran ayrıldı");
    }

    #[test]
    fn volume_mic_and_brightness_hud() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        assert!(t.on_volume(50, false).is_none());
        let v = t.on_volume(65, false).unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::Volume);
        assert_eq!(n.icon, SystemIcon::Volume);
        assert_eq!(n.slider, Some(65));
        assert_eq!(n.badge, "65");

        let v = t.on_volume(65, true).unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.icon, SystemIcon::VolumeMute);
        assert_eq!(n.title, "Sessiz");
        assert_eq!(n.slider, None);

        assert!(t.on_mic(false).is_none());
        let n = t.on_mic(true).unwrap();
        let n = n.system().unwrap();
        assert_eq!(n.group, SystemGroup::Mic);
        assert_eq!(n.icon, SystemIcon::MicMute);
        assert_eq!(n.badge_tone, NoticeTone::Danger);

        assert!(t.on_brightness(80).is_none());
        let n = t.on_brightness(72).unwrap();
        let n = n.system().unwrap();
        assert_eq!(n.group, SystemGroup::Brightness);
        assert_eq!(n.icon, SystemIcon::Brightness);
        assert_eq!(n.slider, Some(72));
        assert_eq!(n.badge, "72");
    }

    #[test]
    fn wifi_bluetooth_and_radios() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        let v = t.on_wifi(true, "Ev-WiFi").unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::Wifi);
        assert_eq!(n.icon, SystemIcon::Wifi);
        assert_eq!(n.subtitle, "Ev-WiFi");
        let v = t.on_wifi(false, "").unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.icon, SystemIcon::WifiOff);
        assert_eq!(n.badge, "Kapalı");
        // Tekrarlayan kopma yok sayılır.
        assert!(t.on_wifi(false, "").is_none());

        let v = t.on_bluetooth_radio(true).unwrap();
        assert_eq!(v.system().unwrap().group, SystemGroup::Bluetooth);
        let v = t.on_radios_off(true).unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::Radio);
        assert_eq!(n.badge_tone, NoticeTone::Warning);
    }

    #[test]
    fn bluetooth_device_connect_battery_and_disconnect() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        let v = t
            .on_bluetooth_device("AirPods Pro", true, true, Some(78))
            .unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::BluetoothDevice);
        assert_eq!(n.icon, SystemIcon::Headphones);
        assert_eq!(n.title, "AirPods Pro");
        assert_eq!(n.battery, Some((78, false)));
        assert!(n.subtitle.is_empty());

        let v = t
            .on_bluetooth_device("AirPods Pro", true, false, None)
            .unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.icon, SystemIcon::HeadphonesOff);
        assert_eq!(n.icon_tone, NoticeTone::Danger);
        assert!(n.title.is_empty() && n.badge.is_empty() && n.battery.is_none());

        let v = t
            .on_bluetooth_device("MX Master", false, false, None)
            .unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.icon, SystemIcon::Bluetooth);
        assert_eq!(n.title, "MX Master");
        assert_eq!(n.badge, "Ayrıldı");

        let off = SystemEvents {
            bluetooth: false,
            ..SystemEvents::default()
        };
        assert!(
            SystemTracker::new(off, texts())
                .on_bluetooth_device("AirPods Pro", true, true, Some(90))
                .is_none()
        );
    }

    #[test]
    fn remaining_formats_hours_and_minutes() {
        let x = texts();
        assert_eq!(x.remaining(Some(3 * 3600 + 20 * 60)), "Kalan ≈ 3 sa 20 dk");
        assert_eq!(x.remaining(Some(45 * 60)), "Kalan ≈ 45 dk");
        assert_eq!(x.remaining(Some(10)), "Kalan ≈ 1 dk");
        assert_eq!(x.remaining(None), "");
    }

    #[test]
    fn audio_output_switches_and_enriches_bt_battery() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        assert!(t.on_audio_output("").is_none());
        let _ = t.on_bluetooth_device("AirPods Pro", true, true, Some(82));
        let v = t.on_audio_output("Kulaklık (AirPods Pro Stereo)").unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::AudioOutput);
        assert_eq!(n.icon, SystemIcon::Headphones);
        assert_eq!(n.title, "Ses çıkışı");
        assert_eq!(n.subtitle, "Kulaklık (AirPods Pro Stereo)");
        assert_eq!(n.battery, Some((82, false)));

        // Ayrılınca pil önbelleği temizlenir.
        let _ = t.on_bluetooth_device("AirPods Pro", true, false, None);
        let v = t.on_audio_output("Hoparlör").unwrap();
        assert_eq!(v.system().unwrap().battery, None);
    }

    #[test]
    fn camera_activation_skips_baseline_and_respects_toggle() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        let active = PrivacyState {
            camera: vec!["Zoom".into()],
            microphone: Vec::new(),
        };
        assert!(
            t.on_privacy(&active).is_none(),
            "açılışta kamera açıksa susar"
        );
        assert!(t.on_privacy(&active).is_none(), "süregelen kullanım");
        assert!(t.on_privacy(&PrivacyState::default()).is_none());
        let v = t.on_privacy(&active).unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::Camera);
        assert_eq!(n.icon, SystemIcon::Camera);
        assert_eq!(n.title, "Kamera kullanılıyor");
        assert_eq!(n.subtitle, "Zoom");
        assert_eq!(n.dot, Some(NoticeTone::Success));

        let off = SystemEvents {
            camera: false,
            ..SystemEvents::default()
        };
        let mut t2 = SystemTracker::new(off, texts());
        assert!(t2.on_privacy(&PrivacyState::default()).is_none());
        assert!(t2.on_privacy(&active).is_none());
    }

    #[test]
    fn welcome_debounces_and_formats_away_duration() {
        let mut t = SystemTracker::new(SystemEvents::default(), texts());
        let start = Instant::now();
        t.on_away(start);
        // Uyku + 2 sn sonra kilit: ilk zaman korunur, 2 sa 14 dk uyku çıkar.
        t.on_away(start + Duration::from_secs(7000));
        let wake = start + Duration::from_secs(2 * 3600 + 14 * 60);
        let v = t.on_welcome(wake, "20:14").unwrap();
        let n = v.system().unwrap();
        assert_eq!(n.group, SystemGroup::Welcome);
        assert_eq!(n.icon, SystemIcon::Power);
        assert_eq!(n.title, "Tekrar hoş geldin");
        assert_eq!(n.subtitle, "2 sa 14 dk uykuda");
        assert_eq!(n.badge, "20:14");

        // 10 sn içinde gelen SessionUnlock çift gösterim yapmaz.
        assert!(
            t.on_welcome(wake + Duration::from_secs(3), "20:14")
                .is_none()
        );

        // Sonraki uzun beklemede sadece dakika formatı.
        let later = wake + Duration::from_secs(60);
        t.on_away(later);
        let v = t
            .on_welcome(later + Duration::from_secs(5 * 60), "20:20")
            .unwrap();
        assert_eq!(v.system().unwrap().subtitle, "5 dk uykuda");

        // 60 sn altı ayrılıkta alt satır boş.
        let short = later + Duration::from_secs(400);
        t.on_away(short);
        let v = t
            .on_welcome(short + Duration::from_secs(20), "20:21")
            .unwrap();
        assert!(v.system().unwrap().subtitle.is_empty());

        let off = SystemEvents {
            welcome: false,
            ..SystemEvents::default()
        };
        let mut t2 = SystemTracker::new(off, texts());
        t2.on_away(start);
        assert!(t2.on_welcome(wake, "20:14").is_none());
    }
}
