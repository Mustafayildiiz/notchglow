// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Exe simgesi: `icon/notchglow.ico`, bağlayıcının doğrudan aldığı `.res` dosyasına
//! çevrilir. Kaynak derleyicisi (`rc.exe`) ve ek crate gerekmez.

use std::path::PathBuf;
use std::{env, fs};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_MANIFEST: u16 = 24;
const LANGUAGE: u16 = 0x0409;

fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed=icon/notchglow.ico");
    println!("cargo:rerun-if-changed=notchglow.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return Ok(());
    }
    let ico = fs::read("icon/notchglow.ico").map_err(|e| format!("simge okunamadı: {e}"))?;
    let manifest =
        fs::read("notchglow.manifest").map_err(|e| format!("manifest okunamadı: {e}"))?;
    let res = resources(&ico, &manifest).ok_or("simge veya manifest dosyası bozuk")?;
    let out = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?).join("icon.res");
    fs::write(&out, res).map_err(|e| format!("kaynak dosyası yazılamadı: {e}"))?;
    println!("cargo:rustc-link-arg-bins={}", out.display());
    Ok(())
}

/// `.ico` + `.manifest` → `.res`: her görüntü bir `RT_ICON`, dizin bir `RT_GROUP_ICON` (1),
/// sparse kimlik bildirimi `RT_MANIFEST` (1).
fn resources(ico: &[u8], manifest: &[u8]) -> Option<Vec<u8>> {
    let word = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    let count = word(4)?;
    let mut out = Vec::new();
    // `.res` dosyasının zorunlu boş ilk kaydı.
    entry(&mut out, 0, 0, 0, &[])?;
    let mut group = Vec::new();
    group.extend_from_slice(ico.get(0..6)?);
    for i in 0..count {
        let at = 6 + 16 * usize::from(i);
        let (size, offset) = (long(at + 8)? as usize, long(at + 12)? as usize);
        let id = i + 1;
        entry(
            &mut out,
            RT_ICON,
            id,
            LANGUAGE,
            ico.get(offset..offset + size)?,
        )?;
        // Dizin kaydı `.ico` ile aynıdır; dosya konumu yerine kaynak kimliği taşır.
        group.extend_from_slice(ico.get(at..at + 12)?);
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut out, RT_GROUP_ICON, 1, LANGUAGE, &group)?;
    entry(&mut out, RT_MANIFEST, 1, LANGUAGE, manifest)?;
    Some(out)
}

fn entry(out: &mut Vec<u8>, kind: u16, name: u16, language: u16, data: &[u8]) -> Option<()> {
    out.extend_from_slice(&u32::try_from(data.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    for ordinal in [kind, name] {
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&ordinal.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes()); // veri sürümü
    let flags: u16 = if kind == 0 { 0 } else { 0x1030 };
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&language.to_le_bytes());
    out.extend_from_slice(&[0; 8]); // sürüm ve özellikler
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(4), 0);
    Some(())
}
