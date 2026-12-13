// SPDX-License-Identifier: LicenseRef-NotchGlow
//! COM dairesi. Arka plan iş parçacıkları (ör. medya modülünün SMTC iş parçacığı) WinRT
//! çağrılarından önce çok iş parçacıklı daireye (MTA) girer. UI iş parçacığı STA'dır
//! (ADR 0006); orada kullanılmaz.

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Bu iş parçacığını MTA'ya sokar; bırakılınca daireden çıkar. İş parçacığına bağlıdır
/// (`Send` değil): aynı iş parçacığında oluşturulup bırakılmalıdır.
pub struct MtaGuard {
    joined: bool,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl MtaGuard {
    /// İş parçacığı zaten başka bir dairedeyse (`RPC_E_CHANGED_MODE`) mevcut daire
    /// kullanılır ve bırakmada çıkış yapılmaz.
    pub fn enter() -> Self {
        // SAFETY: Ayrılmış parametre `None`; çağrı yalnızca bu iş parçacığının dairesini
        // değiştirir. Başarılıysa (S_OK veya S_FALSE) eşleşen `CoUninitialize` Drop'ta
        // aynı iş parçacığında yapılır (tür `Send` değil).
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            joined: hr.is_ok(),
            _not_send: std::marker::PhantomData,
        }
    }

    /// Daireye bu koruyucu ile girildi mi.
    pub fn joined(&self) -> bool {
        self.joined
    }
}

impl Drop for MtaGuard {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: `enter`'deki başarılı `CoInitializeEx` ile eşleşir; aynı iş
            // parçacığındayız (tür `Send` değil).
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enters_mta_on_fresh_thread() {
        std::thread::spawn(|| {
            let g = MtaGuard::enter();
            assert!(g.joined());
            // İkinci giriş S_FALSE döner, o da sayılır ve ayrıca bırakılır.
            let g2 = MtaGuard::enter();
            assert!(g2.joined());
        })
        .join()
        .unwrap();
    }
}
