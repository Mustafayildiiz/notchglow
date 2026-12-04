// SPDX-License-Identifier: MIT
//! Windows bildirim alanı simgesi (T-24, ADR 0015): `Shell_NotifyIconW`, sürüm 4.
//!
//! - Simge `uID` ile tanınır, GUID ile değil: GUID exe yoluna bağlanır ve taşınabilir exe
//!   yer değiştirince eklenemez.
//! - Olaylar döngü penceresine gelir ve `Signal::Tray` olur.
//! - Gezgin yeniden başlarsa ya da görev çubuğunun rengi veya boyutu değişirse
//!   [`TrayEvent::Refresh`] gelir; uygulama [`TrayIcon::refresh`] çağırır.

use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON, ICONINFO,
    MF_STRING, PostMessageW, RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_CONTEXTMENU, WM_NULL,
};
use windows::core::{PCWSTR, w};

use crate::event_loop::{EventLoop, WM_APP_TRAY};
use crate::wide::wide;

const ICON_ID: u32 = 1;
/// `NIN_KEYSELECT` (`NIN_SELECT | NINF_KEY`): klavyeyle seçme.
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;

/// Bildirim alanı olayı (ekran pikselleri).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// Sol tık, boşluk ya da Enter. Çift tık tek olay sayılır.
    Select,
    /// Sağ tık ya da menü tuşu; simgenin yanındaki nokta.
    Menu { x: i32, y: i32 },
    /// Yedek menüden "Çıkış" seçildi ([`TrayIcon::set_fallback_exit`]).
    Exit,
    /// Simge yeniden eklenmeli ya da rengi ve boyutu değişmiş olabilir.
    Refresh,
}

thread_local! {
    /// `TaskbarCreated` mesaj numarası (kayıtlı pencere mesajı; 0: simge yok).
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static LAST_SELECT: Cell<Option<Instant>> = const { Cell::new(None) };
    static FALLBACK: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
}

/// Döngü penceresine gelen mesaj `TaskbarCreated` mi.
pub(crate) fn is_taskbar_created(msg: u32) -> bool {
    TASKBAR_CREATED.with(|t| t.get() != 0 && t.get() == msg)
}

/// Simge kurulu mu (değilse tema değişimi bildirilmez).
pub(crate) fn active() -> bool {
    TASKBAR_CREATED.with(Cell::get) != 0
}

/// `WM_SETTINGCHANGE` renk kipinin değiştiğini mi söylüyor (`"ImmersiveColorSet"`).
///
/// # Safety
/// `lparam`, `WM_SETTINGCHANGE` mesajının parametresidir: 0 ya da sıfırla biten bir UTF-16
/// dizgisi.
pub(crate) unsafe fn is_color_change(lparam: LPARAM) -> bool {
    const NAME: &[u8] = b"ImmersiveColorSet\0";
    let p = lparam.0 as *const u16;
    if p.is_null() {
        return false;
    }
    // SAFETY: Dizgi sıfırla biter; ilk uyuşmayan karakterde durulduğu için sonrası okunmaz.
    NAME.iter()
        .enumerate()
        .all(|(i, c)| unsafe { p.add(i).read_unaligned() } == u16::from(*c))
}

/// Sürüm 4 geri çağırmasını çözer: `lparam` alt kelimesi olay, `wparam` konumdur.
/// `lparam` 0 iç yenileme isteğidir.
fn decode(wparam: WPARAM, lparam: LPARAM) -> Option<TrayEvent> {
    match lparam.0 as u32 & 0xFFFF {
        0 => Some(TrayEvent::Refresh),
        NIN_SELECT | NIN_KEYSELECT => Some(TrayEvent::Select),
        WM_CONTEXTMENU => Some(TrayEvent::Menu {
            x: i32::from(wparam.0 as u16 as i16),
            y: i32::from((wparam.0 >> 16) as u16 as i16),
        }),
        _ => None,
    }
}

/// `WM_APP_TRAY` mesajı. İşleyici çağrılmadan önce döngü penceresi yordamında çalışır.
pub(crate) fn event_of(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<TrayEvent> {
    match decode(wparam, lparam)? {
        TrayEvent::Select => {
            // Çift tık ve Enter iki seçme üretir; ikincisi ilkini geri alırdı.
            // SAFETY: Parametresiz sistem ayarı sorgusu.
            let gap = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
            let now = Instant::now();
            let last = LAST_SELECT.with(|l| l.replace(Some(now)));
            let repeat = last.is_some_and(|t| now.duration_since(t) < gap);
            if repeat {
                LAST_SELECT.with(|l| l.set(last));
            }
            (!repeat).then_some(TrayEvent::Select)
        }
        TrayEvent::Menu { x, y } => {
            let label = FALLBACK.with(|f| f.borrow().clone());
            match label {
                // Kendi menümüz yoksa Windows menüsü; modal döngüsü işleyicinin dışında
                // döner, diğer sinyaller çalışmaya devam eder.
                Some(text) => native_exit(hwnd, &text, x, y).then_some(TrayEvent::Exit),
                None => Some(TrayEvent::Menu { x, y }),
            }
        }
        ev => Some(ev),
    }
}

/// Yenileme isteği bırakır (pencere yordamından; işleyici meşgul olabilir).
pub(crate) fn request_refresh(hwnd: HWND) {
    // SAFETY: Kendi penceremize mesaj bırakma.
    let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_TRAY, WPARAM(0), LPARAM(0)) };
}

/// Tek maddeli Windows menüsü; madde seçildiyse `true`.
fn native_exit(hwnd: HWND, label: &[u16], x: i32, y: i32) -> bool {
    // SAFETY: Menü bu blokta oluşturulup yok edilir; metin tamponu çağrılar boyunca yaşar.
    // Öne alma ve sondaki WM_NULL, dışarı tıklayınca menünün kapanması için belgelenen
    // yoldur.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return false;
        };
        let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(label.as_ptr()));
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        picked.0 == 1
    }
}

/// Görev çubuğu açık renkte mi: `SystemUsesLightTheme` ("Windows kipi"; uygulama kipi
/// değil). Değer Microsoft'un "Windows ayarları başvurusu" sayfasında belgelidir. Yoksa
/// Windows 11 varsayılanı olan açık kabul edilir.
pub fn taskbar_is_light() -> bool {
    let mut v = 1u32;
    let mut len = size_of::<u32>() as u32;
    // SAFETY: Adlar sabit dizgiler; çıkış tamponu yerel ve boyutu doğru verilir.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut len),
        )
    };
    r.is_err() || v != 0
}

/// Simgeyi çizen işlev: kenar (piksel), görev çubuğu açık mı, notch gizli mi →
/// `kenar × kenar` PBGRA.
pub type TrayImageFn = fn(u32, bool, bool) -> Vec<u8>;

/// Bildirim alanı simgesi. Bırakılınca kaldırılır. Yalnızca UI iş parçacığında kullanılır.
pub struct TrayIcon {
    hwnd: HWND,
    tip: Vec<u16>,
    image: TrayImageFn,
    hidden: bool,
    icon: Option<HICON>,
}

impl TrayIcon {
    /// Simgeyi ekler. Gezgin henüz hazır değilse (oturum açılışı) `TaskbarCreated` gelince
    /// eklenir.
    pub fn new(lp: &EventLoop, tip: &str, image: TrayImageFn) -> Self {
        // SAFETY: Sabit dizgi; kayıt süreç boyunca geçerlidir.
        let msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        TASKBAR_CREATED.with(|t| t.set(msg));
        let mut t = Self {
            hwnd: HWND(lp.raw_hwnd() as *mut _),
            tip: wide(tip),
            image,
            hidden: false,
            icon: None,
        };
        t.refresh();
        t
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: self.icon.unwrap_or_default(),
            ..Default::default()
        };
        let n = self.tip.len().min(d.szTip.len() - 1);
        d.szTip[..n].copy_from_slice(&self.tip[..n]);
        d
    }

    /// Simgeyi görev çubuğunun rengine ve ana monitörün ölçeğine göre yeniden çizer; yoksa
    /// ekler.
    pub fn refresh(&mut self) {
        let dpi = crate::monitor::primary().map_or(96, |m| m.dpi);
        // SAFETY: Yalnızca tamsayı parametreli sorgu.
        let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.clamp(16, 128) as u32;
        let old = self.icon;
        let pixels = (self.image)(side, taskbar_is_light(), self.hidden);
        self.icon = make_icon(side, &pixels);
        let mut d = self.data();
        // SAFETY: Yapı yerel ve boyutu doğru; simge çağrı boyunca geçerli (kabuk kendi
        // kopyasını alır). Eski simge bu nesneye aittir ve artık kullanılmaz.
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool()
                && Shell_NotifyIconW(NIM_ADD, &d).as_bool()
            {
                d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
            }
            if let Some(i) = old {
                let _ = DestroyIcon(i);
            }
        }
    }

    /// Notch'un gizli olup olmadığını simgeye yansıtır. Yalnızca değişince yeniden çizer ve
    /// `true` döner.
    pub fn set_hidden(&mut self, hidden: bool) -> bool {
        let changed = self.hidden != hidden;
        if changed {
            self.hidden = hidden;
            self.refresh();
        }
        changed
    }

    /// Notch durduysa kendi menümüz çizilemez: sağ tık bundan sonra tek maddeli Windows
    /// menüsü açar (uygulama her durumda kapatılabilsin; NF-06).
    pub fn set_fallback_exit(&self, label: &str) {
        FALLBACK.with(|f| *f.borrow_mut() = Some(wide(label)));
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        TASKBAR_CREATED.with(|t| t.set(0));
        let d = self.data();
        // SAFETY: Kendi simgemizi kaldırır; simge tanıtıcısı bu nesneye aittir.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
            if let Some(i) = self.icon {
                let _ = DestroyIcon(i);
            }
        }
    }
}

/// Alfalı simge; `pixels` yukarıdan aşağı PBGRA.
fn make_icon(side: u32, pixels: &[u8]) -> Option<HICON> {
    if pixels.len() != (side * side * 4) as usize {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // Tek renkli maske: satırlar 16 bite hizalı, hepsi 0 (saydamlığı alfa belirler).
    let mask = vec![0u8; (side.div_ceil(16) * 2 * side) as usize];
    // SAFETY: DIB bölümü tam `pixels` boyundadır ve kopyadan önce denetlenir. Bitmap'ler
    // bu blokta silinir; CreateIconIndirect kendi kopyalarını alır.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let icon = if bits.is_null() {
            None
        } else {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
            let m = CreateBitmap(side as i32, side as i32, 1, 1, Some(mask.as_ptr().cast()));
            let i = CreateIconIndirect(&ICONINFO {
                fIcon: true.into(),
                hbmMask: m,
                hbmColor: color,
                ..Default::default()
            });
            let _ = DeleteObject(m.into());
            i.ok()
        };
        let _ = DeleteObject(color.into());
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_version_4_messages() {
        let at = WPARAM(((700u32 << 16) | u32::from(-5i16 as u16)) as usize);
        // Üst kelime simge kimliğidir.
        let lp = |ev: u32| LPARAM(((ICON_ID << 16) | ev) as isize);
        assert_eq!(
            decode(at, lp(WM_CONTEXTMENU)),
            Some(TrayEvent::Menu { x: -5, y: 700 })
        );
        assert_eq!(decode(at, lp(NIN_SELECT)), Some(TrayEvent::Select));
        assert_eq!(decode(at, lp(NIN_KEYSELECT)), Some(TrayEvent::Select));
        assert_eq!(decode(WPARAM(0), LPARAM(0)), Some(TrayEvent::Refresh));
        assert_eq!(decode(at, lp(0x0200)), None, "fare hareketi");
    }

    #[test]
    fn color_change_compares_whole_name() {
        let is = |s: &str| {
            let w = wide(s);
            // SAFETY: Sıfırla biten yerel tampon.
            unsafe { is_color_change(LPARAM(w.as_ptr() as isize)) }
        };
        assert!(is("ImmersiveColorSet"));
        assert!(!is("ImmersiveColor"));
        assert!(!is("ImmersiveColorSetX"));
        assert!(!is(""));
        // SAFETY: Boş işaretçi açıkça ele alınır.
        assert!(!unsafe { is_color_change(LPARAM(0)) });
    }

    #[test]
    fn icon_needs_matching_buffer() {
        assert!(make_icon(16, &[0; 4]).is_none());
        let i = make_icon(20, &[255; 20 * 20 * 4]).expect("simge");
        // SAFETY: Simge az önce oluşturuldu.
        unsafe { DestroyIcon(i) }.expect("silme");
    }
}
