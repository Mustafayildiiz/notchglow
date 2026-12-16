// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Uygulama ikonu (M-05 oynatıcı seçici; kullanıcı isteği 2026-11-29). Belgelenmiş Shell
//! API'leri: `SHCreateItemFromParsingName` + `IShellItemImageFactory::GetImage`.
//!
//! Sıra:
//! 1. `shell:AppsFolder\<AUMID>`: mağaza uygulamaları ve kısayolu kimlikli masaüstü
//!    uygulamaları;
//! 2. AUMID bir exe adıysa (ör. `Spotify.exe`) çalışan sürecin exe dosyası.
//!
//! COM dairesindeki bir iş parçacığında çağrılır (ör. medya iş parçacığı, MTA).

use windows::Win32::Foundation::{CloseHandle, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::core::PCWSTR;

use crate::wide::wide;

/// Önceden çarpılmış BGRA (PBGRA) ikon pikselleri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// `aumid` için `size × size` piksel ikon; bulunamazsa `None`.
pub fn for_aumid(aumid: &str, size: u32) -> Option<IconPixels> {
    if aumid.is_empty() {
        return None;
    }
    if let Some(px) = for_parsing_name(&format!("shell:AppsFolder\\{aumid}"), size) {
        return Some(px);
    }
    let exe = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid);
    if exe.to_ascii_lowercase().ends_with(".exe") {
        let path = crate::process::find_pids(exe)
            .into_iter()
            .find_map(process_image_path)?;
        return for_parsing_name(&path, size);
    }
    None
}

/// Dosya, klasör veya Shell yolu için `size × size` piksel ikon döner (`T-02`, `T-04`).
pub fn for_path(path: &str, size: u32) -> Option<IconPixels> {
    if path.trim().is_empty() {
        return None;
    }
    for_parsing_name(path, size)
}

pub(crate) fn process_image_path(pid: u32) -> Option<String> {
    // SAFETY: Tanıtıcı yalnızca sorgu hakkıyla açılır ve bu blokta kapatılır; tampon ve
    // uzunluğu yerel.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn for_parsing_name(name: &str, size: u32) -> Option<IconPixels> {
    let w = wide(name);
    // SAFETY: Ad çağrı boyunca yaşayan NUL sonlu tampon; dönen COM nesneleri bu blokta
    // kullanılıp bırakılır. HBITMAP `pixels` içinde silinir.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let side = size.max(1) as i32;
        let bmp = factory
            .GetImage(
                SIZE { cx: side, cy: side },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;
        pixels(bmp)
    }
}

/// HBITMAP'i 32 bit, yukarıdan aşağı BGRA'ya okur, önceden çarpılmış alfaya çevirir ve
/// bitmap'i siler.
///
/// # Safety
/// `bmp` çağıranın sahip olduğu geçerli bir HBITMAP'tir; bu fonksiyon onu siler.
unsafe fn pixels(bmp: HBITMAP) -> Option<IconPixels> {
    // SAFETY: Çağıranın sözleşmesi; DC bu blokta oluşturulup silinir, tamponlar yerel ve
    // `GetDIBits`'e doğru boyutla verilir.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        // İlk çağrı boyutu doldurur.
        let ok = GetDIBits(dc, bmp, 0, 0, None, &mut info, DIB_RGB_COLORS) != 0;
        let (w, h) = (info.bmiHeader.biWidth, info.bmiHeader.biHeight.abs());
        let mut out = None;
        if ok && w > 0 && h > 0 && w <= 256 && h <= 256 {
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB.0;
            info.bmiHeader.biHeight = -h; // yukarıdan aşağı
            info.bmiHeader.biSizeImage = 0;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                dc,
                bmp,
                0,
                h as u32,
                Some(buf.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines == h {
                premultiply(&mut buf);
                out = Some(IconPixels {
                    width: w as u32,
                    height: h as u32,
                    pixels: buf,
                });
            }
        }
        let _ = DeleteDC(dc);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        out
    }
}

/// Shell ikonları alfayı genelde çarpılmamış verir. Renk kanalı alfadan büyükse çarpılmamış
/// sayılır ve çarpılır; tamamen opak ya da zaten çarpılmışsa değişmez.
pub(crate) fn premultiply(buf: &mut [u8]) {
    let straight = buf
        .chunks_exact(4)
        .any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
    if !straight {
        return;
    }
    for p in buf.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplies_only_straight_alpha() {
        let mut straight = vec![200, 100, 50, 128, 0, 0, 0, 0];
        premultiply(&mut straight);
        assert_eq!(&straight[..4], &[100, 50, 25, 128]);
        let mut already = vec![60, 40, 20, 128];
        premultiply(&mut already);
        assert_eq!(already, vec![60, 40, 20, 128], "zaten çarpılmış");
    }

    /// Masaüstü oturumu ister: Explorer'ın ikonu uygulama klasöründen ya da exe'den gelir.
    #[test]
    #[ignore = "masaüstü oturumu ve Shell ister"]
    fn finds_explorer_icon() {
        let _mta = crate::com::MtaGuard::enter();
        let px = for_aumid("explorer.exe", 32)
            .or_else(|| for_aumid("Microsoft.Windows.Explorer", 32))
            .expect("Explorer ikonu");
        assert!(px.width >= 16 && px.height >= 16);
        assert_eq!(px.pixels.len(), (px.width * px.height * 4) as usize);
        assert!(px.pixels.chunks_exact(4).any(|p| p[3] > 0), "boş değil");
        assert!(for_aumid("yok.olmayan.uygulama", 32).is_none());
    }
}
