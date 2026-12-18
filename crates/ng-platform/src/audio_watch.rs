// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem ses çıkışı ve mikrofon sessize alma olayları (E-03, X-04).
//!
//! Belgelenmiş Core Audio COM arayüzleri kullanılır (`IMMDeviceEnumerator`,
//! `IAudioEndpointVolumeCallback`, `IMMNotificationClient`), polling yok. Varsayılan çıkış
//! (`eRender`) ya da giriş (`eCapture`) aygıtı değişince abonelik o iş parçacığında yenilenir.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::{PCWSTR, implement};

use crate::com::MtaGuard;

/// Sistem ses çıkışı veya mikrofonunda gözlenen değişim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioChange {
    Volume { percent: u8, muted: bool },
    Mic { muted: bool },
    OutputDevice { name: String },
}

/// Etkin ses çıkış/giriş uç noktası (`T-17`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioEndpoint {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Sistem ses çıkışında veya girişinde uygulanacak denetim komutu (E-03, X-04, T-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioCmd {
    SetVolume(u8),
    ToggleMute,
    ToggleMicMute,
}

/// Düşünce arka plan MTA iş parçacığını ve COM aboneliklerini temizler.
pub struct AudioWatch {
    stop_ev: isize,
    rebind_ev: isize,
    cmd_ev: isize,
    pending_cmd: Arc<Mutex<Option<AudioCmd>>>,
    thread: Option<JoinHandle<()>>,
}

impl AudioWatch {
    pub fn start(on_event: impl Fn(AudioChange) + Send + Sync + 'static) -> Option<Self> {
        // SAFETY: İsimsiz kapanış olayı.
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        // SAFETY: İsimsiz otomatik sıfırlamalı olay.
        let rebind_ev = unsafe { CreateEventW(None, false, false, None) };
        let rebind_ev = match rebind_ev {
            Ok(h) => h,
            Err(_) => {
                // SAFETY: `stop_ev` yeni açıldı.
                let _ = unsafe { CloseHandle(stop_ev) };
                return None;
            }
        };
        // SAFETY: İsimsiz otomatik sıfırlamalı komut olayı.
        let cmd_ev = unsafe { CreateEventW(None, false, false, None) };
        let cmd_ev = match cmd_ev {
            Ok(h) => h,
            Err(_) => {
                // SAFETY: `stop_ev` ve `rebind_ev` yeni açıldı.
                unsafe {
                    let _ = CloseHandle(stop_ev);
                    let _ = CloseHandle(rebind_ev);
                }
                return None;
            }
        };
        let stop_raw = stop_ev.0 as isize;
        let rebind_raw = rebind_ev.0 as isize;
        let cmd_raw = cmd_ev.0 as isize;
        let pending_cmd: Arc<Mutex<Option<AudioCmd>>> = Arc::new(Mutex::new(None));
        let cmd_in = Arc::clone(&pending_cmd);
        let emit: Arc<dyn Fn(AudioChange) + Send + Sync> = Arc::new(on_event);
        let thread = std::thread::Builder::new()
            .name("ng-audio".into())
            .spawn(move || run(stop_raw, rebind_raw, cmd_raw, cmd_in, emit))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadığı için tanıtıcılar yalnızca bu blokta kapanır.
            unsafe {
                let _ = CloseHandle(stop_ev);
                let _ = CloseHandle(rebind_ev);
                let _ = CloseHandle(cmd_ev);
            }
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            rebind_ev: rebind_raw,
            cmd_ev: cmd_raw,
            pending_cmd,
            thread: Some(thread),
        })
    }

    /// Varsayılan çıkış ses düzeyini arka plan iş parçacığında ayarlar (0..=100).
    pub fn set_volume(&self, percent: u8) {
        self.send_cmd(AudioCmd::SetVolume(percent.min(100)));
    }

    /// Varsayılan çıkışın sessiz durumunu değiştirir.
    pub fn toggle_mute(&self) {
        self.send_cmd(AudioCmd::ToggleMute);
    }

    /// Varsayılan mikrofon girişinin sessiz durumunu değiştirir (`T-11`).
    pub fn toggle_mic_mute(&self) {
        self.send_cmd(AudioCmd::ToggleMicMute);
    }

    fn send_cmd(&self, cmd: AudioCmd) {
        if let Ok(mut g) = self.pending_cmd.lock() {
            *g = Some(cmd);
        }
        // SAFETY: `cmd_ev` arka plan iş parçacığı bitene kadar açık tutulur.
        let _ = unsafe { SetEvent(HANDLE(self.cmd_ev as *mut _)) };
    }
}

impl Drop for AudioWatch {
    fn drop(&mut self) {
        // SAFETY: Tanıtıcılar `thread` bitene dek kapatılmaz.
        unsafe {
            let _ = SetEvent(HANDLE(self.stop_ev as *mut _));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: İş parçacığı bitti, son kez kapanır.
        unsafe {
            let _ = CloseHandle(HANDLE(self.stop_ev as *mut _));
            let _ = CloseHandle(HANDLE(self.rebind_ev as *mut _));
            let _ = CloseHandle(HANDLE(self.cmd_ev as *mut _));
        }
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCb {
    mic: bool,
    emit: Arc<dyn Fn(AudioChange) + Send + Sync>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCb_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows_core::Result<()> {
        if pnotify.is_null() {
            return Ok(());
        }
        // SAFETY: COM çağrısı boyunca `pnotify` geçerlidir.
        let data = unsafe { &*pnotify };
        let muted = data.bMuted.as_bool();
        let change = if self.mic {
            AudioChange::Mic { muted }
        } else {
            AudioChange::Volume {
                percent: scalar_to_percent(data.fMasterVolume),
                muted,
            }
        };
        (self.emit)(change);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceCb {
    rebind_ev: isize,
}

impl IMMNotificationClient_Impl for DeviceCb_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> windows_core::Result<()> {
        if role == eConsole && (flow == eRender || flow == eCapture) {
            // SAFETY: `rebind_ev` arka plan iş parçacığı bitene kadar açık tutulur.
            let _ = unsafe { SetEvent(HANDLE(self.rebind_ev as *mut _)) };
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _: &PCWSTR,
        _: &windows::Win32::Foundation::PROPERTYKEY,
    ) -> windows_core::Result<()> {
        Ok(())
    }
}

struct Binding {
    endpoint: IAudioEndpointVolume,
    cb: IAudioEndpointVolumeCallback,
}

impl Drop for Binding {
    fn drop(&mut self) {
        // SAFETY: Callback bu `endpoint`'e kaydedildi; aynı MTA dairesinden çıkarılır.
        let _ = unsafe { self.endpoint.UnregisterControlChangeNotify(&self.cb) };
    }
}

fn read_device_info(dev: &IMMDevice) -> Option<(String, String)> {
    // SAFETY: `dev` bu MTA dairesinde alındı; GetId ve PropVariantToStringAlloc
    // çıktıları `CoTaskMemFree` ile serbest bırakılır.
    unsafe {
        let id_pw = dev.GetId().ok()?;
        let id = id_pw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id_pw.0 as *const _));
        let mut name = String::new();
        if let Ok(store) = dev.OpenPropertyStore(STGM_READ)
            && let Ok(mut pv) = store.GetValue(&PKEY_Device_FriendlyName)
        {
            if let Ok(pw) = PropVariantToStringAlloc(&raw const pv) {
                name = pw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pw.0 as *const _));
            }
            let _ = PropVariantClear(&raw mut pv);
        }
        Some((id, name))
    }
}

fn bind_render(
    enumerator: &IMMDeviceEnumerator,
    emit: &Arc<dyn Fn(AudioChange) + Send + Sync>,
    last_id: &mut Option<String>,
    announce_switch: bool,
) -> Option<Binding> {
    // SAFETY: MTA iş parçacığındayız; çıkış nesneleri COM başvuru sayımıyla yönetilir.
    unsafe {
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            *last_id = None;
            return None;
        };
        let info = read_device_info(&dev);
        let new_id = info.as_ref().map(|(id, _)| id.clone());
        let switched = announce_switch && new_id.is_some() && new_id != *last_id;
        *last_id = new_id;
        let endpoint: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        let muted = endpoint.GetMute().ok()?.as_bool();
        if switched {
            if let Some((_, name)) = info
                && !name.trim().is_empty()
            {
                emit(AudioChange::OutputDevice {
                    name: name.trim().to_owned(),
                });
            }
        } else {
            let level = endpoint.GetMasterVolumeLevelScalar().ok()?;
            emit(AudioChange::Volume {
                percent: scalar_to_percent(level),
                muted,
            });
        }
        let cb: IAudioEndpointVolumeCallback = VolumeCb {
            mic: false,
            emit: Arc::clone(emit),
        }
        .into();
        endpoint.RegisterControlChangeNotify(&cb).ok()?;
        Some(Binding { endpoint, cb })
    }
}

fn bind_capture(
    enumerator: &IMMDeviceEnumerator,
    emit: &Arc<dyn Fn(AudioChange) + Send + Sync>,
) -> Option<Binding> {
    // SAFETY: MTA iş parçacığındayız; çıkış nesneleri COM başvuru sayımıyla yönetilir.
    unsafe {
        let dev = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .ok()?;
        let endpoint: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        let muted = endpoint.GetMute().ok()?.as_bool();
        emit(AudioChange::Mic { muted });
        let cb: IAudioEndpointVolumeCallback = VolumeCb {
            mic: true,
            emit: Arc::clone(emit),
        }
        .into();
        endpoint.RegisterControlChangeNotify(&cb).ok()?;
        Some(Binding { endpoint, cb })
    }
}

fn apply_cmd(render: Option<&Binding>, capture: Option<&Binding>, cmd: AudioCmd) {
    match cmd {
        AudioCmd::SetVolume(pct) => {
            let Some(b) = render else { return };
            // SAFETY: `b.endpoint` bu MTA dairesinde alındı; yalnızca ses/sessiz ayarı yazılır.
            unsafe {
                let pct = pct.min(100);
                if pct > 0 {
                    let _ = b.endpoint.SetMute(false, std::ptr::null());
                }
                let _ = b
                    .endpoint
                    .SetMasterVolumeLevelScalar(f32::from(pct) / 100.0, std::ptr::null());
            }
        }
        AudioCmd::ToggleMute => {
            let Some(b) = render else { return };
            // SAFETY: `b.endpoint` bu MTA dairesinde alındı; sessiz durumu değiştirilir.
            unsafe {
                if let Ok(muted) = b.endpoint.GetMute() {
                    let _ = b.endpoint.SetMute(!muted.as_bool(), std::ptr::null());
                }
            }
        }
        AudioCmd::ToggleMicMute => {
            let Some(b) = capture else { return };
            // SAFETY: `b.endpoint` bu MTA dairesinde alındı; mikrofon sessiz durumu değiştirilir.
            unsafe {
                if let Ok(muted) = b.endpoint.GetMute() {
                    let _ = b.endpoint.SetMute(!muted.as_bool(), std::ptr::null());
                }
            }
        }
    }
}

/// Etkin ses çıkış (`capture = false`) veya giriş (`capture = true`) aygıtlarını listeler (`T-17`).
pub fn list_endpoints(capture: bool) -> Vec<AudioEndpoint> {
    // SAFETY: Yerel COM başlatma/kapatma eşleşir; `IMMDeviceEnumerator` salt okunurdur.
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let out = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let flow = if capture { eCapture } else { eRender };
            let default_id = enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .ok()
                .and_then(|d| read_device_info(&d))
                .map(|(id, _)| id);
            let col = enumerator
                .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
                .ok()?;
            let count = col.GetCount().ok()?;
            let mut list = Vec::new();
            for i in 0..count {
                if let Ok(dev) = col.Item(i)
                    && let Some((id, name)) = read_device_info(&dev)
                    && !name.trim().is_empty()
                {
                    let is_default = default_id.as_deref() == Some(id.as_str());
                    list.push(AudioEndpoint {
                        id,
                        name: name.trim().to_owned(),
                        is_default,
                    });
                }
            }
            Some(list)
        })()
        .unwrap_or_default();
        if com_ok {
            CoUninitialize();
        }
        out
    }
}

fn run(
    stop_raw: isize,
    rebind_raw: isize,
    cmd_raw: isize,
    pending_cmd: Arc<Mutex<Option<AudioCmd>>>,
    emit: Arc<dyn Fn(AudioChange) + Send + Sync>,
) {
    let _mta = MtaGuard::enter();
    // SAFETY: MTA başlatıldıktan sonra MMDeviceEnumerator oluşturulur.
    let Ok(enumerator): windows_core::Result<IMMDeviceEnumerator> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return;
    };
    let notify: IMMNotificationClient = DeviceCb {
        rebind_ev: rebind_raw,
    }
    .into();
    // SAFETY: `notify` döngü sonunda kaldırılır.
    let registered = unsafe { enumerator.RegisterEndpointNotificationCallback(&notify) }.is_ok();

    let mut last_render_id = None;
    let mut render = bind_render(&enumerator, &emit, &mut last_render_id, false);
    let mut capture = bind_capture(&enumerator, &emit);
    let handles = [
        HANDLE(stop_raw as *mut _),
        HANDLE(rebind_raw as *mut _),
        HANDLE(cmd_raw as *mut _),
    ];
    loop {
        // SAFETY: Üç olay tanıtıcısı `Drop` bitene dek geçerlidir; polling yoktur.
        let w = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        match w.0 {
            1 => {
                drop(render.take());
                drop(capture.take());
                render = bind_render(&enumerator, &emit, &mut last_render_id, true);
                capture = bind_capture(&enumerator, &emit);
            }
            2 => {
                let cmd = pending_cmd.lock().ok().and_then(|mut g| g.take());
                if let Some(c) = cmd {
                    apply_cmd(render.as_ref(), capture.as_ref(), c);
                }
            }
            _ => break,
        }
    }
    drop(render);
    drop(capture);
    if registered {
        // SAFETY: Başarılı kaydın temizlenmesi.
        let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&notify) };
    }
}

/// 0.0..=1.0 skaler ses düzeyini 0..=100 tam yüzdesine çevirir.
pub fn scalar_to_percent(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_to_percent_clamps_and_rounds() {
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.654), 65);
        assert_eq!(scalar_to_percent(0.656), 66);
        assert_eq!(scalar_to_percent(1.4), 100);
    }
}
