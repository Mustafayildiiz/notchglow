// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Duvar saatine göre tek atımlık uyandırma: mutlak süreli beklenebilir zamanlayıcı
//! (`CreateWaitableTimerW` + `SetWaitableTimer`). Windows 8 ve sonrasında mutlak süre
//! uykuda geçen zamanı da sayar: bilgisayar uyurken dolan süre uyanınca bildirilir.
//! İş parçacığı süre dolana ya da durma işaretine kadar uyur (polling yok, NF-04).

use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateEventW, CreateWaitableTimerW, INFINITE, SetEvent, SetWaitableTimer,
    WaitForMultipleObjects,
};
use windows::core::PCWSTR;

/// 1601-01-01 ile 1970-01-01 arası, 100 ns birimiyle (`FILETIME` başlangıcı).
const UNIX_AS_FILETIME: u64 = 116_444_736_000_000_000;

/// Tanıtıcıyı iş parçacığına taşımak için değeri.
#[derive(Clone, Copy)]
struct Raw(isize);

impl Raw {
    fn of(h: HANDLE) -> Self {
        Raw(h.0 as isize)
    }

    fn handle(self) -> HANDLE {
        HANDLE(self.0 as *mut _)
    }

    fn close(self) {
        // SAFETY: Tanıtıcıyı yalnızca sahibi, kullanan kalmayınca kapatır.
        let _ = unsafe { CloseHandle(self.handle()) };
    }
}

/// Tek atımlık duvar saati alarmı. Bırakılınca iş parçacığı durur.
pub struct Alarm {
    timer: Raw,
    stop: Raw,
    thread: Option<JoinHandle<()>>,
}

impl Alarm {
    /// `fired` alarm iş parçacığında çağrılır. Kurulamazsa `None`.
    pub fn new(fired: impl Fn() + Send + 'static) -> Option<Self> {
        // SAFETY: Adsız, varsayılan güvenlikli, kendiliğinden sıfırlanan zamanlayıcı.
        let timer = Raw::of(unsafe { CreateWaitableTimerW(None, false, PCWSTR::null()) }.ok()?);
        // SAFETY: Adsız, varsayılan güvenlikli olay; başarısızlıkta hata döner.
        let Ok(stop) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
            timer.close();
            return None;
        };
        let stop = Raw::of(stop);
        let spawned = thread::Builder::new()
            .name("ng-alarm".into())
            .spawn(move || run(timer, stop, &fired));
        let Ok(thread) = spawned else {
            timer.close();
            stop.close();
            return None;
        };
        Some(Self {
            timer,
            stop,
            thread: Some(thread),
        })
    }

    /// Alarmı `at` anına kurar (öncekinin yerine geçer). Geçmiş bir an hemen çalar.
    pub fn set(&self, at: SystemTime) -> bool {
        let due = filetime(at);
        // SAFETY: Zamanlayıcı bu yapıya ait ve açık; `due` çağrı boyunca yaşar. Geri çağırma
        // yok ve bilgisayar uykudan uyandırılmaz.
        unsafe { SetWaitableTimer(self.timer.handle(), &due, 0, None, None, false) }.is_ok()
    }

    /// Kurulu alarmı iptal eder.
    pub fn clear(&self) {
        // SAFETY: Zamanlayıcı bu yapıya ait ve açık.
        let _ = unsafe { CancelWaitableTimer(self.timer.handle()) };
    }
}

/// Mutlak (UTC) süre: pozitif `FILETIME` değeri.
fn filetime(at: SystemTime) -> i64 {
    let ticks = at
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() / 100);
    let ticks = u64::try_from(ticks).unwrap_or(u64::MAX);
    i64::try_from(ticks.saturating_add(UNIX_AS_FILETIME)).unwrap_or(i64::MAX)
}

fn run(timer: Raw, stop: Raw, fired: &dyn Fn()) {
    let handles = [stop.handle(), timer.handle()];
    // SAFETY: İki tanıtıcı da iş parçacığı birleştirilene kadar açıktır.
    while unsafe { WaitForMultipleObjects(&handles, false, INFINITE) }.0 == WAIT_OBJECT_0.0 + 1 {
        fired();
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        // SAFETY: `stop` bu yapıya ait, açık bir olay tanıtıcısıdır.
        let signalled = unsafe { SetEvent(self.stop.handle()) }.is_ok();
        // İşaret verilemezse iş parçacığı tanıtıcıları kullanmayı sürdürür: ikisi de bırakılır.
        if signalled {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            self.timer.close();
            self.stop.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn fires_once_and_can_be_cleared() {
        let (tx, rx) = mpsc::channel();
        let alarm = Alarm::new(move || {
            let _ = tx.send(());
        })
        .unwrap();
        assert!(alarm.set(SystemTime::now() + Duration::from_millis(100)));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        assert!(alarm.set(SystemTime::now() + Duration::from_millis(300)));
        alarm.clear();
        assert!(rx.recv_timeout(Duration::from_millis(700)).is_err());
        // Geçmiş bir an hemen çalar.
        assert!(alarm.set(SystemTime::now() - Duration::from_secs(60)));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(alarm);
        assert!(rx.recv().is_err(), "iş parçacığı bitmeli");
    }

    #[test]
    fn filetime_epoch() {
        assert_eq!(filetime(UNIX_EPOCH), UNIX_AS_FILETIME as i64);
        assert_eq!(
            filetime(UNIX_EPOCH + Duration::from_secs(1)),
            UNIX_AS_FILETIME as i64 + 10_000_000
        );
    }
}
