// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Alt taskbar platform desteği (`T-01..T-03`, `T-06`, `T-13`, `T-14`; ADR 0046).
//!
//! - [`WinTaskbarGuard`]: Windows'un kendi görev çubuklarını (`Shell_TrayWnd`,
//!   `Shell_SecondaryTrayWnd`) güvenli şekilde gizler ve çıkış / panik / oturum
//!   kapanışında eski otomatik gizleme durumuyla geri yükler (Spike 04).
//! - [`BottomAppBar`]: Monitör altında notch'tan bağımsız çalışma alanı ayıran AppBar (`T-01`).
//! - [`TaskbarWinWatch`]: `SetWinEventHook` ile sıfır yoklamalı pencere ve ikincil çubuk
//!   takibi (`T-02`, `T-06`).
//! - [`enumerate_windows`], [`window_icon`], [`activate_or_toggle`],
//!   [`toggle_show_desktop`].

use std::cell::Cell;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, HWND, LPARAM, PROPERTYKEY, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetObjectW, SelectObject,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CHILDID_SELF, DI_NORMAL, DrawIconEx, EVENT_OBJECT_CLOAKED,
    EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EnumChildWindows, EnumWindows,
    FindWindowW, GCLP_HICON, GCLP_HICONSM, GW_OWNER, GWL_EXSTYLE, GetClassLongPtrW, GetClassNameW,
    GetForegroundWindow, GetIconInfo, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL2,
    ICONINFO, IsIconic, IsWindow, IsWindowVisible, KillTimer, OBJID_WINDOW, PostMessageW,
    SMTO_ABORTIFHUNG, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageTimeoutW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_CLOSE, WM_GETICON, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, GUID, PCWSTR, PWSTR};

use crate::app_icon::{self, IconPixels};
use crate::event_loop::{TASKBAR_COALESCE_TIMER, WM_APP_TASKBAR};
use crate::geom::RectPx;
use crate::monitor;
use crate::wide::wide;
use crate::window::Hwnd;

/// Pencere olaylarını birleştirme süresi (ms).
const COALESCE_MS: u32 = 60;

/// Windows görev çubukları bu süreç tarafından gizlendi mi (`T-06`, `T-14`).
static HIDDEN_BY_US: AtomicBool = AtomicBool::new(false);
/// Gizlemeden önceki otomatik gizleme durumu: `0` = bilinmiyor, `1` = kapalıydı, `2` = açıktı.
static SAVED_AUTOHIDE: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static LOOP_HWND: Cell<isize> = const { Cell::new(0) };
    static WINDOWS_PENDING: Cell<bool> = const { Cell::new(false) };
    static TRAY_SHOWN_POSTED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn set_loop_hwnd(hwnd: isize) {
    LOOP_HWND.with(|h| h.set(hwnd));
    if hwnd == 0 {
        WINDOWS_PENDING.with(|p| p.set(false));
        TRAY_SHOWN_POSTED.with(|p| p.set(false));
    }
}

pub(crate) fn take_coalesced(hwnd: isize) {
    WINDOWS_PENDING.with(|p| p.set(false));
    // SAFETY: Döngü penceresi bu iş parçacığına aittir.
    let _ = unsafe { KillTimer(Some(HWND(hwnd as *mut _)), TASKBAR_COALESCE_TIMER as usize) };
}

pub(crate) fn take_tray_shown() {
    TRAY_SHOWN_POSTED.with(|p| p.set(false));
}

fn is_win_taskbar_class(class: &str) -> bool {
    class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd"
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: Tampon yerel ve sonlandırılmış; geçersiz tanıtıcıda 0 döner.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

unsafe extern "system" fn collect_win_taskbars(hwnd: HWND, lp: LPARAM) -> BOOL {
    let name = class_of(hwnd);
    if is_win_taskbar_class(&name) {
        // SAFETY: `lp`, `windows_taskbars()` çağrısı süresince yaşayan `Vec<HWND>`'yi gösterir.
        unsafe { (*(lp.0 as *mut Vec<HWND>)).push(hwnd) };
    }
    BOOL(1)
}

fn windows_taskbars() -> Vec<HWND> {
    let mut bars = Vec::new();
    // SAFETY: Geri çağırma yalnızca bu çağrı süresince `bars`'a ekleme yapar.
    unsafe {
        let _ = EnumWindows(Some(collect_win_taskbars), LPARAM(&raw mut bars as isize));
    }
    bars
}

fn primary_tray_hwnd() -> Option<HWND> {
    let cls = wide("Shell_TrayWnd");
    // SAFETY: NUL sonlu sabit sınıf adı.
    let hwnd = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) }.ok()?;
    (!hwnd.is_invalid()).then_some(hwnd)
}

fn set_win_autohide(enable: bool) {
    let Some(tray) = primary_tray_hwnd() else {
        return;
    };
    let mut abd = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        lParam: LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 }),
        ..Default::default()
    };
    // SAFETY: Yapı yereldir ve doğru `cbSize` ile başlatılmıştır.
    let _ = unsafe { SHAppBarMessage(ABM_SETSTATE, &mut abd) };
}

fn read_win_autohide() -> Option<bool> {
    let tray = primary_tray_hwnd()?;
    let mut abd = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        ..Default::default()
    };
    // SAFETY: Yapı yereldir ve doğru `cbSize` ile başlatılmıştır.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) };
    Some((state & (ABS_AUTOHIDE as usize)) != 0)
}

/// Windows görev çubuğunu gizli tutan bekçi (`T-06`, `T-14`).
/// Bırakıldığında (`Drop`) önceki otomatik gizleme durumunu ve çubukları geri yükler.
pub struct WinTaskbarGuard {
    active: bool,
}

impl WinTaskbarGuard {
    /// Tüm monitörlerdeki Windows görev çubuklarını gizler ve ayrılan çalışma alanını
    /// serbest bırakmak için otomatik gizlemeyi etkinleştirir (önceki durum saklanır).
    pub fn hide() -> Self {
        if SAVED_AUTOHIDE.load(Ordering::Acquire) == 0
            && let Some(was_auto) = read_win_autohide()
        {
            SAVED_AUTOHIDE.store(if was_auto { 2 } else { 1 }, Ordering::Release);
        }
        set_win_autohide(true);
        let bars = windows_taskbars();
        for h in bars {
            // SAFETY: Tanıtıcılar `EnumWindows`'tan geldi; `ShowWindow` geçersiz tanıtıcıda zarar vermez.
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
        }
        HIDDEN_BY_US.store(true, Ordering::SeqCst);
        Self { active: true }
    }

    /// Explorer yeniden başladığında veya ikincil çubuk kendi kendine göründüğünde gizlemeyi yeniler.
    pub fn rehide(&self) {
        if !self.active {
            return;
        }
        set_win_autohide(true);
        for h in windows_taskbars() {
            // SAFETY: Tanıtıcılar `EnumWindows`'tan geldi.
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
        }
        HIDDEN_BY_US.store(true, Ordering::SeqCst);
    }
}

impl Drop for WinTaskbarGuard {
    fn drop(&mut self) {
        if self.active {
            restore_if_hidden();
        }
    }
}

/// Bu süreç tarafından gizlenmiş Windows görev çubuklarını güvenli biçimde geri yükler
/// (çıkış, `WM_ENDSESSION` ve panik kancası tarafından çağrılır; Spike 04).
pub fn restore_if_hidden() -> usize {
    if !HIDDEN_BY_US.swap(false, Ordering::SeqCst) {
        return 0;
    }
    let prev = SAVED_AUTOHIDE.swap(0, Ordering::AcqRel);
    match prev {
        1 => set_win_autohide(false),
        2 => set_win_autohide(true),
        _ => {}
    }
    let bars = windows_taskbars();
    let count = bars.len();
    for h in bars {
        // SAFETY: Tanıtıcılar `EnumWindows`'tan geldi.
        let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
    }
    count
}

/// `--restore-taskbar` kurtarma komutu için koşulsuz olarak Windows görev çubuklarını gösterir.
pub fn restore_taskbar_cli() -> usize {
    HIDDEN_BY_US.store(false, Ordering::SeqCst);
    SAVED_AUTOHIDE.store(0, Ordering::Release);
    set_win_autohide(false);
    let bars = windows_taskbars();
    let count = bars.len();
    for h in bars {
        // SAFETY: Tanıtıcılar `EnumWindows`'tan geldi.
        let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
    }
    count
}

/// Monitörün alt kenarında `height_px` yüksekliğinde AppBar dikdörtgenini hesaplar.
pub fn bottom_bar_rect(monitor: RectPx, height_px: i32) -> RectPx {
    let h = height_px.max(1);
    RectPx::new(
        monitor.left,
        (monitor.bottom - h).max(monitor.top),
        monitor.right,
        monitor.bottom,
    )
}

/// Monitörün altında notch'tan bağımsız çalışma alanı ayıran AppBar kaydı (`T-01`).
pub struct BottomAppBar {
    hwnd: isize,
}

impl BottomAppBar {
    pub fn register(hwnd: Hwnd, monitor: RectPx, height_px: i32) -> Option<Self> {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: HWND(hwnd.raw() as *mut _),
            ..Default::default()
        };
        // SAFETY: `hwnd` geçerli pencere tanıtıcısı; yapı yerel.
        let ok = unsafe { SHAppBarMessage(ABM_NEW, &mut abd) } != 0;
        if !ok {
            return None;
        }
        let mut bar = Self { hwnd: hwnd.raw() };
        let _ = bar.update(monitor, height_px);
        Some(bar)
    }

    pub fn update(&mut self, monitor: RectPx, height_px: i32) -> RectPx {
        let want = bottom_bar_rect(monitor, height_px);
        let h = want.height().max(1);
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: HWND(self.hwnd as *mut _),
            uEdge: ABE_BOTTOM,
            rc: RECT {
                left: want.left,
                top: want.top,
                right: want.right,
                bottom: want.bottom,
            },
            ..Default::default()
        };
        // SAFETY: Kayıt bu nesne tarafından yapıldı; `ABM_QUERYPOS` ve `ABM_SETPOS` belgelenmiştir.
        unsafe {
            let _ = SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.top = (abd.rc.bottom - h).max(monitor.top);
            let _ = SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
        RectPx::new(abd.rc.left, abd.rc.top, abd.rc.right, abd.rc.bottom)
    }
}

impl Drop for BottomAppBar {
    fn drop(&mut self) {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: HWND(self.hwnd as *mut _),
            ..Default::default()
        };
        // SAFETY: Kayıt bu nesne tarafından yapıldı.
        let _ = unsafe { SHAppBarMessage(ABM_REMOVE, &mut abd) };
    }
}

/// Alt taskbar'da listelenen açık pencere (`T-02`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskWindow {
    pub hwnd: Hwnd,
    pub pid: u32,
    pub title: String,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub monitor_device: String,
    pub active: bool,
    pub minimized: bool,
}

pub(crate) fn should_include_window(
    visible: bool,
    cloaked: bool,
    ex_style: u32,
    has_owner: bool,
    class: &str,
    title_empty: bool,
    own_popup: bool,
) -> bool {
    if !visible || cloaked || title_empty || own_popup {
        return false;
    }
    if matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "ForegroundStaging"
            | "ApplicationManager_ImmersiveShellWindow"
    ) {
        return false;
    }
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return false;
    }
    if (ex_style & WS_EX_NOACTIVATE.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return false;
    }
    if has_owner && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return false;
    }
    true
}

struct EnumCtx {
    own_pid: u32,
    fg: HWND,
    out: Vec<TaskWindow>,
}

unsafe extern "system" fn collect_task_window(hwnd: HWND, lp: LPARAM) -> BOOL {
    // SAFETY: `lp`, `enumerate_windows()` çağrısı süresince yaşayan `EnumCtx` yapısını gösterir.
    unsafe {
        let ctx = &mut *(lp.0 as *mut EnumCtx);
        let visible = IsWindowVisible(hwnd).as_bool();
        if !visible {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let is_cloaked = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
        let has_owner = !owner.is_invalid();
        let class = class_of(hwnd);

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let own_popup = pid == ctx.own_pid && (ex_style & WS_EX_APPWINDOW.0) == 0;

        let tlen = GetWindowTextLengthW(hwnd);
        let title = if tlen > 0 {
            let mut buf = vec![0u16; tlen as usize + 1];
            let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
            String::from_utf16_lossy(&buf[..n])
        } else {
            String::new()
        };

        if !should_include_window(
            visible,
            is_cloaked,
            ex_style,
            has_owner,
            &class,
            title.trim().is_empty(),
            own_popup,
        ) {
            return BOOL(1);
        }

        let exe_path = app_icon::process_image_path(pid);
        let exe_name = exe_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        let wrapped = Hwnd::from_raw(hwnd.0 as isize);
        let monitor_device = monitor::of_window(wrapped)
            .map(|m| m.device_name())
            .unwrap_or_default();

        ctx.out.push(TaskWindow {
            hwnd: wrapped,
            pid,
            title,
            exe_name,
            exe_path,
            monitor_device,
            active: hwnd == ctx.fg,
            minimized: IsIconic(hwnd).as_bool(),
        });
    }
    BOOL(1)
}

/// Masaüstündeki görünür, pencerelenebilir açık uygulamaları listeler (`T-02`).
pub fn enumerate_windows() -> Vec<TaskWindow> {
    // SAFETY: `GetCurrentProcessId` ve `GetForegroundWindow` salt okunurdur; `ctx` bu çağrı süresince yaşar.
    unsafe {
        let mut ctx = EnumCtx {
            own_pid: GetCurrentProcessId(),
            fg: GetForegroundWindow(),
            out: Vec::new(),
        };
        let _ = EnumWindows(Some(collect_task_window), LPARAM(&raw mut ctx as isize));
        ctx.out
    }
}

fn hicon_from_window(hwnd: HWND) -> Option<HICON> {
    let query = |kind: u32| -> Option<HICON> {
        let mut res = 0usize;
        // SAFETY: Yalnızca yanıt vermeyen pencerede 50 ms zaman aşımıyla `WM_GETICON` sorulur.
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut res),
            )
        };
        (ok.0 != 0 && res != 0).then_some(HICON(res as *mut _))
    };
    query(ICON_BIG)
        .or_else(|| query(ICON_SMALL2))
        .or_else(|| {
            // SAFETY: Sınıf uzunluk/ikon değeri yalnızca okunur.
            let raw = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
            (raw != 0).then_some(HICON(raw as *mut _))
        })
        .or_else(|| {
            // SAFETY: Sınıf küçük ikon değeri yalnızca okunur.
            let raw = unsafe { GetClassLongPtrW(hwnd, GCLP_HICONSM) };
            (raw != 0).then_some(HICON(raw as *mut _))
        })
}

const PKEY_APPUSERMODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};

fn is_frame_host(path: Option<&str>) -> bool {
    path.and_then(|p| Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("applicationframehost.exe"))
}

fn window_aumid(hwnd: HWND) -> Option<String> {
    // SAFETY: `SHGetPropertyStoreForWindow` pencere özellik deposunu salt okunur açar;
    // dönen `PWSTR` `CoTaskMemFree` ile bu blokta serbest bırakılır.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let pv = store.GetValue(&PKEY_APPUSERMODEL_ID).ok()?;
        let pw = PropVariantToStringAlloc(&pv).ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0.cast()));
        s.filter(|v| !v.trim().is_empty())
    }
}

fn process_aumid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: Yalnızca sınırlı sorgu hakkıyla süreç açılır, AUMID okunur ve tanıtıcı kapatılır.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let err = GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(h);
        if err != ERROR_SUCCESS || len <= 1 {
            return None;
        }
        let s = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
        (!s.trim().is_empty()).then_some(s)
    }
}

struct ChildPidCtx {
    host_pid: u32,
    found: u32,
}

unsafe extern "system" fn collect_uwp_child_pid(hwnd: HWND, lp: LPARAM) -> BOOL {
    // SAFETY: `lp` `uwp_child_pid` çağrısındaki yerel `ChildPidCtx` işaretçisidir.
    unsafe {
        let ctx = &mut *(lp.0 as *mut ChildPidCtx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != ctx.host_pid {
            ctx.found = pid;
            return BOOL(0);
        }
    }
    BOOL(1)
}

fn uwp_child_pid(hwnd: HWND, host_pid: u32) -> Option<u32> {
    let mut ctx = ChildPidCtx { host_pid, found: 0 };
    // SAFETY: `ctx` bu çağrı boyunca yığında yaşar.
    unsafe {
        let _ = EnumChildWindows(
            Some(hwnd),
            Some(collect_uwp_child_pid),
            LPARAM(&raw mut ctx as isize),
        );
    }
    (ctx.found != 0).then_some(ctx.found)
}

fn hicon_min_side(icon: HICON) -> Option<u32> {
    let mut info = ICONINFO::default();
    // SAFETY: `GetIconInfo` başarılıysa `hbmColor` ve `hbmMask` bitmapleri bu blokta silinir.
    unsafe {
        GetIconInfo(icon, &mut info).ok()?;
        let mut min_side = None;
        if !info.hbmColor.is_invalid() {
            let mut bmp = BITMAP::default();
            if GetObjectW(
                info.hbmColor.into(),
                size_of::<BITMAP>() as i32,
                Some(std::ptr::from_mut(&mut bmp).cast()),
            ) > 0
                && bmp.bmWidth > 0
                && bmp.bmHeight > 0
            {
                min_side = Some((bmp.bmWidth as u32).min(bmp.bmHeight as u32));
            }
        } else if !info.hbmMask.is_invalid() {
            let mut bmp = BITMAP::default();
            if GetObjectW(
                info.hbmMask.into(),
                size_of::<BITMAP>() as i32,
                Some(std::ptr::from_mut(&mut bmp).cast()),
            ) > 0
                && bmp.bmWidth > 0
                && bmp.bmHeight > 1
            {
                min_side = Some((bmp.bmWidth as u32).min((bmp.bmHeight as u32) / 2));
            }
        }
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }
        min_side
    }
}

fn render_hicon_pbgra(icon: HICON, size: u32) -> Option<IconPixels> {
    let side = i32::try_from(size.clamp(16, 256)).ok()?;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let len = (side as usize) * (side as usize) * 4;
    let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `CreateDIBSection` geçerli `side × side` piksel tamponu verir; seçilen bitmap ve DC çıkışta silinir.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let Ok(bmp) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
        else {
            let _ = DeleteDC(dc);
            return None;
        };
        if bmp.is_invalid() || bits_ptr.is_null() {
            let _ = DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp.into());
        std::ptr::write_bytes(bits_ptr.cast::<u8>(), 0, len);
        let drawn = DrawIconEx(dc, 0, 0, icon, side, side, 0, None, DI_NORMAL).is_ok();
        let mut buf = if drawn {
            std::slice::from_raw_parts(bits_ptr.cast::<u8>(), len).to_vec()
        } else {
            Vec::new()
        };
        let _ = SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        if buf.is_empty() {
            return None;
        }
        app_icon::premultiply(&mut buf);
        Some(IconPixels {
            width: side as u32,
            height: side as u32,
            pixels: buf,
        })
    }
}

/// Pencerenin `size × size` PBGRA ikonunu döner (AUMID / Shell .exe yüksek çözünürlük öncelikli).
pub fn window_icon(hwnd: Hwnd, exe_path: Option<&str>, size: u32) -> Option<IconPixels> {
    let raw = HWND(hwnd.raw() as *mut _);
    let mut target_pid = None;
    let mut cached_hicon = None;

    if !raw.is_invalid() {
        if let Some(aumid) = window_aumid(raw)
            && let Some(px) = app_icon::for_aumid(&aumid, size)
        {
            return Some(px);
        }

        let mut host_pid = 0u32;
        // SAFETY: Pencere geçerliyse süreç kimliği yalnızca okunur.
        unsafe {
            GetWindowThreadProcessId(raw, Some(&mut host_pid));
        }
        target_pid = if is_frame_host(exe_path) {
            uwp_child_pid(raw, host_pid)
        } else {
            (host_pid != 0).then_some(host_pid)
        };
        if let Some(pid) = target_pid
            && let Some(aumid) = process_aumid(pid)
            && let Some(px) = app_icon::for_aumid(&aumid, size)
        {
            return Some(px);
        }

        cached_hicon = hicon_from_window(raw);
        if let Some(hicon) = cached_hicon
            && hicon_min_side(hicon).is_some_and(|side| side >= 96)
            && let Some(px) = render_hicon_pbgra(hicon, size)
        {
            return Some(px);
        }
    }

    let resolved_path = if is_frame_host(exe_path) {
        target_pid.and_then(app_icon::process_image_path)
    } else {
        exe_path.map(str::to_owned)
    };
    if let Some(px) = resolved_path
        .as_deref()
        .and_then(|p| app_icon::for_path(p, size))
    {
        return Some(px);
    }

    cached_hicon.and_then(|hicon| render_hicon_pbgra(hicon, size))
}

/// Pencere simge durumundaysa geri yükler ve öne alır; etkinse küçültür; arkadaysa öne getirir (`T-03`).
pub fn activate_or_toggle(hwnd: Hwnd) {
    let raw = HWND(hwnd.raw() as *mut _);
    // SAFETY: Tanıtıcı önce `IsWindow` ile doğrulanır.
    unsafe {
        if raw.is_invalid() || !IsWindow(Some(raw)).as_bool() {
            return;
        }
        if IsIconic(raw).as_bool() {
            let _ = ShowWindow(raw, SW_RESTORE);
            if !SetForegroundWindow(raw).as_bool() {
                let _ = BringWindowToTop(raw);
            }
        } else if GetForegroundWindow() == raw {
            let _ = ShowWindow(raw, SW_MINIMIZE);
        } else if !SetForegroundWindow(raw).as_bool() {
            let _ = BringWindowToTop(raw);
        }
    }
}

/// Hedef pencereye bağlı canlı DWM küçük resmi (`T-05`). Bırakıldığında kaydı siler.
pub struct DwmThumbnail {
    id: isize,
}

impl DwmThumbnail {
    pub fn register(dest: Hwnd, src: Hwnd) -> Option<Self> {
        let dst_raw = HWND(dest.raw() as *mut _);
        let src_raw = HWND(src.raw() as *mut _);
        if dst_raw.is_invalid() || src_raw.is_invalid() {
            return None;
        }
        // SAFETY: Kaynak pencere varlığı DWM tarafından doğrulanır; başarısızsa hata döner.
        unsafe {
            if !IsWindow(Some(dst_raw)).as_bool() || !IsWindow(Some(src_raw)).as_bool() {
                return None;
            }
            let id = DwmRegisterThumbnail(dst_raw, src_raw).ok()?;
            (id != 0).then_some(Self { id })
        }
    }

    pub fn source_size(&self) -> Option<(u32, u32)> {
        // SAFETY: `self.id` bu nesne yaşadıkça geçerli bir DWM thumbnail tanıtıcısıdır.
        let sz: SIZE = unsafe { DwmQueryThumbnailSourceSize(self.id).ok()? };
        (sz.cx > 0 && sz.cy > 0).then_some((sz.cx as u32, sz.cy as u32))
    }

    pub fn update(&self, dst: RectPx, opacity: u8) -> bool {
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_OPACITY
                | DWM_TNP_VISIBLE
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: dst.left,
                top: dst.top,
                right: dst.right,
                bottom: dst.bottom,
            },
            rcSource: RECT::default(),
            opacity,
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
        };
        // SAFETY: `self.id` bu nesne yaşadıkça geçerlidir; özellik yapısı yereldir.
        unsafe { DwmUpdateThumbnailProperties(self.id, &props) }.is_ok()
    }
}

impl Drop for DwmThumbnail {
    fn drop(&mut self) {
        // SAFETY: Tanıtıcı `register` tarafından oluşturuldu ve bir kez serbest bırakılır.
        let _ = unsafe { DwmUnregisterThumbnail(self.id) };
    }
}

/// Pencereye kapatma isteği (`WM_CLOSE`) gönderir (`T-05`).
pub fn close_window(hwnd: Hwnd) {
    let raw = HWND(hwnd.raw() as *mut _);
    // SAFETY: Tanıtıcı önce `IsWindow` ile doğrulanır.
    unsafe {
        if !raw.is_invalid() && IsWindow(Some(raw)).as_bool() {
            let _ = PostMessageW(Some(raw), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Pencere simge durumundaysa geri yükler ve öne getirir; küçültmez (`T-05`).
pub fn bring_to_front(hwnd: Hwnd) {
    let raw = HWND(hwnd.raw() as *mut _);
    // SAFETY: Tanıtıcı önce `IsWindow` ile doğrulanır.
    unsafe {
        if raw.is_invalid() || !IsWindow(Some(raw)).as_bool() {
            return;
        }
        if IsIconic(raw).as_bool() {
            let _ = ShowWindow(raw, SW_RESTORE);
        }
        if !SetForegroundWindow(raw).as_bool() {
            let _ = BringWindowToTop(raw);
        }
    }
}

/// Görünmez DWM pencere gölge kenar boşluğunu telafi ederek hedef dikdörtgeni hesaplar (`T-18`).
pub fn adjust_frame_bounds(target: RectPx, win_rect: RectPx, ext_rect: RectPx) -> RectPx {
    let pad_l = (ext_rect.left - win_rect.left).clamp(0, 32);
    let pad_t = (ext_rect.top - win_rect.top).clamp(0, 32);
    let pad_r = (win_rect.right - ext_rect.right).clamp(0, 32);
    let pad_b = (win_rect.bottom - ext_rect.bottom).clamp(0, 32);
    RectPx::new(
        target.left - pad_l,
        target.top - pad_t,
        target.right + pad_r,
        target.bottom + pad_b,
    )
}

/// Pencereyi `target` (fiziksel piksel) bölgesine yerleştirir ve öne alır (`T-18`).
pub fn snap_window_to_rect(hwnd: Hwnd, target: RectPx) -> bool {
    let raw = HWND(hwnd.raw() as *mut _);
    // SAFETY: Tanıtıcı `IsWindow` ile doğrulanır; yerel `RECT` yapıları yalnızca okuma/yazma için geçerlidir.
    unsafe {
        if raw.is_invalid() || !IsWindow(Some(raw)).as_bool() {
            return false;
        }
        let _ = ShowWindow(raw, SW_RESTORE);
        let mut wr = RECT::default();
        let mut er = RECT::default();
        let r = if GetWindowRect(raw, &mut wr).is_ok()
            && DwmGetWindowAttribute(
                raw,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                std::ptr::from_mut(&mut er).cast(),
                size_of::<RECT>() as u32,
            )
            .is_ok()
        {
            adjust_frame_bounds(
                target,
                RectPx::new(wr.left, wr.top, wr.right, wr.bottom),
                RectPx::new(er.left, er.top, er.right, er.bottom),
            )
        } else {
            target
        };
        let ok = SetWindowPos(
            raw,
            None,
            r.left,
            r.top,
            r.width().max(120),
            r.height().max(80),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok();
        let _ = SetForegroundWindow(raw);
        ok
    }
}

/// Masaüstünü göster (`Win+D` eşdeğeri; `T-13`).
pub fn toggle_show_desktop() {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let vk_d = VIRTUAL_KEY(b'D' as u16);
    let inputs = [
        key(VK_LWIN, false),
        key(vk_d, false),
        key(vk_d, true),
        key(VK_LWIN, true),
    ];
    // SAFETY: Dört klavye olayı yerel dizide geçerli boyutla gönderilir.
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn taskbar_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let _ = std::panic::catch_unwind(|| {
        if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
            return;
        }
        let loop_hwnd = LOOP_HWND.with(Cell::get);
        if loop_hwnd == 0 {
            return;
        }
        if event == EVENT_OBJECT_SHOW
            && HIDDEN_BY_US.load(Ordering::Relaxed)
            && is_win_taskbar_class(&class_of(hwnd))
        {
            if !TRAY_SHOWN_POSTED.with(|p| p.replace(true)) {
                // SAFETY: Kendi döngü penceremize mesaj bırakma.
                let _ = unsafe {
                    PostMessageW(
                        Some(HWND(loop_hwnd as *mut _)),
                        WM_APP_TASKBAR,
                        WPARAM(0),
                        LPARAM(0),
                    )
                };
            }
            return;
        }
        if !WINDOWS_PENDING.with(|p| p.replace(true)) {
            // SAFETY: Döngü penceresi bu iş parçacığına aittir; 60 ms birleştirme zamanlayıcısı.
            unsafe {
                let _ = SetTimer(
                    Some(HWND(loop_hwnd as *mut _)),
                    TASKBAR_COALESCE_TIMER as usize,
                    COALESCE_MS,
                    None,
                );
            }
        }
    });
}

/// Açık pencere değişikliklerini ve Windows görev çubuklarının yeniden görünmesini sıfır
/// yoklamayla izler (`T-02`, `T-06`). Bırakılınca kancalar kaldırılır.
pub struct TaskbarWinWatch {
    hooks: Vec<HWINEVENTHOOK>,
}

impl TaskbarWinWatch {
    pub fn install() -> Self {
        let install_range = |from: u32, to: u32| -> Option<HWINEVENTHOOK> {
            // SAFETY: Süreç dışı (`WINEVENT_OUTOFCONTEXT`) kanca bu UI iş parçacığında çalışır; `Drop`'ta kaldırılır.
            let h = unsafe {
                SetWinEventHook(
                    from,
                    to,
                    None,
                    Some(taskbar_win_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            (!h.is_invalid()).then_some(h)
        };
        let ranges = [
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        ];
        let hooks = ranges
            .into_iter()
            .filter_map(|(a, b)| install_range(a, b))
            .collect();
        Self { hooks }
    }

    pub fn count(&self) -> usize {
        self.hooks.len()
    }
}

impl Drop for TaskbarWinWatch {
    fn drop(&mut self) {
        for h in self.hooks.drain(..) {
            // SAFETY: Kanca bu nesne tarafından kuruldu ve henüz kaldırılmadı.
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_excludes_cloaked_tool_owned_and_shell_windows() {
        let normal = |class| should_include_window(true, false, 0, false, class, false, false);
        assert!(normal("Notepad"));
        assert!(!normal("Progman"));
        assert!(!normal("Shell_TrayWnd"));
        assert!(!normal("Shell_SecondaryTrayWnd"));
        assert!(!normal("Windows.UI.Core.CoreWindow"));

        assert!(!should_include_window(
            false, false, 0, false, "Notepad", false, false
        ));
        assert!(!should_include_window(
            true, true, 0, false, "Notepad", false, false
        ));
        assert!(!should_include_window(
            true,
            false,
            WS_EX_TOOLWINDOW.0,
            false,
            "Notepad",
            false,
            false
        ));
        assert!(!should_include_window(
            true, false, 0, true, "Notepad", false, false
        ));
        assert!(should_include_window(
            true,
            false,
            WS_EX_APPWINDOW.0,
            true,
            "Notepad",
            false,
            false
        ));
        assert!(!should_include_window(
            true, false, 0, false, "Notepad", true, false
        ));
        assert!(!should_include_window(
            true, false, 0, false, "Notepad", false, true
        ));
    }

    #[test]
    fn bottom_bar_rect_anchors_to_monitor_bottom() {
        let mon = RectPx::new(0, 0, 1920, 1080);
        assert_eq!(bottom_bar_rect(mon, 64), RectPx::new(0, 1016, 1920, 1080));
        let mon2 = RectPx::new(-1920, 0, 0, 1080);
        assert_eq!(bottom_bar_rect(mon2, 52), RectPx::new(-1920, 1028, 0, 1080));
    }

    #[test]
    fn restore_if_hidden_is_noop_when_not_hidden() {
        HIDDEN_BY_US.store(false, Ordering::SeqCst);
        assert_eq!(restore_if_hidden(), 0);
    }

    #[test]
    fn enumerate_windows_runs_without_panicking() {
        let list = enumerate_windows();
        assert!(list.iter().all(|w| !w.title.trim().is_empty()));
    }

    #[test]
    fn frame_host_detection_matches_uwp_host_only() {
        assert!(is_frame_host(Some(
            r"C:\Windows\System32\ApplicationFrameHost.exe"
        )));
        assert!(is_frame_host(Some("applicationframehost.exe")));
        assert!(!is_frame_host(Some(r"C:\Windows\notepad.exe")));
        assert!(!is_frame_host(None));
    }

    #[test]
    fn frame_bounds_adjustment_compensates_dwm_shadow_borders() {
        let target = RectPx::new(0, 0, 960, 1040);
        let win_rect = RectPx::new(100, 100, 900, 700);
        let ext_rect = RectPx::new(107, 100, 893, 693);
        assert_eq!(
            adjust_frame_bounds(target, win_rect, ext_rect),
            RectPx::new(-7, 0, 967, 1047)
        );
    }
}
