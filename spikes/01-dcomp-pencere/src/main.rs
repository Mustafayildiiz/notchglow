// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 01 — şeffaf topmost DirectComposition + Direct2D penceresi.
//!
//! Soru: Kapalı hap ↔ açık panel geçişini yaylı animasyonla çizen bir pencere, boşta
//! %0 CPU ile çalışabilir mi; kare üretiminin hangi yolu en ucuzu?
//!
//! Kare yolları (`--mode`):
//!   a  Her karede `DCompositionWaitForCompositorClock` bekle, D2D ile çiz, Present(0).
//!   b  Waitable swapchain: `MsgWaitForMultipleObjectsEx` ile gecikme nesnesini bekle,
//!      D2D ile çiz, Present(1).
//!   c  İçerik bir kez çizilir; yay `IDCompositionAnimation` kübik parçalarına
//!      çevrilip `IDCompositionRectangleClip` kenarlarına ve köşe yarıçapına verilir.
//!      Animasyonu compositor yürütür; uygulama hiç kare üretmez.
//!
//! Kullanım:
//!   spike-01-dcomp --mode a|b|c [--toggles N] [--interval-ms M]
//!                  [--st] [--trim] [--gpu default|min|max]
//!   --st    D3D11 cihazını tek iş parçacıklı oluştur (sürücü iş parçacıkları azalır mı?)
//!   --trim  Demo bitince working set'i boşalt (SetProcessWorkingSetSizeEx -1, -1)
//!   --gpu   Bağdaştırıcı: varsayılan, en az güç (iGPU) veya yüksek performans (dGPU)
//!   --after-trim N  Kırpmadan 2 s sonra N aç/kapa daha yap ve ilk kare gecikmesini ölç
//!   Pencereye tıklamak hapı açar/kapatır. `--toggles` otomatik aç/kapa sayısıdır;
//!   bitince istatistik yazılır ve süreç boşta bekler (ölçüm için).

use std::cell::RefCell;
use std::time::Instant;

use ng_anim::{Spring, SpringParams};
use windows::Win32::Foundation::{
    HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1DeviceContext, ID2D1Factory1, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_SINGLETHREADED, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, DCompositionWaitForCompositorClock, IDCompositionDevice,
    IDCompositionRectangleClip, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE,
    DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIFactory6,
    IDXGISurface, IDXGISwapChain1, IDXGISwapChain2,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx,
};
use windows::Win32::System::Threading::{GetCurrentProcess, INFINITE};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, IDC_ARROW, KillTimer,
    LoadCursorW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostQuitMessage, QS_ALLINPUT, RegisterClassW, SW_SHOWNOACTIVATE, SetTimer, ShowWindow,
    TranslateMessage, WM_DESTROY, WM_LBUTTONDOWN, WM_QUIT, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Interface, PCWSTR, Result, w};

// Yüzen Ada ölçüleri (DIP). Kaynak: Figma Şekil koleksiyonu (kapalı 190×34, açık
// 420×168, üst boşluk 14). Açık köşe yarıçapı spike için 28 varsayıldı.
const CLOSED: (f64, f64, f64) = (190.0, 34.0, 17.0);
const OPEN: (f64, f64, f64) = (420.0, 168.0, 28.0);
const TOP_GAP: f64 = 14.0;
const POS_EPS: f64 = 0.25; // DIP
const VEL_EPS: f64 = 2.0; // DIP/s
const DEMO_TIMER: usize = 1;
const AFTER_TRIM_TIMER: usize = 10;

#[derive(Clone, Copy, Debug, Default)]
struct Opts {
    single_thread: bool,
    trim: bool,
    gpu: Option<DXGI_GPU_PREFERENCE>,
    after_trim: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    A,
    B,
    C,
}

struct Springs {
    w: Spring,
    h: Spring,
    r: Spring,
}

impl Springs {
    fn new() -> Self {
        let p = SpringParams::DEFAULT;
        Self {
            w: Spring::new(p, CLOSED.0, CLOSED.0),
            h: Spring::new(p, CLOSED.1, CLOSED.1),
            r: Spring::new(p, CLOSED.2, CLOSED.2),
        }
    }
    fn set_target(&mut self, t: (f64, f64, f64)) {
        self.w.set_target(t.0);
        self.h.set_target(t.1);
        self.r.set_target(t.2);
    }
    fn advance(&mut self, dt: f64) {
        self.w.advance(dt);
        self.h.advance(dt);
        self.r.advance(dt);
    }
    fn settled(&self) -> bool {
        [&self.w, &self.h, &self.r]
            .iter()
            .all(|s| s.is_settled(POS_EPS, VEL_EPS))
    }
}

#[derive(Default)]
struct Stats {
    frames: u64,
    dts: Vec<f64>,
    animations: u32,
}

struct App {
    mode: Mode,
    scale: f64,
    win_w: f64, // DIP
    swap: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    clip: IDCompositionRectangleClip,
    waitable: HANDLE,
    springs: Springs,
    open: bool,
    animating: bool,
    last_frame: Option<Instant>,
    anim_anchor: Instant, // mod C: animasyonun commit anı
    stats: Stats,
    toggles_left: u32,
    opts: Opts,
    adapter_name: String,
    toggled_at: Option<Instant>,
    first_frame_ms: Vec<f64>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    // D2D premultiplied hedefte düz renk fırçası alfa ile kendisi çarpar.
    D2D1_COLOR_F { r, g, b, a }
}

impl App {
    fn toggle(&mut self) -> Result<()> {
        self.toggled_at = Some(Instant::now());
        self.open = !self.open;
        self.stats.animations += 1;
        let target = if self.open { OPEN } else { CLOSED };
        match self.mode {
            Mode::A | Mode::B => {
                self.springs.set_target(target);
                self.animating = true;
                self.last_frame = None;
            }
            Mode::C => {
                // Compositor'daki animasyonun şu anki durumunu yaylardan hesapla.
                let el = self.anim_anchor.elapsed().as_secs_f64();
                self.springs.advance(el - self.springs.w.elapsed());
                self.springs.set_target(target);
                self.anim_anchor = Instant::now();
                self.commit_clip_animation()?;
            }
        }
        Ok(())
    }

    /// Mod A/B: tek kare çiz.
    fn render(&mut self) -> Result<()> {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        if self.last_frame.is_some() {
            self.stats.dts.push(dt);
        }
        self.last_frame = Some(now);
        self.springs.advance(dt);
        let (w, h, r) = (
            self.springs.w.value(),
            self.springs.h.value(),
            self.springs.r.value(),
        );
        let left = (self.win_w - w) / 2.0;
        // SAFETY: D2D bağlamı ve swapchain bu iş parçacığına aittir; BeginDraw/EndDraw
        // eşlenir.
        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: left as f32,
                    top: 0.0,
                    right: (left + w) as f32,
                    bottom: h as f32,
                },
                radiusX: r as f32,
                radiusY: r as f32,
            };
            self.ctx.FillRoundedRectangle(&rr, &self.brush);
            self.ctx.EndDraw(None, None)?;
            let sync = if self.mode == Mode::A { 0 } else { 1 };
            self.swap.Present(sync, DXGI_PRESENT(0)).ok()?;
        }
        if let Some(t) = self.toggled_at.take() {
            self.first_frame_ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        self.stats.frames += 1;
        if self.springs.settled() {
            self.animating = false;
        }
        Ok(())
    }

    /// Mod C: yaylardan kübik parçalar üretip clip özelliklerine bağla ve commit et.
    fn commit_clip_animation(&mut self) -> Result<()> {
        let s = self.scale;
        let ww = self.win_w;
        let step = 1.0 / 60.0;
        // (yay, dönüşüm a + b·değer) → clip özelliği (piksel)
        let w_segs = self.springs.w.cubic_segments(step, POS_EPS, VEL_EPS);
        let h_segs = self.springs.h.cubic_segments(step, POS_EPS, VEL_EPS);
        let r_segs = self.springs.r.cubic_segments(step, POS_EPS, VEL_EPS);
        // SAFETY: DComp nesneleri bu iş parçacığında oluşturuldu; animasyon nesneleri
        // clip'e bağlandıktan sonra commit edilir.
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
            let (tw, th, tr) = (
                self.springs.w.target(),
                self.springs.h.target(),
                self.springs.r.target(),
            );
            // left = (ww - w)/2 · s ; right = (ww + w)/2 · s
            let left = build(&w_segs, ww / 2.0 * s, -0.5 * s, tw)?;
            let right = build(&w_segs, ww / 2.0 * s, 0.5 * s, tw)?;
            let bottom = build(&h_segs, 0.0, s, th)?;
            let radius = build(&r_segs, 0.0, s, tr)?;
            self.clip.SetLeft(&left)?;
            self.clip.SetRight(&right)?;
            self.clip.SetTop2(0.0)?;
            self.clip.SetBottom(&bottom)?;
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

    fn print_stats(&self) {
        let st = &self.stats;
        eprintln!("--- mod {:?} ---", self.mode);
        eprintln!("animasyon sayısı: {}", st.animations);
        if !self.first_frame_ms.is_empty() {
            let v: Vec<String> = self
                .first_frame_ms
                .iter()
                .map(|m| format!("{m:.2}"))
                .collect();
            eprintln!("tetikten ilk kareye (ms): {}", v.join(", "));
        }
        eprintln!("uygulamanın ürettiği kare: {}", st.frames);
        if st.dts.is_empty() {
            eprintln!("(kare aralığı yok: animasyonu compositor yürüttü)");
            return;
        }
        let mut d = st.dts.clone();
        d.sort_by(f64::total_cmp);
        let med = d[d.len() / 2];
        let max = *d.last().unwrap_or(&0.0);
        let late = d.iter().filter(|&&x| x > med * 1.5).count();
        eprintln!(
            "kare aralığı: medyan {:.2} ms ({:.0} Hz), en büyük {:.2} ms, geç kare (>1,5× medyan) {} / {}",
            med * 1e3,
            1.0 / med,
            max * 1e3,
            late,
            d.len()
        );
    }
}

fn create(hwnd: HWND, mode: Mode, opts: Opts, scale: f64, win_w: f64, win_h: f64) -> Result<App> {
    let px_w = (win_w * scale).round() as u32;
    let px_h = (win_h * scale).round() as u32;
    // SAFETY: Bütün COM nesneleri bu iş parçacığında oluşturulur ve App içinde yaşar.
    unsafe {
        let adapter: Option<IDXGIAdapter> = match opts.gpu {
            Some(pref) => {
                let f6: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
                Some(f6.EnumAdapterByGpuPreference(0, pref)?)
            }
            None => None,
        };
        let mut flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        if opts.single_thread {
            flags |= D3D11_CREATE_DEVICE_SINGLETHREADED;
        }
        let mut d3d: Option<ID3D11Device> = None;
        D3D11CreateDevice(
            adapter.as_ref(),
            if adapter.is_some() {
                D3D_DRIVER_TYPE_UNKNOWN
            } else {
                D3D_DRIVER_TYPE_HARDWARE
            },
            Default::default(),
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )?;
        let d3d = d3d.expect("D3D11 cihazı");
        let dxgi: IDXGIDevice = d3d.cast()?;
        let used = dxgi.GetAdapter()?;
        let ad = used.GetDesc()?;
        let n = ad
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(ad.Description.len());
        let adapter_name = String::from_utf16_lossy(&ad.Description[..n]);
        let factory: IDXGIFactory2 = used.GetParent()?;
        let flags = if mode == Mode::B {
            DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32
        } else {
            0
        };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: px_w,
            Height: px_h,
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
            Flags: flags,
            ..Default::default()
        };
        let swap = factory.CreateSwapChainForComposition(&d3d, &desc, None)?;
        let waitable = if mode == Mode::B {
            let s2: IDXGISwapChain2 = swap.cast()?;
            s2.SetMaximumFrameLatency(1)?;
            s2.GetFrameLatencyWaitableObject()
        } else {
            HANDLE::default()
        };

        let d2f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let d2dev = d2f.CreateDevice(&dxgi)?;
        let ctx = d2dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let dpi = (96.0 * scale) as f32;
        let surface: IDXGISurface = swap.GetBuffer(0)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let bitmap = ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
        ctx.SetTarget(&bitmap);
        ctx.SetDpi(dpi, dpi);
        let brush = ctx.CreateSolidColorBrush(&color(0.06, 0.06, 0.08, 0.92), None)?;

        let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
        let visual = dcomp.CreateVisual()?;
        visual.SetContent(&swap)?;
        let clip = dcomp.CreateRectangleClip()?;
        target.SetRoot(&visual)?;

        let mut app = App {
            mode,
            scale,
            win_w,
            swap,
            ctx,
            brush,
            dcomp,
            _target: target,
            _visual: visual,
            clip,
            waitable,
            springs: Springs::new(),
            open: false,
            animating: false,
            last_frame: None,
            anim_anchor: Instant::now(),
            stats: Stats::default(),
            toggles_left: 0,
            opts,
            adapter_name,
            toggled_at: None,
            first_frame_ms: Vec::new(),
        };

        if mode == Mode::C {
            // İçerik bir kez: açık boyutta düz dolgu. Şekli clip verir.
            app.ctx.BeginDraw();
            app.ctx.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
            app.ctx.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: win_w as f32,
                    bottom: win_h as f32,
                },
                &app.brush,
            );
            app.ctx.EndDraw(None, None)?;
            app.swap.Present(1, DXGI_PRESENT(0)).ok()?;
            app._visual.SetClip(&app.clip)?;
            app.commit_clip_animation()?; // kapalı hâlde, hareketsiz başlangıç
        } else {
            app.dcomp.Commit()?;
            app.animating = true; // ilk kareyi çiz
        }
        Ok(app)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            with_app(|a| a.toggle().expect("toggle"));
            LRESULT(0)
        }
        WM_TIMER if wp.0 == DEMO_TIMER => {
            let done = with_app(|a| {
                a.toggle().expect("toggle");
                a.toggles_left = a.toggles_left.saturating_sub(1);
                a.toggles_left == 0
            });
            if done == Some(true) {
                // SAFETY: Bu pencerenin zamanlayıcısı.
                let _ = unsafe { KillTimer(Some(hwnd), DEMO_TIMER) };
                // Son animasyonun bitmesine izin ver, sonra istatistik.
                // SAFETY: Bu pencerenin zamanlayıcısı.
                unsafe { SetTimer(Some(hwnd), DEMO_TIMER + 1, 1500, None) };
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == DEMO_TIMER + 1 => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), DEMO_TIMER + 1) };
            let trim = with_app(|a| {
                a.print_stats();
                a.opts.trim
            });
            if trim == Some(true) {
                // SAFETY: Kendi sürecimizin working set'ini boşaltır (-1, -1 belgelenmiş
                // "kırp" anlamına gelir).
                let _ = unsafe {
                    SetProcessWorkingSetSizeEx(
                        GetCurrentProcess(),
                        usize::MAX,
                        usize::MAX,
                        SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
                    )
                };
                eprintln!("working set kırpıldı");
                let n = with_app(|a| a.opts.after_trim).unwrap_or(0);
                if n > 0 {
                    with_app(|a| {
                        a.toggles_left = n;
                        a.stats = Stats::default();
                        a.first_frame_ms.clear();
                    });
                    // SAFETY: Bu pencerenin zamanlayıcısı.
                    unsafe { SetTimer(Some(hwnd), AFTER_TRIM_TIMER, 2000, None) };
                    return LRESULT(0);
                }
            }
            eprintln!("demo bitti; süreç şimdi boşta (ölçüm için hazır). Çıkmak için Ctrl+C.");
            LRESULT(0)
        }
        WM_TIMER if wp.0 == AFTER_TRIM_TIMER => {
            // SAFETY: Bu pencerenin zamanlayıcısı.
            let _ = unsafe { KillTimer(Some(hwnd), AFTER_TRIM_TIMER) };
            with_app(|a| a.opts.trim = false); // ikinci turda tekrar kırpma
            eprintln!("kırpma sonrası tur başlıyor");
            // SAFETY: Bu pencerenin zamanlayıcısı.
            unsafe { SetTimer(Some(hwnd), DEMO_TIMER, 800, None) };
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

fn parse_args() -> (Mode, u32, u32, Opts) {
    let mut opts = Opts::default();
    let mut mode = Mode::A;
    let mut toggles = 0;
    let mut interval = 1000;
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        match k.as_str() {
            "--st" => {
                opts.single_thread = true;
                continue;
            }
            "--trim" => {
                opts.trim = true;
                continue;
            }
            _ => {}
        }
        let v = it.next().unwrap_or_default();
        match k.as_str() {
            "--gpu" => {
                opts.gpu = match v.as_str() {
                    "min" => Some(DXGI_GPU_PREFERENCE_MINIMUM_POWER),
                    "max" => Some(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE),
                    _ => None,
                }
            }
            "--mode" => {
                mode = match v.as_str() {
                    "a" => Mode::A,
                    "b" => Mode::B,
                    "c" => Mode::C,
                    _ => panic!("--mode a|b|c"),
                }
            }
            "--toggles" => toggles = v.parse().expect("--toggles N"),
            "--after-trim" => opts.after_trim = v.parse().expect("--after-trim N"),
            "--interval-ms" => interval = v.parse().expect("--interval-ms M"),
            _ => panic!("bilinmeyen argüman {k}"),
        }
    }
    (mode, toggles, interval, opts)
}

/// Animasyon sürerken mesajları boşalt, kare bekle ve çiz. Bitince false döner.
fn pump_animation(msg: &mut MSG) -> Option<i32> {
    // SAFETY: Standart mesaj işleme; `msg` yerel.
    unsafe {
        while PeekMessageW(msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return Some(msg.wParam.0 as i32);
            }
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
    let Some((mode, waitable)) = with_app(|a| (a.mode, a.waitable)) else {
        return None;
    };
    let ready = match mode {
        // SAFETY: Tanıtıcı yok; yalnızca compositor saatini bekler.
        Mode::A => {
            (unsafe { DCompositionWaitForCompositorClock(None, INFINITE) }) == WAIT_OBJECT_0.0
        }
        // SAFETY: Gecikme nesnesi swapchain'e aittir ve App ile yaşar.
        Mode::B => {
            (unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(&[waitable]),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            }) == WAIT_OBJECT_0
        }
        Mode::C => false,
    };
    if ready {
        with_app(|a| a.render().expect("render"));
    }
    None
}

fn main() -> Result<()> {
    let (mode, toggles, interval, opts) = parse_args();
    // SAFETY: Tek iş parçacıklı spike; Win32 çağrıları belgelendiği gibi kullanılır.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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
        let (win_w, win_h) = (OPEN.0, OPEN.1);
        let px_w = (win_w * scale).round() as i32;
        let px_h = (win_h * scale).round() as i32;
        let x = left + (right - left - px_w) / 2;
        let y = top + (TOP_GAP * scale).round() as i32;

        let hinst = GetModuleHandleW(None)?;
        let class = w!("NotchGlow.Spike01");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            px_w,
            px_h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        let app = create(hwnd, mode, opts, scale, win_w, win_h)?;
        eprintln!("bağdaştırıcı: {} | seçenekler: {opts:?}", app.adapter_name);
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        eprintln!(
            "spike 01: mod {mode:?}, ölçek {scale:.2}, pencere {px_w}×{px_h} px, PID {}",
            std::process::id()
        );
        if toggles > 0 {
            with_app(|a| a.toggles_left = toggles);
            SetTimer(Some(hwnd), DEMO_TIMER, interval, None);
        }

        let mut msg = MSG::default();
        loop {
            let animating = with_app(|a| a.animating).unwrap_or(false);
            if animating {
                if let Some(code) = pump_animation(&mut msg) {
                    std::process::exit(code);
                }
                continue;
            }
            // Boşta: yalnızca mesaj bekle (CPU %0).
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    with_app(|a| a.print_stats());
    Ok(())
}
