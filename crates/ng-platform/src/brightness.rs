// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ekran parlaklığı ayarı (E-09, X-04 HUD etkileşimi).
//!
//! Dizüstü dahili ekranları için belgelenmiş WMI (`root\WMI`, `WmiMonitorBrightnessMethods`
//! / `WmiSetBrightness`), harici monitörler için DDC/CI (`SetMonitorBrightness`) kullanılır.
//! Arka plan MTA iş parçacığı yalnızca ayar istendiğinde uyanır (polling yok); art arda
//! gelen sürükleme hedefleri birleştirilir.

use std::sync::Arc;
use std::sync::atomic::{AtomicI16, Ordering};
use std::thread::JoinHandle;

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};
use windows::core::{BOOL, BSTR, w};

use crate::com::MtaGuard;

/// Henüz bekleyen parlaklık hedefi yok.
const NONE: i16 = -1;

/// Bekleyen parlaklık hedefini tek atomik hücrede tutar (saf, test edilir).
#[derive(Debug)]
struct PendingTarget(AtomicI16);

impl PendingTarget {
    const fn new() -> Self {
        Self(AtomicI16::new(NONE))
    }

    fn push(&self, percent: u8) {
        self.0.store(i16::from(percent.min(100)), Ordering::Release);
    }

    fn take(&self) -> Option<u8> {
        let v = self.0.swap(NONE, Ordering::AcqRel);
        (0..=100).contains(&v).then_some(v as u8)
    }
}

/// Arka plan iş parçacığında ekran parlaklığını ayarlar; düşünce iş parçacığını kapatır.
pub struct BrightnessController {
    stop_ev: isize,
    set_ev: isize,
    target: Arc<PendingTarget>,
    thread: Option<JoinHandle<()>>,
}

impl BrightnessController {
    pub fn start() -> Option<Self> {
        // SAFETY: İsimsiz kapanış olayı.
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        // SAFETY: İsimsiz otomatik sıfırlamalı uyandırma olayı.
        let set_ev = unsafe { CreateEventW(None, false, false, None) };
        let set_ev = match set_ev {
            Ok(h) => h,
            Err(_) => {
                // SAFETY: `stop_ev` yeni açıldı.
                let _ = unsafe { CloseHandle(stop_ev) };
                return None;
            }
        };
        let stop_raw = stop_ev.0 as isize;
        let set_raw = set_ev.0 as isize;
        let target = Arc::new(PendingTarget::new());
        let t_in = Arc::clone(&target);
        let thread = std::thread::Builder::new()
            .name("ng-bright".into())
            .spawn(move || run(stop_raw, set_raw, t_in))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadığı için tanıtıcılar burada kapanır.
            unsafe {
                let _ = CloseHandle(stop_ev);
                let _ = CloseHandle(set_ev);
            }
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            set_ev: set_raw,
            target,
            thread: Some(thread),
        })
    }

    /// Parlaklığı 0..=100 aralığına getirir; hızlı sürüklemede ara değerler birleştirilir.
    pub fn set(&self, percent: u8) {
        self.target.push(percent);
        // SAFETY: `set_ev` arka plan iş parçacığı bitene kadar açık tutulur.
        let _ = unsafe { SetEvent(HANDLE(self.set_ev as *mut _)) };
    }
}

impl Drop for BrightnessController {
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
            let _ = CloseHandle(HANDLE(self.set_ev as *mut _));
        }
    }
}

fn run(stop_raw: isize, set_raw: isize, target: Arc<PendingTarget>) {
    let _mta = MtaGuard::enter();
    let mut wmi = connect_wmi().ok();
    let handles = [HANDLE(stop_raw as *mut _), HANDLE(set_raw as *mut _)];
    loop {
        // SAFETY: İki olay tanıtıcısı `Drop` bitene dek geçerlidir; polling yoktur.
        let w = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if w.0 != 1 {
            break;
        }
        while let Some(pct) = target.take() {
            if wmi.is_none() {
                wmi = connect_wmi().ok();
            }
            let applied_wmi = wmi.as_ref().is_some_and(|svc| set_wmi(svc, pct));
            if !applied_wmi {
                set_ddc(pct);
            }
        }
    }
}

fn connect_wmi() -> windows_core::Result<IWbemServices> {
    // SAFETY: MTA iş parçacığındayız; belgelenmiş WMI COM arayüzleri bağlanır ve vekil
    // güvenliği ayarlanır.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = locator.ConnectServer(
            &BSTR::from("root\\WMI"),
            &BSTR::default(),
            &BSTR::default(),
            &BSTR::default(),
            0,
            &BSTR::default(),
            None,
        )?;
        CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(svc)
    }
}

fn set_wmi(svc: &IWbemServices, percent: u8) -> bool {
    let class_name = BSTR::from("WmiMonitorBrightnessMethods");
    let method_name = BSTR::from("WmiSetBrightness");
    let query = BSTR::from("SELECT __RELPATH FROM WmiMonitorBrightnessMethods");
    let wql = BSTR::from("WQL");
    let mut applied = false;
    // SAFETY: WMI sınıfı, girdi parametresi ve örnek sorgusu bu kapsamda oluşturulup tüketilir.
    unsafe {
        let mut class_obj: Option<IWbemClassObject> = None;
        if svc
            .GetObject(
                &class_name,
                WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
                Some(&mut class_obj),
                None,
            )
            .is_err()
        {
            return false;
        }
        let Some(class_obj) = class_obj else {
            return false;
        };
        let mut in_sig: Option<IWbemClassObject> = None;
        if class_obj
            .GetMethod(w!("WmiSetBrightness"), 0, &mut in_sig, std::ptr::null_mut())
            .is_err()
        {
            return false;
        }
        let Some(in_sig) = in_sig else {
            return false;
        };
        let Ok(in_params) = in_sig.SpawnInstance(0) else {
            return false;
        };
        let timeout = VARIANT::from(0i32);
        let brightness = VARIANT::from(percent);
        if in_params.Put(w!("Timeout"), 0, &timeout, 0).is_err()
            || in_params.Put(w!("Brightness"), 0, &brightness, 0).is_err()
        {
            return false;
        }
        let Ok(enumerator) = svc.ExecQuery(
            &wql,
            &query,
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return false;
        };
        loop {
            let mut objs = [None];
            let mut returned = 0u32;
            if enumerator
                .Next(WBEM_INFINITE, &mut objs, &mut returned)
                .is_err()
                || returned == 0
            {
                break;
            }
            let Some(inst) = objs[0].take() else {
                break;
            };
            let mut rel_var = VARIANT::default();
            if inst
                .Get(w!("__RELPATH"), 0, &mut rel_var, None, None)
                .is_ok()
            {
                let rel_str = rel_var.to_string();
                if !rel_str.is_empty()
                    && svc
                        .ExecMethod(
                            &BSTR::from(rel_str),
                            &method_name,
                            Default::default(),
                            None,
                            &in_params,
                            None,
                            None,
                        )
                        .is_ok()
                {
                    applied = true;
                }
            }
        }
    }
    applied
}

unsafe extern "system" fn collect_monitors(
    mon: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data`, `set_ddc` içindeki yerel `Vec<HMONITOR>` göstericisidir.
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(mon);
    BOOL(1)
}

fn set_ddc(percent: u8) {
    let mut monitors: Vec<HMONITOR> = Vec::new();
    // SAFETY: `monitors` çağrı boyunca yaşar ve geri çağrı aynı iş parçacığında çalışır.
    let ok = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitors),
            LPARAM(std::ptr::from_mut(&mut monitors) as isize),
        )
    };
    if !ok.as_bool() {
        return;
    }
    for mon in monitors {
        let mut count = 0u32;
        // SAFETY: Belgelenmiş DXVA2 monitör sorgusu; dizi yereldir ve sonda bırakılır.
        unsafe {
            if GetNumberOfPhysicalMonitorsFromHMONITOR(mon, &mut count).is_err() || count == 0 {
                continue;
            }
            let mut pms = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(mon, &mut pms).is_ok() {
                for pm in &pms {
                    let _ = SetMonitorBrightness(pm.hPhysicalMonitor, u32::from(percent));
                }
                let _ = DestroyPhysicalMonitors(&pms);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_target_clamps_and_coalesces() {
        let p = PendingTarget::new();
        assert_eq!(p.take(), None);
        p.push(30);
        p.push(140);
        assert_eq!(p.take(), Some(100));
        assert_eq!(p.take(), None);
    }
}
