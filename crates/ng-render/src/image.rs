// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Görsel çözme (WIC) ve GPU'ya yükleme (M-01 kapak, spike 07: ~16 ms).
//!
//! [`decode`] arka plan iş parçacığında çalışır: iş parçacığını COM MTA olarak başlatır ve
//! kendi WIC fabrikasını kullanır (UI iş parçacığı WinRT için STA'dır, ADR 0006). Çıktı
//! önceden çarpılmış BGRA piksellerdir; `Surface::upload` bunu `Image`'a çevirir.

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};

use crate::error::{RenderError, Result, e};

/// Önceden çarpılmış BGRA görsel (satır adımı = genişlik × 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Kodlanmış görseli (PNG, JPEG, BMP...) çözer; uzun kenarı `max_side` pikseli aşarsa
/// oranı koruyarak küçültür. Arka plan iş parçacığında çağrılır.
pub fn decode(bytes: &[u8], max_side: u32) -> Result<Decoded> {
    if bytes.is_empty() {
        return Err(RenderError::new("image_empty", 0));
    }
    // SAFETY: Bu iş parçacığı için COM başlatılır (zaten MTA ise S_FALSE, başka modda
    // ise RPC_E_CHANGED_MODE döner; ikisinde de mevcut daire kullanılır). WIC nesneleri
    // bu çağrı içinde oluşturulup bırakılır; giriş baytları çağrı boyunca yaşar.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(e("wic_factory"))?;
        let stream = wic.CreateStream().map_err(e("wic_stream"))?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(e("wic_stream"))?;
        let decoder = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(e("wic_decoder"))?;
        let frame = decoder.GetFrame(0).map_err(e("wic_frame"))?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(e("wic_size"))?;
        if w == 0 || h == 0 {
            return Err(RenderError::new("image_zero_size", 0));
        }
        let (tw, th) = fit(w, h, max_side);
        let source: IWICBitmapSource = if (tw, th) != (w, h) {
            let scaler = wic.CreateBitmapScaler().map_err(e("wic_scaler"))?;
            scaler
                .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                .map_err(e("wic_scaler"))?;
            windows::core::Interface::cast(&scaler).map_err(e("wic_scaler"))?
        } else {
            windows::core::Interface::cast(&frame).map_err(e("wic_frame"))?
        };
        let conv = wic.CreateFormatConverter().map_err(e("wic_convert"))?;
        conv.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .map_err(e("wic_convert"))?;
        let stride = tw * 4;
        let mut pixels = vec![0u8; (stride * th) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut pixels)
            .map_err(e("wic_copy"))?;
        Ok(Decoded {
            width: tw,
            height: th,
            pixels,
        })
    }
}

/// Oranı koruyarak uzun kenarı `max_side`'a sığdırır (büyütmez).
pub fn fit(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let long = w.max(h);
    if max_side == 0 || long <= max_side {
        return (w, h);
    }
    let k = f64::from(max_side) / f64::from(long);
    (
        ((f64::from(w) * k).round() as u32).max(1),
        ((f64::from(h) * k).round() as u32).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2×2 RGBA PNG: kırmızı, yeşil / mavi, %50 saydam beyaz.
    const PNG: [u8; 76] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6,
        0, 0, 0, 114, 182, 13, 36, 0, 0, 0, 19, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 12, 129, 52, 8, 52, 0, 0, 73, 73, 9, 120, 40, 160, 219, 119, 0, 0, 0, 0, 73, 69, 78,
        68, 174, 66, 96, 130,
    ];

    #[test]
    fn decodes_png_to_premultiplied_bgra() {
        // Arka plan iş parçacığında (ürünle aynı daire modeli).
        let d = std::thread::spawn(|| decode(&PNG, 512))
            .join()
            .unwrap()
            .unwrap();
        assert_eq!((d.width, d.height), (2, 2));
        assert_eq!(&d.pixels[0..4], &[0, 0, 255, 255], "kırmızı (BGRA)");
        assert_eq!(&d.pixels[4..8], &[0, 255, 0, 255], "yeşil");
        assert_eq!(&d.pixels[8..12], &[255, 0, 0, 255], "mavi");
        // %50 saydam beyaz, önceden çarpılmış: ~128.
        assert!(d.pixels[12..15].iter().all(|&c| (127..=129).contains(&c)));
        assert_eq!(d.pixels[15], 128);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(&[1, 2, 3, 4], 64).is_err());
        assert!(decode(&[], 64).is_err());
    }

    #[test]
    fn fit_keeps_aspect() {
        assert_eq!(fit(1000, 500, 200), (200, 100));
        assert_eq!(fit(100, 50, 200), (100, 50));
        assert_eq!(fit(1, 3000, 300), (1, 300));
    }
}
