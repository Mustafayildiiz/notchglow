// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 02 — arka plan bulanıklığı (V-05; Liquid Glass ve Buzlu Cam temaları).
//!
//! Soru: Notch'un arkasındaki masaüstü, belgelenmiş ve izinli çizim yığınıyla
//! (D3D11 + D2D + DComp, DWM öznitelikleri) hap/panel şeklinde bulanıklaştırılabilir mi?
//!
//! Yollar (`--way`):
//!   backdrop         DWMWA_SYSTEMBACKDROP_TYPE = Acrylic (transient) +
//!                    DwmExtendFrameIntoClientArea(-1) + köşe tercihi ROUND.
//!   backdrop-region  Aynısı + SetWindowRgn ile hap/panel şekli.
//!   gauss            DComp IDCompositionGaussianBlurEffect (yalnızca kendi içeriğimiz).
//!   grain            Yedek: yarı saydam yüzey + gren dokusu (bulanıklık yok).
//! `--size closed|open`: pencere kapalı hap (190×34) veya açık panel (420×168) boyutunda.
//!
//! `--auto` ayrı bir süreçte renkli şeritli bir desen penceresi açar (ADR 0005: nötr,
//! kişisel içerik yok), notch'u üstüne koyar, yalnızca desen alanının görüntüsünü alır
//! ve boşta CPU/bellek için PID yazar.

use std::process::{Command, Stdio};
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_EXTEND_MODE_WRAP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT, D2D1CreateFactory,
    ID2D1Brush, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice3, IDCompositionDesktopDevice, IDCompositionDevice3,
};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIFactory6,
    IDXGISurface,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
    SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_TOP, HWND_TOPMOST, MSG,
    PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowPos, ShowWindow, TranslateMessage, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Interface, PCWSTR, Result, w};

const CLOSED: (f64, f64, f64) = (190.0, 34.0, 17.0);
const OPEN: (f64, f64, f64) = (420.0, 168.0, 28.0);
const TOP_GAP: f64 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Backdrop,
    BackdropRegion,
    Gauss,
    Grain,
}

fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Çerçeveli varyant: istemci dışı alanı sıfırla (tüm pencere istemci alanı olur).
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE && wp.0 != 0 {
        return LRESULT(0);
    }
    if msg == WM_DESTROY {
        // SAFETY: WM_QUIT.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: Parametreler olduğu gibi iletilir.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Desen penceresi: 16 px'lik renkli dikey şeritler (bulanıklığı görünür kılar).
unsafe extern "system" fn pattern_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_PAINT {
        // SAFETY: WM_PAINT içinde standart BeginPaint/EndPaint; fırçalar silinir.
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let colors = [
                0x0000_33E6u32,
                0x00E6_9900,
                0x0033_CC33,
                0x00F0_F0F0,
                0x0022_2222,
            ];
            let mut x = 0;
            let mut i = 0;
            while x < ps.rcPaint.right + 16 {
                let br = CreateSolidBrush(COLORREF(colors[i % colors.len()]));
                FillRect(
                    hdc,
                    &RECT {
                        left: x,
                        top: 0,
                        right: x + 16,
                        bottom: 4000,
                    },
                    br,
                );
                let _ = DeleteObject(br.into());
                x += 16;
                i += 1;
            }
            let _ = EndPaint(hwnd, &ps);
        }
        return LRESULT(0);
    }
    // SAFETY: Parametreler olduğu gibi iletilir.
    unsafe { plain_proc(hwnd, msg, wp, lp) }
}

fn run_pattern(x: i32, y: i32, w: i32, h: i32) -> Result<()> {
    // SAFETY: Yardımcı sürecin tek iş parçacığı.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(pattern_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike02.Pattern"),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("NotchGlow.Spike02.Pattern"),
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        println!("PATTERN_READY");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

struct Geo {
    scale: f64,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
}

fn geo() -> Result<Geo> {
    // SAFETY: Monitör sorguları; çıkış yapıları yerel.
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy)?;
        Ok(Geo {
            scale: f64::from(dx) / 96.0,
            mon_x: mi.rcMonitor.left,
            mon_y: mi.rcMonitor.top,
            mon_w: mi.rcMonitor.right - mi.rcMonitor.left,
        })
    }
}

/// Bulanıklık penceresini kurar; dönen nesneler pencere yaşadıkça tutulmalıdır.
fn create(
    way: Way,
    shape: (f64, f64, f64),
    g: &Geo,
) -> Result<(HWND, Vec<windows::core::IUnknown>)> {
    let s = g.scale;
    let pw = (shape.0 * s).round() as i32;
    let ph = (shape.1 * s).round() as i32;
    let x = g.mon_x + (g.mon_w - pw) / 2;
    let y = g.mon_y + (TOP_GAP * s).round() as i32;
    let mut keep: Vec<windows::core::IUnknown> = Vec::new();
    // SAFETY: Pencere ve COM nesneleri bu iş parçacığında oluşturulur; `keep` ile yaşar.
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike02"),
            ..Default::default()
        });
        let active = std::env::var_os("NG_ACTIVATE").is_some();
        let no_nrb = std::env::var_os("NG_NO_NRB").is_some();
        let framed = std::env::var_os("NG_FRAME").is_some();
        let mut ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        if !no_nrb {
            ex |= WS_EX_NOREDIRECTIONBITMAP;
        }
        if !active {
            ex |= WS_EX_NOACTIVATE;
        }
        let hwnd = CreateWindowExW(
            ex,
            w!("NotchGlow.Spike02"),
            PCWSTR::null(),
            if framed {
                WS_POPUP
                    | windows::Win32::UI::WindowsAndMessaging::WS_CAPTION
                    | windows::Win32::UI::WindowsAndMessaging::WS_THICKFRAME
            } else {
                WS_POPUP
            },
            x,
            y,
            pw,
            ph,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;

        if matches!(way, Way::Backdrop | Way::BackdropRegion) {
            let dark: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                4,
            )?;
            let corner = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner).cast(),
                4,
            )?;
            let bd = DWMSBT_TRANSIENTWINDOW;
            DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const bd).cast(), 4)?;
            DwmExtendFrameIntoClientArea(
                hwnd,
                &MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                },
            )?;
            if way == Way::BackdropRegion {
                let r2 = (2.0 * shape.2 * s).round() as i32;
                let rgn = CreateRoundRectRgn(0, 0, pw + 1, ph + 1, r2, r2);
                SetWindowRgn(hwnd, Some(rgn), true);
            }
        }

        // D3D/D2D/DComp (iGPU).
        let f6: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let adapter: IDXGIAdapter =
            f6.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)?;
        let mut d3d: Option<ID3D11Device> = None;
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )?;
        let d3d = d3d.expect("D3D11");
        let dxgi: IDXGIDevice = d3d.cast()?;
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let swap = factory.CreateSwapChainForComposition(
            &d3d,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: pw as u32,
                Height: ph as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            None,
        )?;
        let d2f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let ctx: ID2D1DeviceContext = d2f
            .CreateDevice(&dxgi)?
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let dpi = (96.0 * s) as f32;
        let surface: IDXGISurface = swap.GetBuffer(0)?;
        let bmp = ctx.CreateBitmapFromDxgiSurface(
            &surface,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            }),
        )?;
        ctx.SetTarget(&bmp);
        ctx.SetDpi(dpi, dpi);

        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: shape.0 as f32,
                bottom: shape.1 as f32,
            },
            radiusX: shape.2 as f32,
            radiusY: shape.2 as f32,
        };
        ctx.BeginDraw();
        ctx.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
        match way {
            Way::Backdrop | Way::BackdropRegion => {
                // Hafif koyu ton; bulanıklık arkadan görünsün diye düşük alfa.
                let b = ctx.CreateSolidColorBrush(&color(0.05, 0.05, 0.07, 0.35), None)?;
                ctx.FillRoundedRectangle(&rr, &b);
            }
            Way::Gauss => {
                // Kendi içeriğimiz: renkli şeritler. Efekt bunları bulanıklaştırır.
                let cols = [
                    color(1.0, 0.2, 0.2, 1.0),
                    color(0.2, 0.4, 1.0, 1.0),
                    color(1.0, 0.85, 0.1, 1.0),
                ];
                let mut x = 0.0f32;
                let mut i = 0;
                while x < shape.0 as f32 {
                    let b = ctx.CreateSolidColorBrush(&cols[i % 3], None)?;
                    ctx.FillRectangle(
                        &D2D_RECT_F {
                            left: x,
                            top: 0.0,
                            right: x + 12.0,
                            bottom: shape.1 as f32,
                        },
                        &b,
                    );
                    x += 12.0;
                    i += 1;
                }
            }
            Way::Grain => {
                let tint = ctx.CreateSolidColorBrush(&color(0.10, 0.10, 0.13, 0.78), None)?;
                ctx.FillRoundedRectangle(&rr, &tint);
                // 128×128 gren dokusu (premultiplied BGRA, düşük alfa beyaz gürültü).
                let n = 128usize;
                let mut px = vec![0u8; n * n * 4];
                let mut seed = 0x1234_5678u32;
                for p in px.chunks_exact_mut(4) {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let a = (seed % 22) as u8; // 0..21 / 255 ≈ %0–8
                    p.copy_from_slice(&[a, a, a, a]);
                }
                let noise = ctx.CreateBitmap(
                    D2D_SIZE_U {
                        width: n as u32,
                        height: n as u32,
                    },
                    Some(px.as_ptr().cast()),
                    (n * 4) as u32,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        ..Default::default()
                    },
                )?;
                let nb = ctx.CreateBitmapBrush(
                    &noise,
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                        extendModeX: D2D1_EXTEND_MODE_WRAP,
                        extendModeY: D2D1_EXTEND_MODE_WRAP,
                        ..Default::default()
                    }),
                    None,
                )?;
                let nb: ID2D1Brush = nb.cast()?;
                ctx.FillRoundedRectangle(&rr, &nb);
            }
        }
        ctx.EndDraw(None, None)?;
        swap.Present(1, DXGI_PRESENT(0)).ok()?;

        let dcomp: IDCompositionDesktopDevice = DCompositionCreateDevice3(&dxgi)?;
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(&swap)?;
        if way == Way::Gauss {
            let d3: IDCompositionDevice3 = dcomp.cast()?;
            let blur = d3.CreateGaussianBlurEffect()?;
            blur.SetStandardDeviation2(6.0)?;
            visual.SetEffect(&blur)?;
            keep.push(blur.cast()?);
        }
        target.SetRoot(&visual)?;
        dcomp.Commit()?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        if active {
            // Yalnızca tanı için: pencere etkinleşince Acrylic görünüyor mu?
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        }
        keep.extend([
            d3d.cast()?,
            swap.cast()?,
            ctx.cast()?,
            dcomp.cast()?,
            target.cast()?,
            visual.cast()?,
        ]);
        Ok((hwnd, keep))
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: Standart mesaj döngüsü.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pump_for(ms: u64) {
    use windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while std::time::Instant::now() < end {
        // SAFETY: Standart mesaj işleme.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--pattern") {
        let n: Vec<i32> = args[1..5]
            .iter()
            .map(|a| a.parse().expect("sayı"))
            .collect();
        return run_pattern(n[0], n[1], n[2], n[3]);
    }
    let mut way = Way::Backdrop;
    let mut shape = OPEN;
    let mut auto: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--way" => {
                way = match it.next().map(String::as_str) {
                    Some("backdrop") => Way::Backdrop,
                    Some("backdrop-region") => Way::BackdropRegion,
                    Some("gauss") => Way::Gauss,
                    Some("grain") => Way::Grain,
                    _ => panic!("--way backdrop|backdrop-region|gauss|grain"),
                }
            }
            "--size" => {
                shape = match it.next().map(String::as_str) {
                    Some("closed") => CLOSED,
                    _ => OPEN,
                }
            }
            "--auto" => auto = it.next().cloned(),
            _ => panic!("bilinmeyen argüman {a}"),
        }
    }
    // SAFETY: Süreç çapında DPI ayarı.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let g = geo()?;
    let Some(out) = auto else {
        let (_hwnd, _keep) = create(way, shape, &g)?;
        eprintln!(
            "spike 02: {way:?}, PID {} (Ctrl+C ile çık)",
            std::process::id()
        );
        pump();
        return Ok(());
    };

    // Otomatik: desen penceresi (ayrı süreç) + notch + yalnızca desen alanının görüntüsü.
    let s = g.scale;
    let cap_w = ((OPEN.0 + 60.0) * s).round() as i32;
    let cap_h = ((OPEN.1 + TOP_GAP + 30.0) * s).round() as i32;
    let cap_x = g.mon_x + (g.mon_w - cap_w) / 2;
    let cap_y = g.mon_y;
    let exe = std::env::current_exe().expect("exe");
    let mut pat = Command::new(exe)
        .args([
            "--pattern",
            &cap_x.to_string(),
            &cap_y.to_string(),
            &cap_w.to_string(),
            &cap_h.to_string(),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("desen süreci");
    {
        use std::io::{BufRead, BufReader};
        let mut line = String::new();
        let _ = BufReader::new(pat.stdout.as_mut().expect("stdout")).read_line(&mut line);
    }
    let (hwnd, _keep) = create(way, shape, &g)?;
    pump_for(500);
    if std::env::var_os("NG_ACTIVATE").is_some() {
        // Tanı: pencereye gerçek bir tıklama ile odak ver, imleci geri koy.
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
            SendInput,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, SetCursorPos,
        };
        // SAFETY: İmleç ve sentetik tıklama; yapılar yerel.
        unsafe {
            let mut saved = POINT::default();
            let _ = GetCursorPos(&mut saved);
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let _ = SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let mk = |f| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: f,
                        ..Default::default()
                    },
                },
            };
            SendInput(
                &[mk(MOUSEEVENTF_LEFTDOWN), mk(MOUSEEVENTF_LEFTUP)],
                size_of::<INPUT>() as i32,
            );
            pump_for(300);
            let _ = SetCursorPos(saved.x, saved.y);
            eprintln!(
                "ön plan bizim pencere mi: {}",
                GetForegroundWindow() == hwnd
            );
        }
    }
    pump_for(1500);
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "tools/gorsel/yakala.ps1",
        ])
        .args(["-X", &cap_x.to_string(), "-Y", &cap_y.to_string()])
        .args([
            "-W",
            &cap_w.to_string(),
            "-H",
            &cap_h.to_string(),
            "-Out",
            &out,
        ])
        .status();
    println!("PID {}", std::process::id());
    pump_for(2000);
    let _ = pat.kill();
    Ok(())
}
