// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Olağan uygulama penceresi: ayarlar (S-01, S-04).
//!
//! [`crate::window::PopupWindow`]'dan farkı: etkinleşir, topmost değildir, görev çubuğunda ve
//! Alt+Tab'da görünür, küçültülür ve klavye alır. Çerçeve kendimizindir: istemci alanı
//! pencerenin tamamıdır (`WM_NCCALCSIZE`), gölge ve köşe yuvarlama DWM'nindir. İçerik
//! DirectComposition'dan gelir (`WS_EX_NOREDIRECTIONBITMAP`).
//!
//! **Yeniden giriş kuralı** [`crate::window`] ile aynıdır: işleyici mesajı kuyruğa alıp
//! hemen döner.

use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, GetWindowRect, HTCAPTION, HTCLIENT, IDC_ARROW, IsIconic, LoadCursorW,
    LoadIconW, RegisterClassW, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowDisplayAffinity, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, WA_INACTIVE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_SETTINGCHANGE, WM_SYSKEYDOWN,
    WNDCLASSW, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOREDIRECTIONBITMAP, WS_MINIMIZEBOX, WS_SYSMENU,
};
use windows::core::PCWSTR;

use crate::geom::RectPx;
use crate::guard::guarded;
use crate::uia;
use crate::wide::wide;
use crate::window::{Hwnd, hide_from_capture, note_hide_failure};

/// `WM_MOUSELEAVE` (windows crate'inde `Win32::UI::Controls` altında farklı adla).
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Exe'ye gömülü uygulama ikonunun kaynak kimliği (`app/notchglow/build.rs`).
const ICON_ID: usize = 1;

/// Ayarlar penceresinde anlamı olan tuşlar; diğerleri okunmaz ve saklanmaz (E-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    /// `back`: Shift basılı.
    Tab {
        back: bool,
    },
    Enter,
    Space,
    Escape,
}

/// Shift, Ctrl, Alt ve Win tuşları (sağ/sol dahil).
fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

fn app_key(vk: usize, shift: bool) -> Option<AppKey> {
    Some(match VIRTUAL_KEY(vk as u16) {
        VK_UP => AppKey::Up,
        VK_DOWN => AppKey::Down,
        VK_LEFT => AppKey::Left,
        VK_RIGHT => AppKey::Right,
        VK_HOME => AppKey::Home,
        VK_END => AppKey::End,
        VK_PRIOR => AppKey::PageUp,
        VK_NEXT => AppKey::PageDown,
        VK_TAB => AppKey::Tab { back: shift },
        VK_RETURN => AppKey::Enter,
        VK_SPACE => AppKey::Space,
        VK_ESCAPE => AppKey::Escape,
        _ => return None,
    })
}

/// İşleyiciye iletilen mesajlar (istemci pikseli).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMsg {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseLeave,
    LButtonDown {
        x: i32,
        y: i32,
    },
    LButtonUp {
        x: i32,
        y: i32,
    },
    CaptureChanged,
    /// Bir çentik ±120; pozitif = yukarı.
    Wheel {
        delta: i16,
    },
    Key(AppKey),
    /// Yazılan karakter (`WM_CHAR`): Geri `\u{8}`, Ctrl+V `\u{16}`.
    Char(char),
    /// Kısayol yakalama açıkken basılan birleşim (S-08). Değiştiriciler tek başına gelmez.
    Chord {
        win: bool,
        ctrl: bool,
        alt: bool,
        shift: bool,
        vk: u32,
    },
    Activated(bool),
    /// Alt+F4, sistem menüsü ya da görev çubuğundan kapatma; pencereyi sahibi bırakır.
    CloseRequested,
    DpiChanged {
        dpi: u32,
        suggested: RectPx,
    },
    DisplayChanged,
    SettingChanged,
}

/// İstemci pikseli sürükleme (başlık) alanında mı. Pencere yordamında eşzamanlı çağrılır;
/// pencere çağrısı yapmamalıdır.
pub type CaptionFn = Box<dyn Fn(i32, i32) -> bool>;

struct Slot {
    handler: RefCell<Box<dyn FnMut(AppMsg)>>,
    caption: CaptionFn,
    tracking: Cell<bool>,
    /// Kısayol yakalama: tuş vuruşları `AppMsg::Chord` olur (yalnızca kullanıcı isteyince).
    capture: Cell<bool>,
    uia: Rc<uia::Host>,
}

/// Ayarlar penceresi. Bırakılınca yok edilir ve UI Automation ağacı bağlantısı kesilir.
pub struct AppWindow {
    hwnd: HWND,
    // Pencere yordamı bu kutuya GWLP_USERDATA üzerinden erişir; kutu pencereden uzun yaşar.
    slot: Box<Slot>,
}

impl AppWindow {
    /// Pencereyi gizli olarak oluşturur; [`Self::show`] ile gösterilir. `access`, UI
    /// Automation istemcilerine verilecek ağacı ve gelen istekleri taşır.
    pub fn new(
        class: &str,
        title: &str,
        bounds: RectPx,
        caption: CaptionFn,
        access: uia::Shared,
        handler: impl FnMut(AppMsg) + 'static,
    ) -> windows::core::Result<Self> {
        let slot = Box::new(Slot {
            handler: RefCell::new(Box::new(handler)),
            caption,
            tracking: Cell::new(false),
            capture: Cell::new(false),
            uia: Rc::new(uia::Host::new(access)),
        });
        let class_w = wide(class);
        let title_w = wide(title);
        // SAFETY: Tamponlar çağrılar boyunca yaşar; `slot` işaretçisi WM_NCCREATE'te
        // GWLP_USERDATA'ya yazılır ve kutu pencereden uzun yaşar. Kaynak kimliği
        // MAKEINTRESOURCE biçimindedir; kaynak yoksa (testler) ikon boş kalır.
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_w.as_ptr()),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: LoadIconW(Some(hinst.into()), PCWSTR(ICON_ID as *const u16))
                    .unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                None,
                None,
                Some(hinst.into()),
                Some(std::ptr::from_ref::<Slot>(&slot).cast()),
            )?
        };
        let w = Self { hwnd, slot };
        w.set_capture_hidden(hide_from_capture());
        // SAFETY: Pencere bu nesneye aittir; yapılar yereldir ve boyutları veriliyor. DWM
        // çağrıları başarısız olursa pencere köşesiz ya da gölgesiz kalır.
        unsafe {
            let margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 1,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(w.hwnd, &margins);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                w.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                std::ptr::from_ref(&round).cast(),
                size_of_val(&round) as u32,
            );
            // Çerçeve hesabı yeni istemci alanıyla yinelenir.
            SetWindowPos(
                w.hwnd,
                None,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        Ok(w)
    }

    pub fn hwnd(&self) -> Hwnd {
        Hwnd::from_raw(self.hwnd.0 as isize)
    }

    /// UI Automation ağacı değiştikten sonra bildirimleri yollar (istemci dinlemiyorsa
    /// hiçbir şey yapmaz).
    pub fn accessibility_changed(&self, change: uia::Change) {
        self.slot.uia.changed(self.hwnd, change);
    }

    pub fn show(&self) {
        // SAFETY: Pencere bu nesneye aittir.
        unsafe {
            let cmd = if IsIconic(self.hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOWNORMAL
            };
            let _ = ShowWindow(self.hwnd, cmd);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Kısayol yakalamayı açar ya da kapatır (S-08). Açıkken pencereye gelen her tuş birleşimi
    /// `AppMsg::Chord` olur ve başka işlem görmez; bir şey saklanmaz (E-11).
    pub fn set_key_capture(&self, on: bool) {
        self.slot.capture.set(on);
    }

    pub fn minimize(&self) {
        // SAFETY: Pencere bu nesneye aittir.
        let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
    }

    pub fn minimized(&self) -> bool {
        // SAFETY: Pencere bu nesneye aittir; yalnızca okuma.
        unsafe { IsIconic(self.hwnd) }.as_bool()
    }

    pub fn rect(&self) -> RectPx {
        let mut r = RECT::default();
        // SAFETY: Pencere bu nesneye aittir; yapı yereldir.
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        RectPx::new(r.left, r.top, r.right, r.bottom)
    }

    /// Konum ve boyut; z sırası ve etkinlik değişmez.
    pub fn set_bounds(&self, r: RectPx) -> windows::core::Result<()> {
        // SAFETY: Pencere bu nesneye aittir.
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                r.left,
                r.top,
                r.width(),
                r.height(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
    }

    pub fn set_title(&self, title: &str) {
        let w = wide(title);
        // SAFETY: Tampon çağrı boyunca yaşar.
        let _ = unsafe { SetWindowTextW(self.hwnd, PCWSTR(w.as_ptr())) };
    }

    /// S-06: ayar bu pencere açıkken değişirse yeniden kurmadan uygulanır.
    pub fn set_capture_hidden(&self, on: bool) {
        let affinity = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: Pencere bu nesneye aittir.
        if unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) }.is_err() && on {
            note_hide_failure();
        }
    }

    /// Fare yakalaması (kaydırma çubuğunu sürükleme).
    pub fn capture(&self) {
        // SAFETY: Pencere bu iş parçacığına aittir.
        let _ = unsafe { SetCapture(self.hwnd) };
    }

    pub fn release(&self) {
        // SAFETY: Bu iş parçacığının yakalamasını bırakır; yoksa etkisizdir.
        let _ = unsafe { ReleaseCapture() };
    }
}

impl Drop for AppWindow {
    fn drop(&mut self) {
        // S-04: istemciler (ör. Ekran Okuyucusu) ağacı tutmasın.
        self.slot.uia.disconnect(self.hwnd);
        // SAFETY: Pencere bu iş parçacığında oluşturuldu; yok edilirken yordam hâlâ
        // geçerli olan `slot`'a erişebilir (alan sırası gereği sonra bırakılır).
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    (
        i32::from(v as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

fn dispatch(slot: &Slot, msg: AppMsg) {
    if let Ok(mut h) = slot.handler.try_borrow_mut() {
        h(msg);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded(hwnd, msg, wparam, lparam, || {
        // SAFETY: Parametreler değiştirilmeden varsayılan yordama iletilir.
        let default = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        if msg == WM_NCCREATE {
            // SAFETY: WM_NCCREATE'te lparam geçerli bir CREATESTRUCTW'yi gösterir;
            // lpCreateParams `AppWindow::new`'un verdiği `Slot` işaretçisidir.
            unsafe {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            return default();
        }
        if msg == WM_NCDESTROY {
            // SAFETY: Pencere yok ediliyor; işaretçi bundan sonra kullanılmaz.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            return default();
        }
        // İstemci alanı pencerenin tamamıdır: sistem başlık çubuğu çizilmez.
        if msg == WM_NCCALCSIZE && wparam.0 != 0 {
            return LRESULT(0);
        }
        // SAFETY: GWLP_USERDATA yalnızca bu modülün `Slot` işaretçisiyle dolar.
        let slot = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Slot).as_ref() };
        let Some(slot) = slot else {
            return default();
        };
        match msg {
            WM_NCHITTEST => {
                let (sx, sy) = point(lparam);
                let mut pt = POINT { x: sx, y: sy };
                let mut rc = RECT::default();
                // SAFETY: Pencere geçerli; yapılar yereldir.
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut pt);
                    let _ = GetClientRect(hwnd, &mut rc);
                }
                let inside = pt.x >= 0 && pt.y >= 0 && pt.x < rc.right && pt.y < rc.bottom;
                let hit = if inside && (slot.caption)(pt.x, pt.y) {
                    HTCAPTION
                } else {
                    HTCLIENT
                };
                LRESULT(hit as isize)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if slot.capture.get() => {
                let vk = wparam.0 as u32;
                if !is_modifier(vk) {
                    let down = |k: VIRTUAL_KEY| {
                        // SAFETY: Yalnızca tuş durumu okunur.
                        let state = unsafe { GetKeyState(i32::from(k.0)) };
                        state < 0
                    };
                    dispatch(
                        slot,
                        AppMsg::Chord {
                            win: down(VK_LWIN) || down(VK_RWIN),
                            ctrl: down(VK_CONTROL),
                            alt: down(VK_MENU),
                            shift: down(VK_SHIFT),
                            vk,
                        },
                    );
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                // SAFETY: Yalnızca tuş durumu okunur.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                match app_key(wparam.0, shift) {
                    Some(k) => {
                        dispatch(slot, AppMsg::Key(k));
                        LRESULT(0)
                    }
                    None => default(),
                }
            }
            WM_CHAR => {
                if let Some(c) = char::from_u32(wparam.0 as u32) {
                    dispatch(slot, AppMsg::Char(c));
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                dispatch(slot, AppMsg::CloseRequested);
                LRESULT(0)
            }
            WM_ACTIVATE => {
                let active = wparam.0 as u32 & 0xFFFF != WA_INACTIVE;
                dispatch(slot, AppMsg::Activated(active));
                default()
            }
            WM_GETOBJECT => slot
                .uia
                .get_object(hwnd, wparam, lparam)
                .unwrap_or_else(default),
            WM_MOUSEMOVE => {
                if !slot.tracking.get() {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: Yapı yerel ve doğru boyutla başlatıldı.
                    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                        slot.tracking.set(true);
                    }
                }
                let (x, y) = point(lparam);
                dispatch(slot, AppMsg::MouseMove { x, y });
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                slot.tracking.set(false);
                dispatch(slot, AppMsg::MouseLeave);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point(lparam);
                dispatch(slot, AppMsg::LButtonDown { x, y });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = point(lparam);
                dispatch(slot, AppMsg::LButtonUp { x, y });
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                dispatch(slot, AppMsg::CaptureChanged);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                // Üst kelime işaretli tekerlek miktarıdır.
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
                dispatch(slot, AppMsg::Wheel { delta });
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // SAFETY: WM_DPICHANGED'de lparam önerilen RECT'i gösterir.
                let r = unsafe { *(lparam.0 as *const RECT) };
                dispatch(
                    slot,
                    AppMsg::DpiChanged {
                        dpi: (wparam.0 & 0xFFFF) as u32,
                        suggested: RectPx::new(r.left, r.top, r.right, r.bottom),
                    },
                );
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                dispatch(slot, AppMsg::DisplayChanged);
                default()
            }
            WM_SETTINGCHANGE => {
                dispatch(slot, AppMsg::SettingChanged);
                default()
            }
            _ => default(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_carry_shift_only_for_tab() {
        assert_eq!(
            app_key(usize::from(VK_TAB.0), true),
            Some(AppKey::Tab { back: true })
        );
        assert_eq!(app_key(usize::from(VK_RETURN.0), true), Some(AppKey::Enter));
        assert_eq!(app_key(usize::from(b'A'), false), None, "yazı okunmaz");
    }

    /// Pencere etkinleşebilir, topmost ve araç penceresi değildir; istemci alanı pencerenin
    /// tamamıdır. Ekran dışındadır. `cargo test -p ng-platform -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn app_window_style_and_frame() {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        };
        let bounds = RectPx::new(-3000, -3000, -2100, -2360);
        let w = AppWindow::new(
            "NgAppTest",
            "t",
            bounds,
            Box::new(|_, y| y < 40),
            uia::shared(),
            |_| {},
        )
        .expect("pencere");
        // SAFETY: Pencere bu sürece aittir; yalnızca okuma.
        let (ex, client) = unsafe {
            let mut rc = RECT::default();
            GetClientRect(w.hwnd, &mut rc).expect("istemci");
            (GetWindowLongPtrW(w.hwnd, GWL_EXSTYLE) as u32, rc)
        };
        assert_eq!(
            ex & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
            0
        );
        assert_eq!(
            (client.right, client.bottom),
            (bounds.width(), bounds.height())
        );
        assert_eq!(w.rect(), bounds);
    }
}
