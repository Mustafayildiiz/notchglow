// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Wi-Fi bağlantı olayları (E-07): Win32 WLAN API (`WlanRegisterNotification`).
//!
//! Yalnızca ağa bağlanma (`wlan_notification_acm_connection_complete`) ve kopma
//! (`wlan_notification_acm_disconnected`) olaylarını dinler; polling yok (NF-04). SSID
//! yalnızca ekranda göstermek için bellekte taşınır, diske ya da log'a yazılmaz (NF-09).

use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    L2_NOTIFICATION_DATA, WLAN_CONNECTION_NOTIFICATION_DATA, WLAN_NOTIFICATION_SOURCE_ACM,
    WLAN_NOTIFICATION_SOURCE_NONE, WlanCloseHandle, WlanOpenHandle, WlanRegisterNotification,
    wlan_notification_acm_connection_complete, wlan_notification_acm_disconnected,
};

type Emit = Box<dyn Fn(bool, String) + Send + Sync>;

/// Düşünce WLAN bildirim aboneliğini ve istemci tanıtıcısını kapatır.
pub struct WifiWatch {
    handle: isize,
    ctx: *mut Emit,
}

impl WifiWatch {
    pub fn start(on_event: impl Fn(bool, String) + Send + Sync + 'static) -> Option<Self> {
        let mut ver = 0u32;
        let mut handle = HANDLE::default();
        // SAFETY: Çıkış işaretçileri yerel ve başlatılmış.
        let err = unsafe { WlanOpenHandle(2, None, &mut ver, &mut handle) };
        if err != ERROR_SUCCESS.0 {
            return None;
        }
        let ctx = Box::into_raw(Box::new(Box::new(on_event) as Emit));
        // SAFETY: `ctx` geçerlidir; `Drop` önce kaydı ve tanıtıcıyı kapatıp callback'in
        // bitmesini bekler, ardından `ctx` serbest bırakılır.
        let reg = unsafe {
            WlanRegisterNotification(
                handle,
                WLAN_NOTIFICATION_SOURCE_ACM,
                true,
                Some(on_wlan),
                Some(ctx.cast()),
                None,
                None,
            )
        };
        if reg != ERROR_SUCCESS.0 {
            // SAFETY: Kayıt başarısız; hiçbir callback gelmeyecek.
            unsafe {
                let _ = WlanCloseHandle(handle, None);
                drop(Box::from_raw(ctx));
            }
            return None;
        }
        Some(Self {
            handle: handle.0 as isize,
            ctx,
        })
    }
}

impl Drop for WifiWatch {
    fn drop(&mut self) {
        let h = HANDLE(self.handle as *mut _);
        // SAFETY: `WLAN_NOTIFICATION_SOURCE_NONE` ve ardından `WlanCloseHandle`
        // devam eden WLAN bildirim çağrılarının bitmesini bekler; sonra `ctx` bırakılır.
        unsafe {
            let _ = WlanRegisterNotification(
                h,
                WLAN_NOTIFICATION_SOURCE_NONE,
                true,
                None,
                None,
                None,
                None,
            );
            let _ = WlanCloseHandle(h, None);
            drop(Box::from_raw(self.ctx));
        }
    }
}

unsafe extern "system" fn on_wlan(data: *mut L2_NOTIFICATION_DATA, ctx: *mut c_void) {
    if data.is_null() || ctx.is_null() {
        return;
    }
    // SAFETY: WLAN API callback süresince `data` ve `Drop` öncesi `ctx` geçerlidir.
    let d = unsafe { &*data };
    if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    let connected = if d.NotificationCode == wlan_notification_acm_connection_complete.0 as u32 {
        true
    } else if d.NotificationCode == wlan_notification_acm_disconnected.0 as u32 {
        false
    } else {
        return;
    };
    if d.pData.is_null() || (d.dwDataSize as usize) < size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>()
    {
        return;
    }
    // SAFETY: Boyut `WLAN_CONNECTION_NOTIFICATION_DATA` için doğrulandı.
    let conn = unsafe { &*(d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA) };
    if connected && conn.wlanReasonCode != 0 {
        return;
    }
    let ssid = ssid_name(
        &conn.dot11Ssid.ucSSID,
        conn.dot11Ssid.uSSIDLength,
        &conn.strProfileName,
    );
    // SAFETY: `ctx` geçerli bir `Emit` kutusuna işaret eder (`Send + Sync`).
    let emit = unsafe { &*(ctx as *const Emit) };
    emit(connected, ssid);
}

fn ssid_name(raw: &[u8; 32], len: u32, profile: &[u16; 256]) -> String {
    let n = (len as usize).min(raw.len());
    if n > 0 {
        let s = String::from_utf8_lossy(&raw[..n]).trim().to_owned();
        if !s.is_empty() {
            return s;
        }
    }
    let end = profile
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(profile.len());
    String::from_utf16_lossy(&profile[..end]).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssid_prefers_raw_and_falls_back_to_profile() {
        let mut raw = [0u8; 32];
        raw[..9].copy_from_slice(b"Kampus-5G");
        let prof = [0u16; 256];
        assert_eq!(ssid_name(&raw, 9, &prof), "Kampus-5G");

        let mut prof = [0u16; 256];
        for (i, ch) in "EvAgi".encode_utf16().enumerate() {
            prof[i] = ch;
        }
        assert_eq!(ssid_name(&[0u8; 32], 0, &prof), "EvAgi");
    }
}
