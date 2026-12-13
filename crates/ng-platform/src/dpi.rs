// SPDX-License-Identifier: LicenseRef-NotchGlow
//! DPI farkındalığı (N-06, NF-07).

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// Süreci Per-Monitor V2 DPI farkında yapar. Herhangi bir pencere oluşturulmadan önce
/// çağrılmalıdır. Zaten ayarlıysa (ör. manifest ile) hata döner; bu zararsızdır.
pub fn enable_per_monitor_v2() -> bool {
    // SAFETY: Belgelenmiş, parametresi sabit bir bağlam tanıtıcısı olan süreç çapında
    // ayar; bellek erişimi yoktur.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() }
}
