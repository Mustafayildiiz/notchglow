// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem pil durumu (B-01) ve güç modu (E-06): `GetSystemPowerStatus` ile anlık pil yüzdesi
//! ve şarj bilgisi; `RegisterPowerSettingNotification` ile olay güdümlü güç modu.

use std::cell::Cell;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    SYSTEM_POWER_STATUS, UnregisterPowerSettingNotification,
};
use windows::Win32::System::SystemServices::{
    GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS, GUID_MAX_POWER_SAVINGS, GUID_MIN_POWER_SAVINGS,
    GUID_POWER_SAVING_STATUS, GUID_POWERSCHEME_PERSONALITY, GUID_TYPICAL_POWER_SAVINGS,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE;
use windows::core::GUID;

/// Bilgisayarın pil durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    /// 0..=100; masaüstünde pil yoksa ya da okunamazsa `None`.
    pub percent: Option<u8>,
    pub charging: bool,
    /// Tahmini kalan pil süresi, saniye (Windows bilmiyorsa `None`).
    pub life_secs: Option<u32>,
}

/// Güç modu (E-06): pil tasarrufu, dengeli ya da en iyi performans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerMode {
    Saver,
    Balanced,
    Performance,
}

/// Güç ayarı bildiriminin çözülmüş hâli.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PowerSettingEvent {
    /// Pil tasarrufu (Battery Saver) açıldı ya da kapandı.
    Saver(bool),
    /// Güç şeması kişiliği değişti.
    Personality(PowerMode),
    /// Ekran parlaklığı (0..=100; X-04).
    Brightness(u8),
}

/// `WM_POWERBROADCAST` (`PBT_POWERSETTINGCHANGE`) ile UI döngüsüne giden değişim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PowerBroadcast {
    Mode(PowerMode),
    Brightness(u8),
}

/// Pil tasarrufu ile güç şeması kişiliğini birleştirir: tasarruf açıksa her zaman
/// [`PowerMode::Saver`]; değilse şemanın kişiliği. Windows kaydın hemen ardından iki ayar
/// için de başlangıç değerini gönderir; ikisi de gelmeden mod bilinmez. Başlangıç modu bir
/// kez bildirilir (izleyici bunu başlangıç olarak alır); sonra her gerçek değişim bildirilir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PowerModeState {
    saver: Option<bool>,
    personality: Option<PowerMode>,
    last: Option<PowerMode>,
}

impl PowerModeState {
    pub(crate) const fn new() -> Self {
        Self {
            saver: None,
            personality: None,
            last: None,
        }
    }

    fn current(self) -> Option<PowerMode> {
        let personality = self.personality?;
        Some(if self.saver? {
            PowerMode::Saver
        } else {
            personality
        })
    }

    /// Olayı uygular; başlangıç modu ilk kez belli olunca ya da etkin güç modu
    /// değişince yeni modu döner.
    pub(crate) fn apply(&mut self, ev: PowerSettingEvent) -> Option<PowerMode> {
        match ev {
            PowerSettingEvent::Saver(on) => self.saver = Some(on),
            PowerSettingEvent::Personality(p) => self.personality = Some(p),
            PowerSettingEvent::Brightness(_) => return None,
        }
        let now = self.current()?;
        (self.last.replace(now) != Some(now)).then_some(now)
    }
}

thread_local! {
    static MODE: Cell<PowerModeState> = const { Cell::new(PowerModeState::new()) };
}

/// `PBT_POWERSETTINGCHANGE` bildirimini çözer ve güç modu ya da parlaklık değiştiyse döner.
///
/// # Safety
/// `lparam`, `PBT_POWERSETTINGCHANGE` için gelen geçerli bir `POWERBROADCAST_SETTING`
/// göstericisi olmalıdır (mesaj işleme sırasında).
pub(crate) unsafe fn on_setting_change(lparam: isize) -> Option<PowerBroadcast> {
    // SAFETY: Çağıran, göstericinin mesaj süresince geçerli olduğunu garanti eder.
    let ev = unsafe { parse_setting(lparam) }?;
    if let PowerSettingEvent::Brightness(pct) = ev {
        return Some(PowerBroadcast::Brightness(pct));
    }
    MODE.with(|m| {
        let mut s = m.get();
        let changed = s.apply(ev);
        m.set(s);
        changed.map(PowerBroadcast::Mode)
    })
}

/// # Safety
/// [`on_setting_change`] ile aynı koşul.
unsafe fn parse_setting(lparam: isize) -> Option<PowerSettingEvent> {
    if lparam == 0 {
        return None;
    }
    let base = lparam as *const POWERBROADCAST_SETTING;
    // SAFETY: Gösterici geçerli (çağıranın sözü); alanlar hizasız okunur.
    let (guid, len, data) = unsafe {
        (
            std::ptr::read_unaligned(&raw const (*base).PowerSetting),
            std::ptr::read_unaligned(&raw const (*base).DataLength) as usize,
            (&raw const (*base).Data).cast::<u8>(),
        )
    };
    if guid == GUID_POWER_SAVING_STATUS && len >= 4 {
        // SAFETY: Veri alanı `len` bayt uzunluğunda ve en az 4 bayt var.
        let v = unsafe { std::ptr::read_unaligned(data.cast::<u32>()) };
        return Some(PowerSettingEvent::Saver(v != 0));
    }
    if guid == GUID_POWERSCHEME_PERSONALITY && len >= size_of::<GUID>() {
        // SAFETY: Veri alanı en az bir GUID uzunluğunda.
        let g = unsafe { std::ptr::read_unaligned(data.cast::<GUID>()) };
        return personality(g).map(PowerSettingEvent::Personality);
    }
    if guid == GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS && len >= 4 {
        // SAFETY: Veri alanı en az 4 bayt (0..=100 arası DWORD parlaklık).
        let v = unsafe { std::ptr::read_unaligned(data.cast::<u32>()) };
        return Some(PowerSettingEvent::Brightness(v.min(100) as u8));
    }
    None
}

/// Şema kişiliği GUID'ini güç moduna çevirir.
fn personality(g: GUID) -> Option<PowerMode> {
    if g == GUID_MAX_POWER_SAVINGS {
        Some(PowerMode::Saver)
    } else if g == GUID_TYPICAL_POWER_SAVINGS {
        Some(PowerMode::Balanced)
    } else if g == GUID_MIN_POWER_SAVINGS {
        Some(PowerMode::Performance)
    } else {
        None
    }
}

/// Güç ayarı bildirimlerinin kaydı; düşünce kayıt silinir (E-06, NF-04: olay güdümlü).
pub struct PowerSettings {
    handles: Vec<HPOWERNOTIFY>,
}

impl PowerSettings {
    pub(crate) fn register(hwnd: HWND) -> Self {
        let mut handles = Vec::new();
        for guid in [
            GUID_POWER_SAVING_STATUS,
            GUID_POWERSCHEME_PERSONALITY,
            GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS,
        ] {
            // SAFETY: Pencere bu iş parçacığına aittir; GUID yereldir ve çağrı boyunca yaşar.
            let r = unsafe {
                RegisterPowerSettingNotification(HANDLE(hwnd.0), &guid, DEVICE_NOTIFY_WINDOW_HANDLE)
            };
            if let Ok(h) = r {
                handles.push(h);
            }
        }
        Self { handles }
    }
}

impl Drop for PowerSettings {
    fn drop(&mut self) {
        for h in self.handles.drain(..) {
            // SAFETY: Tanıtıcı `RegisterPowerSettingNotification` ile alındı ve bir kez silinir.
            let _ = unsafe { UnregisterPowerSettingNotification(h) };
        }
    }
}

/// Windows güç durumunu okur (polling yok; değişim `PBT_APMPOWERSTATUSCHANGE` ile gelir).
pub fn battery() -> Battery {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: Belgelenmiş, yan etkisiz sorgu; çıktı yapısı yereldir.
    let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    if !ok || (s.BatteryFlag & 128) != 0 || s.BatteryLifePercent > 100 {
        return Battery::default();
    }
    Battery {
        percent: Some(s.BatteryLifePercent),
        charging: s.ACLineStatus == 1 || (s.BatteryFlag & 8) != 0,
        life_secs: (s.BatteryLifeTime != u32::MAX && s.BatteryLifeTime > 0)
            .then_some(s.BatteryLifeTime),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_percent_is_bounded_or_absent() {
        let b = battery();
        assert!(b.percent.is_none_or(|p| p <= 100));
    }

    #[test]
    fn saver_wins_over_personality_and_changes_are_reported() {
        let mut s = PowerModeState::new();
        // İki ayar da gelmeden mod bilinmez.
        assert_eq!(s.apply(PowerSettingEvent::Saver(false)), None);
        // Başlangıç modu bir kez bildirilir.
        assert_eq!(
            s.apply(PowerSettingEvent::Personality(PowerMode::Balanced)),
            Some(PowerMode::Balanced)
        );
        assert_eq!(
            s.apply(PowerSettingEvent::Personality(PowerMode::Performance)),
            Some(PowerMode::Performance)
        );
        // Aynı değer yeniden gelirse değişim yok.
        assert_eq!(
            s.apply(PowerSettingEvent::Personality(PowerMode::Performance)),
            None
        );
        // Tasarruf açılınca kişilikten bağımsız Saver.
        assert_eq!(
            s.apply(PowerSettingEvent::Saver(true)),
            Some(PowerMode::Saver)
        );
        assert_eq!(
            s.apply(PowerSettingEvent::Personality(PowerMode::Balanced)),
            None
        );
        // Tasarruf kapanınca güncel kişiliğe dönülür.
        assert_eq!(
            s.apply(PowerSettingEvent::Saver(false)),
            Some(PowerMode::Balanced)
        );
    }

    #[test]
    fn personality_guids_map_to_modes() {
        assert_eq!(personality(GUID_MAX_POWER_SAVINGS), Some(PowerMode::Saver));
        assert_eq!(
            personality(GUID_TYPICAL_POWER_SAVINGS),
            Some(PowerMode::Balanced)
        );
        assert_eq!(
            personality(GUID_MIN_POWER_SAVINGS),
            Some(PowerMode::Performance)
        );
        assert_eq!(personality(GUID::zeroed()), None);
    }
}
