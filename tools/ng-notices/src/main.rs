// SPDX-License-Identifier: LicenseRef-NotchGlow
//! `THIRD-PARTY-LICENSES.txt` üretici (ADR 0016). `notchglow` exe'sine bağlanan dış
//! crate'lerin paketlerindeki lisans dosyaları toplanır; aynı metin bir kez yazılır.
//!
//! ```text
//! cargo run -p ng-notices            # dosyayı yeniden üretir
//! cargo run -p ng-notices -- --check # dosya güncel değilse hata
//! ```
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::Deserialize;

const APP: &str = "notchglow";
const TARGET: &str = "x86_64-pc-windows-msvc";
const OUTPUT: &str = "THIRD-PARTY-LICENSES.txt";

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    license: Option<String>,
    source: Option<String>,
    manifest_path: PathBuf,
    #[serde(default)]
    authors: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dep>,
}

#[derive(Deserialize)]
struct Dep {
    pkg: String,
    dep_kinds: Vec<DepKind>,
}

#[derive(Deserialize)]
struct DepKind {
    kind: Option<String>,
}

fn main() -> ExitCode {
    let check = std::env::args().skip(1).any(|a| a == "--check");
    match run(check) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(check: bool) -> Result<String, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = notices(&metadata(&root)?)?;
    let path = root.join(OUTPUT);
    if check {
        let current = fs::read_to_string(&path).map_err(|e| format!("{OUTPUT} okunamadı: {e}"))?;
        if normalize(&current) != normalize(&text) {
            return Err(format!("{OUTPUT} güncel değil: cargo run -p ng-notices"));
        }
        Ok(format!("güncel: {OUTPUT}"))
    } else {
        fs::write(&path, text).map_err(|e| format!("{OUTPUT} yazılamadı: {e}"))?;
        Ok(format!("yazıldı: {OUTPUT}"))
    }
}

fn metadata(root: &Path) -> Result<Metadata, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", TARGET])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata çalışmadı: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata okunamadı: {e}"))
}

/// Uygulamadan normal bağımlılıkla ulaşılan dış paketler (geliştirme ve derleme
/// bağımlılıkları exe'ye girmez), ada ve sürüme göre sıralı.
fn shipped(m: &Metadata) -> Result<Vec<&Package>, String> {
    let root = m
        .packages
        .iter()
        .find(|p| p.name == APP && p.source.is_none())
        .ok_or("uygulama paketi bulunamadı")?;
    let nodes: BTreeMap<&str, &Node> = m.resolve.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut seen = BTreeSet::new();
    let mut stack = vec![root.id.as_str()];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let node = nodes.get(id).ok_or("bağımlılık grafiği eksik")?;
        for d in &node.deps {
            if d.dep_kinds.iter().any(|k| k.kind.is_none()) {
                stack.push(&d.pkg);
            }
        }
    }
    let mut list: Vec<&Package> = m
        .packages
        .iter()
        .filter(|p| p.source.is_some() && seen.contains(p.id.as_str()))
        .collect();
    list.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(list)
}

/// Alınacak lisans dosyası mı. İkili lisanslarda izin verici seçenek kullanılır
/// (deny.toml): GPL metni ve Unlicense seçeneğinin dosyaları alınmaz.
fn is_license_file(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    (n.starts_with("LICENSE") || n.starts_with("LICENCE") || n.starts_with("NOTICE"))
        && !n.contains("GPL")
}

fn normalize(text: &str) -> String {
    let mut s: String = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|l| format!("{}\n", l.trim_end()))
        .collect();
    while s.ends_with("\n\n") {
        s.pop();
    }
    s
}

fn files(p: &Package) -> Result<Vec<(String, String)>, String> {
    let dir = p.manifest_path.parent().ok_or("paket klasörü yok")?;
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", p.name))?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_license_file(n))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let text =
                fs::read_to_string(dir.join(&n)).map_err(|e| format!("{}/{n}: {e}", p.name))?;
            Ok((n, normalize(&text)))
        })
        .collect()
}

fn notices(m: &Metadata) -> Result<String, String> {
    let list = shipped(m)?;
    // Metin → onu taşıyan paketler. Sıra paket sırasından gelir, çıktı belirlenimlidir.
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    let mut bare = Vec::new();
    let mut apache = None;
    for p in &list {
        let found = files(p)?;
        if found.is_empty() {
            bare.push(*p);
            continue;
        }
        for (name, text) in found {
            if apache.is_none() && name.to_ascii_uppercase().contains("APACHE") {
                apache = Some(text.clone());
            }
            let label = format!("{} {} ({name})", p.name, p.version);
            match texts.iter_mut().find(|(t, _)| *t == text) {
                Some((_, users)) => users.push(label),
                None => texts.push((text, vec![label])),
            }
        }
    }
    // Paketinde lisans dosyası olmayan crate'ler yalnızca Apache-2.0 seçeneği varsa kabul
    // edilir: o metin başka paketlerden alınır. Yoksa bildirim eksik kalır, üretim durur.
    if !bare.is_empty() {
        let apache = apache.ok_or("Apache-2.0 metni bulunamadı")?;
        let mut users = Vec::new();
        for p in &bare {
            let license = p.license.as_deref().unwrap_or_default();
            if !license.contains("Apache-2.0") {
                return Err(format!(
                    "{} {}: lisans dosyası yok ({license})",
                    p.name, p.version
                ));
            }
            users.push(format!(
                "{} {} (Apache-2.0; yazarlar: {})",
                p.name,
                p.version,
                p.authors.join(", ")
            ));
        }
        texts.push((apache, users));
    }

    let mut out = String::from(
        "NotchGlow: third-party licenses / üçüncü taraf lisansları\n\n\
         NotchGlow's own code is all rights reserved (LICENSE). The executable also contains the Rust crates\n\
         below, the Rust standard library (MIT OR Apache-2.0, https://www.rust-lang.org) and\n\
         the Inter font (SIL Open Font License, Inter-OFL.txt). Where a crate offers several\n\
         licenses, NotchGlow uses it under the MIT, Apache-2.0 or Unicode-3.0 option.\n\n\
         Crates:\n",
    );
    for p in &list {
        out.push_str(&format!(
            "  {} {}: {}\n",
            p.name,
            p.version,
            p.license.as_deref().unwrap_or("(belirtilmemiş)")
        ));
    }
    for (text, users) in &texts {
        out.push_str(
            "\n================================================================================\n",
        );
        for u in users {
            out.push_str(&format!("{u}\n"));
        }
        out.push_str(
            "--------------------------------------------------------------------------------\n",
        );
        out.push_str(text);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_permissive_license_files() {
        for n in [
            "LICENSE",
            "LICENSE-MIT",
            "license-apache-2.0",
            "LICENSE-UNICODE",
            "NOTICE",
        ] {
            assert!(is_license_file(n), "{n}");
        }
        for n in ["LICENSE-GPLv2", "UNLICENSE", "COPYING", "README.md"] {
            assert!(!is_license_file(n), "{n}");
        }
    }

    #[test]
    fn normalizes_line_endings() {
        assert_eq!(normalize("\u{feff}a  \r\nb\r\n\r\n"), "a\nb\n");
    }

    #[test]
    fn committed_notice_is_current() {
        run(true).unwrap();
    }
}
