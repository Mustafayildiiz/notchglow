// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Tek örnek kilidi: aynı oturumda ikinci NotchGlow süreci başlamaz.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::PCWSTR;

use crate::wide::wide;

pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Kilidi almaya çalışır. Başka bir örnek çalışıyorsa `None`.
    /// `name` örn. `Local\NotchGlow.SingleInstance` (oturum başına).
    pub fn acquire(name: &str) -> Option<Self> {
        let w = wide(name);
        // SAFETY: Ad tamponu çağrı boyunca yaşar. Başarılı CreateMutexW sonrasında
        // GetLastError, mutex'in önceden var olup olmadığını bildirir.
        unsafe {
            let handle = CreateMutexW(None, true, PCWSTR(w.as_ptr())).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: Tanıtıcı bu nesneye aittir ve yalnızca burada kapatılır.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_fails_until_released() {
        let name = format!("Local\\NotchGlow.Test.{}", std::process::id());
        let first = SingleInstance::acquire(&name).expect("ilk kilit");
        assert!(SingleInstance::acquire(&name).is_none());
        drop(first);
        assert!(SingleInstance::acquire(&name).is_some());
    }
}
