// SPDX-License-Identifier: LicenseRef-NotchGlow
//! UI iş parçacığı mesaj döngüsü (NF-04).
//!
//! Saf `GetMessageW` döngüsüdür: mesaj yokken iş parçacığı çekirdekte bekler ve CPU
//! kullanmaz. Arka plan olayları [`HwndWaker`] ile `WM_APP_EVENT` olarak gelir;
//! `ng_core::EventBus` bu uyandırmaları birleştirir.
//!
//! Döngü penceresi gizli, üst düzey bir araç penceresidir (`HWND_MESSAGE` değildir):
//! mesaj-yalnız pencereler yayın mesajlarını (`WM_ENDSESSION`, `WM_DISPLAYCHANGE`,
//! `WM_SETTINGCHANGE`, `TaskbarCreated`) almaz; NF-05 için bunlara ihtiyaç vardır.

use std::cell::RefCell;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::Shell::ABN_FULLSCREENAPP;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, TranslateMessage, WINDOW_STYLE,
    WM_APP, WM_CLIPBOARDUPDATE, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_HOTKEY, WM_INPUT,
    WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::PCWSTR;

use crate::guard::guarded;
use crate::hotkey::HotkeyHandle;
use crate::shell::{self, ShellEvents};
use crate::tray::{self, TrayEvent};
use crate::wide::wide;

/// Olay yolu uyandırma mesajı.
pub const WM_APP_EVENT: u32 = WM_APP + 1;
/// Bekleyen kabuk olayları var (`shell` modülü bırakır).
pub(crate) const WM_APP_SHELL: u32 = WM_APP + 2;
/// AppBar bildirimi (`ABN_FULLSCREENAPP`).
pub(crate) const WM_APP_APPBAR: u32 = WM_APP + 3;
/// Bildirim alanı simgesinin geri çağırması (`tray` modülü).
pub(crate) const WM_APP_TRAY: u32 = WM_APP + 4;
/// Kilit tuşu basıldı (`locks`; wparam: [`LockKey`] sıra sayısı).
pub(crate) const WM_APP_LOCK: u32 = WM_APP + 5;
/// Gizlenen Windows görev çubuklarından biri yeniden göründü (`taskbar`; T-06).
pub(crate) const WM_APP_TASKBAR: u32 = WM_APP + 6;

/// Zamanlayıcı kimlik aralıkları (tek yer; ADR 0008):
/// - `1..`: `ng_core::timer::TimerRegistry` (modül zamanlayıcıları, `Event::TimerFired`)
/// - [`APP_TIMER_BASE`]`..`: uygulama ve notch zamanlayıcıları (`Signal::Timer`)
/// - [`SHELL_COALESCE_TIMER`] / [`TASKBAR_COALESCE_TIMER`]: platformun iç zamanlayıcıları
pub const APP_TIMER_BASE: u32 = 0x4000_0000;
pub(crate) const SHELL_COALESCE_TIMER: u32 = 0x4000_F000;
pub(crate) const TASKBAR_COALESCE_TIMER: u32 = 0x4000_F001;

const CLASS_NAME: &str = "NotchGlow.EventLoop";

/// Döngünün işleyiciye ilettiği sinyal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Olay yolunda bekleyen olay var.
    Events,
    /// Windows oturumu kapanıyor.
    EndSession,
    /// [`TimerHandle::start`] ile kurulan zamanlayıcı tetiklendi. Zamanlayıcılar periyodiktir;
    /// tek atımlık kullanımda işleyici [`TimerHandle::stop`] çağırır. İşleyici meşgulken
    /// gelen tetik düşer ama zamanlayıcı çalışmaya devam ettiği için bir sonraki tetik gelir.
    Timer(u32),
    /// Kayıtlı global kısayol basıldı (`HotkeyHandle::register`).
    Hotkey(i32),
    /// Kabuk olayları (`shell::ShellHooks`, `shell::AppBar`).
    Shell(ShellEvents),
    /// Bildirim alanı simgesi (`tray::TrayIcon`).
    Tray(TrayEvent),
    /// Yüksek Kontrast ya da animasyon ayarı değişti (`a11y`).
    Accessibility,
    /// Bilgisayar uykuya geçiyor (`PBT_APMSUSPEND`; E-13).
    Suspend,
    /// Bilgisayar uykudan ya da beklemeden döndü (NF-05, E-13): pencereler ve GPU yeniden kurulur.
    Resume,
    /// Windows oturumu kilitlendi (`WTS_SESSION_LOCK`; E-13).
    SessionLock,
    /// Windows oturum kilidi açıldı (`WTS_SESSION_UNLOCK`; E-13).
    SessionUnlock,
    /// Pil yüzdesi veya güç kaynağı değişti (`PBT_APMPOWERSTATUSCHANGE`, B-01).
    PowerStatus,
    /// Güç modu değişti (pil tasarrufu / dengeli / en iyi performans; E-06).
    PowerMode(crate::power::PowerMode),
    /// Ekran parlaklığı değişti (0..=100; E-09 / X-04).
    Brightness(u8),
    /// Caps Lock ya da Num Lock basıldı; `bool`: şimdi açık mı (E-04, E-11).
    LockChanged(crate::locks::LockKey, bool),
    /// Ekran bağlantısı ya da çözünürlük değişti (`WM_DISPLAYCHANGE`; E-09).
    DisplayChanged,
    /// Sistem panosu güncellendi (`WM_CLIPBOARDUPDATE`; R-02).
    ClipboardUpdate,
    /// Windows Explorer yeniden başlatıldı (`TaskbarCreated`; T-06).
    TaskbarCreated,
    /// Açık pencereler listesinde değişiklik (birleştirilmiş `SetWinEventHook`; T-02).
    TaskbarWindows,
    /// Gizli tutulması gereken Windows görev çubuğu yeniden göründü (`EVENT_OBJECT_SHOW`; T-06).
    TaskbarTrayShown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Continue,
    Quit,
}

type Handler = Box<dyn FnMut(Signal) -> Control>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// Herhangi bir iş parçacığından UI döngüsünü uyandırır.
#[derive(Debug, Clone, Copy)]
pub struct HwndWaker {
    // HWND `Send` değildir; tanıtıcı değeri saklanır. PostMessageW iş parçacığı
    // güvenlidir ve pencere yok olduysa zararsızca başarısız olur.
    hwnd: isize,
}

impl ng_core::Waker for HwndWaker {
    fn wake(&self) {
        let hwnd = HWND(self.hwnd as *mut _);
        // SAFETY: PostMessageW yalnızca tanıtıcı değerini kullanır; geçersiz tanıtıcıda
        // hata döner, bellek erişimi olmaz.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_EVENT, WPARAM(0), LPARAM(0)) };
    }
}

/// Döngü penceresine bağlı zamanlayıcıları kurar/kaldırır (`SetTimer`/`KillTimer`).
/// `ng_core::timer::TimerRegistry` komutlarını uygular (NF-04). Yalnızca UI iş
/// parçacığında kullanılır.
#[derive(Debug, Clone, Copy)]
pub struct TimerHandle {
    hwnd: isize,
}

impl TimerHandle {
    fn win(self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    /// Zamanlayıcıyı kurar; aynı kimlik varsa aralığı günceller. `id` 0 olamaz.
    pub fn start(self, id: u32, interval: Duration) {
        debug_assert!(id != 0, "zamanlayıcı kimliği 0 olamaz");
        let ms = u32::try_from(interval.as_millis())
            .unwrap_or(u32::MAX)
            .max(1);
        // SAFETY: Döngü penceresi bu iş parçacığına aittir; geri çağırma yok (WM_TIMER).
        unsafe { SetTimer(Some(self.win()), id as usize, ms, None) };
    }

    pub fn stop(self, id: u32) {
        // SAFETY: Döngü penceresi bu iş parçacığına aittir; olmayan kimlik zararsızca
        // hata döner.
        let _ = unsafe { KillTimer(Some(self.win()), id as usize) };
    }

    /// `TimerRegistry::reconcile` çıktısını uygular.
    pub fn apply(self, cmd: ng_core::timer::TimerCmd) {
        match cmd {
            ng_core::timer::TimerCmd::Start { id, interval } => self.start(id.0, interval),
            ng_core::timer::TimerCmd::Stop { id } => self.stop(id.0),
        }
    }
}

pub struct EventLoop {
    hwnd: HWND,
    session_notified: bool,
    clipboard_listened: bool,
}

/// Caps/Num Lock izlemesini döngü başladıktan sonra da açıp kapatmak için tutamak (E-10).
#[derive(Debug, Clone, Copy)]
pub struct LockHandle {
    hwnd: isize,
}

impl LockHandle {
    /// Raw Input klavye kaydını açar ya da kapatır; başarılıysa `true`.
    pub fn set(self, enable: bool) -> bool {
        crate::locks::set_registered(HWND(self.hwnd as *mut _), enable)
    }
}

impl EventLoop {
    pub fn new() -> windows::core::Result<Self> {
        let class = wide(CLASS_NAME);
        // SAFETY: Sınıf adı tamponu çağrılar boyunca yaşar; pencere bu iş parçacığına
        // aittir ve `run` sonunda yok edilir.
        unsafe {
            let hinst = GetModuleHandleW(None)?;
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            // Sınıf zaten kayıtlıysa 0 döner; CreateWindowExW yine çalışır.
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0), // görünmez (WS_VISIBLE yok)
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            shell::LOOP_HWND.with(|h| h.set(hwnd.0 as isize));
            crate::taskbar::set_loop_hwnd(hwnd.0 as isize);
            let session_notified =
                WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok();
            let clipboard_listened = AddClipboardFormatListener(hwnd).is_ok();
            Ok(Self {
                hwnd,
                session_notified,
                clipboard_listened,
            })
        }
    }

    pub(crate) fn raw_hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn hotkeys(&self) -> HotkeyHandle {
        HotkeyHandle {
            hwnd: self.raw_hwnd(),
        }
    }

    pub fn waker(&self) -> HwndWaker {
        HwndWaker {
            hwnd: self.hwnd.0 as isize,
        }
    }

    pub fn timers(&self) -> TimerHandle {
        TimerHandle {
            hwnd: self.hwnd.0 as isize,
        }
    }

    /// Güç modu bildirimlerine abone olur (E-06); düşerse abonelik biter.
    pub fn register_power_settings(&self) -> crate::power::PowerSettings {
        crate::power::PowerSettings::register(self.hwnd)
    }

    /// Caps/Num Lock izlemeyi açar ya da kapatır (E-10). Kapalıyken Raw Input kaydı yoktur.
    pub fn locks(&self) -> LockHandle {
        LockHandle {
            hwnd: self.raw_hwnd(),
        }
    }

    /// Döngüyü çalıştırır; `PostQuitMessage` ile biter ve çıkış kodunu döner.
    pub fn run(self, handler: impl FnMut(Signal) -> Control + 'static) -> i32 {
        HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
        let mut msg = MSG::default();
        // SAFETY: `msg` yerel ve geçerli; GetMessageW/DispatchMessageW standart döngü.
        let code = unsafe {
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0);
                if r.0 <= 0 {
                    break if r.0 == 0 { msg.wParam.0 as i32 } else { -1 };
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        };
        HANDLER.with(|h| *h.borrow_mut() = None);
        shell::LOOP_HWND.with(|h| h.set(0));
        crate::taskbar::set_loop_hwnd(0);
        if self.clipboard_listened {
            // SAFETY: Pencere bu iş parçacığında `AddClipboardFormatListener` ile kaydedildi.
            let _ = unsafe { RemoveClipboardFormatListener(self.hwnd) };
        }
        if self.session_notified {
            // SAFETY: Pencere bu iş parçacığında `WTSRegisterSessionNotification` ile kaydedildi.
            let _ = unsafe { WTSUnRegisterSessionNotification(self.hwnd) };
        }
        // SAFETY: Pencere bu iş parçacığında oluşturuldu ve hâlâ geçerli.
        let _ = unsafe { DestroyWindow(self.hwnd) };
        code
    }
}

/// İşleyiciyi çağırır. İşleyici zaten çalışıyorsa (ör. modal döngü içinden yeniden giriş)
/// `false` döner; çağıran kaybolmaması gereken sinyali yeniden kuyruğa koyar.
fn call_handler(signal: Signal) -> bool {
    let control = HANDLER.with(|h| match h.try_borrow_mut() {
        Ok(mut slot) => Some(slot.as_mut().map(|f| f(signal))),
        Err(_) => None,
    });
    match control {
        None => false,
        Some(c) => {
            if c == Some(Control::Quit) {
                // SAFETY: Bu iş parçacığının mesaj kuyruğuna WM_QUIT bırakır.
                unsafe { PostQuitMessage(0) };
            }
            true
        }
    }
}

fn repost(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    // SAFETY: Kendi penceremize mesaj bırakma.
    let _ = unsafe { PostMessageW(Some(hwnd), msg, wparam, lparam) };
}

fn deliver_shell(ev: ShellEvents) {
    if !ev.is_empty() && !call_handler(Signal::Shell(ev)) {
        shell::requeue(ev);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded(hwnd, msg, wparam, lparam, || match msg {
        WM_APP_EVENT => {
            if !call_handler(Signal::Events) {
                repost(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        // PBT_APMSUSPEND (0x04): uyku başlamadan önce süre başlangıcı tutulur (E-13).
        WM_POWERBROADCAST if wparam.0 == 0x04 => {
            call_handler(Signal::Suspend);
            LRESULT(1)
        }
        // PBT_APMRESUMEAUTOMATIC (0x12): uykudan her dönüşte gelir.
        WM_POWERBROADCAST if wparam.0 == 0x12 => {
            call_handler(Signal::Resume);
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => {
                    call_handler(Signal::SessionLock);
                }
                WTS_SESSION_UNLOCK => {
                    call_handler(Signal::SessionUnlock);
                }
                _ => {}
            }
            LRESULT(0)
        }
        // PBT_APMPOWERSTATUSCHANGE (0x0A): pil yüzdesi veya şarj durumu değişti.
        WM_POWERBROADCAST if wparam.0 == 0x0A => {
            call_handler(Signal::PowerStatus);
            LRESULT(1)
        }
        // PBT_POWERSETTINGCHANGE (0x8013): pil tasarrufu, güç şeması kişiliği ya da parlaklık (E-06, E-09).
        WM_POWERBROADCAST if wparam.0 == 0x8013 => {
            // SAFETY: Bu mesajda lparam geçerli bir POWERBROADCAST_SETTING göstericisidir.
            match unsafe { crate::power::on_setting_change(lparam.0) } {
                Some(crate::power::PowerBroadcast::Mode(mode)) => {
                    call_handler(Signal::PowerMode(mode));
                }
                Some(crate::power::PowerBroadcast::Brightness(pct)) => {
                    call_handler(Signal::Brightness(pct));
                }
                None => {}
            }
            LRESULT(1)
        }
        // E-11: her tuş bu pencereye ulaşır; yalnızca kilit tuşları `locks::read_raw`
        // sınırından geçer, diğerleri orada atılır.
        WM_INPUT => {
            if let Some(key) = crate::locks::read_raw(lparam) {
                repost(hwnd, WM_APP_LOCK, WPARAM(key as usize), LPARAM(0));
            }
            // SAFETY: WM_INPUT için DefWindowProc temizlik yapar.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_APP_LOCK => {
            let key = if wparam.0 == crate::locks::LockKey::Caps as usize {
                crate::locks::LockKey::Caps
            } else {
                crate::locks::LockKey::Num
            };
            call_handler(Signal::LockChanged(key, crate::locks::is_on(key)));
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            call_handler(Signal::DisplayChanged);
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            call_handler(Signal::ClipboardUpdate);
            LRESULT(0)
        }
        WM_ENDSESSION if wparam.0 != 0 => {
            call_handler(Signal::EndSession);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 as u32 == SHELL_COALESCE_TIMER => {
            deliver_shell(shell::take_coalesced(hwnd.0 as isize));
            LRESULT(0)
        }
        WM_TIMER if wparam.0 as u32 == TASKBAR_COALESCE_TIMER => {
            crate::taskbar::take_coalesced(hwnd.0 as isize);
            call_handler(Signal::TaskbarWindows);
            LRESULT(0)
        }
        WM_TIMER => {
            call_handler(Signal::Timer(wparam.0 as u32));
            LRESULT(0)
        }
        WM_HOTKEY => {
            if !call_handler(Signal::Hotkey(wparam.0 as i32)) {
                repost(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            if let Some(ev) = tray::event_of(hwnd, wparam, lparam)
                && !call_handler(Signal::Tray(ev))
                && ev == TrayEvent::Refresh
            {
                // Tıklama düşebilir; yenileme kaybolmamalı.
                repost(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        // Gezgin yeniden başladı: tepsi simgesi ve görev çubuğu gizleme yenilenir.
        _ if tray::is_taskbar_created(msg) => {
            tray::request_refresh(hwnd);
            call_handler(Signal::TaskbarCreated);
            LRESULT(0)
        }
        WM_APP_TASKBAR => {
            crate::taskbar::take_tray_shown();
            call_handler(Signal::TaskbarTrayShown);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if crate::a11y::is_change(wparam.0) => {
            call_handler(Signal::Accessibility);
            LRESULT(0)
        }
        // SAFETY: Parametre WM_SETTINGCHANGE'indir.
        WM_SETTINGCHANGE if tray::active() && unsafe { tray::is_color_change(lparam) } => {
            tray::request_refresh(hwnd);
            LRESULT(0)
        }
        WM_APP_SHELL => {
            deliver_shell(shell::take_posted());
            LRESULT(0)
        }
        WM_APP_APPBAR => {
            if wparam.0 as u32 == ABN_FULLSCREENAPP {
                shell::push(if lparam.0 != 0 {
                    ShellEvents::FULLSCREEN_ON
                } else {
                    ShellEvents::FULLSCREEN_OFF
                });
            }
            LRESULT(0)
        }
        // SAFETY: Parametreler değiştirilmeden varsayılan yordama iletilir.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{Event, EventBus};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn background_events_wake_loop_and_quit() {
        let lp = EventLoop::new().unwrap();
        let bus = EventBus::new(Box::new(lp.waker()));
        let tx = bus.sender();
        let worker = std::thread::spawn(move || {
            for _ in 0..1_000 {
                tx.send(Event::ConfigChanged).unwrap();
            }
            tx.send(Event::Shutdown).unwrap();
        });
        let received = Rc::new(Cell::new(0));
        let r = Rc::clone(&received);
        let code = lp.run(move |_| {
            let mut quit = false;
            bus.drain(|e| {
                r.set(r.get() + 1);
                quit |= e == Event::Shutdown;
            });
            if quit {
                Control::Quit
            } else {
                Control::Continue
            }
        });
        worker.join().unwrap();
        assert_eq!(code, 0);
        assert_eq!(received.get(), 1_001);
    }

    #[test]
    fn timer_fires_and_stops() {
        let lp = EventLoop::new().unwrap();
        let timers = lp.timers();
        timers.start(7, Duration::from_millis(10));
        let fired = Rc::new(Cell::new(0u32));
        let f = Rc::clone(&fired);
        let code = lp.run(move |signal| match signal {
            Signal::Timer(7) => {
                f.set(f.get() + 1);
                if f.get() == 3 {
                    timers.stop(7);
                    Control::Quit
                } else {
                    Control::Continue
                }
            }
            _ => Control::Continue,
        });
        assert_eq!(code, 0);
        assert_eq!(fired.get(), 3);
    }
}
