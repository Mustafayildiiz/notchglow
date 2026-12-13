// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kabuk olayları (N-05, N-07, N-10; ADR 0011): ön plan değişimi, pencere taşıma ve
//! küçültme, ön plan penceresinin konumu, tam ekran uygulama. Hepsi olay güdümlüdür;
//! polling yok.
//!
//! - `SetWinEventHook` (`WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`): geri çağrı
//!   bu iş parçacığında, mesaj beklenirken gelir.
//! - Geri çağrı hiçbir iş yapmaz: olayı süzer, bekleyen bit kümesine ekler ve döngüye tek
//!   bir mesaj bırakır (pencere yeniden giriş kuralıyla aynı). Döngü bunu
//!   `Signal::Shell` olarak iletir.
//! - Konum olayları (`EVENT_OBJECT_LOCATIONCHANGE`) çok sık gelir. Kancada yalnızca ön
//!   plan penceresinin kendi konumu geçer; geçen olaylar 100 ms'lik tek atımlık bir
//!   zamanlayıcıda birleştirilir. Sürüklemedeki yüzlerce olay saniyede ~10 sinyale iner;
//!   pencere durunca hiçbir şey çalışmaz. Başlık çubuğuna çift tıklayıp büyütmek yalnızca
//!   bu olayı ürettiği için kanca gereklidir.
//! - Tam ekran: döngü penceresi `ABM_NEW` ile AppBar olarak kaydolur (yer ayırmaz) ve
//!   `ABN_FULLSCREENAPP` bildirimini alır. Yedek olarak ön plan değişiminde
//!   [`fullscreen_busy`] sorgulanır.

use std::cell::Cell;
use std::mem::size_of;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::{
    ABM_NEW, ABM_REMOVE, APPBARDATA, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHAppBarMessage, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, GWL_STYLE, GetClassNameW,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    KillTimer, OBJID_WINDOW, PostMessageW, SetForegroundWindow, SetTimer, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION,
};

use crate::event_loop::{EventLoop, SHELL_COALESCE_TIMER, WM_APP_APPBAR, WM_APP_SHELL};
use crate::geom::RectPx;
use crate::window::Hwnd;

/// Konum olaylarının birleştirme süresi.
pub const COALESCE: Duration = Duration::from_millis(100);

/// Bekleyen kabuk olayları (bit kümesi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellEvents(pub u8);

impl ShellEvents {
    pub const FOREGROUND: Self = Self(1);
    pub const MOVE_SIZE: Self = Self(2);
    pub const MINIMIZE: Self = Self(4);
    /// Ön plan penceresinin konumu değişti (birleştirilmiş).
    pub const LOCATION: Self = Self(8);
    pub const FULLSCREEN_ON: Self = Self(16);
    pub const FULLSCREEN_OFF: Self = Self(32);
    /// İzlenen bir sürecin penceresi taşındı, gizlendi, göründü ya da kapandı
    /// ([`ProcessWatch`]; birleştirilmiş).
    pub const WINDOWS: Self = Self(64);

    /// Birleştirme zamanlayıcısıyla gelen bitler.
    const COALESCED: u8 = Self::LOCATION.0 | Self::WINDOWS.0;

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

thread_local! {
    /// Geri çağrının mesaj bırakacağı döngü penceresi (`EventLoop::new` kurar).
    pub(crate) static LOOP_HWND: Cell<isize> = const { Cell::new(0) };
    pub(crate) static PENDING: Cell<u8> = const { Cell::new(0) };
    static POSTED: Cell<bool> = const { Cell::new(false) };
    static COALESCING: Cell<bool> = const { Cell::new(false) };
}

/// Kancanın süzme kararı (saf; birim testli). `is_foreground` yalnızca konum olayında
/// ve ucuz denetimler geçtikten sonra sorulur.
pub(crate) fn classify(
    event: u32,
    id_object: i32,
    id_child: i32,
    is_foreground: impl FnOnce() -> bool,
) -> Option<ShellEvents> {
    match event {
        EVENT_SYSTEM_FOREGROUND => Some(ShellEvents::FOREGROUND),
        EVENT_SYSTEM_MOVESIZEEND => Some(ShellEvents::MOVE_SIZE),
        EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => Some(ShellEvents::MINIMIZE),
        EVENT_OBJECT_LOCATIONCHANGE
            if id_object == OBJID_WINDOW.0
                && id_child == CHILDID_SELF as i32
                && is_foreground() =>
        {
            Some(ShellEvents::LOCATION)
        }
        _ => None,
    }
}

/// Bekleyen olaylara ekler ve gerekiyorsa döngüye tek mesaj bırakır.
pub(crate) fn push(ev: ShellEvents) {
    PENDING.with(|p| p.set(p.get() | ev.0));
    let hwnd = LOOP_HWND.with(Cell::get);
    if hwnd == 0 {
        return;
    }
    if ev.0 & ShellEvents::COALESCED != 0 {
        if !COALESCING.with(|c| c.replace(true)) {
            // SAFETY: Döngü penceresi bu iş parçacığına aittir; geri çağırma yok (WM_TIMER).
            unsafe {
                SetTimer(
                    Some(HWND(hwnd as *mut _)),
                    SHELL_COALESCE_TIMER as usize,
                    COALESCE.as_millis() as u32,
                    None,
                )
            };
        }
    } else if !POSTED.with(|p| p.replace(true)) {
        // SAFETY: Kendi döngü penceremize mesaj bırakma.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                WM_APP_SHELL,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

/// `WM_APP_SHELL`: konum dışındaki bekleyen olayları alır.
pub(crate) fn take_posted() -> ShellEvents {
    POSTED.with(|p| p.set(false));
    PENDING.with(|p| {
        let all = p.get();
        let keep = all & ShellEvents::COALESCED;
        p.set(keep);
        ShellEvents(all & !ShellEvents::COALESCED)
    })
}

/// Birleştirme zamanlayıcısı doldu: konum olayını alır.
pub(crate) fn take_coalesced(hwnd: isize) -> ShellEvents {
    COALESCING.with(|c| c.set(false));
    // SAFETY: Döngü penceresi bu iş parçacığına aittir.
    let _ = unsafe { KillTimer(Some(HWND(hwnd as *mut _)), SHELL_COALESCE_TIMER as usize) };
    PENDING.with(|p| {
        let all = p.get();
        p.set(all & !ShellEvents::COALESCED);
        ShellEvents(all & ShellEvents::COALESCED)
    })
}

/// İletilemeyen olayları geri koyar (işleyici meşguldü) ve yeniden dener.
pub(crate) fn requeue(ev: ShellEvents) {
    let rest = ShellEvents(ev.0 & !ShellEvents::COALESCED);
    if !rest.is_empty() {
        push(rest);
    }
    let late = ShellEvents(ev.0 & ShellEvents::COALESCED);
    if !late.is_empty() {
        push(late);
    }
}

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Panik buradan dışarı taşamaz (extern "system"); geri çağrı yalnızca bit kurar.
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: GetForegroundWindow parametresizdir.
        let fg = || unsafe { GetForegroundWindow() } == hwnd;
        if let Some(ev) = classify(event, id_object, id_child, fg) {
            push(ev);
        }
    });
}

/// Tek bir sürecin pencere değişiklikleri (F-03: beyaz listedeki pencerenin deliği onu
/// izlesin). Kanca yalnızca o sürece kurulur; diğer uygulamaların olayları süreci
/// uyandırmaz. Bırakılınca kaldırılır. Yalnızca UI iş parçacığında.
pub struct ProcessWatch {
    pid: u32,
    /// Kapanma/gösterme/gizleme aralığı ve konum olayı. Aradaki olaylar (z sırası, odak,
    /// seçim, durum) istenmez: yoksa izlenen uygulamada çalışırken sürekli uyanılır.
    hooks: [HWINEVENTHOOK; 2],
}

unsafe extern "system" fn process_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Panik buradan dışarı taşamaz (extern "system"); geri çağrı yalnızca bit kurar.
    let _ = std::panic::catch_unwind(|| {
        if watched(event, id_object, id_child) {
            push(ShellEvents::WINDOWS);
        }
    });
}

/// Pencerenin kendisini ilgilendiren ve yerini ya da görünürlüğünü değiştiren olay mı.
fn watched(event: u32, id_object: i32, id_child: i32) -> bool {
    matches!(
        event,
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_LOCATIONCHANGE
    ) && id_object == OBJID_WINDOW.0
        && id_child == CHILDID_SELF as i32
}

impl ProcessWatch {
    pub fn new(pid: u32) -> Option<Self> {
        let hook = |from, to| {
            // SAFETY: Geri çağrı süreç dışı (OUTOFCONTEXT) ve bu iş parçacığında çağrılır.
            // Kanca `Drop`'ta kaldırılır.
            unsafe {
                SetWinEventHook(
                    from,
                    to,
                    None,
                    Some(process_event),
                    pid,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            }
        };
        let this = Self {
            pid,
            hooks: [
                hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            ],
        };
        // Biri kurulamazsa diğeri `Drop` ile kaldırılır.
        this.hooks.iter().all(|h| !h.is_invalid()).then_some(this)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }
}

impl Drop for ProcessWatch {
    fn drop(&mut self) {
        for h in self.hooks.iter().filter(|h| !h.is_invalid()) {
            // SAFETY: Kanca bu nesne tarafından kuruldu ve henüz kaldırılmadı.
            let _ = unsafe { UnhookWinEvent(*h) };
        }
    }
}

fn hook(event: u32) -> Option<HWINEVENTHOOK> {
    // SAFETY: Geri çağrı süreç dışı (OUTOFCONTEXT) ve bu iş parçacığında, mesaj
    // beklenirken çağrılır; modül tanıtıcısı gerekmez. Kanca `Drop`'ta kaldırılır.
    let h = unsafe {
        SetWinEventHook(
            event,
            event,
            None,
            Some(win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    (!h.is_invalid()).then_some(h)
}

/// Kurulu kancalar. Bırakılınca kaldırılır. Yalnızca UI iş parçacığında.
pub struct ShellHooks {
    base: Vec<HWINEVENTHOOK>,
    location: Option<HWINEVENTHOOK>,
}

impl ShellHooks {
    /// Ön plan, taşıma ve küçültme kancalarını kurar. Konum kancası ayrıca açılır
    /// ([`ShellHooks::set_location`]); yalnızca Akıllı görünürlükte gerekir.
    pub fn install(_loop: &EventLoop) -> Self {
        let base = [
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
        ]
        .into_iter()
        .filter_map(hook)
        .collect();
        Self {
            base,
            location: None,
        }
    }

    /// Kurulan kanca sayısı (konum dahil).
    pub fn count(&self) -> usize {
        self.base.len() + usize::from(self.location.is_some())
    }

    pub fn set_location(&mut self, on: bool) {
        match (on, self.location) {
            (true, None) => self.location = hook(EVENT_OBJECT_LOCATIONCHANGE),
            (false, Some(h)) => {
                // SAFETY: Kanca bu nesne tarafından kuruldu ve henüz kaldırılmadı.
                let _ = unsafe { UnhookWinEvent(h) };
                self.location = None;
            }
            _ => {}
        }
    }
}

impl Drop for ShellHooks {
    fn drop(&mut self) {
        self.set_location(false);
        for h in self.base.drain(..) {
            // SAFETY: Kanca bu nesne tarafından kuruldu ve henüz kaldırılmadı.
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}

fn appbar_data(hwnd: isize) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: HWND(hwnd as *mut _),
        uCallbackMessage: WM_APP_APPBAR,
        ..Default::default()
    }
}

/// Tam ekran bildirimi için AppBar kaydı (yer ayırmaz: `ABM_SETPOS` çağrılmaz).
pub struct AppBar {
    hwnd: isize,
}

impl AppBar {
    pub fn register(lp: &EventLoop) -> Option<Self> {
        let hwnd = lp.raw_hwnd();
        let mut d = appbar_data(hwnd);
        // SAFETY: Yapı yerel ve doğru boyutla başlatıldı; pencere bu iş parçacığına aittir.
        let ok = unsafe { SHAppBarMessage(ABM_NEW, &mut d) } != 0;
        ok.then_some(Self { hwnd })
    }
}

impl Drop for AppBar {
    fn drop(&mut self) {
        let mut d = appbar_data(self.hwnd);
        // SAFETY: Kayıt bu nesne tarafından yapıldı; yapı yerel.
        let _ = unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) };
    }
}

/// Kullanıcı bildirim durumunun tam ekranla ilgili kısmı (N-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenHint {
    /// D3D tam ekran (oyun) veya sunum modu: kesin.
    Exclusive,
    /// `QUNS_BUSY`: "tam ekran uygulama veya sunum ayarları". Hangi monitörde olduğunu
    /// söylemez; çağıran ön plan penceresinin hangi monitörü kapladığını ayrıca denetler
    /// (N-07 kararı monitör başınadır).
    Busy,
    None,
}

pub fn fullscreen_hint() -> FullscreenHint {
    // SAFETY: Parametresiz sorgu; sonuç değer olarak döner.
    match unsafe { SHQueryUserNotificationState() } {
        Ok(s) if s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE => {
            FullscreenHint::Exclusive
        }
        Ok(s) if s == QUNS_BUSY => FullscreenHint::Busy,
        _ => FullscreenHint::None,
    }
}

/// Ön plandaki pencere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Foreground {
    pub hwnd: Hwnd,
    /// Görünen çerçeve (DWM; görünmez kenarlıklar hariç), piksel.
    pub rect: RectPx,
    /// Örtme kararında yok sayılmalı: masaüstü, görev çubuğu, bu süreç, küçültülmüş,
    /// görünmez veya gizlenmiş (cloaked).
    pub ignorable: bool,
    /// Geçici kabuk penceresi (Alt+Tab, Başlat/arama, bildirim merkezi): kısa süre öne
    /// geçer, sonra önceki pencere döner. Örtme kararı değiştirilmez; yoksa Akıllı modda
    /// notch Alt+Tab sırasında belirip kaybolur (kullanıcı denemesi 2026-11-29).
    pub transient: bool,
    /// Başlık çubuğu var (`WS_CAPTION`). Görev çubuğu olmayan monitörde ekranı kaplayan
    /// (maximized) pencere monitöre eşit olur; tam ekranı ondan ayıran budur (N-07,
    /// ADR 0011). Tarayıcı, maximized durumdan tam ekrana geçince `IsZoomed`'u korur, bu
    /// yüzeden o bayrak kullanılmaz (kullanıcı denemesi 2026-11-28).
    pub caption: bool,
}

/// Geçici kabuk pencerelerinin sınıfları (Windows 11 Alt+Tab `XamlExplorerHostIslandWindow`,
/// eski Alt+Tab `MultitaskingViewFrame`, Başlat/arama/bildirim `Windows.UI.Core.CoreWindow`).
const TRANSIENT_CLASSES: [&str; 5] = [
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "Windows.UI.Core.CoreWindow",
];

/// Sınıf adı geçici bir kabuk penceresi mi.
pub fn is_transient(class: &str) -> bool {
    TRANSIENT_CLASSES.contains(&class)
}

const SHELL_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// Pencereyi öne alır (notch klavye gezinmesi bitince odak önceki pencereye döner).
/// Pencere kapanmış ya da sistem izin vermiyorsa `false`.
pub fn restore_foreground(h: Hwnd) -> bool {
    // SAFETY: Yalnızca tanıtıcı değeri kullanılır; geçersiz tanıtıcıda hata döner.
    unsafe { SetForegroundWindow(HWND(h.raw() as *mut _)) }.as_bool()
}

pub fn foreground() -> Option<Foreground> {
    // SAFETY: Bütün çağrılar tanıtıcı ve yerel çıkış tamponları kullanır; geçersiz
    // tanıtıcıda hata döner, bellek erişimi olmaz.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut r = RECT::default();
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::from_mut(&mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        let ignorable = SHELL_CLASSES.contains(&class.as_str())
            || pid == GetCurrentProcessId()
            || IsIconic(hwnd).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || cloaked != 0;
        Some(Foreground {
            hwnd: Hwnd::from_raw(hwnd.0 as isize),
            rect: RectPx::new(r.left, r.top, r.right, r.bottom),
            ignorable,
            transient: is_transient(&class),
            caption: GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::OBJID_CARET;

    #[test]
    fn transient_shell_windows() {
        assert!(
            is_transient("XamlExplorerHostIslandWindow"),
            "Win11 Alt+Tab"
        );
        assert!(is_transient("Windows.UI.Core.CoreWindow"), "Başlat / arama");
        assert!(!is_transient("Chrome_WidgetWin_1"));
        assert!(!is_transient("Progman"));
    }

    #[test]
    fn classify_filters_location_events() {
        let never = || panic!("ucuz denetim geçmeden ön plan sorulmamalı");
        assert_eq!(
            classify(EVENT_OBJECT_LOCATIONCHANGE, OBJID_CARET.0, 0, never),
            None
        );
        assert_eq!(classify(EVENT_OBJECT_LOCATIONCHANGE, 0, 5, never), None);
        assert_eq!(classify(EVENT_OBJECT_LOCATIONCHANGE, 0, 0, || false), None);
        assert_eq!(
            classify(EVENT_OBJECT_LOCATIONCHANGE, 0, 0, || true),
            Some(ShellEvents::LOCATION)
        );
        assert_eq!(
            classify(EVENT_SYSTEM_FOREGROUND, 0, 0, || false),
            Some(ShellEvents::FOREGROUND)
        );
        assert_eq!(
            classify(EVENT_SYSTEM_MINIMIZEEND, 0, 0, || false),
            Some(ShellEvents::MINIMIZE)
        );
        assert_eq!(classify(0x0004, 0, 0, || true), None);
    }

    #[test]
    fn pending_bits_split_location_from_posted() {
        // Döngü penceresi yok (LOOP_HWND = 0): yalnızca bit kümesi denetlenir.
        push(ShellEvents::FOREGROUND);
        push(ShellEvents::LOCATION);
        push(ShellEvents::MINIMIZE);
        let posted = take_posted();
        assert!(posted.contains(ShellEvents::FOREGROUND) && posted.contains(ShellEvents::MINIMIZE));
        assert!(!posted.contains(ShellEvents::LOCATION));
        assert_eq!(take_coalesced(0), ShellEvents::LOCATION);
        assert!(take_posted().is_empty() && take_coalesced(0).is_empty());
    }

    #[test]
    fn watched_window_changes() {
        assert!(watched(EVENT_OBJECT_DESTROY, OBJID_WINDOW.0, 0));
        assert!(watched(EVENT_OBJECT_LOCATIONCHANGE, OBJID_WINDOW.0, 0));
        assert!(
            !watched(EVENT_OBJECT_LOCATIONCHANGE, OBJID_CARET.0, 0),
            "imleç"
        );
        assert!(!watched(EVENT_OBJECT_HIDE, OBJID_WINDOW.0, 3), "alt öğe");
        assert!(!watched(0x800C, OBJID_WINDOW.0, 0), "ad değişimi");
        push(ShellEvents::WINDOWS);
        assert!(take_posted().is_empty());
        assert_eq!(take_coalesced(0), ShellEvents::WINDOWS);
    }

    #[test]
    fn events_set_ops() {
        let e = ShellEvents::FOREGROUND.union(ShellEvents::FULLSCREEN_ON);
        assert!(e.contains(ShellEvents::FULLSCREEN_ON));
        assert!(!e.contains(ShellEvents::LOCATION));
        assert!(!e.contains(ShellEvents::default()));
    }

    /// Masaüstü oturumu gerekir: `cargo test -p ng-platform -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn hooks_appbar_and_queries() {
        let lp = EventLoop::new().unwrap();
        let mut hooks = ShellHooks::install(&lp);
        assert_eq!(hooks.count(), 4);
        hooks.set_location(true);
        assert_eq!(hooks.count(), 5);
        hooks.set_location(false);
        assert_eq!(hooks.count(), 4);
        let bar = AppBar::register(&lp);
        assert!(bar.is_some(), "AppBar kaydı");
        let _ = fullscreen_hint();
        let _ = foreground();
    }
}
