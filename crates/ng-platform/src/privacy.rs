// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kamera ve mikrofon kullanım izleme (N-12).
//!
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore`
//! altındaki `webcam` ve `microphone` anahtarlarını `RegNotifyChangeKeyValue` ile
//! polling olmadan (NF-04) izler. Uygulama adları kişisel veri olabilir; kalıcı
//! saklanmaz ve log'a yazılmaz (NF-09).

use std::collections::HashSet;
use std::sync::Arc;
use std::thread::JoinHandle;

use ng_core::PrivacyState;
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, REG_QWORD, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW,
    RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::{PCWSTR, PWSTR, w};

const WEBCAM_KEY: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam");
const MIC_KEY: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
);
const NON_PACKAGED: &str = "NonPackaged";

/// Düşünce arka plan kayıt defteri izleyici iş parçacığını ve tanıtıcıları temizler.
pub struct PrivacyWatch {
    stop_ev: isize,
    thread: Option<JoinHandle<()>>,
}

impl PrivacyWatch {
    pub fn start(on_change: impl Fn(PrivacyState) + Send + Sync + 'static) -> Option<Self> {
        // SAFETY: İsimsiz kapanış olayı.
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        let stop_raw = stop_ev.0 as isize;
        let emit: Arc<dyn Fn(PrivacyState) + Send + Sync> = Arc::new(on_event_wrap(on_change));
        let thread = std::thread::Builder::new()
            .name("ng-privacy".into())
            .spawn(move || run(stop_raw, emit))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadığı için tanıtıcı yalnızca burada kapanır.
            let _ = unsafe { CloseHandle(stop_ev) };
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            thread: Some(thread),
        })
    }
}

fn on_event_wrap(
    f: impl Fn(PrivacyState) + Send + Sync + 'static,
) -> impl Fn(PrivacyState) + Send + Sync + 'static {
    f
}

impl Drop for PrivacyWatch {
    fn drop(&mut self) {
        // SAFETY: İş parçacığı bitene kadar tanıtıcı açıktır.
        let _ = unsafe { SetEvent(HANDLE(self.stop_ev as *mut _)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: İş parçacığı bitti, son kez kapanır.
        let _ = unsafe { CloseHandle(HANDLE(self.stop_ev as *mut _)) };
    }
}

struct RegKey(HKEY);

impl RegKey {
    fn open(
        parent: HKEY,
        sub: PCWSTR,
        sam: windows::Win32::System::Registry::REG_SAM_FLAGS,
    ) -> Option<Self> {
        let mut h = HKEY::default();
        // SAFETY: Belgelenmiş kayıt defteri anahtarı açılışı; çıkış tanıtıcısı `Drop` ile kapanır.
        let err = unsafe { RegOpenKeyExW(parent, sub, None, sam, &mut h) };
        (err == ERROR_SUCCESS).then_some(Self(h))
    }

    fn open_wide(&self, sub_wide: &[u16]) -> Option<Self> {
        Self::open(self.0, PCWSTR(sub_wide.as_ptr()), KEY_READ)
    }

    fn subkeys(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            // SAFETY: Tampon bu döngü boyunca geçerlidir.
            let err = unsafe {
                RegEnumKeyExW(
                    self.0,
                    idx,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            if err == ERROR_SUCCESS {
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
            idx = idx.saturating_add(1);
        }
        out
    }

    fn read_qword(&self, name: PCWSTR) -> Option<u64> {
        let mut ty = REG_VALUE_TYPE::default();
        let mut val = 0u64;
        let mut size = size_of::<u64>() as u32;
        // SAFETY: Yerel `u64` tamponu 8 bayttır.
        let err = unsafe {
            RegQueryValueExW(
                self.0,
                name,
                None,
                Some(&mut ty),
                Some(std::ptr::from_mut(&mut val).cast::<u8>()),
                Some(&mut size),
            )
        };
        (err == ERROR_SUCCESS && ty == REG_QWORD && size == size_of::<u64>() as u32).then_some(val)
    }

    fn watch(&self, ev: HANDLE) {
        // SAFETY: `ev` arka plan iş parçacığı boyunca geçerlidir; alt ağaç değişimleri bildirilir.
        let _ = unsafe {
            RegNotifyChangeKeyValue(
                self.0,
                true,
                REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                Some(ev),
                true,
            )
        };
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: Tanıtıcı `RegOpenKeyExW` ile açıldı ve burada bir kez kapanır.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn run(stop_raw: isize, emit: Arc<dyn Fn(PrivacyState) + Send + Sync>) {
    let sam = KEY_READ | KEY_NOTIFY;
    let cam_key = RegKey::open(HKEY_CURRENT_USER, WEBCAM_KEY, sam);
    let mic_key = RegKey::open(HKEY_CURRENT_USER, MIC_KEY, sam);
    if cam_key.is_none() && mic_key.is_none() {
        return;
    }
    // SAFETY: İsimsiz otomatik sıfırlamalı olaylar.
    let Ok(cam_ev) = (unsafe { CreateEventW(None, false, false, None) }) else {
        return;
    };
    // SAFETY: İsimsiz otomatik sıfırlamalı olaylar.
    let Ok(mic_ev) = (unsafe { CreateEventW(None, false, false, None) }) else {
        // SAFETY: `cam_ev` yeni açıldı.
        let _ = unsafe { CloseHandle(cam_ev) };
        return;
    };

    let mut last = PrivacyState::default();
    let initial = snapshot(cam_key.as_ref(), mic_key.as_ref());
    if initial != last {
        last = initial.clone();
        emit(initial);
    }

    if let Some(k) = &cam_key {
        k.watch(cam_ev);
    }
    if let Some(k) = &mic_key {
        k.watch(mic_ev);
    }

    let handles = [HANDLE(stop_raw as *mut _), cam_ev, mic_ev];
    loop {
        // SAFETY: Tanıtıcılar iş parçacığı çıkana kadar geçerlidir; polling yoktur.
        let w = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        match w.0 {
            1 => {
                if let Some(k) = &cam_key {
                    k.watch(cam_ev);
                }
            }
            2 => {
                if let Some(k) = &mic_key {
                    k.watch(mic_ev);
                }
            }
            _ => break,
        }
        let next = snapshot(cam_key.as_ref(), mic_key.as_ref());
        if next != last {
            last = next.clone();
            emit(next);
        }
    }

    // SAFETY: Yerel olay tanıtıcılarının kapanması.
    unsafe {
        let _ = CloseHandle(cam_ev);
        let _ = CloseHandle(mic_ev);
    }
}

fn snapshot(cam: Option<&RegKey>, mic: Option<&RegKey>) -> PrivacyState {
    PrivacyState {
        camera: cam.map(scan_capability).unwrap_or_default(),
        microphone: mic.map(scan_capability).unwrap_or_default(),
    }
}

fn scan_capability(root: &RegKey) -> Vec<String> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for name in root.subkeys() {
        let wide = to_wide(&name);
        let Some(sub) = root.open_wide(&wide) else {
            continue;
        };
        if name.eq_ignore_ascii_case(NON_PACKAGED) {
            for np_name in sub.subkeys() {
                let np_wide = to_wide(&np_name);
                if let Some(np_key) = sub.open_wide(&np_wide)
                    && is_key_active(&np_key)
                {
                    push_unique(&mut apps, &mut seen, format_app_name(&np_name, true));
                }
            }
        } else if is_key_active(&sub) {
            push_unique(&mut apps, &mut seen, format_app_name(&name, false));
        }
    }
    apps.sort_by_key(|a| a.to_lowercase());
    apps
}

fn push_unique(apps: &mut Vec<String>, seen: &mut HashSet<String>, label: String) {
    if label.is_empty() {
        return;
    }
    let key = label.to_lowercase();
    if seen.insert(key) {
        apps.push(label);
    }
}

fn is_key_active(key: &RegKey) -> bool {
    let start = key.read_qword(w!("LastUsedTimeStart")).unwrap_or(0);
    let stop = key.read_qword(w!("LastUsedTimeStop")).unwrap_or(0);
    is_active_timestamps(start, stop)
}

pub(crate) fn is_active_timestamps(start: u64, stop: u64) -> bool {
    start > 0 && stop == 0
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// ConsentStore alt anahtar adını okunabilir uygulama adına çevirir (saf, test edilir).
pub(crate) fn format_app_name(subkey: &str, non_packaged: bool) -> String {
    let raw = if non_packaged {
        let tail = subkey.rsplit('#').next().unwrap_or(subkey);
        strip_exe(tail)
    } else {
        let base = subkey.rsplit_once('_').map_or(subkey, |(a, _)| a);
        let segment = base.rsplit('.').next().unwrap_or(base);
        segment.strip_suffix("Win").unwrap_or(segment)
    };
    capitalize_leading(raw.trim())
}

fn strip_exe(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(".exe") && s.len() > 4 {
        &s[..s.len() - 4]
    } else {
        s
    }
}

fn capitalize_leading(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    if first.is_ascii_lowercase() {
        format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_timestamps_require_positive_start_and_zero_stop() {
        assert!(!is_active_timestamps(0, 0));
        assert!(!is_active_timestamps(100, 200));
        assert!(is_active_timestamps(134_336_942_428, 0));
    }

    #[test]
    fn formats_packaged_and_non_packaged_app_names() {
        assert_eq!(
            format_app_name("C:#Users#Mustafa#AppData#Local#Discord#app.exe", true),
            "App"
        );
        assert_eq!(
            format_app_name(
                r"C:#Program Files#Google#Chrome#Application#chrome.exe",
                true
            ),
            "Chrome"
        );
        assert_eq!(
            format_app_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm", false),
            "WhatsAppDesktop"
        );
        assert_eq!(
            format_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe", false),
            "WindowsCamera"
        );
        assert_eq!(
            format_app_name("AppleInc.AppleMusicWin_nzyj5cx40ttqa", false),
            "AppleMusic"
        );
    }
}
