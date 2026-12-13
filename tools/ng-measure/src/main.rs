// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Boşta CPU ve bellek ölçümü (NF-01, NF-02). Çıktı `docs/olcumler.md` için hazır
//! bir markdown satırıdır.
//!
//! Kullanım:
//!   ng-measure --name notchglow.exe [--secs 60] [--scenario "boşta, notch kapalı"]
//!   ng-measure --pid 1234 ...
//!
//! Yöntem:
//! - CPU % = Δ(çekirdek + kullanıcı zamanı) / (Δduvar saati × mantıksal işlemci) × 100.
//!   Görev Yöneticisi'nin "İşlemler" sekmesiyle aynı ölçek. Çözünürlük ~15,6 ms tıktır.
//! - Döngü/s = Δ`QueryProcessCycleTime` / Δduvar saati (tık çözünürlüğü yok).
//! - Bellek: son örnekteki WorkingSetSize, private working set (Görev Yöneticisi
//!   "Bellek" sütunu) ve PrivateUsage / commit (MB = 1024²).
#![forbid(unsafe_code)]

use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use ng_platform::process::{Process, find_pids};

struct Args {
    pid: Option<u32>,
    name: Option<String>,
    secs: u64,
    scenario: String,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        pid: None,
        name: None,
        secs: 60,
        scenario: "boşta".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} için değer eksik"));
        match k.as_str() {
            "--pid" => a.pid = Some(v()?.parse().map_err(|_| "geçersiz pid")?),
            "--name" => a.name = Some(v()?),
            "--secs" => a.secs = v()?.parse().map_err(|_| "geçersiz süre")?,
            "--scenario" => a.scenario = v()?,
            _ => return Err(format!("bilinmeyen argüman: {k}")),
        }
    }
    if a.secs < 1 {
        return Err("--secs en az 1 olmalı".into());
    }
    Ok(a)
}

fn git_commit() -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "-".into())
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "hata: {e}\nkullanım: ng-measure (--pid N | --name exe) [--secs 60] [--scenario metin]"
            );
            return ExitCode::from(2);
        }
    };
    let pid = match (args.pid, &args.name) {
        (Some(p), _) => p,
        (None, Some(n)) => match find_pids(n).as_slice() {
            [p] => *p,
            [] => {
                eprintln!("hata: {n} çalışmıyor");
                return ExitCode::from(1);
            }
            many => {
                eprintln!("hata: birden fazla {n} var: {many:?}; --pid kullanın");
                return ExitCode::from(1);
            }
        },
        (None, None) => {
            eprintln!("hata: --pid veya --name gerekli");
            return ExitCode::from(2);
        }
    };
    let proc_ = match Process::open(pid) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("hata: süreç açılamadı: {e}");
            return ExitCode::from(1);
        }
    };
    let cpus = thread::available_parallelism().map_or(1, |n| n.get()) as f64;

    eprintln!("PID {pid} ölçülüyor, {} s...", args.secs);
    let sample = || proc_.sample().map_err(|e| e.to_string());
    let (a, b) = match sample().and_then(|a| {
        thread::sleep(Duration::from_secs(args.secs));
        sample().map(|b| (a, b))
    }) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("hata: örnekleme başarısız: {e}");
            return ExitCode::from(1);
        }
    };

    let wall = b.at.duration_since(a.at).as_secs_f64();
    let cpu_s = (b.cpu_100ns - a.cpu_100ns) as f64 / 1e7;
    let cpu_pct = cpu_s / (wall * cpus) * 100.0;
    let cycles_per_s = (b.cycles - a.cycles) as f64 / wall;
    let mb = |x: u64| x as f64 / (1024.0 * 1024.0);

    eprintln!(
        "CPU zamanı {cpu_s:.4} s / {wall:.1} s ({cpus} mantıksal işlemci), tepe WS {:.2} MB",
        mb(b.peak_working_set)
    );
    println!(
        "| {} | {} | {} | {:.3} | {:.0} | {:.2} | {:.2} | {:.2} | ng-measure {}s |",
        ng_core::time::utc_date(),
        git_commit(),
        args.scenario,
        cpu_pct,
        cycles_per_s,
        mb(b.working_set),
        mb(b.private_working_set),
        mb(b.private_bytes),
        args.secs,
    );
    ExitCode::SUCCESS
}
