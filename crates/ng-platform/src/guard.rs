// SPDX-License-Identifier: LicenseRef-NotchGlow
//! WndProc panik yalıtımı (NF-06).
//!
//! `extern "system"` fonksiyondan dışarı taşmaya çalışan bir panik, Rust 1.81'den beri
//! süreci sonlandırır. Bu yüzden her pencere yordamının gövdesi [`guarded`] içinde
//! çalışır: panik yakalanır, log'a yazılır ve mesaj `DefWindowProcW`'ya bırakılır.

use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::DefWindowProcW;

/// `f` panik atarsa varsayılan pencere yordamının sonucunu döner.
pub fn guarded(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    f: impl FnOnce() -> LRESULT,
) -> LRESULT {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => {
            ng_core::logging::error("platform", "panic_in_wndproc");
            // SAFETY: Aynı pencere yordamına gelen parametreler olduğu gibi varsayılan
            // yordama iletilir.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wide::wide;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, RegisterClassW, SendMessageW,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_USER, WNDCLASSW,
    };
    use windows::core::PCWSTR;

    const WM_PANIC: u32 = WM_USER + 1;
    const WM_OK: u32 = WM_USER + 2;

    unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        guarded(h, m, w, l, || match m {
            WM_PANIC => panic!("test: WndProc paniği"),
            WM_OK => LRESULT(42),
            // SAFETY: Parametreler değiştirilmeden iletilir.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        })
    }

    #[test]
    fn panic_in_wndproc_does_not_abort() {
        let class = wide("NgGuardTest");
        // SAFETY: Test penceresi bu iş parçacığında oluşturulur, kullanılır ve yok
        // edilir; sınıf adı ve tampon çağrılar boyunca yaşar.
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap();

            let r = SendMessageW(hwnd, WM_PANIC, None, None);
            assert_eq!(r, LRESULT(0), "panik sonrası DefWindowProcW sonucu");
            // Süreç ayakta ve pencere çalışmaya devam ediyor.
            assert_eq!(SendMessageW(hwnd, WM_OK, None, None), LRESULT(42));
            DestroyWindow(hwnd).unwrap();
        }
    }
}
