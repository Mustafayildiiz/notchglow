// SPDX-License-Identifier: MIT
//! Spike 03 — tıklama geçirme ve hover histerezisi (N-08, SRS 8.3 "hover sınırında titreme").
//!
//! Soru: Notch penceresi açık panel boyutunda dururken yalnızca görünen şeklin içinde
//! fare olayı alıp geri kalan alandaki tıklamaları altındaki (başka süreçteki)
//! pencereye geçirebilir mi? Hover açma/kapama titremesiz ve polling'siz yapılabilir mi?
//!
//! Yollar (`--hit`):
//!   region       `SetWindowRgn` ile yuvarlak bölge. Açılırken bölge hemen açık şekle
//!                (+8 px histerezis payı) büyür, kapanış yerleşince kapalı şekle küçülür.
//!   transparent  `WM_NCHITTEST` şekil dışında `HTTRANSPARENT` döner (başka süreçte
//!                çalışmaması beklenir; doğrulama için).
//!   sensor       Görsel pencere `WS_EX_LAYERED | WS_EX_TRANSPARENT` (tümüyle tıklama
//!                geçirir); fare olaylarını şekil boyutundaki ayrı, neredeyse saydam bir
//!                algılayıcı pencere alır.
//!
//! Görsel: yay animasyonu compositor'da (spike 01 mod C).
//!
//! `--auto`: notch'un altına ayrı bir süreçte gri bir hedef pencere açar, imleci
//! hareket ettirip gerçek tıklamalar (SendInput) gönderir, kimin aldığını raporlar ve
//! imleci eski yerine koyar.

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ng_anim::{Spring, SpringParams};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory,
    ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BORDER_MODE_SOFT, DCompositionCreateDevice, IDCompositionDevice,
    IDCompositionRectangleClip, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIFactory6,
    IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, CreateSolidBrush, GetMonitorInfoW, HBRUSH, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GA_ROOT, GetAncestor, GetCursorPos,
    GetMessageW, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, KillTimer, LWA_ALPHA,
    LoadCursorW, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursorPos, SetLayeredWindowAttributes, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, WM_DESTROY, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
};
use windows::core::{Interface, PCWSTR, Result, w};

const CLOSED: (f64, f64, f64) = (190.0, 34.0, 17.0);
const OPEN: (f64, f64, f64) = (420.0, 168.0, 28.0);
const TOP_GAP: f64 = 14.0;
/// Açıkken kapanmayı geciktiren dış pay (DIP).
const HYST_MARGIN: f64 = 8.0;
/// Kapalı hapta bölge payı (DIP): GDI bölgesi kenar yumuşatmasız kırptığı için
/// yumuşatılmış kenar bölgenin içinde kalmalı.
const CLOSED_PAD: f64 = 2.0;
/// Fare ayrıldıktan sonra kapanma gecikmesi.
const CLOSE_DELAY_MS: u32 = 300;
const POS_EPS: f64 = 0.25;
const VEL_EPS: f64 = 2.0;
/// winuser.h WM_MOUSELEAVE (crate'te Win32_UI_Controls özelliği altında).
const WM_MOUSELEAVE: u32 = 0x02A3;
const CLOSE_TIMER: usize = 1;
const SETTLE_TIMER: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Region,
    Transparent,
    Sensor,
}

struct Notch {
    hit: Hit,
    hwnd: HWND,
    sensor: Option<HWND>,
    scale: f64,
    win_w: f64,
    win_h: f64,
    origin: (i32, i32), // pencerenin ekran konumu (px)
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    _swap: IDXGISwapChain1,
    clip: IDCompositionRectangleClip,
    w: Spring,
    h: Spring,
    r: Spring,
    anchor: Instant,
    open: bool,
    tracking: bool,
    // ölçüm
    clicks: u32,
    enter_at: Option<Instant>,
    open_latency_ms: Vec<f64>,
    region_us: Vec<f64>,
    toggles: u32,
}

thread_local! {
    static NOTCH: RefCell<Option<Notch>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Notch) -> R) -> Option<R> {
    NOTCH.with(|n| n.try_borrow_mut().ok().and_then(|mut n| n.as_mut().map(f)))
}

impl Notch {
    /// Şeklin pencere içindeki dikdörtgeni (DIP): (sol, üst, sağ, alt, yarıçap).
    fn shape(&self, s: (f64, f64, f64), margin: f64) -> (f64, f64, f64, f64, f64) {
        let left = (self.win_w - s.0) / 2.0 - margin;
        (
            left,
            0.0,
            left + s.0 + 2.0 * margin,
            s.1 + margin,
            s.2 + margin,
        )
    }

    fn inside(&self, sx: i32, sy: i32) -> bool {
        let shape = if self.open { OPEN } else { CLOSED };
        let margin = if self.open { HYST_MARGIN } else { CLOSED_PAD };
        let (l, t, r, b, rad) = self.shape(shape, margin);
        let x = f64::from(sx - self.origin.0) / self.scale;
        let y = f64::from(sy - self.origin.1) / self.scale;
        if x < l || x > r || y < t || y > b {
            return false;
        }
        // Yuvarlak köşeler
        let cx = x.clamp(l + rad, r - rad);
        let cy = y.clamp(t + rad, b - rad);
        (x - cx).powi(2) + (y - cy).powi(2) <= rad * rad
    }

    /// Fare olayı alan alanı uygular (bölge veya algılayıcı pencere).
    fn apply_hit_area(&mut self, shape: (f64, f64, f64), margin: f64) {
        let t0 = Instant::now();
        let (l, t, r, b, rad) = self.shape(shape, margin);
        let s = self.scale;
        let px = |v: f64| (v * s).round() as i32;
        match self.hit {
            Hit::Region => {
                // SAFETY: Bölge oluşturulur ve sahipliği SetWindowRgn ile sisteme geçer.
                unsafe {
                    let rgn = CreateRoundRectRgn(
                        px(l),
                        px(t),
                        px(r) + 1,
                        px(b) + 1,
                        px(2.0 * rad),
                        px(2.0 * rad),
                    );
                    SetWindowRgn(self.hwnd, Some(rgn), true);
                }
            }
            Hit::Sensor => {
                if let Some(sensor) = self.sensor {
                    // SAFETY: Algılayıcı penceremiz; bölge sahipliği sisteme geçer.
                    unsafe {
                        let _ = SetWindowPos(
                            sensor,
                            Some(HWND_TOPMOST),
                            self.origin.0 + px(l),
                            self.origin.1 + px(t),
                            px(r - l),
                            px(b - t),
                            SWP_NOACTIVATE,
                        );
                        let rgn = CreateRoundRectRgn(
                            0,
                            0,
                            px(r - l) + 1,
                            px(b - t) + 1,
                            px(2.0 * rad),
                            px(2.0 * rad),
                        );
                        SetWindowRgn(sensor, Some(rgn), true);
                    }
                }
            }
            Hit::Transparent => {}
        }
        self.region_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }

    fn set_open(&mut self, open: bool) -> Result<()> {
        if open == self.open {
            return Ok(());
        }
        self.open = open;
        self.toggles += 1;
        if open {
            if let Some(t) = self.enter_at.take() {
                self.open_latency_ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            // Açılırken alan hemen büyür (panel animasyonu bu alanın içinde kalır).
            self.apply_hit_area(OPEN, HYST_MARGIN);
        }
        let target = if open { OPEN } else { CLOSED };
        let el = self.anchor.elapsed().as_secs_f64();
        for s in [&mut self.w, &mut self.h, &mut self.r] {
            s.advance(el - s.elapsed());
        }
        self.w.set_target(target.0);
        self.h.set_target(target.1);
        self.r.set_target(target.2);
        self.anchor = Instant::now();
        self.commit_clip()?;
        if !open {
            // Kapanış yerleşince alanı küçült (zamanlayıcı yalnızca bir kez çalışır).
            // SAFETY: Bu pencerenin zamanlayıcısı.
            unsafe { SetTimer(Some(self.hwnd), SETTLE_TIMER, 600, None) };
        }
        Ok(())
    }

    fn commit_clip(&self) -> Result<()> {
        let s = self.scale;
        let ww = self.win_w;
        let step = 1.0 / 60.0;
        let ws = self.w.cubic_segments(step, POS_EPS, VEL_EPS);
        let hs = self.h.cubic_segments(step, POS_EPS, VEL_EPS);
        let rs = self.r.cubic_segments(step, POS_EPS, VEL_EPS);
        // SAFETY: DComp nesneleri bu iş parçacığına aittir.
        unsafe {
            let build = |segs: &[ng_anim::CubicSegment], a: f64, b: f64, end: f64| -> Result<_> {
                let anim = self.dcomp.CreateAnimation()?;
                for sg in segs {
                    anim.AddCubic(
                        sg.begin,
                        (a + b * sg.constant) as f32,
                        (b * sg.linear) as f32,
                        (b * sg.quadratic) as f32,
                        (b * sg.cubic) as f32,
                    )?;
                }
                let t_end = segs.last().map_or(0.0, |sg| sg.begin + step);
                anim.End(t_end, (a + b * end) as f32)?;
                Ok(anim)
            };
            let (tw, th, tr) = (self.w.target(), self.h.target(), self.r.target());
            self.clip
                .SetLeft(&build(&ws, ww / 2.0 * s, -0.5 * s, tw)?)?;
            self.clip
                .SetRight(&build(&ws, ww / 2.0 * s, 0.5 * s, tw)?)?;
            self.clip.SetTop2(0.0)?;
            self.clip.SetBottom(&build(&hs, 0.0, s, th)?)?;
            let radius = build(&rs, 0.0, s, tr)?;
            for set in [
                IDCompositionRectangleClip::SetTopLeftRadiusX,
                IDCompositionRectangleClip::SetTopLeftRadiusY,
                IDCompositionRectangleClip::SetTopRightRadiusX,
                IDCompositionRectangleClip::SetTopRightRadiusY,
                IDCompositionRectangleClip::SetBottomLeftRadiusX,
                IDCompositionRectangleClip::SetBottomLeftRadiusY,
                IDCompositionRectangleClip::SetBottomRightRadiusX,
                IDCompositionRectangleClip::SetBottomRightRadiusY,
            ] {
                set(&self.clip, &radius)?;
            }
            self.dcomp.Commit()?;
        }
        Ok(())
    }

    fn on_mouse_move(&mut self, from: HWND) {
        if !self.tracking {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: from,
                dwHoverTime: 0,
            };
            // SAFETY: Yapı yerel ve geçerli; olay güdümlü ayrılma bildirimi ister.
            let _ = unsafe { TrackMouseEvent(&mut tme) };
            self.tracking = true;
            if !self.open && self.enter_at.is_none() {
                self.enter_at = Some(Instant::now());
            }
        }
        // Yeniden girildi: bekleyen kapanmayı iptal et.
        // SAFETY: Bu pencerenin zamanlayıcısı.
        let _ = unsafe { KillTimer(Some(self.hwnd), CLOSE_TIMER) };
        if !self.open {
            self.set_open(true).expect("open");
        }
    }

    fn on_mouse_leave(&mut self) {
        self.tracking = false;
        if self.open {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            unsafe { SetTimer(Some(self.hwnd), CLOSE_TIMER, CLOSE_DELAY_MS, None) };
        }
    }
}

fn mouse_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_MOUSEMOVE => {
            with(|n| n.on_mouse_move(hwnd));
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            with(|n| n.on_mouse_leave());
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN => {
            with(|n| n.clicks += 1);
            Some(LRESULT(0))
        }
        WM_NCHITTEST => {
            let hit = with(|n| n.hit).unwrap_or(Hit::Region);
            if hit == Hit::Transparent {
                let x = (lp.0 & 0xFFFF) as i16 as i32;
                let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
                let inside = with(|n| n.inside(x, y)).unwrap_or(true);
                return Some(LRESULT(if inside {
                    HTCLIENT as isize
                } else {
                    HTTRANSPARENT as isize
                }));
            }
            let _ = wp;
            None
        }
        _ => None,
    }
}

unsafe extern "system" fn notch_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = mouse_proc(hwnd, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_TIMER if wp.0 == CLOSE_TIMER => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), CLOSE_TIMER) };
            with(|n| n.set_open(false).expect("close"));
            LRESULT(0)
        }
        WM_TIMER if wp.0 == SETTLE_TIMER => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), SETTLE_TIMER) };
            with(|n| {
                if !n.open {
                    n.apply_hit_area(CLOSED, CLOSED_PAD);
                }
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: Bu iş parçacığının kuyruğuna WM_QUIT.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: Parametreler olduğu gibi iletilir.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn sensor_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = mouse_proc(hwnd, msg, wp, lp) {
        return r;
    }
    // SAFETY: Parametreler olduğu gibi iletilir.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

struct Geometry {
    scale: f64,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn geometry() -> Result<Geometry> {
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
        let scale = f64::from(dx) / 96.0;
        let RECT {
            left, top, right, ..
        } = mi.rcMonitor;
        let w = ((OPEN.0 + 2.0 * HYST_MARGIN) * scale).round() as i32;
        let h = ((OPEN.1 + HYST_MARGIN) * scale).round() as i32;
        Ok(Geometry {
            scale,
            x: left + (right - left - w) / 2,
            y: top + (TOP_GAP * scale).round() as i32,
            w,
            h,
        })
    }
}

fn create_notch(hit: Hit, g: &Geometry) -> Result<Notch> {
    let win_w = OPEN.0 + 2.0 * HYST_MARGIN;
    let win_h = OPEN.1 + HYST_MARGIN;
    // SAFETY: Bütün pencere ve COM nesneleri bu iş parçacığında oluşturulur.
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(notch_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike03"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let mut ex =
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if hit == Hit::Sensor {
            ex |= WS_EX_LAYERED | WS_EX_TRANSPARENT;
        }
        let hwnd = CreateWindowExW(
            ex,
            w!("NotchGlow.Spike03"),
            PCWSTR::null(),
            WS_POPUP,
            g.x,
            g.y,
            g.w,
            g.h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        if hit == Hit::Sensor {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        }
        let sensor = if hit == Hit::Sensor {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(sensor_proc),
                hInstance: hinst.into(),
                lpszClassName: w!("NotchGlow.Spike03.Sensor"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            });
            let s = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("NotchGlow.Spike03.Sensor"),
                PCWSTR::null(),
                WS_POPUP,
                g.x,
                g.y,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            // Alfa 1/255: görünmez ama isabet testine katılır (alfa 0 tıklama geçirir).
            SetLayeredWindowAttributes(s, COLORREF(0), 1, LWA_ALPHA)?;
            let _ = ShowWindow(s, SW_SHOWNOACTIVATE);
            Some(s)
        } else {
            None
        };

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
                Width: g.w as u32,
                Height: g.h as u32,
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
        let dpi = (96.0 * g.scale) as f32;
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
        let brush = ctx.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.06,
                g: 0.06,
                b: 0.08,
                a: 0.92,
            },
            None,
        )?;
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F::default()));
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: win_w as f32,
                bottom: win_h as f32,
            },
            &brush,
        );
        ctx.EndDraw(None, None)?;
        swap.Present(1, DXGI_PRESENT(0)).ok()?;

        let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(&swap)?;
        let clip = dcomp.CreateRectangleClip()?;
        visual.SetClip(&clip)?;
        if std::env::var_os("NG_HARD_EDGE").is_none() {
            // Varsayılan kenar modu sert: yuvarlak clip kenarı yumuşatılmaz.
            visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
        }
        target.SetRoot(&visual)?;

        let p = SpringParams::DEFAULT;
        let mut n = Notch {
            hit,
            hwnd,
            sensor,
            scale: g.scale,
            win_w,
            win_h,
            origin: (g.x, g.y),
            dcomp,
            _target: target,
            _visual: visual,
            _swap: swap,
            clip,
            w: Spring::new(p, CLOSED.0, CLOSED.0),
            h: Spring::new(p, CLOSED.1, CLOSED.1),
            r: Spring::new(p, CLOSED.2, CLOSED.2),
            anchor: Instant::now(),
            open: false,
            tracking: false,
            clicks: 0,
            enter_at: None,
            open_latency_ms: Vec::new(),
            region_us: Vec::new(),
            toggles: 0,
        };
        n.commit_clip()?;
        n.apply_hit_area(CLOSED, CLOSED_PAD);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Ok(n)
    }
}

// ---------------------------------------------------------------- yardımcı hedef süreç

unsafe extern "system" fn helper_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            println!("HELPER_CLICK");
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: WM_QUIT.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: Parametreler olduğu gibi iletilir.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Notch'un altında, nötr gri arka plan ve tıklama sayacı olan pencere (ayrı süreç).
fn run_helper(x: i32, y: i32, w: i32, h: i32) -> Result<()> {
    // SAFETY: Yardımcı sürecin tek iş parçacığı.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(helper_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("NotchGlow.Spike03.Helper"),
            hbrBackground: HBRUSH(CreateSolidBrush(COLORREF(0x0080_8080)).0),
            ..Default::default()
        });
        // Topmost DEĞİL: topmost bir pencere tıklanınca z-sırasında notch'un üstüne
        // çıkabiliyor (ilk koşuda gözlendi). Normal pencerelerin en üstüne konur.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("NotchGlow.Spike03.Helper"),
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
            Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        println!("HELPER_READY");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- otomatik test

fn pump_for(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: Standart mesaj işleme.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn click_at(x: i32, y: i32) {
    // SAFETY: İmleç konumu ve sentetik tıklama; yapılar yerel.
    unsafe {
        let _ = SetCursorPos(x, y);
        let mk = |flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        SendInput(
            &[mk(MOUSEEVENTF_LEFTDOWN), mk(MOUSEEVENTF_LEFTUP)],
            size_of::<INPUT>() as i32,
        );
    }
}

fn who(x: i32, y: i32, notch: HWND, sensor: Option<HWND>, helper_pid_hwnd: &str) -> String {
    // SAFETY: Salt okunur pencere sorgusu.
    let h = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    if h == notch {
        "notch".into()
    } else if Some(h) == sensor {
        "algılayıcı".into()
    } else {
        helper_pid_hwnd.into()
    }
}

struct Case {
    name: &'static str,
    expect_notch: bool,
    pt: (i32, i32),
}

fn auto_test(hit: Hit) -> Result<()> {
    let g = geometry()?;
    let exe = std::env::current_exe().expect("exe");
    let mut helper: Child = Command::new(exe)
        .args([
            "--helper",
            &g.x.to_string(),
            &g.y.to_string(),
            &g.w.to_string(),
            &(g.h + 40).to_string(),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("yardımcı süreç");
    let (tx, rx) = mpsc::channel::<String>();
    let out = helper.stdout.take().expect("stdout");
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
            let _ = tx.send(line);
        }
    });
    rx.recv_timeout(Duration::from_secs(5))
        .expect("HELPER_READY");

    let notch = create_notch(hit, &g)?;
    let (hwnd, sensor) = (notch.hwnd, notch.sensor);
    NOTCH.with(|n| *n.borrow_mut() = Some(notch));
    // Notch'u yardımcının üstüne al.
    // SAFETY: Kendi pencerelerimiz.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        if let Some(s) = sensor {
            let _ = SetWindowPos(
                s,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    pump_for(500);
    if let Ok(dir) = std::env::var("NG_SHOT_DIR") {
        let out = format!("{dir}/spike03-{hit:?}-kapali.png").to_lowercase();
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "tools/gorsel/yakala.ps1",
            ])
            .args(["-X", &g.x.to_string(), "-Y", &g.y.to_string()])
            .args([
                "-W",
                &g.w.to_string(),
                "-H",
                &(g.h + 40).to_string(),
                "-Out",
                &out,
            ])
            .status();
    }

    let mut saved = POINT::default();
    // SAFETY: Çıkış yapısı yerel.
    let _ = unsafe { GetCursorPos(&mut saved) };
    let s = g.scale;
    let cx = g.x + g.w / 2;
    let px = |v: f64| (v * s).round() as i32;
    let side_x = g.x + px(HYST_MARGIN + 30.0); // açık panelin içinde, kapalı hapın dışında
    let side_y = g.y + px(60.0);
    let far = (g.x + g.w / 2, g.y + g.h + px(30.0)); // pencerenin altında (yardımcı üzerinde)

    let mut rows = Vec::new();
    let mut run_case = |c: Case, rows: &mut Vec<String>| {
        while rx.try_recv().is_ok() {}
        let before = with(|n| n.clicks).unwrap_or(0);
        let wfp = who(c.pt.0, c.pt.1, hwnd, sensor, "hedef");
        click_at(c.pt.0, c.pt.1);
        pump_for(250);
        let notch_got = with(|n| n.clicks).unwrap_or(0) > before;
        let helper_got = rx.try_iter().any(|l| l == "HELPER_CLICK");
        let ok = notch_got == c.expect_notch && helper_got == !c.expect_notch;
        rows.push(format!(
            "| {} | {} | {} | {} | {} | {} |",
            c.name,
            if c.expect_notch { "notch" } else { "hedef" },
            wfp,
            if notch_got { "evet" } else { "hayır" },
            if helper_got { "evet" } else { "hayır" },
            if ok { "✓" } else { "✗" }
        ));
    };

    // 1) Kapalı: hap dışı (panel alanı) tıklaması geçmeli.
    run_case(
        Case {
            name: "kapalı, hap dışı (panel alanı)",
            expect_notch: false,
            pt: (side_x, side_y),
        },
        &mut rows,
    );
    // 2) Kapalı hapın ortası: imleç girince açılır; tıklama notch'a.
    run_case(
        Case {
            name: "hap ortası (hover → açılır)",
            expect_notch: true,
            pt: (cx, g.y + px(17.0)),
        },
        &mut rows,
    );
    pump_for(600);
    let opened = with(|n| n.open).unwrap_or(false);
    if let Ok(dir) = std::env::var("NG_SHOT_DIR") {
        // ADR 0005: yalnızca gri hedef pencerenin kapladığı alan yakalanır.
        // İmleci görüntü dışına al (hover sürsün diye panel içinde, sağ alt köşe).
        let out = format!("{dir}/spike03-{hit:?}-acik.png").to_lowercase();
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "tools/gorsel/yakala.ps1",
            ])
            .args(["-X", &g.x.to_string(), "-Y", &g.y.to_string()])
            .args([
                "-W",
                &g.w.to_string(),
                "-H",
                &(g.h + 40).to_string(),
                "-Out",
                &out,
            ])
            .status();
    }
    // 3) Açıkken panel alanı notch'a.
    run_case(
        Case {
            name: "açık, panel alanı",
            expect_notch: true,
            pt: (side_x, side_y),
        },
        &mut rows,
    );
    // 4) Açıkken 8 px histerezis payının içi (panelin sol kenarının 4 px dışı).
    run_case(
        Case {
            name: "açık, kenarın 4 px dışı (histerezis payı)",
            expect_notch: true,
            pt: (g.x + px(HYST_MARGIN - 4.0), side_y),
        },
        &mut rows,
    );
    // 5) İmleci uzaklaştır → 300 ms + yerleşme sonra kapanmalı.
    // SAFETY: İmleç konumu.
    let _ = unsafe { SetCursorPos(far.0, far.1) };
    let left_at = Instant::now();
    let mut closed_ms = None;
    while left_at.elapsed() < Duration::from_millis(2000) {
        pump_for(10);
        if closed_ms.is_none() && !with(|n| n.open).unwrap_or(true) {
            closed_ms = Some(left_at.elapsed().as_secs_f64() * 1e3);
        }
    }
    run_case(
        Case {
            name: "kapandıktan sonra panel alanı",
            expect_notch: false,
            pt: (side_x, side_y),
        },
        &mut rows,
    );
    // 6) Titreme: hap kenarında 1 px ileri geri 20 kez → açma/kapama sayısı.
    let toggles_before = with(|n| n.toggles).unwrap_or(0);
    let edge_y = g.y + px(CLOSED.1) - 1;
    for i in 0..20 {
        let y = if i % 2 == 0 { edge_y } else { edge_y + 2 };
        // SAFETY: İmleç konumu.
        let _ = unsafe { SetCursorPos(cx, y) };
        pump_for(40);
    }
    // SAFETY: İmleç konumu.
    let _ = unsafe { SetCursorPos(far.0, far.1) };
    pump_for(1200);
    let jitter_toggles = with(|n| n.toggles).unwrap_or(0) - toggles_before;

    // SAFETY: İmleci geri koy.
    let _ = unsafe { SetCursorPos(saved.x, saved.y) };
    let _ = helper.kill();

    println!("## --hit {hit:?}");
    println!("| Durum | Beklenen | WindowFromPoint | Notch aldı | Hedef aldı | Sonuç |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for r in &rows {
        println!("{r}");
    }
    with(|n| {
        println!();
        println!("- hover ile açıldı: {opened}");
        let lat: Vec<String> = n
            .open_latency_ms
            .iter()
            .map(|m| format!("{m:.2}"))
            .collect();
        println!("- imleç girişinden açma komutuna (ms): {}", lat.join(", "));
        println!(
            "- imleç ayrıldıktan sonra kapanma komutu: {}",
            closed_ms.map_or("kapanmadı".into(), |m| format!("{m:.0} ms"))
        );
        println!("- kenarda 1 px titreme (20 hareket) sırasında aç/kapa sayısı: {jitter_toggles}");
        let mut r = n.region_us.clone();
        r.sort_by(f64::total_cmp);
        if let (Some(min), Some(max)) = (r.first(), r.last()) {
            println!(
                "- isabet alanı güncellemesi: {} kez, {:.0}–{:.0} µs",
                r.len(),
                min,
                max
            );
        }
    });
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--helper") {
        let n: Vec<i32> = args[1..5]
            .iter()
            .map(|a| a.parse().expect("sayı"))
            .collect();
        return run_helper(n[0], n[1], n[2], n[3]);
    }
    let mut hit = Hit::Region;
    let mut auto = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hit" => {
                hit = match it.next().map(String::as_str) {
                    Some("region") => Hit::Region,
                    Some("transparent") => Hit::Transparent,
                    Some("sensor") => Hit::Sensor,
                    _ => panic!("--hit region|transparent|sensor"),
                }
            }
            "--auto" => auto = true,
            "--diag" => {
                // SAFETY: Süreç çapında DPI ayarı.
                let _ = unsafe {
                    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                };
                let g = geometry()?;
                let n = create_notch(hit, &g)?;
                pump_for(300);
                let mut rc = RECT::default();
                // SAFETY: tanı sorguları
                unsafe {
                    let k = windows::Win32::Graphics::Gdi::GetWindowRgnBox(n.hwnd, &mut rc);
                    let mut wr = RECT::default();
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(n.hwnd, &mut wr);
                    eprintln!(
                        "region kind {k:?} box {rc:?} window {wr:?} geom x{} y{} w{} h{}",
                        g.x, g.y, g.w, g.h
                    );
                    for (dx, dy) in [(g.w / 2, 10), (g.w / 2, 30), (10, 10), (g.w / 2, 100)] {
                        let h = GetAncestor(
                            WindowFromPoint(POINT {
                                x: g.x + dx,
                                y: g.y + dy,
                            }),
                            GA_ROOT,
                        );
                        eprintln!("WFP(+{dx},+{dy}) = {:?} notch={:?}", h, n.hwnd);
                    }
                }
                return Ok(());
            }
            _ => panic!("bilinmeyen argüman {a}"),
        }
    }
    // SAFETY: Süreç çapında DPI ayarı.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if auto {
        return auto_test(hit);
    }
    let g = geometry()?;
    let n = create_notch(hit, &g)?;
    NOTCH.with(|c| *c.borrow_mut() = Some(n));
    eprintln!(
        "spike 03: --hit {hit:?}, PID {} (elle deneme; Ctrl+C ile çık)",
        std::process::id()
    );
    let mut msg = MSG::default();
    // SAFETY: Standart mesaj döngüsü; boşta yalnızca GetMessageW (polling yok).
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
