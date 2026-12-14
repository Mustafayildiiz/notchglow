// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sistem ses çıkışı ve mikrofon sessize alma olayları (E-03, X-04).
//!
//! Belgelenmiş Core Audio COM arayüzleri kullanılır (`IMMDeviceEnumerator`,
//! `IAudioEndpointVolumeCallback`, `IMMNotificationClient`), polling yok. Varsayılan çıkış
//! (`eRender`) ya da giriş (`eCapture`) aygıtı değişince abonelik o iş parçacığında yenilenir.

use std::sync::Arc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eCapture, eConsole,
    eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::{PCWSTR, implement};

use crate::com::MtaGuard;

/// Sistem ses çıkışı veya mikrofonunda gözlenen değişim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioChange {
    Volume { percent: u8, muted: bool },
    Mic { muted: bool },
}

/// Düşünce arka plan MTA iş parçacığını ve COM aboneliklerini temizler.
pub struct AudioWatch {
    stop_ev: isize,
    rebind_ev: isize,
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
        let stop_raw = stop_ev.0 as isize;
        let rebind_raw = rebind_ev.0 as isize;
        let emit: Arc<dyn Fn(AudioChange) + Send + Sync> = Arc::new(on_event);
        let thread = std::thread::Builder::new()
            .name("ng-audio".into())
            .spawn(move || run(stop_raw, rebind_raw, emit))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadığı için tanıtıcılar yalnızca bu blokta kapanır.
            unsafe {
                let _ = CloseHandle(stop_ev);
                let _ = CloseHandle(rebind_ev);
            }
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            rebind_ev: rebind_raw,
            thread: Some(thread),
        })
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

fn bind(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    mic: bool,
    emit: &Arc<dyn Fn(AudioChange) + Send + Sync>,
) -> Option<Binding> {
    // SAFETY: MTA iş parçacığındayız; çıkış nesneleri COM başvuru sayımıyla yönetilir.
    unsafe {
        let dev = enumerator.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
        let endpoint: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        let muted = endpoint.GetMute().ok()?.as_bool();
        let change = if mic {
            AudioChange::Mic { muted }
        } else {
            let level = endpoint.GetMasterVolumeLevelScalar().ok()?;
            AudioChange::Volume {
                percent: scalar_to_percent(level),
                muted,
            }
        };
        emit(change);
        let cb: IAudioEndpointVolumeCallback = VolumeCb {
            mic,
            emit: Arc::clone(emit),
        }
        .into();
        endpoint.RegisterControlChangeNotify(&cb).ok()?;
        Some(Binding { endpoint, cb })
    }
}

fn run(stop_raw: isize, rebind_raw: isize, emit: Arc<dyn Fn(AudioChange) + Send + Sync>) {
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

    let mut render = bind(&enumerator, eRender, false, &emit);
    let mut capture = bind(&enumerator, eCapture, true, &emit);
    let handles = [HANDLE(stop_raw as *mut _), HANDLE(rebind_raw as *mut _)];
    loop {
        // SAFETY: İki olay tanıtıcısı `Drop` bitene dek geçerlidir; polling yoktur.
        let w = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if w.0 != 1 {
            break;
        }
        drop(render.take());
        drop(capture.take());
        render = bind(&enumerator, eRender, false, &emit);
        capture = bind(&enumerator, eCapture, true, &emit);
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
