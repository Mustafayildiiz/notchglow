// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows bildirim sesi (P-03). Ses dosyası dağıtılmaz: kullanıcının ses şemasındaki
//! sistem bildirimi çalınır ve Windows'un sistem sesleri düzeyine uyar.

use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_SYSTEM};
use windows::core::w;

/// Bildirim sesini başlatır ve beklemeden döner. Şemada ses atanmamışsa sessiz kalır;
/// çalınamazsa `false`.
pub fn notify() -> bool {
    // SAFETY: Takma ad sabit ve sıfırla biten bir dizidir; modül tanıtıcısı gerekmez.
    unsafe {
        PlaySoundW(
            w!("SystemNotification"),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM,
        )
    }
    .as_bool()
}
