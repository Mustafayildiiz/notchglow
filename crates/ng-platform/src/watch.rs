// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Klasör değişim bildirimi (V-04): `FindFirstChangeNotificationW`. İş parçacığı bir
//! değişiklik ya da durma işareti gelene kadar uyur (polling yok, NF-04).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::PCWSTR;

/// Bir kaydın art arda gelen bildirimleri bu kadar sessizlikten sonra tek bildirim olur.
const QUIET_MS: u32 = 200;

/// Tanıtıcıyı iş parçacığına taşımak için değeri.
#[derive(Clone, Copy)]
struct Raw(isize);

impl Raw {
    fn handle(self) -> HANDLE {
        HANDLE(self.0 as *mut _)
    }
}

/// Bir klasörün (alt klasörler hariç) izlenmesi. Bırakılınca iş parçacığı durur.
pub struct DirWatch {
    stop: Raw,
    thread: Option<JoinHandle<()>>,
}

impl DirWatch {
    /// `changed` izleme iş parçacığında çağrılır. Klasör açılamazsa `None`.
    pub fn new(dir: &Path, changed: impl Fn() + Send + 'static) -> Option<Self> {
        let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `path` sıfırla biten ve çağrı boyunca yaşayan bir UTF-16 dizisidir.
        let change = unsafe {
            FindFirstChangeNotificationW(
                PCWSTR(path.as_ptr()),
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
            )
        }
        .ok()?;
        // SAFETY: Adsız, varsayılan güvenlikli olay; başarısızlıkta hata döner.
        let Ok(stop) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
            // SAFETY: `change` az önce açıldı ve başka kimseye verilmedi.
            let _ = unsafe { FindCloseChangeNotification(change) };
            return None;
        };
        let (change, stop) = (Raw(change.0 as isize), Raw(stop.0 as isize));
        let thread = thread::Builder::new()
            .name("ng-watch".into())
            .spawn(move || run(change, stop, &changed));
        let mut watch = Self { stop, thread: None };
        match thread {
            Ok(t) => watch.thread = Some(t),
            Err(_) => {
                // SAFETY: İş parçacığı başlamadı; `change` yalnızca burada kapatılır.
                let _ = unsafe { FindCloseChangeNotification(change.handle()) };
                return None;
            }
        }
        Some(watch)
    }
}

/// `change` tanıtıcısının sahibidir ve çıkarken kapatır.
fn run(change: Raw, stop: Raw, changed: &dyn Fn()) {
    let handles = [stop.handle(), change.handle()];
    let signalled = |index: u32| WAIT_OBJECT_0.0 + index;
    // SAFETY: İki tanıtıcı da bu döngü boyunca açıktır: `stop` iş parçacığı birleştirildikten
    // sonra, `change` döngüden çıkınca kapatılır.
    let wait = |ms: u32| unsafe { WaitForMultipleObjects(&handles, false, ms) }.0;
    // SAFETY: `change` açık bir değişim bildirimi tanıtıcısıdır.
    let rearm = || unsafe { FindNextChangeNotification(change.handle()) }.is_ok();
    'outer: while wait(INFINITE) == signalled(1) && rearm() {
        loop {
            match wait(QUIET_MS) {
                r if r == WAIT_TIMEOUT.0 => break,
                r if r == signalled(1) && rearm() => {}
                _ => break 'outer,
            }
        }
        changed();
    }
    // SAFETY: Tanıtıcı bu iş parçacığına verildi ve bir daha kullanılmaz.
    let _ = unsafe { FindCloseChangeNotification(change.handle()) };
}

impl Drop for DirWatch {
    fn drop(&mut self) {
        // SAFETY: `stop` bu yapıya ait, açık bir olay tanıtıcısıdır.
        let signalled = unsafe { SetEvent(self.stop.handle()) }.is_ok();
        // İşaret verilemezse iş parçacığı tanıtıcıyı kullanmayı sürdürür: ikisi de bırakılır.
        if signalled {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            // SAFETY: İş parçacığı bitti ya da hiç başlamadı; tanıtıcıyı kullanan kalmadı.
            let _ = unsafe { CloseHandle(self.stop.handle()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn reports_a_file_change_once_and_stops() {
        let dir = std::env::temp_dir().join(format!("ng-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = mpsc::channel();
        let watch = DirWatch::new(&dir, move || {
            let _ = tx.send(());
        })
        .unwrap();
        // Geçici dosyaya yazıp yeniden adlandırma: uygulamanın kayıt yolu.
        std::fs::write(dir.join("a.tmp"), "x").unwrap();
        std::fs::rename(dir.join("a.tmp"), dir.join("a.toml")).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
        drop(watch);
        assert!(rx.recv().is_err(), "iş parçacığı bitmeli");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
