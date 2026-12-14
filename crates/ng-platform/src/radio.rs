// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kablosuz radyo olayları (E-05 Bluetooth radyo, E-08 kablosuz radyolar; spike 06).
//!
//! Belgelenmiş WinRT `Windows.Devices.Radios::Radio` kullanılır; belgelenmemiş kayıt defteri
//! anahtarı okunmaz (spike 06 kararı). Polling yok (NF-04).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};

use crate::com::MtaGuard;

/// Radyo izlemesinden çıkan olaylar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioEvent {
    /// Bluetooth radyo açıldı (`true`) veya kapandı (`false`) (E-05).
    Bluetooth(bool),
    /// Mevcut kablosuz radyoların hepsi kapalı (`true`) veya en az biri açıldı (`false`) (E-08).
    AllOff(bool),
}

/// Bilinen radyoların açık/kapalı durumunu birleştirir (saf, test edilir).
#[derive(Debug, Default)]
pub(crate) struct RadioTracker {
    radios: HashMap<usize, (RadioKind, bool)>,
    all_off: Option<bool>,
}

impl RadioTracker {
    pub(crate) fn seed(&mut self, id: usize, kind: RadioKind, on: bool) {
        self.radios.insert(id, (kind, on));
        self.all_off = self.compute_all_off();
    }

    pub(crate) fn update(&mut self, id: usize, kind: RadioKind, on: bool) -> Vec<RadioEvent> {
        let prev = self.radios.insert(id, (kind, on)).map(|(_, o)| o);
        let mut out = Vec::new();
        if kind == RadioKind::Bluetooth && prev != Some(on) {
            out.push(RadioEvent::Bluetooth(on));
        }
        if let Some(now_off) = self.compute_all_off() {
            let before = self.all_off.replace(now_off);
            if before.is_some() && before != Some(now_off) {
                out.push(RadioEvent::AllOff(now_off));
            }
        }
        out
    }

    fn compute_all_off(&self) -> Option<bool> {
        let mut seen = false;
        let mut any_on = false;
        for (kind, on) in self.radios.values() {
            if matches!(
                *kind,
                RadioKind::WiFi | RadioKind::Bluetooth | RadioKind::MobileBroadband
            ) {
                seen = true;
                any_on |= *on;
            }
        }
        seen.then_some(!any_on)
    }
}

/// Düşünce arka plan WinRT iş parçacığını ve radyo aboneliklerini temizler.
pub struct RadioWatch {
    stop_ev: isize,
    thread: Option<JoinHandle<()>>,
}

impl RadioWatch {
    pub fn start(on_event: impl Fn(RadioEvent) + Send + Sync + 'static) -> Option<Self> {
        // SAFETY: İsimsiz kapanış olayı.
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        let stop_raw = stop_ev.0 as isize;
        let emit: Arc<dyn Fn(RadioEvent) + Send + Sync> = Arc::new(on_event);
        let thread = std::thread::Builder::new()
            .name("ng-radio".into())
            .spawn(move || run(stop_raw, emit))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadı.
            let _ = unsafe { CloseHandle(stop_ev) };
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            thread: Some(thread),
        })
    }
}

impl Drop for RadioWatch {
    fn drop(&mut self) {
        // SAFETY: İş parçacığı katılana dek tanıtıcı açık.
        unsafe {
            let _ = SetEvent(HANDLE(self.stop_ev as *mut _));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: İş parçacığı bitti.
        unsafe {
            let _ = CloseHandle(HANDLE(self.stop_ev as *mut _));
        }
    }
}

fn run(stop_raw: isize, emit: Arc<dyn Fn(RadioEvent) + Send + Sync>) {
    let _mta = MtaGuard::enter();
    let Ok(op) = Radio::GetRadiosAsync() else {
        return;
    };
    let Ok(radios) = op.join() else {
        return;
    };
    let tracker = Arc::new(Mutex::new(RadioTracker::default()));
    let mut tokens = Vec::new();
    for (idx, r) in radios.into_iter().enumerate() {
        let Ok(kind) = r.Kind() else { continue };
        if !matches!(
            kind,
            RadioKind::WiFi | RadioKind::Bluetooth | RadioKind::MobileBroadband
        ) {
            continue;
        }
        let Ok(st) = r.State() else { continue };
        let on = st == RadioState::On;
        if let Ok(mut tr) = tracker.lock() {
            tr.seed(idx, kind, on);
        }
        // Bluetooth ilk değeri SystemTracker için tohumlanır; AllOff yalnız değişimde gider.
        if kind == RadioKind::Bluetooth {
            emit(RadioEvent::Bluetooth(on));
        }
        let tr_cb = Arc::clone(&tracker);
        let emit_cb = Arc::clone(&emit);
        let handler =
            TypedEventHandler::<Radio, windows_core::IInspectable>::new(move |sender, _| {
                if let Some(s) = sender.as_ref()
                    && let Ok(st) = s.State()
                {
                    let events = tr_cb
                        .lock()
                        .map(|mut t| t.update(idx, kind, st == RadioState::On))
                        .unwrap_or_default();
                    for ev in events {
                        emit_cb(ev);
                    }
                }
                Ok(())
            });
        if let Ok(tok) = r.StateChanged(&handler) {
            tokens.push((r, tok));
        }
    }
    // SAFETY: `stop_raw` iş parçacığı kapanana dek geçerlidir; polling yoktur.
    unsafe { WaitForSingleObject(HANDLE(stop_raw as *mut _), INFINITE) };
    for (r, tok) in tokens {
        let _ = r.RemoveStateChanged(tok);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_tracker_reports_bluetooth_and_all_off_transitions() {
        let mut t = RadioTracker::default();
        t.seed(0, RadioKind::WiFi, true);
        t.seed(1, RadioKind::Bluetooth, true);
        // Yalnız Wi-Fi kapanırsa Bluetooth açık olduğu için AllOff tetiklenmez.
        assert!(t.update(0, RadioKind::WiFi, false).is_empty());
        // Ardından Bluetooth kapanınca hem Bluetooth(false) hem AllOff(true) üretilir.
        assert_eq!(
            t.update(1, RadioKind::Bluetooth, false),
            vec![RadioEvent::Bluetooth(false), RadioEvent::AllOff(true)]
        );
        // Tekrar açılınca AllOff(false).
        assert_eq!(
            t.update(0, RadioKind::WiFi, true),
            vec![RadioEvent::AllOff(false)]
        );
    }
}
