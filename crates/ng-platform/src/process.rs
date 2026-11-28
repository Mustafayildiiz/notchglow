// SPDX-License-Identifier: MIT
//! Süreç CPU ve bellek ölçümü (NF-01, NF-02). `tools/ng-measure` bunu kullanır.
//!
//! - CPU zamanı: `GetProcessTimes` (çekirdek + kullanıcı, 100 ns birim; pratikte
//!   ~15,6 ms tık çözünürlüğünde birikir).
//! - Döngü sayısı: `QueryProcessCycleTime` (tık çözünürlüğü yok; boşta gerçekten
//!   sıfır mı sorusunu daha hassas yanıtlar).
//! - Bellek: `GetProcessMemoryInfo` (WorkingSetSize, PrivateUsage).

use std::mem::size_of;
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_READ,
};
use windows::Win32::System::WindowsProgramming::QueryProcessCycleTime;

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub at: Instant,
    /// Çekirdek + kullanıcı CPU zamanı, 100 ns biriminde.
    pub cpu_100ns: u64,
    pub cycles: u64,
    pub working_set: u64,
    pub private_bytes: u64,
    pub peak_working_set: u64,
}

pub struct Process {
    handle: HANDLE,
    owned: bool,
}

fn ft(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

impl Process {
    pub fn current() -> Self {
        // SAFETY: Sözde tanıtıcı döner; kapatılması gerekmez.
        let handle = unsafe { GetCurrentProcess() };
        Self {
            handle,
            owned: false,
        }
    }

    pub fn open(pid: u32) -> windows::core::Result<Self> {
        // SAFETY: Yalnızca sorgu hakkıyla açılır; tanıtıcı Drop'ta kapatılır.
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                pid,
            )?
        };
        Ok(Self {
            handle,
            owned: true,
        })
    }

    pub fn sample(&self) -> windows::core::Result<Sample> {
        let (mut c, mut e, mut k, mut u) = Default::default();
        let mut cycles = 0u64;
        let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: Bütün çıkış işaretçileri yerel değişkenlere aittir; `cb` gerçek yapı
        // boyutudur ve EX yapısı temel yapıyla aynı önekle başlar.
        unsafe {
            GetProcessTimes(self.handle, &mut c, &mut e, &mut k, &mut u)?;
            QueryProcessCycleTime(self.handle, &mut cycles)?;
            GetProcessMemoryInfo(
                self.handle,
                (&raw mut mem).cast::<PROCESS_MEMORY_COUNTERS>(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )?;
        }
        Ok(Sample {
            at: Instant::now(),
            cpu_100ns: ft(k) + ft(u),
            cycles,
            working_set: mem.WorkingSetSize as u64,
            private_bytes: mem.PrivateUsage as u64,
            peak_working_set: mem.PeakWorkingSetSize as u64,
        })
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: Tanıtıcı OpenProcess ile bu nesne için açıldı.
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }
}

/// Exe adı (büyük/küçük harf duyarsız, ör. `notchglow.exe`) ile eşleşen PID'ler.
pub fn find_pids(exe_name: &str) -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: Anlık görüntü tanıtıcısı bu blokta kapatılır; PROCESSENTRY32W'nin
    // dwSize alanı gerektiği gibi ayarlanır.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            if name.eq_ignore_ascii_case(exe_name) {
                out.push(e.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_current_process() {
        let p = Process::current();
        let a = p.sample().unwrap();
        // Biraz iş yap ki CPU zamanı ve döngü artsın.
        let mut x = 0u64;
        for i in 0..5_000_000u64 {
            x = x.wrapping_mul(31).wrapping_add(i);
        }
        std::hint::black_box(x);
        let b = p.sample().unwrap();
        assert!(a.working_set > 0 && a.private_bytes > 0);
        assert!(b.cycles > a.cycles);
        assert!(b.cpu_100ns >= a.cpu_100ns);
    }

    #[test]
    fn finds_own_exe() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy();
        assert!(find_pids(&name).contains(&std::process::id()));
    }
}
