// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Konsol: yankısız satır okuma (imzalama aracının parolası, ADR 0018).

use std::io::BufRead;

use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, GetConsoleMode, GetStdHandle,
    STD_INPUT_HANDLE, SetConsoleMode,
};

/// Konsol kipini geri yükler (panikte ve hatada da).
struct Restore(windows::Win32::Foundation::HANDLE, CONSOLE_MODE);

impl Drop for Restore {
    fn drop(&mut self) {
        // SAFETY: Tutamaç sürecin standart girdisi; kip `GetConsoleMode`'dan okunmuştu.
        let _ = unsafe { SetConsoleMode(self.0, self.1) };
    }
}

/// Klavyeden bir satırı ekrana yazdırmadan okur. Girdi konsol değilse (boru, dosya) hata:
/// parola betikten ya da komut satırından verilemez.
pub fn read_secret() -> Result<String, &'static str> {
    // SAFETY: Standart tutamaç sorgusu; tutamaç sahiplenilmez.
    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.map_err(|_| "console_handle")?;
    let mut mode = CONSOLE_MODE::default();
    // SAFETY: Çıkış parametresi yerel.
    unsafe { GetConsoleMode(handle, &mut mode) }.map_err(|_| "not_a_console")?;
    let _restore = Restore(handle, mode);
    // SAFETY: Aynı tutamaç; yalnızca yankı kapatılır.
    unsafe { SetConsoleMode(handle, (mode & !ENABLE_ECHO_INPUT) | ENABLE_LINE_INPUT) }
        .map_err(|_| "console_mode")?;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|_| "console_read")?;
    println!();
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}
