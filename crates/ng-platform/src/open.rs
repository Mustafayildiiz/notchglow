// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Klasörü, dosyayı ya da bağlantıyı kullanıcının varsayılan uygulamasıyla açar
//! (belgelenmiş `ShellExecuteW`, "open" eylemi). Yalnızca uygulamanın kendi ürettiği
//! hedeflerle çağrılır; dış girdi verilmez.

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::wide::wide;

/// Açılamadıysa `false`.
pub fn open(target: &str) -> bool {
    let t = wide(target);
    // SAFETY: Hedef NUL sonlu ve çağrı boyunca yaşar; eylem sabit. COM kullanan arayüz
    // iş parçacığından çağrılır.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(t.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // 32'den büyük değer başarıdır (ShellExecuteW belgesi).
    r.0 as isize > 32
}
