// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Monitör bilgisi (N-05, N-06).

use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

use crate::geom::RectPx;
use crate::window::Hwnd;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MonitorInfo {
    /// Monitörün tamamı (sanal masaüstü koordinatları, piksel).
    pub rect: RectPx,
    /// Görev çubuğu hariç çalışma alanı.
    pub work: RectPx,
    /// Etkin DPI (96 = %100).
    pub dpi: u32,
    /// GDI aygıt adı (ör. `\\.\DISPLAY2`), UTF-16, sıfırla biter. Sabit monitör seçimi
    /// bununla saklanır (N-05).
    pub device: [u16; 32],
}

impl MonitorInfo {
    /// DIP başına piksel.
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    pub fn device_name(&self) -> String {
        let n = self
            .device
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(self.device.len());
        String::from_utf16_lossy(&self.device[..n])
    }
}

fn rect(r: RECT) -> RectPx {
    RectPx::new(r.left, r.top, r.right, r.bottom)
}

/// # Safety
/// `mon` geçerli bir monitör tanıtıcısı olmalıdır.
unsafe fn info(mon: HMONITOR) -> Option<MonitorInfo> {
    let mut mx = MONITORINFOEXW::default();
    mx.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: Çıkış yapıları yereldir ve genişletilmiş yapının boyutuyla başlatılır
    // (cbSize sistem için bunu belirtir); tanıtıcı çağıranın sözleşmesiyle geçerlidir.
    unsafe {
        if !GetMonitorInfoW(mon, std::ptr::from_mut(&mut mx).cast()).as_bool() {
            return None;
        }
        let mi = mx.monitorInfo;
        let mut device = [0u16; 32];
        device.copy_from_slice(&mx.szDevice);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        Some(MonitorInfo {
            rect: rect(mi.rcMonitor),
            work: rect(mi.rcWork),
            dpi: dx,
            device,
        })
    }
}

/// Ana monitör. Sorgu başarısızsa `None`.
pub fn primary() -> Option<MonitorInfo> {
    // SAFETY: DEFAULTTOPRIMARY her zaman geçerli bir tanıtıcı döner.
    unsafe {
        info(MonitorFromPoint(
            POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        ))
    }
}

/// Pencerenin en çok kesiştiği monitör (Aktif monitör modu, N-05).
pub fn of_window(hwnd: Hwnd) -> Option<MonitorInfo> {
    // SAFETY: DEFAULTTONEAREST geçersiz pencere için bile geçerli bir tanıtıcı döner.
    unsafe {
        info(MonitorFromWindow(
            HWND(hwnd.raw() as *mut _),
            MONITOR_DEFAULTTONEAREST,
        ))
    }
}

unsafe extern "system" fn collect(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data`, `all` içindeki yerel `Vec`'i gösterir ve numaralandırma süresince
    // yaşar; tanıtıcı sistemden gelir.
    unsafe {
        let out = &mut *(data.0 as *mut Vec<MonitorInfo>);
        if let Some(i) = info(mon) {
            out.push(i);
        }
    }
    BOOL(1)
}

/// Bütün monitörler (sistem sırasıyla).
pub fn all() -> Vec<MonitorInfo> {
    let mut out: Vec<MonitorInfo> = Vec::new();
    // SAFETY: Geri çağrı yalnızca numaralandırma sırasında, bu iş parçacığında çağrılır;
    // `out` o süre boyunca yaşar.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(std::ptr::from_mut(&mut out) as isize),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_contains_primary() {
        // CI çalıştırıcısında da en az bir (sanal) monitör vardır.
        let all = all();
        if let Some(p) = primary() {
            assert!(all.contains(&p));
            assert!(
                p.device_name().starts_with("\\\\.\\DISPLAY"),
                "{}",
                p.device_name()
            );
        }
    }
}
