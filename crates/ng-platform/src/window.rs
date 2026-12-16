// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Notch ve benzeri yüzen pencereler (N-01, N-06, N-08).
//!
//! [`PopupWindow`] topmost, etkinleşmeyen, görev çubuğunda görünmeyen ve yönlendirme
//! yüzeyi olmayan (`WS_EX_NOREDIRECTIONBITMAP`, içerik DirectComposition'dan gelir) bir
//! penceredir. Fare yalnızca pencere bölgesinde alınır (spike 03, N-08).
//!
//! **Yeniden giriş kuralı:** İşleyici pencere yordamının içinden çağrılır. `SetWindowRgn`,
//! `SetWindowPos`, `ShowWindow` gibi çağrılar mesajları eşzamanlı gönderir; işleyici bunları
//! doğrudan çağırmamalı, mesajı kuyruğa alıp hemen dönmelidir. İşleyici meşgulken gelen
//! mesaj düşürülür (panik yerine).

use std::cell::RefCell;
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::POINTL;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, HRGN, RGN_AND, RGN_DIFF, RGN_OR,
    ScreenToClient, SetWindowRgn,
};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDNEXT, GW_HWNDPREV,
    GWL_EXSTYLE, GWLP_USERDATA, GetWindow, GetWindowLongPtrW, GetWindowRect, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IsWindowVisible, LWA_ALPHA,
    LoadCursorW, MA_NOACTIVATE, MINMAXINFO, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DROPFILES, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_SETTINGCHANGE, WM_SIZE, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::PCWSTR;
use windows_core::implement;

use crate::geom::{RectPx, RegionShape};
use crate::guard::guarded;
use crate::wide::wide;

/// `WM_MOUSELEAVE` (windows crate'inde `Win32::UI::Controls` altında; özellik eklememek
/// için sabit).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// S-06: açıksa bundan sonra oluşturulan her [`PopupWindow`] ekran görüntüsünde, kayıtta ve
/// paylaşımda görünmez (`WDA_EXCLUDEFROMCAPTURE`). Pencereler sık yeniden kurulduğu için
/// (tema, monitör, menü) ayar tek tek pencerelere değil oluşturma anına uygulanır.
static HIDE_FROM_CAPTURE: AtomicBool = AtomicBool::new(false);
static HIDE_FAILED: AtomicBool = AtomicBool::new(false);

/// Ekran yakalamadan gizlemeyi açar ya da kapatır. İlk pencereden önce çağrılır.
pub fn set_hide_from_capture(on: bool) {
    HIDE_FROM_CAPTURE.store(on, Ordering::Relaxed);
}

/// Yeni pencerelere uygulanacak yakalamadan gizleme ayarı.
pub(crate) fn hide_from_capture() -> bool {
    HIDE_FROM_CAPTURE.load(Ordering::Relaxed)
}

pub(crate) fn note_hide_failure() {
    HIDE_FAILED.store(true, Ordering::Relaxed);
}

/// Son sorgudan bu yana bir pencere gizlenemediyse `true` (bir kez).
pub fn take_hide_from_capture_failure() -> bool {
    HIDE_FAILED.swap(false, Ordering::Relaxed)
}

/// Pencere tanıtıcısı. `Send` + `Copy`; yalnızca tanıtıcı değeri taşır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hwnd(isize);

impl Hwnd {
    /// Ham tanıtıcı değeri (`ng-render` DComp hedefi için kullanır).
    pub const fn raw(self) -> isize {
        self.0
    }

    /// Ham değerden tanıtıcı oluşturur (test ve iç köprüler için).
    pub const fn from_raw(v: isize) -> Self {
        Self(v)
    }
}

/// İşleyiciye iletilen pencere mesajları (pencereye göre piksel koordinatları).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMsg {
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
    /// Pencerenin bulunduğu monitörün DPI'ı değişti; önerilen yeni dikdörtgenle.
    DpiChanged {
        dpi: u32,
        suggested: RectPx,
    },
    DisplayChanged,
    SettingChanged,
    /// Fare yakalaması bu pencereden çıktı (bırakıldı ya da başka pencere aldı; Alt+Tab).
    CaptureChanged,
    /// Fare tekerleği; `delta` bir çentik için ±120 (`WHEEL_DELTA`), pozitif = yukarı.
    Wheel {
        delta: i16,
    },
    /// İstemci alanının yeni boyutu (piksel; süzülen pencere).
    Resized {
        w: i32,
        h: i32,
    },
    /// Kullanıcı taşımaya ya da boyutlandırmaya başladı.
    MoveSizeStart,
    /// Kullanıcı taşımayı ya da boyutlandırmayı bitirdi (konum kaydedilir).
    MoveSizeEnd,
    /// Menü penceresi: tuş basıldı.
    Key(MenuKey),
    /// Menü penceresi etkinliğini yitirdi (başka yere tıklandı) ya da kapatılmak istendi.
    Deactivated,
    /// Metin yazımı ([`PopupWindow::set_text_input`]).
    Text(TextKey),
    /// Pencereye dosya sürüklendi ([`PopupWindow::take_dropped_files`]; R-01).
    DropFiles,
    /// Pencerenin üzerine dosya sürüklenerek girildi (OLE `IDropTarget::DragEnter`; R-01).
    DragEnter,
    /// Dosya sürükleme sırasında imleç pencere içinde hareket etti (istemci piksel; X-02).
    DragOver {
        x: i32,
        y: i32,
    },
    /// Sürüklenen dosya bırakılmadan pencereden çıktı (`IDropTarget::DragLeave`).
    DragLeave,
}

/// Metin yazarken anlamı olan tuşlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    Char(char),
    /// Enter.
    Submit,
    /// Shift+Enter.
    Newline,
    Cancel,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    /// Ctrl+V.
    Paste,
}

/// `ctrl`: yalnız Ctrl basılı (AltGr değil).
fn text_key(vk: usize, shift: bool, ctrl: bool) -> Option<TextKey> {
    Some(match VIRTUAL_KEY(vk as u16) {
        VK_RETURN if shift => TextKey::Newline,
        VK_RETURN => TextKey::Submit,
        VK_ESCAPE => TextKey::Cancel,
        VK_BACK => TextKey::Backspace,
        VK_DELETE => TextKey::Delete,
        VK_LEFT => TextKey::Left,
        VK_RIGHT => TextKey::Right,
        VK_HOME => TextKey::Home,
        VK_END => TextKey::End,
        VIRTUAL_KEY(0x56) if ctrl => TextKey::Paste,
        _ => return None,
    })
}

/// `WM_CHAR` birimini karaktere çevirir; vekil çiftin ilk yarısı `high`'da bekler.
/// Denetim karakterleri (Enter, Ctrl+V…) tuş olarak ayrıca gelir.
fn text_char(unit: u16, high: &mut u16) -> Option<char> {
    if (0xD800..0xDC00).contains(&unit) {
        *high = unit;
        return None;
    }
    let first = std::mem::take(high);
    let units = if (0xDC00..0xE000).contains(&unit) {
        [first, unit]
    } else {
        [unit, 0]
    };
    char::decode_utf16(units.into_iter().filter(|&u| u != 0))
        .next()?
        .ok()
        .filter(|c| !c.is_control())
}

/// Menü penceresinde anlamı olan tuşlar; diğerleri okunmaz ve saklanmaz (E-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Activate,
    Escape,
    /// Tab ve Shift+Tab (yalnızca [`PopupWindow::enable_keys`] pencerelerinde; menüde aşağı/yukarı).
    Tab,
    BackTab,
}

/// `shift`: Shift basılı. `tabs`: Tab ayrı bir tuş olarak iletilir (menüde aşağı/yukarı).
fn menu_key(vk: usize, shift: bool, tabs: bool) -> Option<MenuKey> {
    Some(match VIRTUAL_KEY(vk as u16) {
        VK_TAB if tabs && shift => MenuKey::BackTab,
        VK_TAB if tabs => MenuKey::Tab,
        VK_TAB if shift => MenuKey::Up,
        VK_UP => MenuKey::Up,
        VK_LEFT => MenuKey::Left,
        VK_RIGHT => MenuKey::Right,
        VK_DOWN | VK_TAB => MenuKey::Down,
        VK_HOME => MenuKey::Home,
        VK_END => MenuKey::End,
        VK_RETURN | VK_SPACE => MenuKey::Activate,
        VK_ESCAPE => MenuKey::Escape,
        _ => return None,
    })
}

/// Süzülen pencerede bir noktanın anlamı (`WM_NCHITTEST`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NcHit {
    /// Sürükleyerek taşınır (başlık alanı).
    Caption,
    /// Sağ alt köşeden boyutlanır.
    ResizeBottomRight,
    /// Uygulama işler (düğmeler, içerik).
    Client,
}

/// İsabet işlevi: istemci pikseli (x, y) ve istemci boyutu (w, h). Pencere yordamında eşzamanlı
/// çağrılır; yalnızca hesaplama yapmalı, pencere çağrısı yapmamalıdır.
pub type NcHitFn = Box<dyn Fn(i32, i32, i32, i32) -> NcHit>;

type Handler = Box<dyn FnMut(WindowMsg)>;

struct Slot {
    handler: RefCell<Handler>,
    tracking: std::cell::Cell<bool>,
    /// Süzülen pencere: isabet işlevi ve en küçük boyut (piksel).
    nchit: Option<NcHitFn>,
    min_size: std::cell::Cell<(i32, i32)>,
    /// Menü: etkinleşir, klavye ve etkinlik kaybı iletilir.
    menu: bool,
    /// Notch: klavye yalnızca pencere kullanıcı isteğiyle öne alınınca gelir
    /// ([`PopupWindow::enable_keys`]); etkinlik kaybı da iletilir.
    keys: std::cell::Cell<bool>,
    /// Tuşlar metin yazımı olarak iletilir; `high`: bekleyen vekil yarısı.
    text: std::cell::Cell<bool>,
    high: std::cell::Cell<u16>,
    /// `WM_DROPFILES` ile bırakılan dosya yolları.
    dropped: RefCell<Vec<PathBuf>>,
    /// OLE `IDropTarget` kaydı yapıldı (`RevokeDragDrop` gerekir).
    drop_registered: std::cell::Cell<bool>,
}

/// Topmost, etkinleşmeyen yüzen pencere. Bırakılınca yok edilir.
pub struct PopupWindow {
    hwnd: HWND,
    // Pencere yordamı bu kutuya GWLP_USERDATA üzerinden erişir; pencere yok edilene kadar
    // yaşamalıdır (Drop sırası: önce DestroyWindow, sonra kutu).
    _slot: Box<Slot>,
}

impl PopupWindow {
    /// Pencereyi gizli olarak oluşturur. `class` her pencere türü için ayrı bir addır.
    pub fn new(
        class: &str,
        bounds: RectPx,
        handler: impl FnMut(WindowMsg) + 'static,
    ) -> windows::core::Result<Self> {
        Self::create(
            class,
            bounds,
            WINDOW_EX_STYLE(0),
            Box::new(handler),
            None,
            false,
        )
    }

    /// Süzülen pencere (M-07): her zaman üstte, etkinleşmez; `nchit`'in verdiği başlık
    /// alanından taşınır, sağ alt köşeden boyutlanır. En küçük boyut `min_px`.
    pub fn new_float(
        class: &str,
        bounds: RectPx,
        min_px: (i32, i32),
        nchit: NcHitFn,
        handler: impl FnMut(WindowMsg) + 'static,
    ) -> windows::core::Result<Self> {
        let w = Self::create(
            class,
            bounds,
            WINDOW_EX_STYLE(0),
            Box::new(handler),
            Some(nchit),
            false,
        )?;
        w._slot.min_size.set(min_px);
        Ok(w)
    }

    /// Menü penceresi (T-24, ADR 0015): [`Self::activate`] ile öne alınır; klavye ve dışarı
    /// tıklama ([`WindowMsg::Key`], [`WindowMsg::Deactivated`]) ancak böyle gelir.
    pub fn new_menu(
        class: &str,
        bounds: RectPx,
        handler: impl FnMut(WindowMsg) + 'static,
    ) -> windows::core::Result<Self> {
        Self::create(
            class,
            bounds,
            WINDOW_EX_STYLE(0),
            Box::new(handler),
            None,
            true,
        )
    }

    /// Tuş ve etkinlik kaybı iletilmeye başlar (notch klavye gezinmesi, V-08). Pencere yine
    /// fareyle etkinleşmez; klavye ancak [`Self::activate`] ile gelir.
    pub fn enable_keys(&self) {
        self._slot.keys.set(true);
    }

    /// Tuşlar metin yazımı olarak iletilir (yanıt kutusu). Klavye yine [`Self::activate`]
    /// ile gelir.
    pub fn set_text_input(&self, on: bool) {
        self._slot.text.set(on);
        self._slot.high.set(0);
    }

    /// Pencereyi öne alır (menü, notch klavye gezinmesi). Sistem izin vermezse `false`.
    pub fn activate(&self) -> bool {
        // SAFETY: Pencere bu nesneye aittir.
        unsafe { SetForegroundWindow(self.hwnd) }.as_bool()
    }

    /// En küçük boyutu günceller (DPI değişince; piksel).
    pub fn set_min_size(&self, min_px: (i32, i32)) {
        self._slot.min_size.set(min_px);
    }

    /// Pencerenin ekran dikdörtgeni (piksel).
    pub fn rect(&self) -> RectPx {
        let mut r = RECT::default();
        // SAFETY: Pencere bu nesneye aittir; yapı yereldir.
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        RectPx::new(r.left, r.top, r.right, r.bottom)
    }

    /// Fare olaylarını hiç almayan, tıklamaları alttaki pencerelere (başka süreçler dahil)
    /// geçiren pencere: gölge ve parıltı gibi şeklin dışına taşan efektler için (ADR 0010).
    /// `WS_EX_LAYERED | WS_EX_TRANSPARENT`; içerik yine DirectComposition'dan gelir.
    pub fn new_click_through(class: &str, bounds: RectPx) -> windows::core::Result<Self> {
        let w = Self::create(
            class,
            bounds,
            WS_EX_LAYERED | WS_EX_TRANSPARENT,
            Box::new(|_| {}),
            None,
            false,
        )?;
        // SAFETY: Katmanlı pencere görünür olmadan önce öznitelik ister; tam opak alfa,
        // içerik DComp'tan.
        unsafe { SetLayeredWindowAttributes(w.hwnd, COLORREF(0), 255, LWA_ALPHA)? };
        Ok(w)
    }

    /// Odak modunun karartma penceresi (F-01): tıklamaları geçirir, etkinleşmez ve
    /// **topmost değildir**; [`Self::place_after`] ile aktif pencerenin hemen altına konur.
    pub fn new_dim(class: &str, bounds: RectPx) -> windows::core::Result<Self> {
        let w = Self::create_band(
            class,
            bounds,
            WS_EX_LAYERED | WS_EX_TRANSPARENT,
            Box::new(|_| {}),
            None,
            false,
            false,
        )?;
        // SAFETY: Katmanlı pencere görünür olmadan önce öznitelik ister; tam opak alfa,
        // içerik DComp'tan.
        unsafe { SetLayeredWindowAttributes(w.hwnd, COLORREF(0), 255, LWA_ALPHA)? };
        Ok(w)
    }

    /// Z sırasında `above` penceresinin hemen altına koyar; `None`: topmost olmayan
    /// pencerelerin en üstüne. Başka sürecin penceresine dokunulmaz.
    pub fn place_after(&self, above: Option<Hwnd>) -> windows::core::Result<()> {
        let insert = |after| {
            // SAFETY: Yalnızca bu nesneye ait pencerenin z sırası değişir; etkinleştirme
            // yok.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(after),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            }
        };
        match above {
            Some(a) => insert(HWND(a.0 as *mut _)),
            // Arka plandaki süreçte `HWND_TOP` etkisiz kalır (uygulama denemesi
            // 2026-12-05): önce topmost yapıp geri almak pencereyi topmost olmayanların
            // en üstüne koyar.
            None => insert(HWND_TOPMOST).and_then(|()| insert(HWND_NOTOPMOST)),
        }
    }

    /// Pencere istenen sırada mı: `above`ın hemen altında; `None` ise üstünde görünür
    /// topmost olmayan pencere yok.
    pub fn follows(&self, above: Option<Hwnd>) -> bool {
        let get = |h, which| {
            // SAFETY: Yalnızca z sırası okunur; geçersiz tanıtıcıda ya da uçta hata döner.
            unsafe { GetWindow(h, which) }
                .ok()
                .filter(|n: &HWND| !n.is_invalid())
        };
        if let Some(a) = above {
            return get(HWND(a.0 as *mut _), GW_HWNDNEXT) == Some(self.hwnd);
        }
        let mut at = self.hwnd;
        for _ in 0..2048 {
            let Some(prev) = get(at, GW_HWNDPREV) else {
                return true;
            };
            // SAFETY: Yalnızca okuma.
            let (ex, visible) = unsafe {
                (
                    GetWindowLongPtrW(prev, GWL_EXSTYLE) as u32,
                    IsWindowVisible(prev).as_bool(),
                )
            };
            if ex & WS_EX_TOPMOST.0 != 0 {
                return true;
            }
            if visible {
                return false;
            }
            at = prev;
        }
        false
    }

    /// Pencerenin tamamından `holes` (pencereye göre piksel) çıkarılır (F-03). Boş listede
    /// bölge kaldırılır.
    pub fn set_holes(&self, size: (i32, i32), holes: &[RectPx]) -> bool {
        // SAFETY: Bölgeler burada oluşturulur; SetWindowRgn başarılıysa sonuncunun
        // sahipliği sisteme geçer, ara bölgeler silinir.
        unsafe {
            if holes.is_empty() {
                return SetWindowRgn(self.hwnd, None, true) != 0;
            }
            let rgn = CreateRectRgn(0, 0, size.0, size.1);
            if rgn.is_invalid() {
                return false;
            }
            for h in holes {
                let cut = CreateRectRgn(h.left, h.top, h.right, h.bottom);
                CombineRgn(Some(rgn), Some(rgn), Some(cut), RGN_DIFF);
                let _ = DeleteObject(cut.into());
            }
            if SetWindowRgn(self.hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(rgn.into());
                return false;
            }
            true
        }
    }

    /// Bu pencereyi `above` penceresinin hemen altına yerleştirir (ikisi de topmost).
    pub fn place_below(&self, above: Hwnd) -> windows::core::Result<()> {
        // SAFETY: İki pencere de bu sürece aittir; yalnızca z sırası değişir.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND(above.0 as *mut _)),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
    }

    fn create(
        class: &str,
        bounds: RectPx,
        extra: WINDOW_EX_STYLE,
        handler: Handler,
        nchit: Option<NcHitFn>,
        menu: bool,
    ) -> windows::core::Result<Self> {
        Self::create_band(class, bounds, extra, handler, nchit, menu, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_band(
        class: &str,
        bounds: RectPx,
        extra: WINDOW_EX_STYLE,
        handler: Handler,
        nchit: Option<NcHitFn>,
        menu: bool,
        topmost: bool,
    ) -> windows::core::Result<Self> {
        let band = if topmost {
            WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE(0)
        };
        let no_activate = if menu {
            WINDOW_EX_STYLE(0)
        } else {
            WS_EX_NOACTIVATE
        };
        let slot = Box::new(Slot {
            handler: RefCell::new(handler),
            tracking: std::cell::Cell::new(false),
            nchit,
            min_size: std::cell::Cell::new((0, 0)),
            menu,
            keys: std::cell::Cell::new(false),
            text: std::cell::Cell::new(false),
            high: std::cell::Cell::new(0),
            dropped: RefCell::new(Vec::new()),
            drop_registered: std::cell::Cell::new(false),
        });
        let class_w = wide(class);
        // SAFETY: Sınıf adı tamponu çağrılar boyunca yaşar. `slot` işaretçisi
        // WM_NCCREATE'te GWLP_USERDATA'ya yazılır ve kutu pencereden uzun yaşar.
        unsafe {
            let hinst = GetModuleHandleW(None)?;
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_w.as_ptr()),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            // Sınıf zaten kayıtlıysa 0 döner; CreateWindowExW yine çalışır.
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | band | WS_EX_TOOLWINDOW | no_activate | extra,
                PCWSTR(class_w.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                None,
                None,
                Some(hinst.into()),
                Some(std::ptr::from_ref::<Slot>(&slot).cast()),
            )?;
            if HIDE_FROM_CAPTURE.load(Ordering::Relaxed)
                && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_err()
            {
                HIDE_FAILED.store(true, Ordering::Relaxed);
            }
            Ok(Self { hwnd, _slot: slot })
        }
    }

    pub fn hwnd(&self) -> Hwnd {
        Hwnd(self.hwnd.0 as isize)
    }

    /// Etkinleştirmeden gösterir.
    pub fn show(&self) {
        // SAFETY: Pencere bu nesneye aittir ve geçerlidir.
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        // SAFETY: Pencere bu nesneye aittir ve geçerlidir.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Konum ve boyutu ayarlar, topmost sırasını korur.
    pub fn set_bounds(&self, r: RectPx) -> windows::core::Result<()> {
        // SAFETY: Pencere bu nesneye aittir; etkinleştirme yapılmaz.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                r.left,
                r.top,
                r.width(),
                r.height(),
                SWP_NOACTIVATE,
            )
        }
    }

    /// Topmost sırasını yeniden uygular (spike 03: başka bir topmost pencere üste çıkabilir).
    pub fn reassert_topmost(&self) -> windows::core::Result<()> {
        // SAFETY: Pencere bu nesneye aittir; konum ve boyut değişmez.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
    }

    /// Fareyi yakalar: düğme basılıyken imleç pencere dışına çıksa da hareket ve bırakma
    /// bu pencereye gelir (ör. ilerleme çubuğunu sürükleme, M-04).
    pub fn capture(&self) {
        // SAFETY: Pencere bu iş parçacığına aittir; önceki yakalamanın tanıtıcısı
        // kullanılmaz.
        let _ = unsafe { SetCapture(self.hwnd) };
    }

    /// Yakalamayı bırakır (`WindowMsg::CaptureChanged` gelir).
    pub fn release(&self) {
        // SAFETY: Bu iş parçacığının yakalamasını bırakır; yakalama yoksa etkisizdir.
        let _ = unsafe { ReleaseCapture() };
    }

    /// Pencereye dosya sürükle-bırak desteğini açar veya kapatır (R-01). OLE `IDropTarget`
    /// kullanılır: dosya pencerenin üzerine gelince [`WindowMsg::DragEnter`] gelir; OLE
    /// başlatılamazsa (STA dışı iş parçacığı) `WM_DROPFILES` yedeğine düşer.
    pub fn set_accept_files(&self, accept: bool) {
        if accept {
            if self._slot.drop_registered.get() {
                return;
            }
            // SAFETY: OLE bu iş parçacığında başlatılır (zaten başlatılmışsa hata döner ve
            // yok sayılır); pencere bu nesneye aittir ve geçerlidir. Hedef COM nesnesi
            // `RegisterDragDrop` tarafından tutulur.
            let registered = unsafe {
                let _ = OleInitialize(None);
                let target: IDropTarget = DropTarget {
                    hwnd: self.hwnd,
                    accepting: std::cell::Cell::new(false),
                    last_pt: std::cell::Cell::new(None),
                }
                .into();
                RegisterDragDrop(self.hwnd, &target).is_ok()
            };
            if registered {
                self._slot.drop_registered.set(true);
            } else {
                // SAFETY: Pencere bu nesneye aittir ve geçerlidir.
                unsafe { DragAcceptFiles(self.hwnd, true) };
            }
        } else {
            if self._slot.drop_registered.replace(false) {
                // SAFETY: Pencere bu nesneye aittir; kayıt `set_accept_files(true)` ile yapıldı.
                let _ = unsafe { RevokeDragDrop(self.hwnd) };
            }
            // SAFETY: Pencere bu nesneye aittir ve geçerlidir.
            unsafe { DragAcceptFiles(self.hwnd, false) };
        }
    }

    /// `WM_DROPFILES` ile gelen dosya yollarını alır ve kuyruğu temizler.
    pub fn take_dropped_files(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self._slot.dropped.borrow_mut())
    }

    /// Fare isabet alanını şekle göre ayarlar (N-08). Bölge içeriği de sert kırpar; spike
    /// 03'e göre çağıran şekle pay (kapalı +2, açık +8 DIP) ekler.
    pub fn set_region(&self, shape: RegionShape) -> bool {
        // SAFETY: Bölge tanıtıcıları burada oluşturulur. SetWindowRgn başarılıysa son
        // bölgenin sahipliği sisteme geçer; diğer ara bölgeler silinir.
        unsafe {
            let rgn = build_region(shape);
            if rgn.is_invalid() {
                return false;
            }
            if SetWindowRgn(self.hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(rgn.into());
                return false;
            }
            true
        }
    }
}

impl Drop for PopupWindow {
    fn drop(&mut self) {
        if self._slot.drop_registered.replace(false) {
            // SAFETY: Kayıt bu pencere için `set_accept_files(true)` ile yapıldı.
            let _ = unsafe { RevokeDragDrop(self.hwnd) };
        }
        // SAFETY: Pencere bu iş parçacığında oluşturuldu; yok edilirken yordam hâlâ
        // geçerli olan `_slot`'a erişebilir (alan sırası gereği sonra bırakılır).
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// `CF_HDROP`.
const CF_HDROP: u16 = 15;

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// Sürüklenen veri dosya listesi içeriyor mu.
fn has_hdrop(obj: &IDataObject) -> bool {
    let fmt = hdrop_format();
    // SAFETY: Biçim yerel ve geçerli; yalnızca sorgulanır.
    unsafe { obj.QueryGetData(&fmt) }.is_ok()
}

/// OLE bırakma hedefi: yalnızca dosya listesi (`CF_HDROP`) kabul eder.
#[implement(IDropTarget)]
struct DropTarget {
    hwnd: HWND,
    accepting: std::cell::Cell<bool>,
    last_pt: std::cell::Cell<Option<(i32, i32)>>,
}

impl DropTarget {
    fn notify(&self, msg: WindowMsg) {
        // SAFETY: Hedef yalnızca bu pencerenin UI iş parçacığında çağrılır; `Slot`
        // pencere yok edilene kadar geçerlidir (kayıt `Drop`'ta geri alınır).
        if let Some(slot) = unsafe { slot_of(self.hwnd) } {
            dispatch(slot, msg);
        }
    }

    fn client_point(&self, pt: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: pt.x, y: pt.y };
        // SAFETY: `self.hwnd` bu pencerenin geçerli tanıtıcısıdır; `p` yerel ve geçerlidir.
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        (p.x, p.y)
    }

    fn notify_over(&self, pt: &POINTL) {
        let p = self.client_point(pt);
        if self.last_pt.get() != Some(p) {
            self.last_pt.set(Some(p));
            self.notify(WindowMsg::DragOver { x: p.0, y: p.1 });
        }
    }

    fn effect(&self, out: *mut DROPEFFECT) {
        if !out.is_null() {
            // SAFETY: `out` OLE'nin verdiği geçerli yazma göstericisidir.
            unsafe {
                *out = if self.accepting.get() {
                    DROPEFFECT_LINK
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: windows_core::Ref<'_, IDataObject>,
        _key: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let ok = pdataobj.as_ref().is_some_and(has_hdrop);
        self.accepting.set(ok);
        self.last_pt.set(None);
        self.effect(pdweffect);
        if ok {
            self.notify(WindowMsg::DragEnter);
            self.notify_over(pt);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _key: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        self.effect(pdweffect);
        if self.accepting.get() {
            self.notify_over(pt);
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows_core::Result<()> {
        self.last_pt.set(None);
        if self.accepting.replace(false) {
            self.notify(WindowMsg::DragLeave);
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: windows_core::Ref<'_, IDataObject>,
        _key: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        self.accepting.set(false);
        let mut files = Vec::new();
        if let Some(obj) = pdataobj.as_ref() {
            let fmt = hdrop_format();
            // SAFETY: Biçim geçerli; dönen ortam `ReleaseStgMedium` ile bırakılır ve
            // `hGlobal` yalnızca `TYMED_HGLOBAL` ortamında okunur.
            unsafe {
                if let Ok(mut medium) = obj.GetData(&fmt) {
                    files = read_drop_files(HDROP(medium.u.hGlobal.0));
                    ReleaseStgMedium(&mut medium);
                }
            }
        }
        if !pdweffect.is_null() {
            // SAFETY: `pdweffect` OLE'nin verdiği geçerli yazma göstericisidir.
            unsafe {
                *pdweffect = if files.is_empty() {
                    DROPEFFECT_NONE
                } else {
                    DROPEFFECT_LINK
                };
            }
        }
        if !files.is_empty() {
            self.notify_over(pt);
            self.last_pt.set(None);
            // SAFETY: Bkz. `notify`.
            if let Some(slot) = unsafe { slot_of(self.hwnd) } {
                slot.dropped.borrow_mut().extend(files);
                dispatch(slot, WindowMsg::DropFiles);
            }
        } else {
            self.last_pt.set(None);
        }
        Ok(())
    }
}

/// Üst ve alt yarıçapı farklı yuvarlak dikdörtgen bölgesi.
///
/// # Safety
/// GDI bölge çağrıları; dönen bölgenin sahibi çağırandır.
unsafe fn build_region(s: RegionShape) -> HRGN {
    let RectPx {
        left,
        top,
        right,
        bottom,
    } = s.rect;
    // CreateRoundRectRgn sağ/alt kenarı dışarıda bırakır; +1 ile tam kapsar.
    let rr = |r: i32| {
        let d = (2 * r.max(0)).max(1);
        // SAFETY: Yalnızca tamsayı parametreli bölge oluşturma.
        unsafe { CreateRoundRectRgn(left, top, right + 1, bottom + 1, d, d) }
    };
    if s.radius_top == s.radius_bottom {
        return rr(s.radius_top);
    }
    let mid = top + (bottom - top) / 2;
    // SAFETY: Bütün bölgeler burada oluşturulur; birleştirmeden sonra ara bölgeler silinir.
    unsafe {
        let upper = rr(s.radius_top);
        let lower = rr(s.radius_bottom);
        let top_half = CreateRectRgn(left, top, right, mid);
        let bottom_half = CreateRectRgn(left, mid, right, bottom);
        CombineRgn(Some(upper), Some(upper), Some(top_half), RGN_AND);
        CombineRgn(Some(lower), Some(lower), Some(bottom_half), RGN_AND);
        CombineRgn(Some(upper), Some(upper), Some(lower), RGN_OR);
        let _ = DeleteObject(lower.into());
        let _ = DeleteObject(top_half.into());
        let _ = DeleteObject(bottom_half.into());
        upper
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    (
        i32::from(v as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

fn read_drop_files(hdrop: HDROP) -> Vec<PathBuf> {
    // SAFETY: `hdrop` geçerli bir `WM_DROPFILES` tanıtıcısıdır; sorgulanan tampon
    // boyutunda yerel vektör ayrılır.
    unsafe {
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let written = DragQueryFileW(hdrop, i, Some(&mut buf));
            if written > 0 {
                let n = (written as usize).min(buf.len());
                out.push(PathBuf::from(OsString::from_wide(&buf[..n])));
            }
        }
        out
    }
}

/// # Safety
/// Yalnızca pencere sınıfı yordamı olarak sistem tarafından çağrılır.
unsafe fn slot_of(hwnd: HWND) -> Option<&'static Slot> {
    // SAFETY: GWLP_USERDATA yalnızca WM_NCCREATE'te bu modülün `Slot` işaretçisiyle
    // doldurulur ve WM_NCDESTROY'da sıfırlanır; kutu pencereden uzun yaşar.
    unsafe {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Slot;
        p.as_ref()
    }
}

fn dispatch(slot: &Slot, msg: WindowMsg) {
    if let Ok(mut h) = slot.handler.try_borrow_mut() {
        h(msg);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded(hwnd, msg, wparam, lparam, || {
        if msg == WM_NCCREATE {
            // SAFETY: WM_NCCREATE'te lparam geçerli bir CREATESTRUCTW'yi gösterir;
            // lpCreateParams `PopupWindow::new`'un verdiği `Slot` işaretçisidir.
            unsafe {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
        }
        if msg == WM_NCDESTROY {
            // SAFETY: Pencere yok ediliyor; işaretçi bundan sonra kullanılmaz.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
        }
        // SAFETY: Bu yordam yalnızca PopupWindow sınıfları için kayıtlıdır.
        let slot = unsafe { slot_of(hwnd) };
        if let Some(slot) = slot {
            match msg {
                WM_KEYDOWN if slot.text.get() => {
                    // SAFETY: Yalnızca tuş durumu okunur.
                    let down = |vk: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(vk.0)) } < 0;
                    let ctrl = down(VK_CONTROL) && !down(VK_MENU);
                    if let Some(k) = text_key(wparam.0, down(VK_SHIFT), ctrl) {
                        dispatch(slot, WindowMsg::Text(k));
                    }
                    return LRESULT(0);
                }
                WM_CHAR if slot.text.get() => {
                    let mut high = slot.high.get();
                    let c = text_char(wparam.0 as u16, &mut high);
                    slot.high.set(high);
                    if let Some(c) = c {
                        dispatch(slot, WindowMsg::Text(TextKey::Char(c)));
                    }
                    return LRESULT(0);
                }
                WM_KEYDOWN if slot.menu || slot.keys.get() => {
                    // SAFETY: Yalnızca tuş durumu okunur.
                    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                    if let Some(k) = menu_key(wparam.0, shift, !slot.menu) {
                        dispatch(slot, WindowMsg::Key(k));
                    }
                    return LRESULT(0);
                }
                // Alt + F4 pencereyi yok etmesin; sahibi bırakır.
                WM_CLOSE if slot.menu => {
                    dispatch(slot, WindowMsg::Deactivated);
                    return LRESULT(0);
                }
                WM_ACTIVATE
                    if (slot.menu || slot.keys.get())
                        && wparam.0 as u32 & 0xFFFF == WA_INACTIVE =>
                {
                    dispatch(slot, WindowMsg::Deactivated);
                }
                WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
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
                    dispatch(slot, WindowMsg::MouseMove { x, y });
                    return LRESULT(0);
                }
                WM_MOUSELEAVE => {
                    slot.tracking.set(false);
                    dispatch(slot, WindowMsg::MouseLeave);
                    return LRESULT(0);
                }
                WM_LBUTTONDOWN => {
                    let (x, y) = point(lparam);
                    dispatch(slot, WindowMsg::LButtonDown { x, y });
                    return LRESULT(0);
                }
                WM_LBUTTONUP => {
                    let (x, y) = point(lparam);
                    dispatch(slot, WindowMsg::LButtonUp { x, y });
                    return LRESULT(0);
                }
                WM_DPICHANGED => {
                    // SAFETY: WM_DPICHANGED'de lparam önerilen RECT'i gösterir.
                    let r = unsafe { *(lparam.0 as *const RECT) };
                    let dpi = (wparam.0 & 0xFFFF) as u32;
                    dispatch(
                        slot,
                        WindowMsg::DpiChanged {
                            dpi,
                            suggested: RectPx::new(r.left, r.top, r.right, r.bottom),
                        },
                    );
                    return LRESULT(0);
                }
                WM_CAPTURECHANGED => dispatch(slot, WindowMsg::CaptureChanged),
                WM_MOUSEWHEEL => {
                    // Üst kelime işaretli tekerlek miktarıdır.
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
                    dispatch(slot, WindowMsg::Wheel { delta });
                    return LRESULT(0);
                }
                WM_NCHITTEST if slot.nchit.is_some() => {
                    let (sx, sy) = point(lparam);
                    let mut pt = POINT { x: sx, y: sy };
                    let mut rc = RECT::default();
                    // SAFETY: Pencere geçerli; yapılar yereldir.
                    unsafe {
                        let _ = ScreenToClient(hwnd, &mut pt);
                        let _ =
                            windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                    }
                    let hit = slot.nchit.as_ref().map_or(NcHit::Client, |f| {
                        f(pt.x, pt.y, rc.right - rc.left, rc.bottom - rc.top)
                    });
                    return LRESULT(match hit {
                        NcHit::Caption => HTCAPTION,
                        NcHit::ResizeBottomRight => HTBOTTOMRIGHT,
                        NcHit::Client => HTCLIENT,
                    } as isize);
                }
                WM_GETMINMAXINFO if slot.nchit.is_some() => {
                    let (mw, mh) = slot.min_size.get();
                    // SAFETY: WM_GETMINMAXINFO'da lparam geçerli bir MINMAXINFO'yu gösterir.
                    unsafe {
                        let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                        mmi.ptMinTrackSize.x = mw;
                        mmi.ptMinTrackSize.y = mh;
                    }
                    return LRESULT(0);
                }
                WM_SIZE => {
                    let v = lparam.0 as u32;
                    let (w, h) = (i32::from(v as u16), i32::from((v >> 16) as u16));
                    dispatch(slot, WindowMsg::Resized { w, h });
                }
                WM_ENTERSIZEMOVE => dispatch(slot, WindowMsg::MoveSizeStart),
                WM_EXITSIZEMOVE => dispatch(slot, WindowMsg::MoveSizeEnd),
                WM_DISPLAYCHANGE => dispatch(slot, WindowMsg::DisplayChanged),
                WM_SETTINGCHANGE => dispatch(slot, WindowMsg::SettingChanged),
                WM_DROPFILES => {
                    let hdrop = HDROP(wparam.0 as *mut _);
                    let files = read_drop_files(hdrop);
                    // SAFETY: `WM_DROPFILES` tanıtıcısı burada serbest bırakılır.
                    unsafe { DragFinish(hdrop) };
                    if !files.is_empty() {
                        slot.dropped.borrow_mut().extend(files);
                        dispatch(slot, WindowMsg::DropFiles);
                    }
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        // SAFETY: Parametreler değiştirilmeden varsayılan yordama iletilir.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lparam_point_is_signed() {
        // Çoklu monitörde negatif koordinat: x = -5, y = 7.
        let lp = LPARAM(((7u32 << 16) | (-5i16 as u16 as u32)) as isize);
        assert_eq!(point(lp), (-5, 7));
    }

    #[test]
    fn window_and_region_roundtrip() {
        let w = PopupWindow::new(
            "NgPopupTest",
            RectPx::new(-2000, -2000, -1800, -1900),
            |_| {},
        )
        .expect("pencere");
        assert!(w.set_region(RegionShape {
            rect: RectPx::new(0, 0, 200, 40),
            radius_top: 0,
            radius_bottom: 18,
        }));
        assert!(w.set_region(RegionShape {
            rect: RectPx::new(0, 0, 200, 40),
            radius_top: 20,
            radius_bottom: 20,
        }));
        w.reassert_topmost().expect("topmost");
    }

    /// F-01, F-03: karartma penceresi topmost değildir, verilen pencerenin hemen altına
    /// girer ve delikli bölge kabul eder. Pencereler ekran dışındadır.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn dim_window_sits_below_target_and_takes_holes() {
        use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetWindow, WS_EX_TOPMOST};
        let bounds = RectPx::new(-2000, -2000, -1800, -1900);
        let a = PopupWindow::new_dim("NgDimTestA", bounds).expect("pencere");
        let b = PopupWindow::new_dim("NgDimTestB", bounds).expect("pencere");
        a.show();
        b.show();
        let raw = |w: &PopupWindow| HWND(w.hwnd().raw() as *mut _);
        let follows = |first: HWND, second: HWND| {
            let mut at = first;
            for _ in 0..2048 {
                // SAFETY: Yalnızca z sırası okunur.
                match unsafe { GetWindow(at, GW_HWNDNEXT) } {
                    Ok(n) if n == second => return true,
                    Ok(n) if !n.is_invalid() => at = n,
                    _ => break,
                }
            }
            false
        };
        b.place_after(Some(a.hwnd())).expect("altına");
        assert!(follows(raw(&a), raw(&b)));
        a.place_after(Some(b.hwnd())).expect("altına");
        assert!(follows(raw(&b), raw(&a)));
        a.place_after(None).expect("en üste");
        assert!(a.follows(None), "üstünde görünür olağan pencere kalmamalı");
        // SAFETY: Pencere bu sürece aittir; yalnızca okuma.
        let ex = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                raw(&a),
                windows::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE,
            )
        };
        assert_eq!(ex as u32 & WS_EX_TOPMOST.0, 0, "topmost olmamalı");
        assert!(a.set_holes((200, 100), &[RectPx::new(10, 10, 60, 50)]));
        assert!(a.set_holes((200, 100), &[]));
    }

    /// S-06: her pencere türü yakalamadan gizlenir. İmleç ve ekran kullanılmaz.
    /// Masaüstü oturumu gerekir: `cargo test -p ng-platform -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn hidden_from_capture_applies_to_every_window_kind() {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowDisplayAffinity;
        let affinity = |w: &PopupWindow| {
            let mut v = 0u32;
            // SAFETY: Pencere bu sürece aittir; çıktı yereldir.
            unsafe { GetWindowDisplayAffinity(HWND(w.hwnd().raw() as *mut _), &mut v) }
                .expect("sorgu");
            v
        };
        let r = RectPx::new(-3000, -3000, -2900, -2950);
        let before = PopupWindow::new("NgCaptureOff", r, |_| {}).expect("pencere");
        set_hide_from_capture(true);
        let all = [
            PopupWindow::new("NgCaptureA", r, |_| {}).expect("pencere"),
            PopupWindow::new_menu("NgCaptureB", r, |_| {}).expect("pencere"),
            PopupWindow::new_click_through("NgCaptureC", r).expect("pencere"),
        ];
        set_hide_from_capture(false);
        assert_eq!(affinity(&before), 0);
        for w in &all {
            assert_eq!(affinity(w), WDA_EXCLUDEFROMCAPTURE.0);
        }
        assert!(!take_hide_from_capture_failure());
    }

    /// Göz atma şeridi (N-10, ADR 0011): içeriksiz, yönlendirme yüzeyi olmayan ince pencere
    /// fareyi almalıdır. İmleç hareket ettirilmez; yalnızca isabet sorgulanır.
    /// Masaüstü oturumu gerekir: `cargo test -p ng-platform -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn empty_strip_window_is_hit_testable() {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::WindowFromPoint;
        let w =
            PopupWindow::new("NgStripTest", RectPx::new(100, 0, 300, 2), |_| {}).expect("pencere");
        w.show();
        w.reassert_topmost().expect("topmost");
        // SAFETY: Yalnızca nokta sorgusu.
        let hit = unsafe { WindowFromPoint(POINT { x: 200, y: 0 }) };
        assert_eq!(hit.0 as isize, w.hwnd().raw(), "şerit isabet almalı");
        w.hide();
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn characters_and_editing_keys_are_told_apart() {
        let mut high = 0;
        assert_eq!(text_char(u16::from(b'a'), &mut high), Some('a'));
        assert_eq!(text_char(0x15F, &mut high), Some('ş'));
        assert_eq!(text_char(0x0D, &mut high), None);
        assert_eq!(text_char(0x16, &mut high), None);
        assert_eq!(text_char(0xD83D, &mut high), None);
        assert_eq!(text_char(0xDE00, &mut high), Some('\u{1F600}'));
        assert_eq!(text_char(0xDE00, &mut high), None, "yetim yarı");
        let enter = usize::from(VK_RETURN.0);
        assert_eq!(text_key(enter, false, false), Some(TextKey::Submit));
        assert_eq!(text_key(enter, true, false), Some(TextKey::Newline));
        assert_eq!(text_key(0x56, false, true), Some(TextKey::Paste));
        assert_eq!(text_key(0x56, false, false), None);
    }
}
