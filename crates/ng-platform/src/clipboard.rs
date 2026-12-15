// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem panosu okuma ve yazma (E-04, R-02, R-03).
//!
//! Yalnızca `WM_CLIPBOARDUPDATE` bildiriminde okunur (sıfır yoklama; NF-04). Parola
//! yöneticilerinin işaretlediği içerikler atlanır (R-03); uygulama içi kopyalamada kendi
//! yazımının yankısı `SELF_SEQ` ile süzülür.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::copy_nonoverlapping;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::Graphics::Gdi::{BI_BITFIELDS, BI_RGB, BITMAPINFOHEADER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::Shell::{DROPFILES, SHCreateMemStream};
use windows::core::PCWSTR;

use crate::com::MtaGuard;
use crate::wide::wide;

/// `CF_DIB`.
const CF_DIB: u32 = 8;
/// `CF_UNICODETEXT`.
const UNICODE_TEXT: u32 = 13;
/// `CF_HDROP`.
const CF_HDROP: u32 = 15;
/// `CF_DIBV5`.
const CF_DIBV5: u32 = 17;

/// Okunan en uzun metin (UTF-16 birimi).
const MAX_UNITS: usize = 4096;
/// Saklanan en büyük görsel boyutu (bayt, SRS 8.1 #15).
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// Görsel boyut sınırı (piksel).
const MAX_IMAGE_DIM: u32 = 8192;

/// Kendi yazdığımız pano sıra numarası; `WM_CLIPBOARDUPDATE` yankısını atlamak için.
static SELF_SEQ: AtomicU32 = AtomicU32::new(0);

/// Panodan okunan içerik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardData {
    Text(String),
    ImagePng {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
}

struct RegisteredFormats {
    png: u32,
    exclude_monitor: u32,
    can_history: u32,
    viewer_ignore: u32,
    concealed: u32,
    password: u32,
}

fn formats() -> &'static RegisteredFormats {
    static CACHE: OnceLock<RegisteredFormats> = OnceLock::new();
    CACHE.get_or_init(|| {
        let reg = |name: &str| {
            let w = wide(name);
            // SAFETY: Null sonlandırmalı statik/geçici geniş dizge.
            unsafe { RegisterClipboardFormatW(PCWSTR(w.as_ptr())) }
        };
        RegisteredFormats {
            png: reg("PNG"),
            exclude_monitor: reg("ExcludeClipboardContentFromMonitorProcessing"),
            can_history: reg("CanIncludeInClipboardHistory"),
            viewer_ignore: reg("Clipboard Viewer Ignore"),
            concealed: reg("org.nspasteboard.ConcealedType"),
            password: reg("Password"),
        }
    })
}

/// Panodaki metin; kırpılmış ve en çok [`MAX_UNITS`] uzunlukta.
pub fn read_text() -> Option<String> {
    // SAFETY: Okuma yalnız OpenClipboard..CloseClipboard arasında; GlobalLock/Unlock eşli.
    unsafe {
        if IsClipboardFormatAvailable(UNICODE_TEXT).is_err() {
            return None;
        }
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = read_open_text();
        let _ = CloseClipboard();
        result
    }
}

/// Panodaki metin veya görseli okur.
///
/// Kendi yazımımızysa (`SELF_SEQ`), ya da `skip_passwords` açıkken parola yöneticisi
/// biçimleri varsa `None` döner (R-03). `save_images` kapalıysa görseller atlanır.
pub fn read(skip_passwords: bool, save_images: bool) -> Option<ClipboardData> {
    // SAFETY: Pano sıra numarası iş parçacığı güvenli okunur.
    let seq = unsafe { GetClipboardSequenceNumber() };
    let expected_self = SELF_SEQ.load(Ordering::Relaxed);
    if expected_self != 0
        && seq == expected_self
        && SELF_SEQ
            .compare_exchange(expected_self, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        return None;
    }

    let fmts = formats();
    // SAFETY: Pano kilidi işlev boyunca açık tutulur ve her dönüşte kapatılır.
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = read_open(fmts, skip_passwords, save_images);
        let _ = CloseClipboard();
        result
    }
}

/// Metni panoya yazar (`CF_UNICODETEXT`) ve kendi yankı korumasını günceller.
pub fn write_text(text: &str) -> bool {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    let bytes_len = units.len() * std::mem::size_of::<u16>();
    let Some(hglobal) = alloc_global_from_slice(bytes_len, |dst| {
        // SAFETY: `dst` `bytes_len` bayt uzunluğundadır.
        unsafe {
            copy_nonoverlapping(units.as_ptr().cast::<u8>(), dst, bytes_len);
        }
    }) else {
        return false;
    };

    // SAFETY: OpenClipboard başarısız olursa tahsis edilen bellek serbest bırakılır.
    unsafe {
        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(hglobal));
            return false;
        }
        if EmptyClipboard().is_err()
            || SetClipboardData(UNICODE_TEXT, Some(HANDLE(hglobal.0))).is_err()
        {
            let _ = CloseClipboard();
            let _ = GlobalFree(Some(hglobal));
            return false;
        }
        let _ = CloseClipboard();
        SELF_SEQ.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
        true
    }
}

/// PNG baytlarını hem `"PNG"` hem `CF_DIB` olarak panoya yazar; kendi yankı korumasını günceller.
pub fn write_image_png(png: &[u8]) -> bool {
    let fmts = formats();
    let dib = png_to_dib(png);
    let png_hg = if fmts.png != 0 {
        alloc_global_from_bytes(png)
    } else {
        None
    };
    let dib_hg = dib.as_deref().and_then(alloc_global_from_bytes);
    if png_hg.is_none() && dib_hg.is_none() {
        return false;
    }

    // SAFETY: SetClipboardData'ya devredilmeyen her HGLOBAL serbest bırakılır.
    unsafe {
        if OpenClipboard(None).is_err() {
            if let Some(h) = png_hg {
                let _ = GlobalFree(Some(h));
            }
            if let Some(h) = dib_hg {
                let _ = GlobalFree(Some(h));
            }
            return false;
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            if let Some(h) = png_hg {
                let _ = GlobalFree(Some(h));
            }
            if let Some(h) = dib_hg {
                let _ = GlobalFree(Some(h));
            }
            return false;
        }
        let mut wrote = false;
        if let Some(h) = png_hg {
            if SetClipboardData(fmts.png, Some(HANDLE(h.0))).is_ok() {
                wrote = true;
            } else {
                let _ = GlobalFree(Some(h));
            }
        }
        if let Some(h) = dib_hg {
            if SetClipboardData(CF_DIB, Some(HANDLE(h.0))).is_ok() {
                wrote = true;
            } else {
                let _ = GlobalFree(Some(h));
            }
        }
        let _ = CloseClipboard();
        if wrote {
            SELF_SEQ.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
        }
        wrote
    }
}

fn encode_dropfiles_bytes(paths: &[PathBuf]) -> Option<Vec<u8>> {
    let valid: Vec<&OsStr> = paths
        .iter()
        .map(|p| p.as_os_str())
        .filter(|s| !s.is_empty())
        .collect();
    if valid.is_empty() {
        return None;
    }
    let header_size = std::mem::size_of::<DROPFILES>();
    debug_assert_eq!(header_size, 20);
    let mut out = Vec::with_capacity(header_size + 128);
    // DROPFILES: pFiles (u32), pt.x (i32), pt.y (i32), fNC (BOOL/i32), fWide (BOOL/i32 = 1).
    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    for p in valid {
        for unit in p.encode_wide() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    Some(out)
}

/// Dosya yollarını `CF_HDROP` biçiminde panoya yazar (Ctrl+V ile paylaşım için, X-02);
/// kendi yankı korumasını (`SELF_SEQ`) günceller.
pub fn write_files(paths: &[PathBuf]) -> bool {
    let Some(bytes) = encode_dropfiles_bytes(paths) else {
        return false;
    };
    let Some(hglobal) = alloc_global_from_bytes(&bytes) else {
        return false;
    };

    // SAFETY: OpenClipboard/EmptyClipboard/SetClipboardData başarısız olursa `hglobal`
    // serbest bırakılır; başarılı olursa sahiplik panoya devredilir.
    unsafe {
        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(hglobal));
            return false;
        }
        if EmptyClipboard().is_err() || SetClipboardData(CF_HDROP, Some(HANDLE(hglobal.0))).is_err()
        {
            let _ = CloseClipboard();
            let _ = GlobalFree(Some(hglobal));
            return false;
        }
        let _ = CloseClipboard();
        SELF_SEQ.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
        true
    }
}

/// # Safety
/// Pano şu anda açık olmalıdır.
unsafe fn read_open(
    fmts: &RegisteredFormats,
    skip_passwords: bool,
    save_images: bool,
) -> Option<ClipboardData> {
    // SAFETY: Çağıran panonun açık olduğunu garanti eder.
    if skip_passwords && unsafe { is_sensitive_clipboard(fmts) } {
        return None;
    }
    // SAFETY: Çağıran panonun açık olduğunu garanti eder.
    if let Some(text) = unsafe { read_open_text() } {
        return Some(ClipboardData::Text(text));
    }
    if save_images {
        // SAFETY: Çağıran panonun açık olduğunu garanti eder.
        if let Some((png, width, height)) = unsafe { read_open_image(fmts) } {
            return Some(ClipboardData::ImagePng { png, width, height });
        }
    }
    None
}

/// # Safety
/// Pano şu anda açık olmalıdır.
unsafe fn is_sensitive_clipboard(fmts: &RegisteredFormats) -> bool {
    let flagged = [
        fmts.exclude_monitor,
        fmts.viewer_ignore,
        fmts.concealed,
        fmts.password,
    ]
    .into_iter()
    .any(|fmt| {
        // SAFETY: Panoda yalnızca format varlığı sorgulanır.
        fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt) }.is_ok()
    });
    if flagged {
        return true;
    }
    if fmts.can_history != 0 {
        // SAFETY: Çağıran panonun açık olduğunu garanti eder.
        if let Some(bytes) = unsafe { read_format_bytes(fmts.can_history, 16) }
            && bytes.len() >= 4
            && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0
        {
            return true;
        }
    }
    false
}

/// # Safety
/// Pano şu anda açık olmalıdır.
unsafe fn read_open_text() -> Option<String> {
    // SAFETY: Pano açık; UNICODE_TEXT formatı varsa tanıtıcısı kilitlenir.
    unsafe {
        if IsClipboardFormatAvailable(UNICODE_TEXT).is_err() {
            return None;
        }
        let handle = GetClipboardData(UNICODE_TEXT).ok()?;
        let hg = HGLOBAL(handle.0);
        let bytes = GlobalSize(hg);
        if bytes < 2 {
            return None;
        }
        let ptr = GlobalLock(hg);
        if ptr.is_null() {
            return None;
        }
        let units = (bytes / 2).min(MAX_UNITS);
        let slice = std::slice::from_raw_parts(ptr.cast::<u16>(), units);
        let len = slice.iter().position(|&c| c == 0).unwrap_or(units);
        let text = String::from_utf16_lossy(&slice[..len]);
        let _ = GlobalUnlock(hg);
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }
}

/// # Safety
/// Pano şu anda açık olmalıdır.
unsafe fn read_open_image(fmts: &RegisteredFormats) -> Option<(Vec<u8>, u32, u32)> {
    if fmts.png != 0 {
        // SAFETY: Çağıran panonun açık olduğunu garanti eder.
        let png = unsafe { read_format_bytes(fmts.png, MAX_IMAGE_BYTES) };
        if let Some(bytes) = png
            && let Some((w, h)) = parse_png_dimensions(&bytes)
            && valid_dims(w, h)
        {
            return Some((bytes, w, h));
        }
    }
    for dib_fmt in [CF_DIBV5, CF_DIB] {
        // SAFETY: Çağıran panonun açık olduğunu garanti eder.
        if let Some(dib) = unsafe { read_format_bytes(dib_fmt, MAX_IMAGE_BYTES * 4) }
            && let Some(bmp) = dib_to_bmp_bytes(&dib)
            && let Some((png, w, h)) = bmp_to_png(&bmp)
            && png.len() <= MAX_IMAGE_BYTES
            && valid_dims(w, h)
        {
            return Some((png, w, h));
        }
    }
    None
}

/// # Safety
/// Pano şu anda açık olmalıdır.
unsafe fn read_format_bytes(format: u32, max_bytes: usize) -> Option<Vec<u8>> {
    // SAFETY: Pano açık; boyut sınırı `max_bytes` ile doğrulanır ve GlobalLock/Unlock eşlidir.
    unsafe {
        if IsClipboardFormatAvailable(format).is_err() {
            return None;
        }
        let handle = GetClipboardData(format).ok()?;
        let hg = HGLOBAL(handle.0);
        let size = GlobalSize(hg);
        if size == 0 || size > max_bytes {
            return None;
        }
        let ptr = GlobalLock(hg);
        if ptr.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr.cast::<u8>(), size);
        let out = slice.to_vec();
        let _ = GlobalUnlock(hg);
        Some(out)
    }
}

fn alloc_global_from_bytes(bytes: &[u8]) -> Option<HGLOBAL> {
    alloc_global_from_slice(bytes.len(), |dst| {
        // SAFETY: `dst` `bytes.len()` bayt uzunluğundadır.
        unsafe { copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len()) };
    })
}

fn alloc_global_from_slice(len: usize, fill: impl FnOnce(*mut u8)) -> Option<HGLOBAL> {
    // SAFETY: Taşınabilir HGLOBAL tahsisi, yazımı ve kilidinin açılması eşlidir.
    unsafe {
        let hg = GlobalAlloc(GMEM_MOVEABLE, len.max(1)).ok()?;
        let ptr = GlobalLock(hg);
        if ptr.is_null() {
            let _ = GlobalFree(Some(hg));
            return None;
        }
        fill(ptr.cast::<u8>());
        let _ = GlobalUnlock(hg);
        Some(hg)
    }
}

fn valid_dims(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w <= MAX_IMAGE_DIM && h <= MAX_IMAGE_DIM
}

/// PNG IHDR parçasından (varsa) genişlik ve yüksekliği okur.
fn parse_png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if png.len() < 24 || png[..8] != SIG || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    Some((w, h))
}

/// `CF_DIB` / `CF_DIBV5` gövdesinin başına 14 baytlık `BITMAPFILEHEADER` ekler.
fn dib_to_bmp_bytes(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
    if header_size < 40 || header_size as usize > dib.len() {
        return None;
    }
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);

    let mask_bytes: u32 = if header_size == 40 && compression == BI_BITFIELDS.0 {
        12
    } else {
        0
    };
    let palette_entries = if clr_used > 0 {
        clr_used
    } else if bit_count > 0 && bit_count <= 8 {
        1u32 << bit_count
    } else {
        0
    };
    let palette_bytes = palette_entries.checked_mul(4)?;
    let offset = 14u32
        .checked_add(header_size)?
        .checked_add(mask_bytes)?
        .checked_add(palette_bytes)?;
    let total = 14u32.checked_add(u32::try_from(dib.len()).ok()?)?;
    if (offset as usize) > (total as usize) {
        return None;
    }

    let mut bmp = Vec::with_capacity(total as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&offset.to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

fn wic_factory() -> Option<(MtaGuard, IWICImagingFactory)> {
    let guard = MtaGuard::enter();
    // SAFETY: COM dairesi girili; CLSID_WICImagingFactory standart sistem nesnesidir.
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
    Some((guard, factory))
}

fn bmp_to_png(bmp: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let (_guard, factory) = wic_factory()?;
    // SAFETY: WIC ve IStream çağrıları COM dairesi içinde yaşam süresi geçerli tamponlarla yapılır.
    unsafe {
        let in_stream = factory.CreateStream().ok()?;
        in_stream.InitializeFromMemory(bmp).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&in_stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if !valid_dims(w, h) {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let stride = w.checked_mul(4)?;
        let len = stride.checked_mul(h)? as usize;
        let mut pixels = vec![0u8; len];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .ok()?;

        let png = encode_bgra_png(&factory, w, h, &pixels, MAX_IMAGE_BYTES)?;
        Some((png, w, h))
    }
}

/// Üstten aşağı `32bpp BGRA` piksel tamponunu WIC ile PNG baytlarına kodlar (`X-10`).
pub(crate) fn encode_bgra_to_png_with_limit(
    w: u32,
    h: u32,
    bgra: &[u8],
    max_bytes: usize,
) -> Option<Vec<u8>> {
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || bgra.len() < expected {
        return None;
    }
    let (_guard, factory) = wic_factory()?;
    encode_bgra_png(&factory, w, h, &bgra[..expected], max_bytes)
}

fn encode_bgra_png(
    factory: &IWICImagingFactory,
    w: u32,
    h: u32,
    bgra: &[u8],
    max_bytes: usize,
) -> Option<Vec<u8>> {
    let stride = w.checked_mul(4)?;
    // SAFETY: Çıkış IStream bellekte oluşturulur, WIC kodlayıcı kareyi PNG olarak yazar.
    unsafe {
        let out_stream = SHCreateMemStream(None)?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .ok()?;
        encoder
            .Initialize(&out_stream, WICBitmapEncoderNoCache)
            .ok()?;
        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .ok()?;
        let frame = frame?;
        frame.Initialize(None).ok()?;
        frame.SetSize(w, h).ok()?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).ok()?;
        if fmt != GUID_WICPixelFormat32bppBGRA {
            return None;
        }
        frame.WritePixels(h, stride, bgra).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;
        read_all_istream(&out_stream, max_bytes)
    }
}

fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let (_guard, factory) = wic_factory()?;
    // SAFETY: WIC PNG kod çözücüsü geçerli `png` tamponundan 32bpp BGRA okur.
    unsafe {
        let in_stream = factory.CreateStream().ok()?;
        in_stream.InitializeFromMemory(png).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&in_stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if !valid_dims(w, h) {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let stride = w.checked_mul(4)? as usize;
        let pixel_bytes = stride.checked_mul(h as usize)?;
        let mut top_down = vec![0u8; pixel_bytes];
        converter
            .CopyPixels(std::ptr::null(), stride as u32, &mut top_down)
            .ok()?;

        // Klasik Win32 uygulamaları için alttan yukarı DIB (biHeight > 0).
        let hdr = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: i32::try_from(w).ok()?,
            biHeight: i32::try_from(h).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: u32::try_from(pixel_bytes).ok()?,
            ..Default::default()
        };
        let hdr_bytes = std::slice::from_raw_parts(
            std::ptr::from_ref(&hdr).cast::<u8>(),
            std::mem::size_of::<BITMAPINFOHEADER>(),
        );
        let mut dib = Vec::with_capacity(hdr_bytes.len() + pixel_bytes);
        dib.extend_from_slice(hdr_bytes);
        for row in (0..h as usize).rev() {
            let start = row * stride;
            dib.extend_from_slice(&top_down[start..start + stride]);
        }
        Some(dib)
    }
}

/// PNG baytlarını 32bpp PBGRA küçük önizlemeye (`<= max_side`) çözer.
pub fn decode_png_thumb(png: &[u8], max_side: u32) -> Option<(u32, u32, Vec<u8>)> {
    if png.is_empty() || max_side == 0 {
        return None;
    }
    let (_guard, factory) = wic_factory()?;
    // SAFETY: WIC nesneleri bu COM dairesi içinde oluşturulup bırakılır; `png` canlıdır.
    unsafe {
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(png).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if !valid_dims(w, h) {
            return None;
        }
        let long = w.max(h);
        let (tw, th) = if long <= max_side {
            (w, h)
        } else {
            let k = f64::from(max_side) / f64::from(long);
            (
                ((f64::from(w) * k).round() as u32).max(1),
                ((f64::from(h) * k).round() as u32).max(1),
            )
        };
        let source: IWICBitmapSource = if (tw, th) != (w, h) {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                .ok()?;
            windows::core::Interface::cast(&scaler).ok()?
        } else {
            windows::core::Interface::cast(&frame).ok()?
        };
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .ok()?;
        let stride = tw.checked_mul(4)?;
        let len = stride.checked_mul(th)? as usize;
        let mut pixels = vec![0u8; len];
        conv.CopyPixels(std::ptr::null(), stride, &mut pixels)
            .ok()?;
        Some((tw, th, pixels))
    }
}

/// # Safety
/// `stream` geçerli ve okunabilir bir COM `IStream` olmalıdır.
unsafe fn read_all_istream(stream: &IStream, max_bytes: usize) -> Option<Vec<u8>> {
    // SAFETY: Stat/Seek/Read standart IStream yöntemleridir.
    unsafe {
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
        let len = usize::try_from(stat.cbSize).ok()?;
        if len == 0 || len > max_bytes {
            return None;
        }
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let mut buf = vec![0u8; len];
        let mut read = 0u32;
        let hr = stream.Read(
            buf.as_mut_ptr().cast(),
            u32::try_from(len).ok()?,
            Some(&mut read),
        );
        if hr.is_err() {
            return None;
        }
        buf.truncate(read as usize);
        Some(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_png_dimensions_reads_ihdr() {
        let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&320u32.to_be_bytes());
        bytes.extend_from_slice(&180u32.to_be_bytes());
        assert_eq!(parse_png_dimensions(&bytes), Some((320, 180)));
        assert_eq!(parse_png_dimensions(&bytes[..16]), None);
    }

    #[test]
    fn dib_to_bmp_adds_file_header_with_bitfields() {
        let mut dib = vec![0u8; 40 + 12 + 4];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1u32.to_le_bytes());
        dib[8..12].copy_from_slice(&1u32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&BI_BITFIELDS.0.to_le_bytes());

        let bmp = dib_to_bmp_bytes(&dib).expect("bmp");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(
            u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]),
            14 + 40 + 12
        );
    }

    #[test]
    fn bmp_to_png_roundtrip_via_wic() {
        let mut dib = vec![0u8; 40 + 4];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1u32.to_le_bytes());
        dib[8..12].copy_from_slice(&1u32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&BI_RGB.0.to_le_bytes());
        // 1x1 mavi-alfa piksel
        dib[40..44].copy_from_slice(&[0xFF, 0x20, 0x10, 0xFF]);

        let bmp = dib_to_bmp_bytes(&dib).expect("bmp");
        let (png, w, h) = bmp_to_png(&bmp).expect("png");
        assert_eq!((w, h), (1, 1));
        assert_eq!(parse_png_dimensions(&png), Some((1, 1)));

        let back = png_to_dib(&png).expect("dib");
        assert_eq!(back.len(), 40 + 4);
    }

    #[test]
    fn encode_dropfiles_builds_wide_double_nul_header() {
        assert!(encode_dropfiles_bytes(&[]).is_none());
        let bytes = encode_dropfiles_bytes(&[PathBuf::from(r"C:\A.txt"), PathBuf::from(r"D:\B")])
            .expect("dropfiles");
        let p_files = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        assert_eq!(p_files, std::mem::size_of::<DROPFILES>());
        assert_eq!(
            i32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            1
        );
        let units: Vec<u16> = bytes[p_files..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(&units[units.len() - 2..], &[0, 0]);
        let decoded = String::from_utf16_lossy(&units);
        assert_eq!(decoded, "C:\\A.txt\0D:\\B\0\0");
    }
}
