// SPDX-License-Identifier: LicenseRef-NotchGlow
//! "Agent'a git" (ADR 0036): hook sürecinin üst süreçlerini toplar ve sonradan onlardan
//! birinin penceresini öne getirir.

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

/// Zincirde en çok bu kadar üst süreç tutulur.
pub const MAX_ANCESTORS: usize = 12;

/// Bu sürecin üst süreçleri, en yakından uzağa. Kabukta (`explorer.exe`) durulur: onun
/// pencereleri agent'ın penceresi değildir.
pub fn ancestors() -> Vec<u32> {
    // SAFETY: Anlık görüntü burada açılıp kapatılır; kayıt boyutu verilir.
    let table = unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut table = HashMap::new();
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            table.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        table
    };
    // SAFETY: Girdisiz sorgu.
    chain(&table, unsafe { GetCurrentProcessId() })
}

fn chain(table: &HashMap<u32, (u32, String)>, from: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut at = from;
    while let Some(&(parent, _)) = table.get(&at) {
        let stop = table
            .get(&parent)
            .is_none_or(|(_, name)| name.eq_ignore_ascii_case("explorer.exe"));
        if stop || parent == 0 || out.contains(&parent) || out.len() == MAX_ANCESTORS {
            break;
        }
        out.push(parent);
        at = parent;
    }
    out
}

struct Found {
    pids: Vec<u32>,
    hint: String,
    /// (süreç sırası, başlıkta ipucu yok, pencere): en küçüğü seçilir.
    best: Option<(usize, bool, HWND)>,
}

unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data`, `focus` içindeki `Found`'a işaretçidir ve sayım boyunca yaşar.
    unsafe {
        let found = &mut *(data.0 as *mut Found);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Some(rank) = found.pids.iter().position(|&p| p == pid) else {
            return true.into();
        };
        let tool = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let mut title = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut title).max(0) as usize;
        if !IsWindowVisible(hwnd).as_bool() || tool || owned || len == 0 {
            return true.into();
        }
        let title = String::from_utf16_lossy(&title[..len]).to_lowercase();
        let plain = found.hint.is_empty() || !title.contains(&found.hint);
        if found.best.is_none_or(|(r, p, _)| (rank, plain) < (r, p)) {
            found.best = Some((rank, plain, hwnd));
        }
        true.into()
    }
}

/// Süreç kimliği: numara ve doğum anı. Numaralar yeniden kullanılır; doğum anı değişmişse
/// o artık başka bir süreçtir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pid: u32,
    born: u64,
}

fn born(pid: u32) -> Option<u64> {
    // SAFETY: Tanıtıcı burada açılıp kapatılır; çıktı yapıları yereldir.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut t = [FILETIME::default(); 4];
        let [created, exit, kernel, user] = &mut t;
        let read = GetProcessTimes(handle, created, exit, kernel, user);
        let _ = CloseHandle(handle);
        read.ok()?;
        Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// Süreçler henüz yaşarken kimliklerini alır; açılamayan atlanır.
pub fn identify(pids: &[u32]) -> Vec<Owner> {
    pids.iter()
        .filter_map(|&pid| born(pid).map(|born| Owner { pid, born }))
        .collect()
}

fn live(owners: &[Owner], born: impl Fn(u32) -> Option<u64>) -> Vec<u32> {
    owners
        .iter()
        .filter(|o| born(o.pid) == Some(o.born))
        .map(|o| o.pid)
        .collect()
}

/// Süreçlerden birinin öne getirilebilecek bir penceresi var mı.
pub fn has_window(owners: &[Owner]) -> bool {
    find(owners, "").is_some()
}

/// Öndeki pencere bu süreçlerden birinin mi.
pub fn is_front(owners: &[Owner]) -> bool {
    let mut pid = 0;
    // SAFETY: Girdisiz sorgu ve yerel çıktı; geçersiz tanıtıcıda kimlik 0 kalır.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    }
    pid != 0 && live(owners, born).contains(&pid)
}

/// Süreçlerden (yakından uzağa) birinin penceresi; `hint` başlıkta geçen pencere yeğlenir
/// (aynı uygulamada birden çok proje açıkken).
fn find(owners: &[Owner], hint: &str) -> Option<HWND> {
    let pids = live(owners, born);
    if pids.is_empty() {
        return None;
    }
    let mut found = Found {
        pids,
        hint: hint.to_lowercase(),
        best: None,
    };
    // SAFETY: Geri çağrım yalnızca bu çağrı süresince `found`'a erişir.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut Found as isize));
    }
    found.best.map(|(_, _, hwnd)| hwnd)
}

/// Pencereyi öne getirir; bulunamazsa ya da Windows izin vermezse `false`.
pub fn focus(owners: &[Owner], hint: &str) -> bool {
    let Some(hwnd) = find(owners, hint) else {
        return false;
    };
    // SAFETY: Geçersizleşmiş tanıtıcıda çağrılar yalnızca başarısız olur.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_or_dead_process_id_is_ignored() {
        let owners = [(1, 10), (2, 20), (3, 30)].map(|(pid, born)| Owner { pid, born });
        let now = |pid| match pid {
            1 => Some(10),
            2 => Some(99),
            _ => None,
        };
        assert_eq!(live(&owners, now), [1]);
    }

    #[test]
    fn this_process_identifies_itself() {
        // SAFETY: Girdisiz sorgu.
        let me = unsafe { GetCurrentProcessId() };
        let owners = identify(&[me]);
        assert_eq!(live(&owners, born), [me]);
    }

    #[test]
    fn the_chain_stops_before_the_shell() {
        let table: HashMap<u32, (u32, String)> = [
            (10, (9, "hook.exe")),
            (9, (8, "cmd.exe")),
            (8, (7, "node.exe")),
            (7, (2, "WindowsTerminal.exe")),
            (2, (1, "Explorer.EXE")),
        ]
        .into_iter()
        .map(|(k, (p, n))| (k, (p, n.to_owned())))
        .collect();
        assert_eq!(chain(&table, 10), [9, 8, 7]);
        assert!(chain(&table, 99).is_empty());
    }
}
