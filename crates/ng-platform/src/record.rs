// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows Media Foundation H.264/MP4 ekran kaydı (`X-10`).
//!
//! Ek bağ kurmadan yerleşik `MFCreateSinkWriterFromURL` API'sini kullanır; isteğe bağlı
//! donanım hızlandırmalı dönüşümle (`MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS`) başlar,
//! yoksa yazılım kodlayıcısına düşer.

use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Gdi::{
    BLACKNESS, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, HALFTONE, HBITMAP, HDC, PatBlt, ReleaseDC, SRCCOPY,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows::Win32::Media::MediaFoundation::{
    IMFByteStream, IMFMediaBuffer, IMFMediaType, IMFSinkWriter, MF_MT_AVG_BITRATE,
    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video,
    MFSTARTUP_LITE, MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
    MFVideoInterlace_Progressive,
};
use windows::core::PCWSTR;

use crate::capture::{
    MAX_CAPTURE_PNG_BYTES, WindowState, draw_cursor_mapped, draw_cursor_onto, top_down_bmi,
    window_frame_state,
};
use crate::clipboard::encode_bgra_to_png_with_limit;
use crate::com::MtaGuard;
use crate::geom::RectPx;
use crate::wide::wide;
use crate::window::Hwnd;

/// Ekran kaydının izleyeceği hedef.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordTarget {
    /// Sabit ekran dikdörtgeni (Bölge veya Tam ekran).
    Rect(RectPx),
    /// Canlı pencereyi her karede güncel konumuyla takip eder.
    Window { hwnd: Hwnd, initial: RectPx },
}

impl RecordTarget {
    pub const fn initial_rect(self) -> RectPx {
        match self {
            Self::Rect(r) | Self::Window { initial: r, .. } => r,
        }
    }
}

fn fit_into_frame(src_w: i32, src_h: i32, dst_w: i32, dst_h: i32) -> RectPx {
    if src_w == dst_w && src_h == dst_h {
        return RectPx::new(0, 0, dst_w, dst_h);
    }
    let sw = i64::from(src_w.max(1));
    let sh = i64::from(src_h.max(1));
    let dw = i64::from(dst_w.max(1));
    let dh = i64::from(dst_h.max(1));
    let (fw, fh) = if sw * dh >= sh * dw {
        (dw, (sh * dw / sw).max(1))
    } else {
        ((sw * dh / sh).max(1), dh)
    };
    let x = ((dw - fw) / 2) as i32;
    let y = ((dh - fh) / 2) as i32;
    RectPx::new(x, y, x + fw as i32, y + fh as i32)
}

/// Tamamlanan ekran kaydı özeti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedVideo {
    pub width: u32,
    pub height: u32,
    pub first_frame_png: Option<Vec<u8>>,
}

struct MfGuard {
    active: bool,
}

impl MfGuard {
    fn startup() -> Option<Self> {
        // SAFETY: `MFStartup` ve eşleşen `MFShutdown` bu RAII bekçisiyle dengelenir.
        let ok = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.is_ok();
        ok.then_some(Self { active: true })
    }
}

impl Drop for MfGuard {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: Başarılı `MFStartup` ile eşleşir.
            unsafe {
                let _ = MFShutdown();
            }
        }
    }
}

fn pack_u64(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

fn scaled_bitrate(width: u32, height: u32, fps: u32) -> u32 {
    let pixels_per_sec = u64::from(width) * u64::from(height) * u64::from(fps);
    // ~0.13 bit/piksel H.264 hedefi; 2 Mbps..20 Mbps aralığında sınırlandırılır.
    let bits = (pixels_per_sec / 8).clamp(2_000_000, 20_000_000);
    bits as u32
}

/// Top-down `32bpp BGRA` kareleri H.264 `.mp4` dosyasına yazan sarmalayıcı.
pub struct Mp4Writer {
    _mta: MtaGuard,
    _mf: MfGuard,
    writer: IMFSinkWriter,
    stream_idx: u32,
    width: u32,
    height: u32,
    frame_duration_100ns: i64,
    frame_count: u64,
}

impl Mp4Writer {
    /// Verilen yolda `width × height` (çift piksele yuvarlanmış, `>= 16`) MP4 yazıcısı açar.
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, &'static str> {
        if width < 16 || height < 16 || width % 2 != 0 || height % 2 != 0 {
            return Err("invalid_dimensions");
        }
        let fps = fps.clamp(1, 60);
        let mta = MtaGuard::enter();
        let mf = MfGuard::startup().ok_or("mf_startup_failed")?;
        let url = wide(&path.to_string_lossy());

        let writer = Self::open_writer(&url, width, height, fps, true)
            .or_else(|_| Self::open_writer(&url, width, height, fps, false))?;

        Ok(Self {
            _mta: mta,
            _mf: mf,
            writer,
            stream_idx: 0,
            width,
            height,
            frame_duration_100ns: 10_000_000 / i64::from(fps),
            frame_count: 0,
        })
    }

    fn open_writer(
        url: &[u16],
        width: u32,
        height: u32,
        fps: u32,
        hardware: bool,
    ) -> Result<IMFSinkWriter, &'static str> {
        // SAFETY: Geçerli geniş yol ve COM Media Foundation nesneleri yerel kapsamda kurulur.
        unsafe {
            let attrs = if hardware {
                let mut a = None;
                MFCreateAttributes(&mut a, 1).map_err(|_| "mf_attr_failed")?;
                if let Some(ref attr) = a {
                    let _ = attr.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
                }
                a
            } else {
                None
            };

            let writer = MFCreateSinkWriterFromURL(
                PCWSTR(url.as_ptr()),
                None::<&IMFByteStream>,
                attrs.as_ref(),
            )
            .map_err(|_| "mf_sink_writer_failed")?;

            let out_type: IMFMediaType = MFCreateMediaType().map_err(|_| "mf_out_type")?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|_| "mf_out_major")?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|_| "mf_out_subtype")?;
            out_type
                .SetUINT32(&MF_MT_AVG_BITRATE, scaled_bitrate(width, height, fps))
                .map_err(|_| "mf_out_bitrate")?;
            out_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|_| "mf_out_interlace")?;
            out_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
                .map_err(|_| "mf_out_size")?;
            out_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
                .map_err(|_| "mf_out_fps")?;
            out_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
                .map_err(|_| "mf_out_par")?;

            let stream_idx = writer.AddStream(&out_type).map_err(|_| "mf_add_stream")?;

            let in_type: IMFMediaType = MFCreateMediaType().map_err(|_| "mf_in_type")?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|_| "mf_in_major")?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|_| "mf_in_subtype")?;
            in_type
                .SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)
                .map_err(|_| "mf_in_stride")?;
            in_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|_| "mf_in_interlace")?;
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
                .map_err(|_| "mf_in_size")?;
            in_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
                .map_err(|_| "mf_in_fps")?;
            in_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
                .map_err(|_| "mf_in_par")?;

            writer
                .SetInputMediaType(
                    stream_idx,
                    &in_type,
                    None::<&windows::Win32::Media::MediaFoundation::IMFAttributes>,
                )
                .map_err(|_| "mf_set_input_type")?;
            writer.BeginWriting().map_err(|_| "mf_begin_writing")?;

            Ok(writer)
        }
    }

    /// Tamponu (`width * height * 4` bayt, top-down BGRA) video karesi olarak yazar.
    pub fn write_bgra_frame(&mut self, bgra: &[u8]) -> Result<(), &'static str> {
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or("frame_size_overflow")?;
        if bgra.len() != expected {
            return Err("frame_len_mismatch");
        }
        let len_u32 = u32::try_from(expected).map_err(|_| "frame_len_u32")?;
        let ts = i64::try_from(self.frame_count)
            .unwrap_or(i64::MAX)
            .saturating_mul(self.frame_duration_100ns);

        // SAFETY: Bellek tamponu kilitlenir, tam `expected` bayt kopyalanır, kilidi açılıp örneğe eklenir.
        unsafe {
            let buffer: IMFMediaBuffer =
                MFCreateMemoryBuffer(len_u32).map_err(|_| "mf_create_buffer")?;
            let mut dst = std::ptr::null_mut();
            buffer
                .Lock(&mut dst, None, None)
                .map_err(|_| "mf_buffer_lock")?;
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), dst, expected);
            let _ = buffer.Unlock();
            buffer
                .SetCurrentLength(len_u32)
                .map_err(|_| "mf_buffer_len")?;

            let sample = MFCreateSample().map_err(|_| "mf_create_sample")?;
            sample.AddBuffer(&buffer).map_err(|_| "mf_add_buffer")?;
            sample.SetSampleTime(ts).map_err(|_| "mf_sample_time")?;
            sample
                .SetSampleDuration(self.frame_duration_100ns)
                .map_err(|_| "mf_sample_duration")?;
            self.writer
                .WriteSample(self.stream_idx, &sample)
                .map_err(|_| "mf_write_sample")?;
        }
        self.frame_count += 1;
        Ok(())
    }

    /// MP4 konteyner başlığını mühürler; çağrılmazsa dosya oynatılamaz.
    pub fn finish(self) -> Result<(), &'static str> {
        // SAFETY: `BeginWriting` sonrası tek kez çağrılır ve yazıcı tüketilir.
        unsafe { self.writer.Finalize().map_err(|_| "mf_finalize") }
    }
}

/// Verilen sabit ekran dikdörtgenini `stop` bayrağı kalkana kadar `fps` hızında MP4 olarak kaydeder.
/// Durdurulunca MP4 mühürlenir; sıfır kare veya hata durumunda yarım dosya silinip `None` döner.
pub fn record_rect_to_mp4(
    rect: RectPx,
    path: &Path,
    include_cursor: bool,
    fps: u32,
    stop: &AtomicBool,
    on_tick: impl FnMut(u32),
) -> Option<RecordedVideo> {
    record_target_to_mp4(
        RecordTarget::Rect(rect),
        path,
        include_cursor,
        fps,
        stop,
        on_tick,
    )
}

/// Verilen hedefi (`Rect` veya canlı `Window`) `stop` bayrağı kalkana kadar `fps` hızında MP4 olarak kaydeder.
/// Pencere modunda hedef pencere taşındıkça güncel konumundan yakalanır; boyut değişirse oran korunarak sığdırılır.
pub fn record_target_to_mp4(
    target: RecordTarget,
    path: &Path,
    include_cursor: bool,
    fps: u32,
    stop: &AtomicBool,
    mut on_tick: impl FnMut(u32),
) -> Option<RecordedVideo> {
    let initial = target.initial_rect();
    // H.264 4:2:0 kodlayıcıları çift genişlik ve yükseklik ister.
    let w = (initial.width() & !1).max(0) as u32;
    let h = (initial.height() & !1).max(0) as u32;
    if w < 16 || h < 16 {
        return None;
    }

    let mut writer = match Mp4Writer::create(path, w, h, fps) {
        Ok(w) => w,
        Err(_) => {
            let _ = std::fs::remove_file(path);
            return None;
        }
    };

    let buf_len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut bgra = vec![0u8; buf_len];
    let mut bmi = top_down_bmi(w as i32, h as i32);

    // SAFETY: Masaüstü ve bellek DC/bitmap'i döngü boyunca yaşar ve çıkışta temizlenir.
    let (screen_dc, mem_dc, bmp, old) = unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            drop(writer);
            let _ = std::fs::remove_file(path);
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let bmp = if mem_dc.is_invalid() {
            HBITMAP::default()
        } else {
            CreateCompatibleBitmap(screen_dc, w as i32, h as i32)
        };
        if mem_dc.is_invalid() || bmp.is_invalid() {
            if !bmp.is_invalid() {
                let _ = DeleteObject(bmp.into());
            }
            if !mem_dc.is_invalid() {
                let _ = DeleteDC(mem_dc);
            }
            let _ = ReleaseDC(None, screen_dc);
            drop(writer);
            let _ = std::fs::remove_file(path);
            return None;
        }
        let old = SelectObject(mem_dc, bmp.into());
        let _ = SetStretchBltMode(mem_dc, HALFTONE);
        let _ = SetBrushOrgEx(mem_dc, 0, 0, None);
        (screen_dc, mem_dc, bmp, old)
    };

    let fps = fps.clamp(1, 60);
    let interval = Duration::from_secs_f64(1.0 / f64::from(fps));
    let started = Instant::now();
    let mut next_frame = started;
    let mut last_sec = 0u32;
    let mut first_frame_png = None;
    let mut wrote_ok = true;
    let mut has_frame = false;

    while !stop.load(Ordering::Acquire) {
        enum FrameAction {
            Capture(RectPx),
            HoldLast,
            Stop,
        }

        let action = match target {
            RecordTarget::Rect(r) => FrameAction::Capture(RectPx::new(
                r.left,
                r.top,
                r.left + w as i32,
                r.top + h as i32,
            )),
            RecordTarget::Window { hwnd, .. } => match window_frame_state(hwnd) {
                WindowState::Visible(cur) => FrameAction::Capture(cur),
                WindowState::Hidden => FrameAction::HoldLast,
                WindowState::Closed => FrameAction::Stop,
            },
        };

        match action {
            FrameAction::Stop => break,
            FrameAction::HoldLast => {
                if has_frame && writer.write_bgra_frame(&bgra).is_err() {
                    wrote_ok = false;
                    break;
                }
            }
            FrameAction::Capture(cur) => {
                // SAFETY: `mem_dc` ve `bmp`, döngü boyunca `w × h` boyutunda geçerlidir.
                let got = unsafe {
                    let ok = if (cur.width() & !1) == w as i32 && (cur.height() & !1) == h as i32 {
                        let aligned =
                            RectPx::new(cur.left, cur.top, cur.left + w as i32, cur.top + h as i32);
                        let res = BitBlt(
                            mem_dc,
                            0,
                            0,
                            w as i32,
                            h as i32,
                            Some(screen_dc),
                            aligned.left,
                            aligned.top,
                            SRCCOPY,
                        )
                        .is_ok();
                        if res && include_cursor {
                            draw_cursor_onto(mem_dc, aligned);
                        }
                        res
                    } else {
                        let _ = PatBlt(mem_dc, 0, 0, w as i32, h as i32, BLACKNESS);
                        let dst = fit_into_frame(cur.width(), cur.height(), w as i32, h as i32);
                        let res = StretchBlt(
                            mem_dc,
                            dst.left,
                            dst.top,
                            dst.width(),
                            dst.height(),
                            Some(screen_dc),
                            cur.left,
                            cur.top,
                            cur.width(),
                            cur.height(),
                            SRCCOPY,
                        )
                        .as_bool();
                        if res && include_cursor {
                            draw_cursor_mapped(mem_dc, cur, dst);
                        }
                        res
                    };
                    if ok {
                        let _ = SelectObject(mem_dc, old);
                        let scan = GetDIBits(
                            mem_dc,
                            bmp,
                            0,
                            h,
                            Some(bgra.as_mut_ptr().cast()),
                            &mut bmi,
                            DIB_RGB_COLORS,
                        );
                        let _ = SelectObject(mem_dc, bmp.into());
                        scan != 0
                    } else {
                        false
                    }
                };

                if got {
                    for px in bgra.chunks_exact_mut(4) {
                        px[3] = 0xFF;
                    }
                    has_frame = true;
                    if first_frame_png.is_none() {
                        first_frame_png =
                            encode_bgra_to_png_with_limit(w, h, &bgra, MAX_CAPTURE_PNG_BYTES);
                    }
                    if writer.write_bgra_frame(&bgra).is_err() {
                        wrote_ok = false;
                        break;
                    }
                }
            }
        }

        let elapsed = started.elapsed().as_secs() as u32;
        if elapsed != last_sec {
            last_sec = elapsed;
            on_tick(elapsed);
        }

        next_frame += interval;
        let now = Instant::now();
        if next_frame > now {
            std::thread::sleep(next_frame - now);
        } else if now.duration_since(next_frame) > interval * 3 {
            next_frame = now;
        }
    }

    // SAFETY: Döngüde tutulan GDI kaynakları serbest bırakılır.
    unsafe {
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }

    let wrote_frames = writer.frame_count > 0;
    if !wrote_ok || !wrote_frames || writer.finish().is_err() {
        let _ = std::fs::remove_file(path);
        return None;
    }

    let _ = size_of::<HDC>();
    Some(RecordedVideo {
        width: w,
        height: h,
        first_frame_png,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_into_frame_preserves_aspect_and_centers() {
        assert_eq!(
            fit_into_frame(1000, 700, 1000, 700),
            RectPx::new(0, 0, 1000, 700)
        );
        assert_eq!(
            fit_into_frame(1000, 500, 500, 500),
            RectPx::new(0, 125, 500, 375)
        );
        assert_eq!(
            fit_into_frame(500, 1000, 500, 500),
            RectPx::new(125, 0, 375, 500)
        );
    }

    #[test]
    fn writes_valid_mp4_from_synthetic_frames() {
        let dir = std::env::temp_dir().join("notchglow-record-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("synthetic.mp4");
        let _ = std::fs::remove_file(&path);

        let (w, h) = (64u32, 64u32);
        let mut writer = Mp4Writer::create(&path, w, h, 30).expect("mp4 writer");
        let mut frame = vec![0u8; (w * h * 4) as usize];
        for i in 0..10u8 {
            for px in frame.chunks_exact_mut(4) {
                px[0] = i.saturating_mul(24);
                px[1] = 120;
                px[2] = 220u8.saturating_sub(i.saturating_mul(16));
                px[3] = 0xFF;
            }
            writer.write_bgra_frame(&frame).expect("write frame");
        }
        writer.finish().expect("finalize");

        let bytes = std::fs::read(&path).expect("read mp4");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);

        assert!(bytes.len() > 256, "mp4 boyutu çok küçük: {}", bytes.len());
        assert_eq!(
            &bytes[4..8],
            b"ftyp",
            "geçerli ISO BMFF/MP4 başlığı beklenir"
        );
    }
}
