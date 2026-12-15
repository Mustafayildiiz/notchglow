// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows'un ortak iletişim kutuları (belgelenmiş `comdlg32`): renk seçici ve dosya aç /
//! kaydet. Üçü de kipli kutudur; çağıran UI iş parçacığını döngüye girene kadar tutar,
//! bu yüzden arayüz iş parçacığından çağrılmaz (olay döngüsü bekleyen iletiyi sürekli yeniden
//! kuyruğa koyar, işlemci tükenir): ayrı bir iş parçacığında çalıştırılır, sahip pencere
//! başka iş parçacığında olabilir (V-06, V-07).

use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, CommDlgExtendedError, GetOpenFileNameW,
    GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;

use crate::window::Hwnd;

fn hwnd(h: Hwnd) -> HWND {
    HWND(h.raw() as *mut core::ffi::c_void)
}

/// Kutuyu bu iş parçacığında tek daireli COM ile çalıştırır (kabuk bileşenleri ister).
/// Kutular kiplidir: arayüz iş parçacığında değil, ayrı bir iş parçacığında çağrılmalıdır.
fn with_sta<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: Bu iş parçacığında başlatılır ve başarılıysa aşağıda eşlenir.
    let ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let r = f();
    if ok {
        // SAFETY: Yukarıdaki başarılı çağrıyla eşlenir.
        unsafe { CoUninitialize() };
    }
    r
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Renk seçici. İptalde `None`.
pub fn pick_color(owner: Hwnd, initial: [u8; 3]) -> Option<[u8; 3]> {
    let mut custom = [COLORREF(0); 16];
    let [r, g, b] = initial;
    let mut cc = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd(owner),
        rgbResult: COLORREF(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    // SAFETY: Yapı tam doldurulmuş ve çağrı boyunca yaşar; özel renk dizisi 16 öğeli, yerel
    // ve çağrı boyunca geçerli. Kipli kutu UI iş parçacığında çalışır.
    let ok = with_sta(|| unsafe { ChooseColorW(&mut cc) }).as_bool();
    if !ok {
        // SAFETY: Yalnızca bu iş parçacığının son iletişim kutusu hata kodunu okur.
        if unsafe { CommDlgExtendedError() }.0 != 0 {
            ng_core::logging::warn("dialog", "color_failed");
        }
    }
    ok.then(|| {
        let c = cc.rgbResult.0;
        [
            (c & 0xFF) as u8,
            (c >> 8 & 0xFF) as u8,
            (c >> 16 & 0xFF) as u8,
        ]
    })
}

/// Uzantı filtresi: `"Tema (*.notchtheme)\0*.notchtheme\0\0"` biçiminde çift NUL'lu dizi.
fn filter(label: &str, ext: &str) -> Vec<u16> {
    let mut f: Vec<u16> = label.encode_utf16().collect();
    f.push(0);
    f.extend(format!("*.{ext}").encode_utf16());
    f.extend([0, 0]);
    f
}

fn run(
    owner: Hwnd,
    title: &str,
    label: &str,
    ext: &str,
    default_name: &str,
    save: bool,
) -> Option<PathBuf> {
    let mut file = [0u16; 1024];
    for (d, s) in file.iter_mut().zip(default_name.encode_utf16()).take(1000) {
        *d = s;
    }
    let (filter, title, ext) = (filter(label, ext), wide_z(title), wide_z(ext));
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd(owner),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        Flags: if save {
            OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST
        } else {
            OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        },
        ..Default::default()
    };
    // SAFETY: Yapının işaret ettiği tamponlar (filtre, başlık, uzantı, dosya adı) çağrı
    // boyunca yerelde yaşar; `nMaxFile` dosya tamponunun uzunluğudur. Kipli kutu UI iş
    // parçacığında çalışır.
    let ok = with_sta(|| unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    })
    .as_bool();
    if !ok {
        return None;
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..n])))
}

/// Var olan bir dosya seçtirir (`ext` noktasız uzantı). İptalde `None`.
pub fn open_file(owner: Hwnd, title: &str, label: &str, ext: &str) -> Option<PathBuf> {
    run(owner, title, label, ext, "", false)
}

/// Kaydedilecek dosyanın yolunu seçtirir. İptalde `None`.
pub fn save_file(
    owner: Hwnd,
    title: &str,
    label: &str,
    ext: &str,
    default_name: &str,
) -> Option<PathBuf> {
    run(owner, title, label, ext, default_name, true)
}

/// Hedef klasör seçtirir (`IFileOpenDialog` + `FOS_PICKFOLDERS`; X-02). İptalde `None`.
/// Kiplidir: arayüz iş parçacığında değil, arka plan iş parçacığında çağrılmalıdır.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    let title_w = (!title.is_empty()).then(|| wide_z(title));
    with_sta(|| {
        // SAFETY: Bu iş parçacığında STA COM başlatılıdır; `FileOpenDialog` standart
        // sistem COM sınıfıdır.
        let dlg: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }.ok()?;
        // SAFETY: Geçerli `IFileOpenDialog` örneği üzerinde seçenek ve başlık ayarlanır.
        unsafe {
            let opts = dlg.GetOptions().ok()?;
            dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
                .ok()?;
            if let Some(t) = &title_w {
                dlg.SetTitle(PCWSTR(t.as_ptr())).ok()?;
            }
            if dlg.Show(None).is_err() {
                return None;
            }
            let item = dlg.GetResult().ok()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0.cast()));
            path.filter(|s| !s.is_empty()).map(PathBuf::from)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_is_double_nul_terminated() {
        let f = filter("Tema", "notchtheme");
        assert_eq!(&f[f.len() - 2..], &[0, 0]);
        let s = String::from_utf16_lossy(&f);
        assert!(s.starts_with("Tema\0*.notchtheme\0"));
    }
}
