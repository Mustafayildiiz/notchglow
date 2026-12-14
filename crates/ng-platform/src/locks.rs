// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Caps Lock ve Num Lock izleme (E-04, E-11; ADR 0041, spike 06).
//!
//! Raw Input (`RIDEV_INPUTSINK`) kullanılır; alçak düzey klavye kancası değil (sistem girdi
//! zincirini bloklamaz). Her tuş vuruşu bu pencereye ulaşır ama **E-11** gereği tek giriş
//! noktası [`filter_vk`]'tır: kilit tuşu dışındaki hiçbir tuş saklanmaz, yazdırılmaz, log'a
//! ya da ağa gitmez, bu modülün dışına çıkmaz.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};

/// İzlenen kilit tuşları.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKey {
    Caps,
    Num,
}

/// E-11 sınırı: yalnızca Caps Lock ve Num Lock tuşa basılışı geçer; başka her şey `None`.
pub fn filter_vk(vk: u16, down: bool) -> Option<LockKey> {
    if !down {
        return None;
    }
    match vk {
        v if v == VK_CAPITAL.0 => Some(LockKey::Caps),
        v if v == VK_NUMLOCK.0 => Some(LockKey::Num),
        _ => None,
    }
}

/// Kilit tuşunun şimdiki durumu (açık mı); girdi işlendikten sonra okunur.
pub fn is_on(key: LockKey) -> bool {
    let vk = match key {
        LockKey::Caps => VK_CAPITAL,
        LockKey::Num => VK_NUMLOCK,
    };
    // SAFETY: Salt okunur sorgu.
    (unsafe { GetKeyState(i32::from(vk.0)) } & 1) != 0
}

/// Raw Input klavye kaydını açar ya da kapatır (E-10: yalnızca olay türü açıkken kayıtlı).
pub(crate) fn set_registered(hwnd: HWND, enable: bool) -> bool {
    let dev = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x06,
        dwFlags: if enable {
            RIDEV_INPUTSINK
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: if enable { hwnd } else { HWND::default() },
    };
    // SAFETY: Tek elemanlı yerel dizi; pencere bu iş parçacığına aittir.
    unsafe { RegisterRawInputDevices(&[dev], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
}

/// `WM_INPUT` verisinden kilit tuşu basılışını çıkarır; başka tuşlar hemen atılır (E-11).
pub(crate) fn read_raw(lparam: LPARAM) -> Option<LockKey> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: Tampon RAWINPUT boyutunda ve yerel; tanıtıcı `WM_INPUT`'tan gelir.
    let n = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if n == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
        return None;
    }
    // SAFETY: `dwType` klavye olduğu için birlik alanı klavyedir.
    let kb = unsafe { raw.data.keyboard };
    filter_vk(kb.VKey, (kb.Flags & 1) == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_vk_only_passes_caps_and_num_on_key_down() {
        // Sıradan tuşlar, boşluk, Enter, F24 ve bırakma olayları atılır.
        for vk in [0x41u16, 0x20, 0x0D, 0x87, 0x1B] {
            assert_eq!(filter_vk(vk, true), None, "{vk:#x}");
        }
        assert_eq!(filter_vk(VK_CAPITAL.0, false), None);
        assert_eq!(filter_vk(VK_NUMLOCK.0, false), None);
        assert_eq!(filter_vk(VK_CAPITAL.0, true), Some(LockKey::Caps));
        assert_eq!(filter_vk(VK_NUMLOCK.0, true), Some(LockKey::Num));
    }
}
