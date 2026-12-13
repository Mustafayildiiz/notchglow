// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 04 — Windows görev çubuğunu gizleme (T-06, T-14) ve Explorer yeniden
//! başlayınca (`TaskbarCreated`) gizlemeyi yeniden uygulama.
//!
//! GÜVENLİK: Bu spike kullanıcının gerçek görev çubuğunu gizler. Geri yükleme
//! güvenceleri:
//!   - `--restore`         : yalnızca geri yükler ve çıkar (önce bu test edilir)
//!   - otomatik zamanlayıcı: `--hide --watchdog N` N saniye sonra koşulsuz geri yükler
//!   - Ctrl+C / konsol kapatma: `SetConsoleCtrlHandler` geri yükler
//!   - panik kancası       : geri yükler
//!   - WM_ENDSESSION       : geri yükler
//! Son çare: Explorer'ı yeniden başlatmak görev çubuğunu yeniden oluşturur.
//!
//! Not: Pencere sınıf adları (`Shell_TrayWnd`, `Shell_SecondaryTrayWnd`) Microsoft
//! tarafından sözleşme olarak belgelenmemiştir; `TaskbarCreated` mesajı belgelenmiştir.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, FindWindowW, GetClassNameW,
    GetMessageW, IsWindowVisible, KillTimer, MSG, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, ShowWindow, SystemParametersInfoW,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_DESTROY, WM_ENDSESSION, WM_TIMER,
    WNDCLASSW,
};
use windows::core::{BOOL, PCWSTR, w};

static HIDDEN_BY_US: AtomicBool = AtomicBool::new(false);
const WATCHDOG: usize = 1;
const REHIDE_CHECK: usize = 2;
static mut TASKBAR_CREATED: u32 = 0;
static mut T0: Option<Instant> = None;

fn ts() -> String {
    // SAFETY: Tek iş parçacığında, başlangıçta bir kez yazılır.
    let t0 = unsafe { T0 }.unwrap_or_else(Instant::now);
    format!("{:7.3}s", t0.elapsed().as_secs_f64())
}

unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
    let mut buf = [0u16; 64];
    // SAFETY: Tampon yerel; lp, çağıranın Vec<HWND>'sine işaret eder.
    unsafe {
        let n = GetClassNameW(hwnd, &mut buf) as usize;
        let name = String::from_utf16_lossy(&buf[..n]);
        if name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd" {
            (*(lp.0 as *mut Vec<(HWND, String)>)).push((hwnd, name));
        }
    }
    BOOL(1)
}

/// Bütün görev çubuğu pencereleri (birincil + ikincil monitörler).
fn taskbars() -> Vec<(HWND, String)> {
    let mut v: Vec<(HWND, String)> = Vec::new();
    // SAFETY: Geri çağırma yalnızca bu çağrı süresince `v`'ye yazar.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut v as isize));
    }
    v
}

fn set_visible(show: bool) -> usize {
    let bars = taskbars();
    for (h, _) in &bars {
        // SAFETY: Tanıtıcılar EnumWindows'tan geldi; ShowWindow geçersiz tanıtıcıda zararsızca başarısız olur.
        unsafe {
            let _ = ShowWindow(*h, if show { SW_SHOWNA } else { SW_HIDE });
        }
    }
    HIDDEN_BY_US.store(!show, Ordering::SeqCst);
    bars.len()
}

fn restore(reason: &str) {
    if HIDDEN_BY_US.load(Ordering::SeqCst) {
        let n = set_visible(true);
        eprintln!("[{}] GERİ YÜKLENDİ ({reason}): {n} pencere", ts());
    }
}

fn describe() {
    for (h, name) in taskbars() {
        // SAFETY: Salt okunur sorgu.
        let vis = unsafe { IsWindowVisible(h) }.as_bool();
        eprintln!("[{}]   {name} {:?} görünür={vis}", ts(), h);
    }
    let mut wa = RECT::default();
    // SAFETY: Çıkış yapısı yerel.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut wa).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    eprintln!("[{}]   birincil çalışma alanı {:?}", ts(), wa);
}

unsafe extern "system" fn ctrl_handler(_: u32) -> BOOL {
    restore("Ctrl+C / konsol");
    BOOL(0) // varsayılan işleyici süreci sonlandırsın
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: main içinde, pencere oluşturulmadan önce bir kez yazıldı.
    let tc = unsafe { TASKBAR_CREATED };
    if msg == tc && tc != 0 {
        eprintln!(
            "[{}] TaskbarCreated alındı (Explorer yeniden başladı)",
            ts()
        );
        if HIDDEN_BY_US.load(Ordering::SeqCst) {
            let n = set_visible(false);
            eprintln!("[{}] yeniden gizlendi: {n} pencere", ts());
            // İkincil monitör çubukları biraz sonra oluşabilir; bir kez daha kontrol.
            // SAFETY: Bu pencerenin zamanlayıcısı.
            unsafe { SetTimer(Some(hwnd), REHIDE_CHECK, 1500, None) };
        }
        return LRESULT(0);
    }
    match msg {
        WM_TIMER if wp.0 == WATCHDOG => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), WATCHDOG) };
            restore("otomatik zamanlayıcı");
            describe();
            // SAFETY: WM_QUIT.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_TIMER if wp.0 == REHIDE_CHECK => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), REHIDE_CHECK) };
            if HIDDEN_BY_US.load(Ordering::SeqCst) {
                let n = set_visible(false);
                eprintln!("[{}] 1,5 s sonra kontrol: {n} pencere gizli tutuldu", ts());
                describe();
            }
            LRESULT(0)
        }
        WM_ENDSESSION => {
            restore("oturum kapanıyor");
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: WM_QUIT.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: Parametreler olduğu gibi iletilir.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn main() -> windows::core::Result<()> {
    // SAFETY: Tek iş parçacığı; başlangıçta bir kez.
    unsafe { T0 = Some(Instant::now()) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::panic::set_hook(Box::new(|_| restore("panik")));

    if args.first().map(String::as_str) == Some("--restore") {
        eprintln!("[{}] --restore: görev çubukları:", ts());
        describe();
        let n = taskbars().len();
        for (h, _) in taskbars() {
            // SAFETY: EnumWindows tanıtıcısı.
            unsafe {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
        eprintln!(
            "[{}] {n} pencereye SW_SHOWNA uygulandı (görünürken zararsız olmalı)",
            ts()
        );
        describe();
        // SAFETY: Salt okunur.
        let primary = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) };
        eprintln!("[{}] FindWindow(Shell_TrayWnd) = {:?}", ts(), primary);
        return Ok(());
    }

    let watchdog_s: u32 = args
        .iter()
        .position(|a| a == "--watchdog")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    assert!(
        args.iter().any(|a| a == "--hide"),
        "kullanım: --restore | --hide [--watchdog N]"
    );

    // SAFETY: Tek iş parçacığı; pencere ve zamanlayıcılar bu iş parçacığına aittir.
    unsafe {
        SetConsoleCtrlHandler(Some(ctrl_handler), true)?;
        TASKBAR_CREATED = RegisterWindowMessageW(w!("TaskbarCreated"));
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike04"),
            ..Default::default()
        });
        // Yayın mesajı (TaskbarCreated) alabilmek için üst düzey gizli pencere.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NotchGlow.Spike04"),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        SetTimer(Some(hwnd), WATCHDOG, watchdog_s * 1000, None);
        eprintln!("[{}] gizlemeden önce:", ts());
        describe();
        let n = set_visible(false);
        eprintln!(
            "[{}] GİZLENDİ: {n} pencere; otomatik geri yükleme {watchdog_s} s sonra",
            ts()
        );
        describe();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    restore("çıkış");
    Ok(())
}
