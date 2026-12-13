// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Odak modunun pencere sorguları (F-01, F-03, F-04): hangi pencere parlak kalacak ve
//! karartmanın altında hangi pencereler duruyor. Yalnızca okur; başka süreçlerin
//! pencereleri değiştirilmez.

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GW_HWNDNEXT, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow,
    GetTopWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

use crate::app_icon::process_image_path;
use crate::geom::RectPx;
use crate::shell::is_transient;
use crate::wide::wide;
use crate::window::Hwnd;

/// Z sırasında en çok bu kadar pencere gezilir (sıra gezerken değişirse döngü kalmasın).
const MAX_WALK: usize = 2048;
/// Sahip zinciri sınırı.
const MAX_OWNERS: usize = 16;
/// UWP uygulamalarının penceresini barındıran süreç; uygulamanın kendisi alt penceredir.
const FRAME_HOST: &str = "applicationframehost.exe";

/// Parlak kalacak uygulama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    /// Öndeki pencere (monitör bununla belirlenir).
    pub window: Hwnd,
    /// Karartmanın hemen altına gireceği pencere: sahip zincirinin en altı. İletişim
    /// kutusu açıkken uygulamanın tamamı parlak kalır.
    pub anchor: Hwnd,
    /// Çapa "her zaman üstte" bir pencere; karartma ona göre değil en üste konur.
    pub topmost: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    App(App),
    /// Masaüstü önde: karartılacak bir odak yok.
    Desktop,
    /// Görev çubuğu, Başlat, arama, Alt+Tab, bildirim, bu süreç: önceki odak sürer.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    App,
    Desktop,
    Keep,
}

fn classify(class: &str, own: bool, hidden: bool) -> Kind {
    match class {
        "Progman" | "WorkerW" => Kind::Desktop,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => Kind::Keep,
        c if own || hidden || is_transient(c) => Kind::Keep,
        _ => Kind::App,
    }
}

/// Karartmanın altında görünen bir pencere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// Görünen çerçeve (DWM), piksel.
    pub rect: RectPx,
    pub pid: u32,
    /// Süreç dosyasının adı, küçük harf (ör. `code.exe`); okunamazsa boş.
    pub exe: String,
}

fn handle(h: Hwnd) -> HWND {
    HWND(h.raw() as *mut _)
}

fn wrap(h: HWND) -> Hwnd {
    Hwnd::from_raw(h.0 as isize)
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: Tampon yerel; geçersiz tanıtıcıda 0 döner.
    let n = unsafe { GetClassNameW(h, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: Çıkış değişkeni yerel.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: Yalnızca okuma; geçersiz tanıtıcıda 0 döner.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

/// Görünmez, küçültülmüş ya da gizlenmiş (cloaked; ör. başka sanal masaüstü).
fn hidden(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: Çıkış tamponu yerel ve boyutu veriliyor; geçersiz tanıtıcıda hata döner.
    unsafe {
        let _ = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked != 0
    }
}

fn frame(h: HWND) -> Option<RectPx> {
    let mut r = RECT::default();
    // SAFETY: Çıkış tamponu yerel ve boyutu veriliyor.
    unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::from_mut(&mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .or_else(|_| GetWindowRect(h, &mut r))
        .ok()?;
    }
    let r = RectPx::new(r.left, r.top, r.right, r.bottom);
    (r.width() > 0 && r.height() > 0).then_some(r)
}

fn owner(h: HWND) -> Option<HWND> {
    // SAFETY: Yalnızca okuma; sahip yoksa hata döner.
    unsafe { GetWindow(h, GW_OWNER) }
        .ok()
        .filter(|o| !o.is_invalid())
}

fn next(h: HWND) -> Option<HWND> {
    // SAFETY: Yalnızca okuma; sonraki yoksa hata döner.
    unsafe { GetWindow(h, GW_HWNDNEXT) }
        .ok()
        .filter(|o| !o.is_invalid())
}

fn top() -> Option<HWND> {
    // SAFETY: Masaüstünün en üst penceresi sorulur.
    unsafe { GetTopWindow(None) }
        .ok()
        .filter(|o| !o.is_invalid())
}

fn kind_of(h: HWND) -> Kind {
    // SAFETY: Parametresiz sorgu.
    let own = pid_of(h) == unsafe { GetCurrentProcessId() };
    classify(&class_of(h), own, hidden(h))
}

fn app(window: HWND) -> App {
    let mut anchor = window;
    for _ in 0..MAX_OWNERS {
        match owner(anchor) {
            Some(o) if kind_of(o) == Kind::App => anchor = o,
            _ => break,
        }
    }
    App {
        window: wrap(window),
        anchor: wrap(anchor),
        topmost: ex_style(anchor) & WS_EX_TOPMOST.0 != 0,
    }
}

/// Ön plan penceresinin odak için anlamı.
pub fn front() -> Front {
    // SAFETY: Parametresiz sorgu.
    let h = unsafe { GetForegroundWindow() };
    if h.is_invalid() {
        return Front::Keep;
    }
    match kind_of(h) {
        Kind::App => Front::App(app(h)),
        Kind::Desktop => Front::Desktop,
        Kind::Keep => Front::Keep,
    }
}

/// Z sırasındaki ilk uygulama penceresi: odak açılırken öndeki pencere uygun değilse
/// (notch, tepsi menüsü) kullanılır. "Her zaman üstte" araç pencereleri atlanır.
pub fn first_app() -> Option<App> {
    let mut at = top();
    for _ in 0..MAX_WALK {
        let h = at?;
        let ex = ex_style(h);
        if ex & WS_EX_TOPMOST.0 == 0
            && ex & WS_EX_TRANSPARENT.0 == 0
            && kind_of(h) == Kind::App
            && !class_of(h).is_empty()
            && frame(h).is_some()
        {
            return Some(app(h));
        }
        at = next(h);
    }
    None
}

/// Pencere hâlâ ekranda mı (kapanmadı, küçültülmedi, gizlenmedi).
pub fn on_screen(h: Hwnd) -> bool {
    !hidden(handle(h))
}

/// Penceresi açık bir uygulama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApp {
    /// Süreç dosyasının adı, küçük harf (ör. `code.exe`).
    pub exe: String,
    /// Exe'nin sürüm bilgisindeki açıklaması; yoksa uzantısız dosya adı.
    pub name: String,
}

/// Penceresi açık (küçültülmüş olabilir) uygulamalar, ada göre sıralı; her exe bir kez.
/// Karartılmayacak uygulama seçimi için (F-03).
pub fn apps() -> Vec<RunningApp> {
    // SAFETY: Parametresiz sorgu.
    let own = unsafe { GetCurrentProcessId() };
    let mut out: Vec<RunningApp> = Vec::new();
    let mut at = top();
    for _ in 0..MAX_WALK {
        let Some(h) = at else { break };
        at = next(h);
        if ex_style(h) & WS_EX_TOOLWINDOW.0 != 0 || owner(h).is_some() || !listed(h) {
            continue;
        }
        let mut pid = pid_of(h);
        if pid == own || matches!(class_of(h).as_str(), "Progman" | "WorkerW") {
            continue;
        }
        let Some(mut path) = process_image_path(pid) else {
            continue;
        };
        if file_name(&path) == FRAME_HOST {
            let Some(inner) = core_window_pid(h) else {
                continue;
            };
            pid = inner;
            match process_image_path(pid) {
                Some(p) => path = p,
                None => continue,
            }
        }
        let exe = file_name(&path);
        if exe.is_empty() || exe == FRAME_HOST || out.iter().any(|a| a.exe == exe) {
            continue;
        }
        let name = description(&path).unwrap_or_else(|| stem(&path));
        out.push(RunningApp { exe, name });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Başlığı olan, görünür ve başka sanal masaüstünde ya da askıda olmayan pencere.
fn listed(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: Çıkış tamponu yerel ve boyutu veriliyor; yalnızca okuma.
    unsafe {
        let _ = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        IsWindowVisible(h).as_bool() && cloaked == 0 && GetWindowTextLengthW(h) > 0
    }
}

fn stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_owned()
}

/// Exe'nin sürüm kaynağındaki `FileDescription`.
fn description(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: Yol NUL sonlu ve çağrılar boyunca yaşar. Tampon sistemin bildirdiği
    // boyuttadır; `VerQueryValueW`'nin döndürdüğü işaretçiler bu tamponun içini gösterir
    // ve tampon yaşarken, bildirilen uzunluk kadar okunur.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let translation = wide(r"\VarFileInfo\Translation");
        if !VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(translation.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let pair = std::ptr::read_unaligned(ptr.cast::<[u16; 2]>());
        let query = wide(&format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            pair[0], pair[1]
        ));
        if !VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(query.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || len == 0
        {
            return None;
        }
        let text = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
        let n = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        let text = String::from_utf16_lossy(&text[..n]).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Pencerenin görünen çerçevesi (DWM), piksel.
pub fn frame_of(h: Hwnd) -> Option<RectPx> {
    frame(handle(h))
}

/// `anchor`ın altındaki görünür pencereler, üstten alta. "Her zaman üstte" pencereler
/// karartmanın üstünde kaldığı için listede yoktur.
pub fn below(anchor: Hwnd) -> Vec<Window> {
    // SAFETY: Parametresiz sorgu.
    let own = unsafe { GetCurrentProcessId() };
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut out = Vec::new();
    let mut at = next(handle(anchor));
    for _ in 0..MAX_WALK {
        let Some(h) = at else { break };
        at = next(h);
        let ex = ex_style(h);
        let overlay = ex & WS_EX_LAYERED.0 != 0 && ex & WS_EX_TRANSPARENT.0 != 0;
        if overlay || ex & WS_EX_TOPMOST.0 != 0 || hidden(h) {
            continue;
        }
        if matches!(class_of(h).as_str(), "Progman" | "WorkerW") {
            continue;
        }
        let mut pid = pid_of(h);
        if pid == own {
            continue;
        }
        let Some(rect) = frame(h) else { continue };
        let mut exe = names.entry(pid).or_insert_with(|| exe_name(pid)).clone();
        if exe == FRAME_HOST
            && let Some(inner) = core_window_pid(h)
        {
            pid = inner;
            exe = names.entry(pid).or_insert_with(|| exe_name(pid)).clone();
        }
        out.push(Window { rect, pid, exe });
    }
    out
}

fn exe_name(pid: u32) -> String {
    process_image_path(pid)
        .map(|p| file_name(&p))
        .unwrap_or_default()
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

fn core_window_pid(frame_window: HWND) -> Option<u32> {
    // SAFETY: Sınıf adı sabit, NUL sonlu bir dizgi; yalnızca alt pencere aranır.
    let child = unsafe {
        FindWindowExW(
            Some(frame_window),
            None,
            w!("Windows.UI.Core.CoreWindow"),
            None,
        )
    }
    .ok()?;
    Some(pid_of(child))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_classification() {
        assert_eq!(classify("Chrome_WidgetWin_1", false, false), Kind::App);
        assert_eq!(classify("Progman", false, false), Kind::Desktop);
        assert_eq!(classify("WorkerW", false, false), Kind::Desktop);
        assert_eq!(classify("Shell_TrayWnd", false, false), Kind::Keep);
        assert_eq!(
            classify("XamlExplorerHostIslandWindow", false, false),
            Kind::Keep
        );
        assert_eq!(classify("Notepad", true, false), Kind::Keep, "bu süreç");
        assert_eq!(classify("Notepad", false, true), Kind::Keep, "küçültülmüş");
    }

    #[test]
    fn stem_drops_folder_and_extension() {
        assert_eq!(stem(r"C:\Program Files\App\Code.exe"), "Code");
        assert_eq!(stem("tool"), "tool");
    }

    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn description_of_a_system_exe() {
        let root = std::env::var("SystemRoot").expect("SystemRoot");
        let d = description(&format!(r"{root}\explorer.exe"));
        assert!(d.is_some_and(|d| !d.is_empty()));
        let list = apps();
        assert!(list.iter().all(|a| !a.exe.is_empty() && !a.name.is_empty()));
    }

    #[test]
    fn exe_names_are_lowercase_file_names() {
        assert_eq!(file_name(r"C:\Program Files\App\Code.exe"), "code.exe");
        assert_eq!(file_name("Notepad.EXE"), "notepad.exe");
        assert_eq!(file_name(""), "");
    }
}
