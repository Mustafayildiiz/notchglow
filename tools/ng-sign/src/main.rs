// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow sürüm imzalama aracı (S-09, ADR 0018). Depo kökünden çalıştırılır:
//!
//! ```text
//! cargo run -p ng-sign -- keygen <özel-anahtar-yolu>
//! cargo run -p ng-sign -- sign <exe> <sürüm> <özel-anahtar-yolu>
//! ```
//!
//! Özel anahtar parolayla şifreli saklanır ve depoya konmaz. Parola yalnızca konsoldan,
//! yankısız okunur; komut satırından verilemez.
#![forbid(unsafe_code)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use ng_mod_update::manifest::{Manifest, exe_name, to_hex};
use ng_mod_update::{Version, public_key};
use ng_platform::console::read_secret;
use ng_platform::crypto;

/// Uygulamaya gömülen açık anahtar (depo köküne göre).
const PUBLIC_FILE: &str = "app/notchglow/update-key.pub";
const MIN_PASSWORD: usize = 12;

const USAGE: &str = "kullanım (depo kökünden):
  ng-sign keygen <özel-anahtar-yolu>
  ng-sign sign <exe> <sürüm> <özel-anahtar-yolu>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["keygen", key] => keygen(Path::new(key), Path::new(PUBLIC_FILE)),
        ["sign", exe, version, key] => sign(Path::new(exe), version, Path::new(key)),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(m) => {
            eprintln!("{m}");
            ExitCode::FAILURE
        }
    }
}

fn say(prompt: &str) -> Result<(), String> {
    print!("{prompt}");
    std::io::stdout().flush().map_err(|e| e.to_string())
}

fn password(prompt: &str) -> Result<String, String> {
    say(prompt)?;
    read_secret().map_err(|k| format!("parola okunamadı ({k}); bir terminalde çalıştırın"))
}

/// Özel anahtar yanlışlıkla commit edilmesin: çalışma klasörünün (depo) içine yazılmaz.
fn inside(dir: &Path, path: &Path) -> bool {
    let full = |p: &Path| std::path::absolute(p).map(|p| p.to_string_lossy().to_lowercase());
    match (full(dir), full(path)) {
        (Ok(d), Ok(p)) => Path::new(&p).starts_with(Path::new(&d)),
        _ => true,
    }
}

fn keygen(key: &Path, public_file: &Path) -> Result<(), String> {
    let current = fs::read_to_string(public_file).map_err(|_| {
        format!(
            "{} yok: aracı depo kökünden çalıştırın",
            public_file.display()
        )
    })?;
    if !current.trim().is_empty() {
        return Err(format!(
            "{} zaten bir anahtar içeriyor. Anahtarı değiştirmek, yayınlanmış sürümlerin \
             güncelleme almasını keser; gerçekten isteniyorsa dosyayı önce elle boşaltın.",
            public_file.display()
        ));
    }
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    if inside(&root, key) {
        return Err("özel anahtar depo klasörünün dışına yazılmalı".to_owned());
    }
    if key.exists() {
        return Err(format!("{} zaten var; üzerine yazılmaz", key.display()));
    }
    let first = password(&format!("Yeni parola (en az {MIN_PASSWORD} karakter): "))?;
    if first.chars().count() < MIN_PASSWORD {
        return Err("parola çok kısa".to_owned());
    }
    if password("Parola yeniden: ")? != first {
        return Err("parolalar aynı değil".to_owned());
    }
    let (public, private) = crypto::generate_p256().map_err(|e| e.0.to_owned())?;
    let sealed = crypto::seal(first.as_bytes(), &private).map_err(|e| e.0.to_owned())?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(key)
        .and_then(|mut f| f.write_all(&sealed).and_then(|()| f.sync_all()))
        .map_err(|e| format!("özel anahtar yazılamadı: {e}"))?;
    fs::write(public_file, format!("{}\n", to_hex(&public)))
        .map_err(|e| format!("açık anahtar yazılamadı: {e}"))?;
    println!("Özel anahtar: {} (parolayla şifreli)", key.display());
    println!("Açık anahtar: {} (commit edilir)", public_file.display());
    println!("Özel anahtarı ve parolayı yedekleyin: kaybolursa güncelleme yayınlanamaz.");
    Ok(())
}

fn tag_commit(version: &Version) -> String {
    Command::new("git")
        .args(["rev-list", "-n1", &format!("v{version}"), "--"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "yerelde bu etiket yok (git fetch --tags)".to_owned())
}

fn signature_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(".sig");
    PathBuf::from(s)
}

fn sign(exe: &Path, version: &str, key: &Path) -> Result<(), String> {
    let version = Version::parse(version).ok_or("sürüm biçimi hatalı (ör. 0.1.0-alpha.2)")?;
    let expected = exe_name(&version);
    if exe.file_name().and_then(|n| n.to_str()) != Some(expected.as_str()) {
        return Err(format!("dosya adı {expected} olmalı"));
    }
    let public = fs::read_to_string(PUBLIC_FILE)
        .ok()
        .and_then(|t| public_key(&t))
        .ok_or_else(|| format!("{PUBLIC_FILE} okunamadı ya da boş"))?;
    let bytes = fs::read(exe).map_err(|e| format!("exe okunamadı: {e}"))?;
    let manifest = Manifest::of(version.clone(), &bytes).map_err(str::to_owned)?;
    println!("Sürüm:         {version}");
    println!("Dosya:         {} ({} bayt)", exe.display(), manifest.size);
    println!("SHA-256:       {}", to_hex(&manifest.sha256));
    println!("Etiket commit: {}", tag_commit(&version));
    println!("Bu imza, dosyanın kurulu uygulamalara güncelleme olarak yüklenmesine izin verir.");
    say("İmzalamak için 'evet' yazın: ")?;
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if answer.trim() != "evet" {
        return Err("vazgeçildi".to_owned());
    }
    let sealed = fs::read(key).map_err(|e| format!("özel anahtar okunamadı: {e}"))?;
    let secret = password("Parola: ")?;
    let private: [u8; crypto::PRIVATE_LEN] = crypto::open(secret.as_bytes(), &sealed)
        .map_err(|_| "parola yanlış ya da anahtar dosyası bozuk")?
        .try_into()
        .map_err(|_| "anahtar dosyası bozuk")?;
    let text = manifest.sign(&private).map_err(str::to_owned)?;
    // Gömülü açık anahtarla doğrulanmayan imza yayınlanmasın.
    Manifest::verify(text.as_bytes(), &public)
        .map_err(|_| format!("özel anahtar {PUBLIC_FILE} ile eşleşmiyor"))?;
    let out = signature_path(exe);
    fs::write(&out, text).map_err(|e| format!("imza yazılamadı: {e}"))?;
    println!("İmza: {}", out.display());
    Ok(())
}
