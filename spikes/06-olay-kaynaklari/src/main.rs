// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 06 — uçak modu ve Caps/Num Lock için olay kaynakları (E-04, E-08, E-11).
//!
//! Caps/Num Lock (`--keys raw|hook`):
//!   raw   Raw Input (`RegisterRawInputDevices`, RIDEV_INPUTSINK): WM_INPUT
//!   hook  `WH_KEYBOARD_LL` alçak düzey klavye kancası
//! İki yol da BÜTÜN tuşları görür. E-11 kodda şöyle zorlanır: `on_key` yalnızca
//! VK_CAPITAL / VK_NUMLOCK için iş yapar; diğer her tuş için hiçbir değer saklanmadan,
//! yazdırılmadan hemen döner. Yalnızca "atılan olay sayısı" (bir sayaç) tutulur.
//!
//! Öz test: SendInput ile Caps Lock ×2 ve Num Lock ×2 (durum eski hâline döner) ve
//! hiçbir uygulamanın kullanmadığı F24 ×100 (atılan olay maliyeti) gönderilir.
//!
//! Uçak modu: `Windows.Devices.Radios` — her radyonun `StateChanged` olayı. Ayrıca
//! karşılaştırma için (yalnızca GÖZLEM; ürün kararı değil) belgelenmemiş
//! `HKLM\SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState` anahtarı
//! `RegNotifyChangeKeyValue` ile izlenir.
//! `--wait N`: öz testten sonra N saniye uçak modu değişikliği beklenir.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ng_platform::process::Process;
use windows::Devices::Radios::{Radio, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD,
    RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CAPITAL, VK_F24, VK_NUMLOCK,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, MSG, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_INPUT,
    WM_KEYDOWN, WM_SYSKEYDOWN, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

const WM_LOCK_CHANGED: u32 = WM_APP + 10;
const WM_REG_CHANGED: u32 = WM_APP + 11;

static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn ts() -> String {
    format!(
        "{:7.3}s",
        T0.get_or_init(Instant::now).elapsed().as_secs_f64()
    )
}

/// Atılan (kilit tuşu olmayan) olay sayısı — E-11: yalnızca sayaç, tuş değeri yok.
static DISCARDED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static HWND_MAIN: Cell<isize> = const { Cell::new(0) };
    static LOCK_EVENTS: RefCell<Vec<(u16, Instant)>> = const { RefCell::new(Vec::new()) };
    static SENT_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static LATENCIES: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

/// E-11 sınırı: tuş kodu bu fonksiyonun dışına yalnızca kilit tuşuysa çıkar.
fn on_key(vk: u16, down: bool) {
    if vk != VK_CAPITAL.0 && vk != VK_NUMLOCK.0 {
        DISCARDED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    if !down {
        return;
    }
    if let Some(t) = SENT_AT.with(Cell::take) {
        LATENCIES.with(|l| l.borrow_mut().push(t.elapsed().as_secs_f64() * 1e3));
    }
    LOCK_EVENTS.with(|e| e.borrow_mut().push((vk, Instant::now())));
    // Durum, girdi işlendikten sonra okunur.
    let h = HWND(HWND_MAIN.with(Cell::get) as *mut _);
    // SAFETY: Kendi penceremize mesaj.
    let _ = unsafe { PostMessageW(Some(h), WM_LOCK_CHANGED, WPARAM(vk as usize), LPARAM(0)) };
}

unsafe extern "system" fn ll_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION'da lp bir KBDLLHOOKSTRUCT'a işaret eder.
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
        on_key(k.vkCode as u16, down);
    }
    // SAFETY: Zincirdeki bir sonraki kancaya iletilir (tuş asla yutulmaz).
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn lock_state(vk: u16) -> bool {
    // SAFETY: Salt okunur sorgu.
    (unsafe { GetKeyState(vk as i32) } & 1) != 0
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => {
            let mut raw = RAWINPUT::default();
            let mut size = size_of::<RAWINPUT>() as u32;
            // SAFETY: Tampon RAWINPUT boyutunda ve yerel.
            let n = unsafe {
                GetRawInputData(
                    HRAWINPUT(lp.0 as *mut _),
                    RID_INPUT,
                    Some((&raw mut raw).cast()),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                )
            };
            if n != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                // SAFETY: dwType klavye olduğu için birlik alanı klavyedir.
                let kb = unsafe { raw.data.keyboard };
                on_key(kb.VKey, (kb.Flags & 1) == 0);
            }
            // SAFETY: WM_INPUT için DefWindowProc temizlik yapar.
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_LOCK_CHANGED => {
            let vk = wp.0 as u16;
            let name = if vk == VK_CAPITAL.0 {
                "Caps Lock"
            } else {
                "Num Lock"
            };
            eprintln!("[{}] {name} değişti → açık={}", ts(), lock_state(vk));
            LRESULT(0)
        }
        WM_REG_CHANGED => {
            eprintln!(
                "[{}] (gözlem) RadioManagement\\SystemRadioState değişti → {}",
                ts(),
                read_radio_reg().map_or("okunamadı".into(), |v| v.to_string())
            );
            LRESULT(0)
        }
        // SAFETY: Parametreler olduğu gibi iletilir.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn read_radio_reg() -> Option<u32> {
    let mut v = 0u32;
    let mut sz = 4u32;
    // SAFETY: Çıkış tamponu yerel u32.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\RadioManagement\\SystemRadioState"),
            PCWSTR::null(),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut sz),
        )
        .ok()
        .ok()?;
    }
    Some(v)
}

/// Kayıt defteri anahtarını izleyen arka plan iş parçacığı (olay güdümlü bekleme).
fn watch_registry(hwnd: isize) {
    std::thread::spawn(move || {
        // SAFETY: Anahtar ve olay bu iş parçacığına aittir.
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                w!("SYSTEM\\CurrentControlSet\\Control\\RadioManagement\\SystemRadioState"),
                None,
                KEY_NOTIFY | KEY_READ,
                &mut key,
            )
            .is_err()
            {
                eprintln!("(gözlem) RadioManagement anahtarı açılamadı");
                return;
            }
            let ev: HANDLE = CreateEventW(None, false, false, None).expect("olay");
            loop {
                if RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(ev), true)
                    .is_err()
                {
                    return;
                }
                WaitForSingleObject(ev, INFINITE);
                let _ = PostMessageW(
                    Some(HWND(hwnd as *mut _)),
                    WM_REG_CHANGED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    });
}

fn send_key(vk: VIRTUAL_KEY) {
    let mk = |up: bool| INPUT {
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
    // SAFETY: Yerel INPUT dizisi.
    unsafe { SendInput(&[mk(false), mk(true)], size_of::<INPUT>() as i32) };
}

fn pump_for(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: Standart mesaj işleme.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn main() -> windows::core::Result<()> {
    let _ = ts();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hook = args.iter().any(|a| a == "hook");
    let wait_s: u64 = args
        .iter()
        .position(|a| a == "--wait")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    // SAFETY: Tek UI iş parçacığı; pencere, kanca ve kayıtlar burada.
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike06"),
            ..Default::default()
        });
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NotchGlow.Spike06"),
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
        )?
    };
    HWND_MAIN.with(|h| h.set(hwnd.0 as isize));

    let mut hhook = HHOOK::default();
    if hook {
        // SAFETY: Kanca bu iş parçacığında kurulur ve sonda kaldırılır.
        hhook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_hook), None, 0)? };
        eprintln!("[{}] klavye yolu: WH_KEYBOARD_LL", ts());
    } else {
        let dev = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06, // klavye
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        // SAFETY: Tek aygıt kaydı, yapı yerel.
        unsafe { RegisterRawInputDevices(&[dev], size_of::<RAWINPUTDEVICE>() as u32)? };
        eprintln!("[{}] klavye yolu: Raw Input (RIDEV_INPUTSINK)", ts());
    }

    // Uçak modu: radyolar.
    let radios = Radio::GetRadiosAsync()?.join()?;
    let mut tokens = Vec::new();
    for r in &radios {
        let name = r.Name()?.to_string();
        let kind = r.Kind()?.0;
        eprintln!(
            "[{}] radyo: {name} (tür {kind}) durum {:?}",
            ts(),
            r.State()?
        );
        let n2 = name.clone();
        let t = r.StateChanged(
            &TypedEventHandler::<Radio, windows::core::IInspectable>::new(move |sender, _| {
                if let Some(s) = sender.as_ref() {
                    let st = s.State()?;
                    let label = if st == RadioState::On {
                        "açık"
                    } else if st == RadioState::Off {
                        "kapalı"
                    } else {
                        "diğer"
                    };
                    eprintln!("[{}] RADYO {n2} → {label} ({:?})", ts(), st);
                }
                Ok(())
            }),
        )?;
        tokens.push((r.clone(), t));
    }
    eprintln!(
        "[{}] (gözlem) SystemRadioState başlangıç = {:?}",
        ts(),
        read_radio_reg()
    );
    watch_registry(hwnd.0 as isize);

    // Öz test: kilit tuşları (×2 → eski durum) ve F24 ×100.
    let caps0 = lock_state(VK_CAPITAL.0);
    let num0 = lock_state(VK_NUMLOCK.0);
    for vk in [VK_CAPITAL, VK_CAPITAL, VK_NUMLOCK, VK_NUMLOCK] {
        SENT_AT.with(|s| s.set(Some(Instant::now())));
        send_key(vk);
        pump_for(150);
    }
    let me = Process::current();
    let before = me.sample().ok();
    let d0 = DISCARDED.load(Ordering::Relaxed);
    for _ in 0..100 {
        send_key(VK_F24);
    }
    pump_for(500);
    let after = me.sample().ok();
    let discarded = DISCARDED.load(Ordering::Relaxed) - d0;
    let cyc = match (before, after) {
        (Some(a), Some(b)) => (b.cycles - a.cycles) as f64 / 200.0,
        _ => f64::NAN,
    };
    pump_for(200);
    let lat: Vec<String> =
        LATENCIES.with(|l| l.borrow().iter().map(|m| format!("{m:.2}")).collect());
    let n_lock = LOCK_EVENTS.with(|e| e.borrow().len());
    println!("| Ölçü | Değer |");
    println!("| --- | --- |");
    println!(
        "| Klavye yolu | {} |",
        if hook { "WH_KEYBOARD_LL" } else { "Raw Input" }
    );
    println!("| Kilit tuşu olayı (4 basış gönderildi) | {n_lock} |");
    println!("| Gönderimden olaya gecikme (ms) | {} |", lat.join(", "));
    println!(
        "| Başlangıç durumu geri geldi mi | Caps {} / Num {} |",
        lock_state(VK_CAPITAL.0) == caps0,
        lock_state(VK_NUMLOCK.0) == num0
    );
    println!("| F24 ×100 → atılan olay (aşağı+yukarı) | {discarded} |");
    println!("| Atılan olay başına süreç döngüsü (tahmini) | {cyc:.0} |");

    if wait_s > 0 {
        eprintln!(
            "[{}] {wait_s} s boyunca uçak modu değişikliği bekleniyor...",
            ts()
        );
        pump_for(wait_s * 1000);
    }
    for (r, t) in tokens {
        let _ = r.RemoveStateChanged(t);
    }
    if hook {
        // SAFETY: Bu iş parçacığında kurulan kanca.
        let _ = unsafe { UnhookWindowsHookEx(hhook) };
    }
    Ok(())
}
