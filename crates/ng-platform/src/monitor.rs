// SPDX-License-Identifier: MIT
//! Monitör bilgisi (N-05, N-06).

use std::mem::size_of;

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

use crate::geom::RectPx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Monitörün tamamı (sanal masaüstü koordinatları, piksel).
    pub rect: RectPx,
    /// Görev çubuğu hariç çalışma alanı.
    pub work: RectPx,
    /// Etkin DPI (96 = %100).
    pub dpi: u32,
}

impl MonitorInfo {
    /// DIP başına piksel.
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
}

fn rect(r: windows::Win32::Foundation::RECT) -> RectPx {
    RectPx::new(r.left, r.top, r.right, r.bottom)
}

/// Ana monitör. Sorgu başarısızsa `None`.
pub fn primary() -> Option<MonitorInfo> {
    // SAFETY: Ana monitör tanıtıcısı her zaman geçerlidir (DEFAULTTOPRIMARY); çıkış
    // yapıları yereldir ve doğru boyutla başlatılır.
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        Some(MonitorInfo {
            rect: rect(mi.rcMonitor),
            work: rect(mi.rcWork),
            dpi: dx,
        })
    }
}
