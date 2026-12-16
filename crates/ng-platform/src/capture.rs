// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ekran görüntüsü yakalama (GDI `BitBlt` + WIC PNG + bölge seçimi; `X-10`).

use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACKNESS, BeginPaint, BitBlt, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint, FF_SWISS, FW_SEMIBOLD, GetDC,
    GetDIBits, HBITMAP, HBRUSH, HDC, HFONT, HPEN, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, PatBlt, ReleaseDC, RoundRect, SRCCOPY, SelectObject, SetBkMode, SetDIBitsToDevice,
    SetTextColor, TRANSPARENT, UpdateWindow, WHITENESS,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Screenshots, FOLDERID_Videos, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CURSOR_SHOWING, CURSORINFO, CreateWindowExW, DI_NORMAL, DefWindowProcW,
    DestroyWindow, DispatchMessageW, DrawIconEx, GWLP_USERDATA, GetCursorInfo, GetCursorPos,
    GetIconInfo, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HCURSOR,
    ICONINFO, IDC_CROSS, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    WM_CAPTURECHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::PCWSTR;

use crate::clipboard::encode_bgra_to_png_with_limit;
use crate::geom::RectPx;
use crate::guard::guarded;
use crate::wide::wide;
use crate::window::Hwnd;

/// Ekran görüntüsü PNG üst sınırı (64 MB; büyük yüksek DPI ekranlar için).
pub(crate) const MAX_CAPTURE_PNG_BYTES: usize = 64 * 1024 * 1024;
/// Bölge seçim penceresi en küçük onay boyutu (piksel).
const MIN_REGION_PX: i32 = 4;
/// Video kaydı için en küçük bölge boyutu (piksel).
const MIN_RECORD_REGION_PX: i32 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    /// Üstten aşağı `32bpp BGRA` piksel tamponu.
    pub bgra: Vec<u8>,
}

/// Windows'un Ekran Görüntüleri klasörünü döner (`FOLDERID_Screenshots`, yedeği `Pictures\Screenshots`).
pub fn screenshots_dir() -> Option<PathBuf> {
    // SAFETY: Bilinen klasör GUID'i ve yerel çıkış göstericisi; başarılıysa `CoTaskMemFree` ile bırakılır.
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Screenshots, KNOWN_FOLDER_FLAG(0), None)
            .ok()
            .and_then(|pwstr| {
                let s = pwstr.to_string().ok();
                CoTaskMemFree(Some(pwstr.0.cast()));
                s.filter(|p| !p.is_empty()).map(PathBuf::from)
            })
    };
    known.or_else(|| {
        std::env::var_os("USERPROFILE")
            .map(|home| PathBuf::from(home).join("Pictures").join("Screenshots"))
    })
}

/// Video kayıtlarının kaydedileceği klasörü döner (`Videos\Captures`).
pub fn videos_dir() -> Option<PathBuf> {
    // SAFETY: Bilinen klasör GUID'i ve yerel çıkış göstericisi; başarılıysa `CoTaskMemFree` ile bırakılır.
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Videos, KNOWN_FOLDER_FLAG(0), None)
            .ok()
            .and_then(|pwstr| {
                let s = pwstr.to_string().ok();
                CoTaskMemFree(Some(pwstr.0.cast()));
                s.filter(|p| !p.is_empty())
                    .map(|p| PathBuf::from(p).join("Captures"))
            })
    };
    known.or_else(|| {
        std::env::var_os("USERPROFILE")
            .map(|home| PathBuf::from(home).join("Videos").join("Captures"))
    })
}

/// Verilen ekran dikdörtgenini (piksel) yakalar (`X-10`).
pub fn capture_rect(rect: RectPx, include_cursor: bool) -> Option<CapturedImage> {
    let w = rect.width();
    let h = rect.height();
    if w <= 0 || h <= 0 {
        return None;
    }

    // SAFETY: Masaüstü DC ve bellek DC/bitmap'i çağrı sonunda eksiksiz serbest bırakılır;
    // tampon boyutları `w * h * 4` olarak ayrılır ve taşmaya karşı denetlenir.
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let bmp = if mem_dc.is_invalid() {
            HBITMAP::default()
        } else {
            CreateCompatibleBitmap(screen_dc, w, h)
        };
        if mem_dc.is_invalid() || bmp.is_invalid() {
            if !bmp.is_invalid() {
                let _ = DeleteObject(bmp.into());
            }
            if !mem_dc.is_invalid() {
                let _ = DeleteDC(mem_dc);
            }
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }

        let old = SelectObject(mem_dc, bmp.into());
        let ok = BitBlt(
            mem_dc,
            0,
            0,
            w,
            h,
            Some(screen_dc),
            rect.left,
            rect.top,
            SRCCOPY,
        )
        .is_ok();
        if ok && include_cursor {
            draw_cursor_onto(mem_dc, rect);
        }

        let out = if ok {
            read_bitmap_bgra(mem_dc, bmp, w as u32, h as u32)
        } else {
            None
        };

        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        out
    }
}

/// İmlecin bulunduğu monitörün piksel dikdörtgenini döner.
pub fn cursor_monitor_rect() -> Option<RectPx> {
    let mut pt = POINT::default();
    // SAFETY: `pt` yereldir ve yalnızca okunur.
    let has_pt = unsafe { GetCursorPos(&mut pt) }.is_ok();
    let mons = crate::monitor::all();
    let mon = if has_pt {
        mons.into_iter()
            .find(|m| {
                pt.x >= m.rect.left
                    && pt.x < m.rect.right
                    && pt.y >= m.rect.top
                    && pt.y < m.rect.bottom
            })
            .or_else(crate::monitor::primary)
    } else {
        crate::monitor::primary()
    }?;
    Some(mon.rect)
}

/// İmlecin bulunduğu monitörün tamamını yakalar (`X-10`).
pub fn capture_screen_at_cursor(include_cursor: bool) -> Option<CapturedImage> {
    let rect = cursor_monitor_rect()?;
    capture_rect(rect, include_cursor)
}

/// Ön plandaki pencereyi (tanıtıcısı ve DWM genişletilmiş çerçevesiyle) döner;
/// yalnızca video kaydına uygun görünür/yeterli boyuttaki pencereler kabul edilir.
pub fn foreground_window_target() -> Option<(Hwnd, RectPx)> {
    crate::shell::foreground()
        .filter(|f| {
            !f.ignorable
                && f.rect.width() >= MIN_RECORD_REGION_PX
                && f.rect.height() >= MIN_RECORD_REGION_PX
        })
        .map(|f| (f.hwnd, f.rect))
}

/// Ön plandaki pencereyi (DWM genişletilmiş çerçevesiyle) dikdörtgen olarak döner; yoksa etkin monitörü döner.
pub fn foreground_window_rect() -> Option<RectPx> {
    foreground_window_target()
        .map(|(_, r)| r)
        .or_else(cursor_monitor_rect)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowState {
    Visible(RectPx),
    Hidden,
    Closed,
}

/// Canlı video kaydı sırasında takip edilen pencerenin anlık görünürlük ve çerçeve durumunu sorgular.
pub(crate) fn window_frame_state(hwnd: Hwnd) -> WindowState {
    let raw = HWND(hwnd.raw() as *mut _);
    // SAFETY: `raw` geçersizse erken dönülür; tüm çıkış yapıları yereldir.
    unsafe {
        if raw.is_invalid() || !IsWindow(Some(raw)).as_bool() {
            return WindowState::Closed;
        }
        if IsIconic(raw).as_bool() || !IsWindowVisible(raw).as_bool() {
            return WindowState::Hidden;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            raw,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return WindowState::Hidden;
        }
        let mut r = RECT::default();
        let has_rect = DwmGetWindowAttribute(
            raw,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::from_mut(&mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .is_ok()
            || GetWindowRect(raw, &mut r).is_ok();
        if !has_rect {
            return WindowState::Hidden;
        }
        let rect = RectPx::new(r.left, r.top, r.right, r.bottom);
        if rect.width() < MIN_RECORD_REGION_PX || rect.height() < MIN_RECORD_REGION_PX {
            WindowState::Hidden
        } else {
            WindowState::Visible(rect)
        }
    }
}

/// Ön plandaki pencereyi (DWM genişletilmiş çerçevesiyle) yakalar; yoksa etkin ekranı yakalar.
pub fn capture_foreground_window(include_cursor: bool) -> Option<CapturedImage> {
    let Some(fg) = crate::shell::foreground()
        .filter(|f| !f.ignorable && f.rect.width() > 0 && f.rect.height() > 0)
    else {
        return capture_screen_at_cursor(include_cursor);
    };
    capture_rect(fg.rect, include_cursor)
}

/// Kullanıcıdan sanal ekran üzerinde dikdörtgen bölge seçmesini ister ve seçili alanı döner.
/// `Esc` veya sağ tık ile iptalde `None`.
pub fn select_region_and_capture(include_cursor: bool) -> Option<CapturedImage> {
    // SAFETY: Salt okunur sistem metrikleri.
    let vrect = unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        RectPx::new(left, top, left + vw, top + vh)
    };
    let shot = capture_rect(vrect, include_cursor)?;
    let dim_bgra = dim_pixels(&shot.bgra);

    let mut state = RegionState::new(&shot, &dim_bgra, false)?;
    run_region_overlay(vrect, &mut state);
    state.finish_crop(&shot)
}

/// Video kaydı için kullanıcıdan bölge (veya `Enter` ile etkin monitör) dikdörtgenini alır.
/// `Esc` veya sağ tık ile iptalde `None`.
pub fn select_region_rect() -> Option<RectPx> {
    // SAFETY: Salt okunur sistem metrikleri.
    let vrect = unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        RectPx::new(left, top, left + vw, top + vh)
    };
    let shot = capture_rect(vrect, false)?;
    let dim_bgra = dim_pixels(&shot.bgra);

    let mut state = RegionState::new(&shot, &dim_bgra, true)?;
    run_region_overlay(vrect, &mut state);
    if state.accepted_screen {
        return cursor_monitor_rect();
    }
    let (x, y, w, h) = state.accepted?;
    if w < MIN_RECORD_REGION_PX || h < MIN_RECORD_REGION_PX {
        return None;
    }
    Some(RectPx::new(
        vrect.left + x,
        vrect.top + y,
        vrect.left + x + w,
        vrect.top + y + h,
    ))
}

/// `32bpp BGRA` piksel tamponunu PNG'ye kodlar.
pub fn encode_bgra_to_png(img: &CapturedImage) -> Option<Vec<u8>> {
    encode_bgra_to_png_with_limit(img.width, img.height, &img.bgra, MAX_CAPTURE_PNG_BYTES)
}

/// Verilen üstten aşağı `32bpp BGRA` tampondan alt dikdörtgeni keser (`(x, y, w, h)`).
pub fn crop_bgra(
    src_w: u32,
    src_h: u32,
    bgra: &[u8],
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    if x.checked_add(w)? > src_w || y.checked_add(h)? > src_h {
        return None;
    }
    let src_stride = (src_w as usize).checked_mul(4)?;
    let dst_stride = (w as usize).checked_mul(4)?;
    let need_src = src_stride.checked_mul(src_h as usize)?;
    if bgra.len() < need_src {
        return None;
    }
    let mut out = vec![0u8; dst_stride.checked_mul(h as usize)?];
    for row in 0..h as usize {
        let s_off = (y as usize + row) * src_stride + (x as usize) * 4;
        let d_off = row * dst_stride;
        out[d_off..d_off + dst_stride].copy_from_slice(&bgra[s_off..s_off + dst_stride]);
    }
    Some(out)
}

fn dim_pixels(bgra: &[u8]) -> Vec<u8> {
    let mut out = bgra.to_vec();
    for px in out.chunks_exact_mut(4) {
        px[0] /= 2;
        px[1] /= 2;
        px[2] /= 2;
        px[3] = 0xFF;
    }
    out
}

/// # Safety
/// `mem_dc` geçerli bir bellek bağlamı olmalıdır.
pub(crate) unsafe fn draw_cursor_onto(mem_dc: HDC, rect: RectPx) {
    let mut ci = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `ci` yerel ve `cbSize` doğru başlatılmıştır.
    if unsafe { GetCursorInfo(&mut ci) }.is_err()
        || (ci.flags.0 & CURSOR_SHOWING.0) == 0
        || ci.hCursor.is_invalid()
    {
        return;
    }
    let mut ii = ICONINFO::default();
    // SAFETY: `GetIconInfo` başarılı olursa oluşturduğu maske/renk bitmap'leri aşağıda silinir.
    unsafe {
        if GetIconInfo(ci.hCursor.into(), &mut ii).is_ok() {
            let x = ci.ptScreenPos.x - rect.left - ii.xHotspot as i32;
            let y = ci.ptScreenPos.y - rect.top - ii.yHotspot as i32;
            let _ = DrawIconEx(mem_dc, x, y, ci.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
            if !ii.hbmMask.is_invalid() {
                let _ = DeleteObject(ii.hbmMask.into());
            }
            if !ii.hbmColor.is_invalid() {
                let _ = DeleteObject(ii.hbmColor.into());
            }
        }
    }
}

/// Ölçeklenmiş pencere kaydında imleci kaynak `src` içindeyse hedef `dst` dikdörtgenine orantılı çizer.
///
/// # Safety
/// `mem_dc` geçerli bir bellek bağlamı olmalıdır.
pub(crate) unsafe fn draw_cursor_mapped(mem_dc: HDC, src: RectPx, dst: RectPx) {
    let sw = src.width();
    let sh = src.height();
    let dw = dst.width();
    let dh = dst.height();
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
        return;
    }
    let mut ci = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `ci` yerel ve `cbSize` doğru başlatılmıştır.
    if unsafe { GetCursorInfo(&mut ci) }.is_err()
        || (ci.flags.0 & CURSOR_SHOWING.0) == 0
        || ci.hCursor.is_invalid()
    {
        return;
    }
    if ci.ptScreenPos.x < src.left
        || ci.ptScreenPos.x >= src.right
        || ci.ptScreenPos.y < src.top
        || ci.ptScreenPos.y >= src.bottom
    {
        return;
    }
    let mut ii = ICONINFO::default();
    // SAFETY: `GetIconInfo` başarılı olursa oluşturduğu maske/renk bitmap'leri aşağıda silinir.
    unsafe {
        if GetIconInfo(ci.hCursor.into(), &mut ii).is_ok() {
            let rx = i64::from(ci.ptScreenPos.x - src.left) * i64::from(dw) / i64::from(sw);
            let ry = i64::from(ci.ptScreenPos.y - src.top) * i64::from(dh) / i64::from(sh);
            let x = dst.left + rx as i32 - ii.xHotspot as i32;
            let y = dst.top + ry as i32 - ii.yHotspot as i32;
            let _ = DrawIconEx(mem_dc, x, y, ci.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
            if !ii.hbmMask.is_invalid() {
                let _ = DeleteObject(ii.hbmMask.into());
            }
            if !ii.hbmColor.is_invalid() {
                let _ = DeleteObject(ii.hbmColor.into());
            }
        }
    }
}

pub(crate) fn top_down_bmi(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negatif yükseklik üstten aşağı tarama sırasını ister.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// # Safety
/// `mem_dc` ve `bmp`, `w × h` boyutunda uyumlu ve geçerli olmalıdır.
unsafe fn read_bitmap_bgra(mem_dc: HDC, bmp: HBITMAP, w: u32, h: u32) -> Option<CapturedImage> {
    let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut bgra = vec![0u8; len];
    let mut bmi = top_down_bmi(i32::try_from(w).ok()?, i32::try_from(h).ok()?);
    // SAFETY: `bmp` `SelectObject` dışında kalmalı ya da bellek bağlamıyla uyumlu olmalı;
    // `bgra` tam olarak `w * h * 4` bayt uzunluğundadır.
    let scan = unsafe {
        GetDIBits(
            mem_dc,
            bmp,
            0,
            h,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if scan == 0 {
        return None;
    }
    // GDI ekran yakalamada alfa baytı 0 bırakılabilir; opak `0xFF` yapılır.
    for px in bgra.chunks_exact_mut(4) {
        px[3] = 0xFF;
    }
    Some(CapturedImage {
        width: w,
        height: h,
        bgra,
    })
}

struct DibLayer {
    dc: HDC,
    bmp: HBITMAP,
    old: windows::Win32::Graphics::Gdi::HGDIOBJ,
}

impl DibLayer {
    /// # Safety
    /// `screen_dc` geçerli olmalıdır.
    unsafe fn from_bgra(screen_dc: HDC, w: i32, h: i32, bgra: Option<&[u8]>) -> Option<Self> {
        // SAFETY: DC ve bitmap ömürleri `Drop` ile eşlenir.
        unsafe {
            let dc = CreateCompatibleDC(Some(screen_dc));
            if dc.is_invalid() {
                return None;
            }
            let bmp = CreateCompatibleBitmap(screen_dc, w, h);
            if bmp.is_invalid() {
                let _ = DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp.into());
            if let Some(pixels) = bgra {
                let bmi = top_down_bmi(w, h);
                SetDIBitsToDevice(
                    dc,
                    0,
                    0,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    pixels.as_ptr().cast(),
                    &bmi,
                    DIB_RGB_COLORS,
                );
            }
            Some(Self { dc, bmp, old })
        }
    }
}

impl Drop for DibLayer {
    fn drop(&mut self) {
        // SAFETY: Nesneler `from_bgra`'da bu struct için oluşturuldu.
        unsafe {
            let _ = SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct RegionState {
    w: i32,
    h: i32,
    bright: DibLayer,
    dim: DibLayer,
    back: DibLayer,
    cursor: HCURSOR,
    pill_brush: HBRUSH,
    pill_pen: HPEN,
    pill_font: HFONT,
    dragging: bool,
    start: (i32, i32),
    curr: (i32, i32),
    accepted: Option<(i32, i32, i32, i32)>,
    allow_enter: bool,
    accepted_screen: bool,
}

impl Drop for RegionState {
    fn drop(&mut self) {
        // SAFETY: Yalnızca `RegionState::new` içinde tahsis edilen GDI nesneleri bırakılır;
        // `cursor` paylaşılan sistem imleci olduğundan silinmez.
        unsafe {
            if !self.pill_font.is_invalid() {
                let _ = DeleteObject(self.pill_font.into());
            }
            if !self.pill_pen.is_invalid() {
                let _ = DeleteObject(self.pill_pen.into());
            }
            if !self.pill_brush.is_invalid() {
                let _ = DeleteObject(self.pill_brush.into());
            }
        }
    }
}

impl RegionState {
    fn new(shot: &CapturedImage, dim_bgra: &[u8], allow_enter: bool) -> Option<Self> {
        let w = i32::try_from(shot.width).ok()?;
        let h = i32::try_from(shot.height).ok()?;
        let font_name = wide("Segoe UI");
        // SAFETY: Masaüstü DC üstünden uyumlu katmanlar ve seçim overlay GDI kaynakları oluşturulur.
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return None;
            }
            let bright = DibLayer::from_bgra(screen_dc, w, h, Some(&shot.bgra));
            let dim = DibLayer::from_bgra(screen_dc, w, h, Some(dim_bgra));
            let back = DibLayer::from_bgra(screen_dc, w, h, None);
            let _ = ReleaseDC(None, screen_dc);
            let cursor = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
            let pill_brush = CreateSolidBrush(COLORREF(0x0018_1414));
            let pill_pen = CreatePen(PS_SOLID, 1, COLORREF(0x0066_605E));
            let pill_font = CreateFontW(
                -14,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                PCWSTR(font_name.as_ptr()),
            );
            Some(Self {
                w,
                h,
                bright: bright?,
                dim: dim?,
                back: back?,
                cursor,
                pill_brush,
                pill_pen,
                pill_font,
                dragging: false,
                start: (0, 0),
                curr: (0, 0),
                accepted: None,
                allow_enter,
                accepted_screen: false,
            })
        }
    }

    fn current_rect(&self) -> Option<(i32, i32, i32, i32)> {
        if !self.dragging {
            return None;
        }
        let x0 = self.start.0.min(self.curr.0).clamp(0, self.w);
        let y0 = self.start.1.min(self.curr.1).clamp(0, self.h);
        let x1 = self.start.0.max(self.curr.0).clamp(0, self.w);
        let y1 = self.start.1.max(self.curr.1).clamp(0, self.h);
        let rw = x1 - x0;
        let rh = y1 - y0;
        (rw > 0 && rh > 0).then_some((x0, y0, rw, rh))
    }

    fn finish_crop(&self, shot: &CapturedImage) -> Option<CapturedImage> {
        let (x, y, w, h) = self.accepted?;
        if w < MIN_REGION_PX || h < MIN_REGION_PX {
            return None;
        }
        let bgra = crop_bgra(
            shot.width,
            shot.height,
            &shot.bgra,
            x as u32,
            y as u32,
            w as u32,
            h as u32,
        )?;
        Some(CapturedImage {
            width: w as u32,
            height: h as u32,
            bgra,
        })
    }
}

fn badge_rect(rx: i32, ry: i32, bw: i32, bh: i32, screen_w: i32, screen_h: i32) -> (i32, i32) {
    let max_x = (screen_w - bw - 4).max(4);
    let max_y = (screen_h - bh - 4).max(4);
    let x = rx.clamp(4, max_x);
    let raw_y = if ry < bh + 12 { ry + 8 } else { ry - bh - 8 };
    let y = raw_y.clamp(4, max_y);
    (x, y)
}

/// # Safety
/// `dc` geçerli bir bellek bağlamı olmalıdır; seçim çizimi bunun üzerine yapılır.
unsafe fn draw_selection_overlay(state: &RegionState, rx: i32, ry: i32, rw: i32, rh: i32) {
    let dc = state.back.dc;
    // SAFETY: `state.back.dc` ve `state` GDI kaynakları `RegionState` ömrü boyunca geçerlidir.
    unsafe {
        let _ = BitBlt(dc, rx, ry, rw, rh, Some(state.bright.dc), rx, ry, SRCCOPY);
        // Açık ve koyu zeminde net ayrım: dışta 1 px koyu çerçeve, içte 2 px beyaz çerçeve.
        let _ = PatBlt(dc, rx - 1, ry - 1, rw + 2, 1, BLACKNESS);
        let _ = PatBlt(dc, rx - 1, ry + rh, rw + 2, 1, BLACKNESS);
        let _ = PatBlt(dc, rx - 1, ry, 1, rh, BLACKNESS);
        let _ = PatBlt(dc, rx + rw, ry, 1, rh, BLACKNESS);

        let t = 2;
        let _ = PatBlt(dc, rx, ry, rw, t, WHITENESS);
        let _ = PatBlt(dc, rx, ry + rh - t, rw, t, WHITENESS);
        let _ = PatBlt(dc, rx, ry, t, rh, WHITENESS);
        let _ = PatBlt(dc, rx + rw - t, ry, t, rh, WHITENESS);

        if rw >= 24 && rh >= 24 {
            for (cx, cy) in [(rx, ry), (rx + rw, ry), (rx, ry + rh), (rx + rw, ry + rh)] {
                let _ = PatBlt(dc, cx - 3, cy - 3, 6, 6, WHITENESS);
            }
        }

        if rw >= MIN_REGION_PX
            && rh >= MIN_REGION_PX
            && !state.pill_brush.is_invalid()
            && !state.pill_pen.is_invalid()
            && !state.pill_font.is_invalid()
        {
            let label = format!("{rw} × {rh}");
            let mut label_w: Vec<u16> = label.encode_utf16().collect();
            let bh = 24;
            let bw = ((label.chars().count() as i32) * 8 + 18).max(76);
            let (bx, by) = badge_rect(rx, ry, bw, bh, state.w, state.h);

            let old_brush = SelectObject(dc, state.pill_brush.into());
            let old_pen = SelectObject(dc, state.pill_pen.into());
            let old_font = SelectObject(dc, state.pill_font.into());
            let _ = RoundRect(dc, bx, by, bx + bw, by + bh, 12, 12);
            let _ = SetBkMode(dc, TRANSPARENT);
            let _ = SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let mut rc = RECT {
                left: bx,
                top: by,
                right: bx + bw,
                bottom: by + bh,
            };
            let _ = DrawTextW(
                dc,
                &mut label_w,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            let _ = SelectObject(dc, old_font);
            let _ = SelectObject(dc, old_pen);
            let _ = SelectObject(dc, old_brush);
        }
    }
}

fn run_region_overlay(vrect: RectPx, state: &mut RegionState) {
    let class = wide("NotchGlow.RegionCapture");
    let title = wide("NotchGlow Region Capture");
    // SAFETY: Geçerli modül ve pencere sınıfı yalnızca bu çağrının iş parçacığında kullanılır.
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(region_wndproc),
            hInstance: hinst.into(),
            hCursor: state.cursor,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            vrect.left,
            vrect.top,
            vrect.width(),
            vrect.height(),
            None,
            None,
            Some(hinst.into()),
            Some(std::ptr::from_mut(state).cast()),
        );
        let Ok(hwnd) = hwnd else {
            return;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetCursor(Some(state.cursor));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
    }
}

fn lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    (
        i32::from(v as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

unsafe extern "system" fn region_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded(hwnd, msg, wparam, lparam, || {
        if msg == WM_NCCREATE {
            // SAFETY: `lparam` geçerli bir `CREATESTRUCTW` işaretçisidir.
            unsafe {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
        }
        if msg == WM_NCDESTROY {
            // SAFETY: Pencere yok ediliyor.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
        }
        // SAFETY: `GWLP_USERDATA` `run_region_overlay` içindeki `state` yaşam süresi boyunca geçerlidir.
        let state = unsafe {
            let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RegionState;
            p.as_mut()
        };
        let Some(state) = state else {
            // SAFETY: Varsayılan pencere yordamına devredilir.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_SETCURSOR => {
                // SAFETY: `state.cursor` geçerli bir sistem imleci tutamacıdır.
                unsafe { SetCursor(Some(state.cursor)) };
                LRESULT(1)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: `BeginPaint` / `EndPaint` eşlidir ve tüm DC/bitmap'ler `state` içinde canlıdır.
                unsafe {
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let _ = BitBlt(
                        state.back.dc,
                        0,
                        0,
                        state.w,
                        state.h,
                        Some(state.dim.dc),
                        0,
                        0,
                        SRCCOPY,
                    );
                    if let Some((rx, ry, rw, rh)) = state.current_rect() {
                        draw_selection_overlay(state, rx, ry, rw, rh);
                    }
                    let _ = BitBlt(
                        hdc,
                        0,
                        0,
                        state.w,
                        state.h,
                        Some(state.back.dc),
                        0,
                        0,
                        SRCCOPY,
                    );
                    let _ = EndPaint(hwnd, &ps);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let pt = lparam_xy(lparam);
                state.dragging = true;
                state.start = pt;
                state.curr = pt;
                // SAFETY: Sürükleme süresince fare yakalanır, artı imleç korunur ve ekran yenilenir.
                unsafe {
                    let _ = SetCapture(hwnd);
                    SetCursor(Some(state.cursor));
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                // SAFETY: Yakalama etkinken Windows `WM_SETCURSOR` göndermez; imleç burada tazelenir.
                unsafe { SetCursor(Some(state.cursor)) };
                if state.dragging {
                    state.curr = lparam_xy(lparam);
                    // SAFETY: İstemci alanı yeniden çizim için işaretlenir.
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP if state.dragging => {
                state.curr = lparam_xy(lparam);
                state.accepted = state.current_rect();
                state.dragging = false;
                // SAFETY: Yakalama bırakılır ve mesaj döngüsü sonlandırılır.
                unsafe {
                    let _ = ReleaseCapture();
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                if state.dragging {
                    state.dragging = false;
                    // SAFETY: Yakalama kaybedildi; seçim katmanı sıfırlanır.
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                state.accepted = None;
                let was_dragging = state.dragging;
                state.dragging = false;
                // SAFETY: Sağ tık iptali, varsa yakalama bırakılır ve döngü kapatılır.
                unsafe {
                    if was_dragging {
                        let _ = ReleaseCapture();
                    }
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_KEYDOWN
                if wparam.0 == usize::from(VK_RETURN.0) && state.allow_enter && !state.dragging =>
            {
                state.accepted_screen = true;
                // SAFETY: Enter ile tam ekran seçimi; mesaj döngüsü kapatılır.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
                state.accepted = None;
                let was_dragging = state.dragging;
                state.dragging = false;
                // SAFETY: Esc iptali, varsa yakalama bırakılır ve döngü kapatılır.
                unsafe {
                    if was_dragging {
                        let _ = ReleaseCapture();
                    }
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            // SAFETY: Diğer mesajlar sistem yordamına bırakılır.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_bgra_extracts_subrect() {
        // 4x3 görüntü; her piksel (x, y, 0, 255).
        let mut src = Vec::with_capacity(4 * 3 * 4);
        for y in 0..3u8 {
            for x in 0..4u8 {
                src.extend_from_slice(&[x, y, 0, 255]);
            }
        }
        let cropped = crop_bgra(4, 3, &src, 1, 1, 2, 2).expect("crop");
        assert_eq!(
            cropped,
            vec![
                1, 1, 0, 255, 2, 1, 0, 255, //
                1, 2, 0, 255, 2, 2, 0, 255, //
            ]
        );
        assert!(crop_bgra(4, 3, &src, 3, 0, 2, 1).is_none());
        assert!(crop_bgra(4, 3, &src, 0, 0, 0, 1).is_none());
    }

    #[test]
    fn encode_bgra_to_png_roundtrips_with_decode_thumb() {
        let img = CapturedImage {
            width: 2,
            height: 2,
            bgra: vec![
                10, 20, 30, 255, 40, 50, 60, 255, //
                70, 80, 90, 255, 100, 110, 120, 255,
            ],
        };
        let png = encode_bgra_to_png(&img).expect("png");
        let (tw, th, px) = crate::clipboard::decode_png_thumb(&png, 128).expect("thumb");
        assert_eq!((tw, th), (2, 2));
        assert_eq!(px.len(), 2 * 2 * 4);
    }

    #[test]
    fn badge_rect_flips_inside_near_top_edge() {
        // Yeterli boşluk varken seçimin hemen üstünde açılır.
        assert_eq!(badge_rect(100, 100, 84, 24, 1920, 1080), (100, 68));
        // Üst kenara çok yakınken seçimin içine iner ve ekran sınırlarında kalır.
        assert_eq!(badge_rect(2, 10, 84, 24, 1920, 1080), (4, 18));
        assert_eq!(badge_rect(1890, 1070, 84, 24, 1920, 1080), (1832, 1038));
    }

    #[test]
    fn window_frame_state_marks_invalid_handle_closed() {
        assert_eq!(window_frame_state(Hwnd::from_raw(0)), WindowState::Closed);
    }
}
