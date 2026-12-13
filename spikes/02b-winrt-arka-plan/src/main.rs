// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 02b — Windows.UI.Composition (WinRT Visual Layer) ile şekilli arka plan
//! bulanıklığı (V-05). Kullanıcı onayıyla, yalnızca arka plan fırçası için denenir.
//!
//! Sorular:
//!   1. `Compositor.CreateHostBackdropBrush` etkin OLMAYAN (`WS_EX_NOACTIVATE`) bir
//!      pencerede bulanık masaüstü çiziyor mu?
//!   2. Hap/panel şeklinde, yumuşak kenarlı kırpılabiliyor mu (`CompositionGeometricClip`)?
//!   3. Aynı HWND üzerinde DComp içerik katmanıyla (topmost hedef) birlikte çalışıyor mu?
//!   4. Bellek ve CPU maliyeti?
//!
//! Kullanım: `spike-02b-winrt [--size open|closed] [--with-dcomp] [--auto <png>]`

use std::process::{Command, Stdio};
use std::time::Duration;

use windows::System::DispatcherQueueController;
use windows::UI::Color;
use windows::UI::Composition::Compositor;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory,
    ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice};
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
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetMonitorInfoW,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_TOP, HWND_TOPMOST, MSG,
    PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, WM_DESTROY, WM_PAINT,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{IUnknown, Interface, PCWSTR, Result, w};
use windows_numerics::{Vector2, Vector3};

const CLOSED: (f64, f64, f64) = (190.0, 34.0, 17.0);
const OPEN: (f64, f64, f64) = (420.0, 168.0, 28.0);
const TOP_GAP: f64 = 14.0;

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: WM_QUIT.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: Parametreler olduğu gibi iletilir.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe extern "system" fn pattern_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_PAINT {
        // SAFETY: Standart BeginPaint/EndPaint; fırçalar silinir.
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
            let (mut x, mut i) = (0, 0);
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
            lpszClassName: w!("NotchGlow.Spike02b.Pattern"),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("NotchGlow.Spike02b.Pattern"),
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

/// DComp içerik katmanı (topmost hedef): ortada beyaz bir nokta — iki API'nin aynı
/// pencerede üst üste çalıştığını göstermek için.
fn dcomp_layer(hwnd: HWND, pw: i32, ph: i32) -> Result<Vec<IUnknown>> {
    // SAFETY: COM nesneleri bu iş parçacığında oluşturulur ve döndürülen listede yaşar.
    unsafe {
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
        let ctx = d2f
            .CreateDevice(&dxgi)?
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let surface: IDXGISurface = swap.GetBuffer(0)?;
        let bmp = ctx.CreateBitmapFromDxgiSurface(
            &surface,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            }),
        )?;
        ctx.SetTarget(&bmp);
        let white = ctx.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            None,
        )?;
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F::default()));
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 {
                    X: pw as f32 / 2.0,
                    Y: ph as f32 / 2.0,
                },
                radiusX: 8.0,
                radiusY: 8.0,
            },
            &white,
        );
        ctx.EndDraw(None, None)?;
        swap.Present(1, DXGI_PRESENT(0)).ok()?;
        let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(&swap)?;
        target.SetRoot(&visual)?;
        dcomp.Commit()?;
        Ok(vec![
            d3d.cast()?,
            swap.cast()?,
            ctx.cast()?,
            dcomp.cast()?,
            target.cast()?,
            visual.cast()?,
        ])
    }
}

struct Keep {
    _dq: DispatcherQueueController,
    _compositor: Compositor,
    _rest: Vec<IUnknown>,
}

fn create(shape: (f64, f64, f64), with_dcomp: bool, g: &Geo) -> Result<Keep> {
    let s = g.scale;
    let pw = (shape.0 * s).round() as i32;
    let ph = (shape.1 * s).round() as i32;
    let x = g.mon_x + (g.mon_w - pw) / 2;
    let y = g.mon_y + (TOP_GAP * s).round() as i32;
    // SAFETY: Pencere, dağıtıcı kuyruğu ve kompozitör bu iş parçacığında oluşturulur.
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike02b"),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("NotchGlow.Spike02b"),
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            pw,
            ph,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;

        // Win32 penceresinde host backdrop fırçası için belgelenmiş öznitelik (Win11).
        if std::env::var_os("NG_NO_HOSTBACKDROP_ATTR").is_none() {
            let on: i32 = 1;
            windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWA_USE_HOSTBACKDROPBRUSH,
                (&raw const on).cast(),
                4,
            )?;
        }
        // Windows.UI.Composition, iş parçacığında bir DispatcherQueue ister.
        let dq = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?;
        let compositor = Compositor::new()?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        let target = interop.CreateDesktopWindowTarget(hwnd, false)?;

        let root = compositor.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: pw as f32,
            Y: ph as f32,
        })?;
        let geom = compositor.CreateRoundedRectangleGeometry()?;
        geom.SetSize(Vector2 {
            X: pw as f32,
            Y: ph as f32,
        })?;
        let r = (shape.2 * s) as f32;
        geom.SetCornerRadius(Vector2 { X: r, Y: r })?;
        root.SetClip(&compositor.CreateGeometricClipWithGeometry(&geom)?)?;

        let backdrop = compositor.CreateSpriteVisual()?;
        backdrop.SetSize(Vector2 {
            X: pw as f32,
            Y: ph as f32,
        })?;
        backdrop.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let tint = compositor.CreateSpriteVisual()?;
        tint.SetSize(Vector2 {
            X: pw as f32,
            Y: ph as f32,
        })?;
        tint.SetBrush(&compositor.CreateColorBrushWithColor(Color {
            A: 90,
            R: 12,
            G: 12,
            B: 16,
        })?)?;
        tint.SetOffset(Vector3 {
            X: 0.0,
            Y: 0.0,
            Z: 0.0,
        })?;
        let children = root.Children()?;
        children.InsertAtTop(&backdrop)?;
        children.InsertAtTop(&tint)?;
        target.SetRoot(&root)?;

        let mut rest: Vec<IUnknown> = vec![target.cast()?, root.cast()?];
        if with_dcomp {
            rest.extend(dcomp_layer(hwnd, pw, ph)?);
        }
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
        Ok(Keep {
            _dq: dq,
            _compositor: compositor,
            _rest: rest,
        })
    }
}

fn pump_for(ms: u64) {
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
    let (mut shape, mut with_dcomp, mut auto) = (OPEN, false, None::<String>);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--size" => {
                shape = if it.next().map(String::as_str) == Some("closed") {
                    CLOSED
                } else {
                    OPEN
                }
            }
            "--with-dcomp" => with_dcomp = true,
            "--auto" => auto = it.next().cloned(),
            _ => panic!("bilinmeyen argüman {a}"),
        }
    }
    // SAFETY: Süreç çapında DPI ayarı.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let g = geo()?;
    let Some(out) = auto else {
        let _keep = create(shape, with_dcomp, &g)?;
        eprintln!("spike 02b: PID {} (Ctrl+C ile çık)", std::process::id());
        let mut msg = MSG::default();
        // SAFETY: Standart mesaj döngüsü.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        return Ok(());
    };
    let s = g.scale;
    let cap_w = ((OPEN.0 + 60.0) * s).round() as i32;
    let cap_h = ((OPEN.1 + TOP_GAP + 30.0) * s).round() as i32;
    let cap_x = g.mon_x + (g.mon_w - cap_w) / 2;
    let cap_y = g.mon_y;
    let mut pat = Command::new(std::env::current_exe().expect("exe"))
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
    let _keep = create(shape, with_dcomp, &g)?;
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
    let _ = pat.kill();
    Ok(())
}
