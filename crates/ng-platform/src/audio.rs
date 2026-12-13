// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Bir uygulamanın ses düzeyi (medya ses çubuğu, M-02). Windows ses karıştırıcısındaki
//! uygulama kaydırıcısıyla aynı değerdir; sistem ses düzeyine dokunulmaz.
//!
//! Belgelenmiş Core Audio API'leri: `IMMDeviceEnumerator` → `IAudioSessionManager2` →
//! `IAudioSessionControl2` (süreç kimliği) → `ISimpleAudioVolume`.
//!
//! SMTC oturumunun uygulama kimliği (AUMID) ses oturumunun süreciyle eşlenir ([`matches`]).
//! Tarayıcılarda bütün sekmeler aynı süreçten çaldığı için ayar tarayıcının tamamınadır.
//!
//! COM dairesindeki bir iş parçacığında çağrılır (medya iş parçacığı, MTA).

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::core::{Interface, PWSTR};

/// Uygulamanın ses düzeyi (0–1) ve sessizliği.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppVolume {
    pub level: f32,
    pub muted: bool,
}

/// `aumid` uygulamasının ses oturumları; uygulama ses çıkışı açmadıysa boş.
pub struct AppSessions {
    list: Vec<(ISimpleAudioVolume, bool)>,
}

impl AppSessions {
    pub fn find(aumid: &str) -> Self {
        Self {
            list: sessions(aumid).unwrap_or_default(),
        }
    }

    /// Düzey: sesi çalan oturumun, yoksa ilkinin.
    pub fn get(&self) -> Option<AppVolume> {
        let (v, _) = self.list.iter().find(|s| s.1).or(self.list.first())?;
        // SAFETY: Arayüz bu iş parçacığının COM dairesinde alındı; yalnızca değer okunur.
        unsafe {
            Some(AppVolume {
                level: v.GetMasterVolume().ok()?,
                muted: v.GetMute().ok()?.as_bool(),
            })
        }
    }

    /// Bütün oturumların düzeyini ayarlar.
    pub fn set_level(&self, level: f32) {
        for (v, _) in &self.list {
            // SAFETY: Yalnızca sayısal değer yazılır; olay bağlamı yok.
            let _ = unsafe { v.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null()) };
        }
    }

    pub fn set_muted(&self, muted: bool) {
        for (v, _) in &self.list {
            // SAFETY: Yalnızca mantıksal değer yazılır; olay bağlamı yok.
            let _ = unsafe { v.SetMute(muted, std::ptr::null()) };
        }
    }
}

fn sessions(aumid: &str) -> windows::core::Result<Vec<(ISimpleAudioVolume, bool)>> {
    let mut out = Vec::new();
    // SAFETY: COM nesneleri bu blokta alınır ve başvuru sayımıyla bırakılır; çıkış değerleri
    // yereldir.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        // Uygulama varsayılan dışında bir çıkışa yönlendirilmiş olabilir: hepsine bakılır.
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for d in 0..all.GetCount()? {
            let Ok(mgr) = all
                .Item(d)
                .and_then(|dev| dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
            else {
                continue;
            };
            let Ok(list) = mgr.GetSessionEnumerator() else {
                continue;
            };
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(c) = list
                    .GetSession(i)
                    .and_then(|c| c.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let state = c.GetState().unwrap_or(AudioSessionStateExpired);
                let Ok(pid) = c.GetProcessId() else { continue };
                if state == AudioSessionStateExpired || pid == 0 {
                    continue;
                }
                let Some(path) = crate::app_icon::process_image_path(pid) else {
                    continue;
                };
                if matches(aumid, &path, family(pid).as_deref())
                    && let Ok(v) = c.cast::<ISimpleAudioVolume>()
                {
                    out.push((v, state == AudioSessionStateActive));
                }
            }
        }
    }
    Ok(out)
}

/// Mağaza uygulamasının paket ailesi; paketsiz süreçte `None`.
fn family(pid: u32) -> Option<String> {
    // SAFETY: Tanıtıcı yalnızca sorgu hakkıyla açılır ve bu blokta kapatılır; tampon ve
    // uzunluğu yerel.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let r = GetPackageFamilyName(h, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(h);
        (r == ERROR_SUCCESS).then(|| {
            let n = (len as usize).saturating_sub(1).min(buf.len());
            String::from_utf16_lossy(&buf[..n])
        })
    }
}

/// Ses oturumunun süreci bu uygulamanın mı: mağaza uygulamasında paket ailesi, diğerlerinde
/// exe adı karşılaştırılır.
pub fn matches(aumid: &str, exe_path: &str, family: Option<&str>) -> bool {
    if let Some((pkg, _)) = aumid.split_once('!') {
        return family.is_some_and(|f| f.eq_ignore_ascii_case(pkg));
    }
    let name = |s: &str| {
        let s = s.rsplit(['\\', '/']).next().unwrap_or(s).to_lowercase();
        s.strip_suffix(".exe").map_or(s.clone(), str::to_owned)
    };
    let (app, exe) = (name(aumid), name(exe_path));
    if app.is_empty() || exe.is_empty() {
        return false;
    }
    // Firefox kimlik olarak kurulum yolunun özetini verir.
    if app.len() >= 12 && app.chars().all(|c| c.is_ascii_hexdigit()) {
        return exe == "firefox";
    }
    // "com.squirrel.TIDAL.TIDAL", "Chrome._crx_…", "OperaSoftware.OperaWebBrowser…".
    app == exe || exe.len() >= 4 && app.contains(&exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_match_players() {
        let m = |a, e, f| matches(a, e, f);
        let spotify = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0";
        assert!(m(
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            r"C:\Program Files\WindowsApps\x\Spotify.exe",
            Some(spotify)
        ));
        assert!(!m(
            "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
            r"C:\x\Spotify.exe",
            Some(spotify)
        ));
        assert!(!m("A.B_c!App", r"C:\x\app.exe", None));
        assert!(m("Spotify.exe", r"C:\x\Spotify.exe", None));
        assert!(m("Chrome", r"C:\x\chrome.exe", None));
        assert!(m("MSEdge", r"C:\x\msedge.exe", None));
        assert!(m("308046B0AF4A39CB", r"C:\x\firefox.exe", None));
        assert!(!m("308046B0AF4A39CB", r"C:\x\chrome.exe", None));
        assert!(m("com.squirrel.TIDAL.TIDAL", r"C:\x\TIDAL.exe", None));
        assert!(!m("Chrome", r"C:\x\vlc.exe", None));
        assert!(!m("", r"C:\x\vlc.exe", None));
    }

    /// Ses oturumları okunur; değer değiştirilmez.
    #[test]
    fn unknown_app_has_no_session() {
        let _mta = crate::com::MtaGuard::enter();
        assert_eq!(AppSessions::find("yok-boyle-bir-uygulama").get(), None);
    }

    /// Elle: kurulu oynatıcıların ses oturumu bulunuyor mu (yalnızca okur).
    /// `cargo test -p ng-platform audio -- --ignored --nocapture`
    #[test]
    #[ignore = "çalan bir oynatıcı ister"]
    fn live_players() {
        let _mta = crate::com::MtaGuard::enter();
        for a in [
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
            "Chrome",
            "MSEdge",
            "308046B0AF4A39CB",
        ] {
            println!("{a}: {:?}", AppSessions::find(a).get());
        }
    }
}
