// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Panodaki düz metni okur (ayarlarda takvim adresi yapıştırma). Pano başka uygulamada
//! kilitliyse ya da metin yoksa `None`. İçerik kişisel olabilir: log'a yazılmaz.

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

/// `CF_UNICODETEXT`.
const UNICODE_TEXT: u32 = 13;
/// Okunan en uzun metin (UTF-16 birimi).
const MAX_UNITS: usize = 4096;

/// Panodaki metin; kırpılmış ve en çok [`MAX_UNITS`] uzunlukta.
pub fn read_text() -> Option<String> {
    // SAFETY: Pano, açıldıktan sonra her yolda kapatılır. `GetClipboardData` tutamacı pano
    // sahibidir: kilitlenip okunur, bırakılır, serbest bırakılmaz. Okuma `GlobalSize` ile
    // sınırlıdır ve NUL'da biter.
    unsafe {
        IsClipboardFormatAvailable(UNICODE_TEXT).ok()?;
        OpenClipboard(None).ok()?;
        let text = (|| {
            let handle = GetClipboardData(UNICODE_TEXT).ok()?;
            let global = HGLOBAL(handle.0);
            let units = GlobalSize(global) / 2;
            let p = GlobalLock(global).cast::<u16>();
            if p.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(p, units.min(MAX_UNITS));
            let len = all.iter().position(|&c| c == 0).unwrap_or(all.len());
            let s = String::from_utf16_lossy(&all[..len]);
            let _ = GlobalUnlock(global);
            Some(s.trim().to_owned())
        })();
        let _ = CloseClipboard();
        text.filter(|s| !s.is_empty())
    }
}
