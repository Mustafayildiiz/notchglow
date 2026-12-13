// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Global kısayol (N-04): `RegisterHotKey`, döngü penceresine `WM_HOTKEY`.
//!
//! Kısayol yalnızca basıldığını bildirir; tuş vuruşu okunmaz veya saklanmaz (E-11).

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey,
};

/// Ayrıştırılmış kısayol: değiştirici bayrakları (`MOD_*`, `MOD_NOREPEAT` dahil) ve sanal
/// tuş kodu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyError {
    /// Kısayol metni anlaşılamadı.
    Parse,
    /// Kısayol başka bir uygulamada kayıtlı veya sistem tarafından ayrılmış.
    InUse,
}

impl HotkeyError {
    /// Log için sabit tür.
    pub const fn kind(self) -> &'static str {
        match self {
            HotkeyError::Parse => "hotkey_parse_failed",
            HotkeyError::InUse => "hotkey_in_use",
        }
    }
}

/// `"Win+Alt+N"` biçimini ayrıştırır (büyük/küçük harf duyarsız). En az bir değiştirici
/// gerekir; tuş harf, rakam, `F1`–`F24` veya `Space` olabilir.
pub fn parse(spec: &str) -> Option<Hotkey> {
    let mut modifiers = MOD_NOREPEAT.0;
    let mut vk = None;
    let parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    let (last, mods) = parts.split_last()?;
    for m in mods {
        modifiers |= match m.to_ascii_lowercase().as_str() {
            "win" => MOD_WIN.0,
            "alt" => MOD_ALT.0,
            "ctrl" | "control" => MOD_CONTROL.0,
            "shift" => MOD_SHIFT.0,
            _ => return None,
        };
    }
    if modifiers == MOD_NOREPEAT.0 {
        return None;
    }
    let key = last.to_ascii_uppercase();
    let b = key.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        vk = Some(u32::from(b[0]));
    } else if key == "SPACE" {
        vk = Some(0x20);
    } else if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        vk = Some(0x70 + n - 1);
    }
    Some(Hotkey { modifiers, vk: vk? })
}

/// Basılan birleşimden `parse`'ın okuduğu kısayol metni üretir (`"Win+Ctrl+Alt+Shift+N"`
/// sırasıyla). Değiştirici yoksa ya da tuş desteklenmiyorsa `None`.
pub fn spec_from(win: bool, ctrl: bool, alt: bool, shift: bool, vk: u32) -> Option<String> {
    let key = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x20 => "Space".to_owned(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        _ => return None,
    };
    let mut parts: Vec<&str> = Vec::new();
    for (on, name) in [(win, "Win"), (ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
        if on {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        return None;
    }
    let mut out = parts.join("+");
    out.push('+');
    out.push_str(&key);
    Some(out)
}

/// Döngü penceresine bağlı kısayol kaydı. Yalnızca UI iş parçacığında kullanılır.
#[derive(Debug, Clone, Copy)]
pub struct HotkeyHandle {
    pub(crate) hwnd: isize,
}

impl HotkeyHandle {
    /// Kısayolu `id` ile kaydeder; basılınca döngü `Signal::Hotkey(id)` verir.
    pub fn register(self, id: i32, spec: &str) -> Result<(), HotkeyError> {
        let hk = parse(spec).ok_or(HotkeyError::Parse)?;
        // SAFETY: Döngü penceresi bu iş parçacığına aittir; kayıt yalnızca tanıtıcı ve
        // tamsayı parametreleri kullanır.
        unsafe {
            RegisterHotKey(
                Some(HWND(self.hwnd as *mut _)),
                id,
                HOT_KEY_MODIFIERS(hk.modifiers),
                hk.vk,
            )
        }
        .map_err(|_| HotkeyError::InUse)
    }

    pub fn unregister(self, id: i32) {
        // SAFETY: Döngü penceresi bu iş parçacığına aittir; kayıtlı olmayan kimlik
        // zararsızca hata döner.
        let _ = unsafe { UnregisterHotKey(Some(HWND(self.hwnd as *mut _)), id) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_variants() {
        let n = parse("Win+Alt+N").unwrap();
        assert_eq!(n.vk, u32::from(b'N'));
        assert_eq!(n.modifiers, MOD_WIN.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
        assert_eq!(parse(" win + alt + n "), Some(n));
        assert_eq!(parse("Ctrl+Shift+F12").unwrap().vk, 0x7B);
        assert_eq!(parse("Control+1").unwrap().vk, u32::from(b'1'));
        assert_eq!(parse("Alt+Space").unwrap().vk, 0x20);
    }

    #[test]
    fn spec_from_round_trips_through_parse() {
        let s = spec_from(true, false, true, false, u32::from(b'N')).unwrap();
        assert_eq!(s, "Win+Alt+N");
        assert_eq!(parse(&s), parse("Win+Alt+N"));
        assert_eq!(
            spec_from(false, true, false, true, 0x7B).as_deref(),
            Some("Ctrl+Shift+F12")
        );
        assert_eq!(
            spec_from(false, false, true, false, 0x20).as_deref(),
            Some("Alt+Space")
        );
        assert_eq!(spec_from(false, false, false, false, u32::from(b'N')), None);
        assert_eq!(spec_from(true, false, false, false, 0x1B), None, "Esc");
        for vk in (0x70..=0x87).chain(0x30..=0x39).chain(0x41..=0x5A) {
            let s = spec_from(false, true, false, false, vk).unwrap();
            assert!(parse(&s).is_some(), "{s}");
        }
    }

    #[test]
    fn rejects_bad_input() {
        // Odak modunun varsayılanı (F-06) çözülür ve notch kısayolundan farklıdır.
        assert!(parse("Win+Alt+O").is_some());
        assert_ne!(parse("Win+Alt+O"), parse("Win+Alt+N"));
        for s in [
            "",
            "N",
            "Win+",
            "Win+Hyper+N",
            "Alt+F25",
            "Alt+F0",
            "Alt+NN",
            "Win+Alt+Ö",
        ] {
            assert_eq!(parse(s), None, "{s:?}");
        }
    }

    /// Masaüstü oturumu gerekir (CI'da kararsız): `cargo test -p ng-platform -- --ignored`.
    #[test]
    #[ignore = "masaüstü oturumu gerekir"]
    fn register_and_unregister() {
        let lp = crate::event_loop::EventLoop::new().unwrap();
        let h = lp.hotkeys();
        // Kullanılmayan bir birleşim; çakışırsa InUse döner, panik yok.
        match h.register(0x4F00, "Ctrl+Alt+Shift+F24") {
            Ok(()) => h.unregister(0x4F00),
            Err(e) => assert_eq!(e, HotkeyError::InUse),
        }
        assert_eq!(h.register(1, "bozuk"), Err(HotkeyError::Parse));
    }
}
