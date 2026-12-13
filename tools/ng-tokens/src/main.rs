// SPDX-License-Identifier: LicenseRef-NotchGlow
//! `cargo run -p ng-tokens` → `crates/ng-theme/src/generated.rs` dosyasını yeniden üretir.
//! `--check`: dosya güncel değilse 1 ile çıkar (yazmaz).
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let check = std::env::args().any(|a| a == "--check");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let src = root.join("crates/ng-theme/tokens/figma-variables.json");
    let dst = root.join("crates/ng-theme/src/generated.rs");

    let json = match std::fs::read_to_string(&src) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("okunamadı {}: {e}", src.display());
            return ExitCode::FAILURE;
        }
    };
    let out = match ng_tokens::generate(&json) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("üretim hatası: {e}");
            return ExitCode::FAILURE;
        }
    };
    let current = std::fs::read_to_string(&dst).unwrap_or_default();
    if check {
        if current == out {
            println!("güncel: {}", dst.display());
            return ExitCode::SUCCESS;
        }
        eprintln!("güncel değil: {} (cargo run -p ng-tokens)", dst.display());
        return ExitCode::FAILURE;
    }
    if current == out {
        println!("değişiklik yok: {}", dst.display());
        return ExitCode::SUCCESS;
    }
    if let Err(e) = std::fs::write(&dst, out.as_bytes()) {
        eprintln!("yazılamadı {}: {e}", dst.display());
        return ExitCode::FAILURE;
    }
    println!("yazıldı: {}", dst.display());
    ExitCode::SUCCESS
}
