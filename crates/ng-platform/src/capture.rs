// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ekran görüntüsü yakalama (GDI `BitBlt` + WIC PNG + bölge seçimi; `X-10`).

use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC, GetDIBits,
    HBITMAP, HDC, InvalidateRect, PAINTSTRUCT, PatBlt, ReleaseDC, SRCCOPY, SelectObject,
    SetDIBitsToDevice, WHITENESS,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::Shell::{FOLDERID_Screenshots, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CURSOR_SHOWING, CURSORINFO, CreateWindowExW, DI_NORMAL, DefWindowProcW,
    DestroyWindow, DispatchMessageW, DrawIconEx, GWLP_USERDATA, GetCursorInfo, GetCursorPos,
    GetIconInfo, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, ICONINFO, IDC_CROSS,
    LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetForegroundWindow, SetWindowLongPtrW, TranslateMessage,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
    WM_RBUTTONDOWN, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::PCWSTR;

use crate::clipboard::encode_bgra_to_png_with_limit;
use crate::geom::RectPx;
use crate::guard::guarded;
use crate::wide::wide;

/// Ekran görüntüsü PNG üst sınırı (64 MB; büyük yüksek DPI ekranlar için).
const MAX_CAPTURE_PNG_BYTES: usize = 64 * 1024 * 1024;
/// Bölge seçim penceresi en küçük onay boyutu (piksel).
const MIN_REGION_PX: i32 = 4;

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

/// İmlecin bulunduğu monitörün tamamını yakalar (`X-10`).
pub fn capture_screen_at_cursor(include_cursor: bool) -> Option<CapturedImage> {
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
    capture_rect(mon.rect, include_cursor)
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

    let mut state = RegionState::new(&shot, &dim_bgra)?;
    run_region_overlay(vrect, &mut state);
    state.finish_crop(&shot)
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
unsafe fn draw_cursor_onto(mem_dc: HDC, rect: RectPx) {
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

fn top_down_bmi(w: i32, h: i32) -> BITMAPINFO {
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
    dragging: bool,
    start: (i32, i32),
    curr: (i32, i32),
    accepted: Option<(i32, i32, i32, i32)>,
}

impl RegionState {
    fn new(shot: &CapturedImage, dim_bgra: &[u8]) -> Option<Self> {
        let w = i32::try_from(shot.width).ok()?;
        let h = i32::try_from(shot.height).ok()?;
        // SAFETY: Salt masaüstü DC üstünden uyumlu bellek katmanları oluşturulur.
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return None;
            }
            let bright = DibLayer::from_bgra(screen_dc, w, h, Some(&shot.bgra));
            let dim = DibLayer::from_bgra(screen_dc, w, h, Some(dim_bgra));
            let back = DibLayer::from_bgra(screen_dc, w, h, None);
            let _ = ReleaseDC(None, screen_dc);
            Some(Self {
                w,
                h,
                bright: bright?,
                dim: dim?,
                back: back?,
                dragging: false,
                start: (0, 0),
                curr: (0, 0),
                accepted: None,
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

fn run_region_overlay(vrect: RectPx, state: &mut RegionState) {
    let class = wide("NotchGlow.RegionCapture");
    let title = wide("NotchGlow Region Capture");
    // SAFETY: Geçerli modül ve pencere sınıfı yalnızca bu çağrının iş parçacığında kullanılır.
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(region_wndproc),
            hInstance: hinst.into(),
            hCursor: cursor,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_VISIBLE,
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
        let _ = SetForegroundWindow(hwnd);
        let _ = SetCapture(hwnd);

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
                        let _ = BitBlt(
                            state.back.dc,
                            rx,
                            ry,
                            rw,
                            rh,
                            Some(state.bright.dc),
                            rx,
                            ry,
                            SRCCOPY,
                        );
                        let t = 2;
                        let _ = PatBlt(state.back.dc, rx, ry, rw, t, WHITENESS);
                        let _ = PatBlt(state.back.dc, rx, ry + rh - t, rw, t, WHITENESS);
                        let _ = PatBlt(state.back.dc, rx, ry, t, rh, WHITENESS);
                        let _ = PatBlt(state.back.dc, rx + rw - t, ry, t, rh, WHITENESS);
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
                // SAFETY: İstemci alanı yeniden çizim için işaretlenir.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE if state.dragging => {
                state.curr = lparam_xy(lparam);
                // SAFETY: İstemci alanı yeniden çizim için işaretlenir.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP if state.dragging => {
                state.curr = lparam_xy(lparam);
                state.accepted = state.current_rect();
                state.dragging = false;
                // SAFETY: Seçim tamamlandı, mesaj döngüsü sonlandırılır.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                state.accepted = None;
                state.dragging = false;
                // SAFETY: Sağ tık iptali, mesaj döngüsü sonlandırılır.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
                state.accepted = None;
                state.dragging = false;
                // SAFETY: Esc iptali, mesaj döngüsü sonlandırılır.
                unsafe { PostQuitMessage(0) };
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
}
