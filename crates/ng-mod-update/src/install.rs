// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Bekleyen sürümü çalışan exe'nin yerine koyar (S-09: taşınabilir exe yeniden başlatmada
//! değiştirilir, eski sürüm bir kez `.old` olarak saklanır).
//!
//! Çalışan exe silinemez ve üstüne yazılamaz ama adı değiştirilebilir. Yeni dosya önce
//! hedefin klasörüne `<ad>.new` olarak kopyalanır (geçici klasör başka sürücüde olabilir),
//! sonra iki yeniden adlandırma yapılır.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use ng_platform::crypto::PUBLIC_LEN;

use crate::manifest::{Manifest, exe_name};
use crate::store::{Record, Store};
use crate::version::Version;

/// Büyük bir exe için fazlasıyla yeterli; daha büyüğü okunmaz.
pub const MAX_EXE: u64 = 64 * 1024 * 1024;

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().to_lowercase();
    norm(a) == norm(b)
}

/// İndirilmiş sürümü imza, boyut ve özetle doğrular; geçerliyse exe baytlarını döndürür.
pub fn verified(
    store: &Store,
    version: &Version,
    public: &[u8; PUBLIC_LEN],
) -> Result<Vec<u8>, &'static str> {
    let name = exe_name(version);
    let sig = fs::read(store.signature_path(&name)).map_err(|_| "signature_missing")?;
    let manifest = Manifest::verify(&sig, public)?;
    if manifest.version != *version {
        return Err("version_mismatch");
    }
    let path = store.exe_path(&name);
    let len = fs::metadata(&path).map_err(|_| "exe_missing")?.len();
    if len > MAX_EXE {
        return Err("exe_too_large");
    }
    let exe = fs::read(&path).map_err(|_| "exe_missing")?;
    manifest.matches(&exe)?;
    Ok(exe)
}

/// Hedefin klasörüne yazılabiliyor mu (ör. `Program Files` altında yazılamaz).
pub fn writable(target: &Path) -> bool {
    let probe = with_suffix(target, ".probe");
    let ok = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// `target` için bekleyen daha yeni bir sürüm varsa uygular. `Ok(true)`: exe değişti,
/// uygulama yeniden başlatılmalı. Her bekleyen sürüm bir kez denenir; kayıt değiştirmeden
/// önce silinir, böylece başarısız bir sürüm yeniden başlatma döngüsüne girmez.
pub fn apply(
    store: &Store,
    target: &Path,
    current: &Version,
    public: &[u8; PUBLIC_LEN],
) -> Result<bool, &'static str> {
    let mut record: Record = store.load();
    let Some(pending) = record.pending.clone() else {
        return Ok(false);
    };
    if !same_file(&pending.target, target) {
        return Ok(false);
    }
    record.pending = None;
    store.save(&record)?;
    let version = Version::parse(&pending.version).ok_or("pending_version")?;
    if version <= *current {
        store.clean();
        return Ok(false);
    }
    let exe = verified(store, &version, public)?;
    replace(target, &exe)?;
    store.clean();
    Ok(true)
}

fn replace(target: &Path, exe: &[u8]) -> Result<(), &'static str> {
    let new = with_suffix(target, ".new");
    let old = with_suffix(target, ".old");
    fs::write(&new, exe).map_err(|_| "stage_write")?;
    let swap = || -> Result<(), &'static str> {
        if old.exists() {
            fs::remove_file(&old).map_err(|_| "old_remove")?;
        }
        fs::rename(target, &old).map_err(|_| "rename_current")?;
        if fs::rename(&new, target).is_err() {
            // Eski sürüm yerine döner: kullanıcı uygulamasız kalmasın.
            let _ = fs::rename(&old, target);
            return Err("rename_new");
        }
        Ok(())
    };
    swap().inspect_err(|_| {
        let _ = fs::remove_file(&new);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Pending;
    use ng_platform::crypto;

    struct Fixture {
        store: Store,
        target: PathBuf,
        public: [u8; PUBLIC_LEN],
    }

    fn fixture(name: &str, version: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("ng-install-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store::new(root.join("update"));
        let target = root.join("app").join("NotchGlow.exe");
        fs::create_dir_all(store.dir()).unwrap();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"eski").unwrap();
        fs::write(with_suffix(&target, ".old"), b"daha eski").unwrap();
        let (public, private) = crypto::generate_p256().unwrap();
        let v = Version::parse(version).unwrap();
        let exe = b"yeni exe".to_vec();
        let sig = Manifest::of(v.clone(), &exe)
            .unwrap()
            .sign(&private)
            .unwrap();
        fs::write(store.exe_path(&exe_name(&v)), &exe).unwrap();
        fs::write(store.signature_path(&exe_name(&v)), sig).unwrap();
        store
            .save(&Record {
                pending: Some(Pending {
                    version: version.to_owned(),
                    target: target.clone(),
                }),
                ..Record::default()
            })
            .unwrap();
        Fixture {
            store,
            target,
            public,
        }
    }

    fn current() -> Version {
        Version::parse("0.1.0-alpha.1").unwrap()
    }

    #[test]
    fn replaces_once_and_keeps_old() {
        let f = fixture("ok", "0.1.0-alpha.2");
        assert_eq!(apply(&f.store, &f.target, &current(), &f.public), Ok(true));
        assert_eq!(fs::read(&f.target).unwrap(), b"yeni exe");
        assert_eq!(fs::read(with_suffix(&f.target, ".old")).unwrap(), b"eski");
        assert!(!with_suffix(&f.target, ".new").exists());
        assert_eq!(apply(&f.store, &f.target, &current(), &f.public), Ok(false));
    }

    #[test]
    fn another_copy_does_not_apply() {
        let f = fixture("copy", "0.1.0-alpha.2");
        let other = f.target.with_file_name("baska.exe");
        assert_eq!(apply(&f.store, &other, &current(), &f.public), Ok(false));
        assert!(f.store.load().pending.is_some());
    }

    #[test]
    fn tampered_or_old_versions_are_dropped() {
        let f = fixture("tamper", "0.1.0-alpha.2");
        let v = Version::parse("0.1.0-alpha.2").unwrap();
        fs::write(f.store.exe_path(&exe_name(&v)), b"zararli!").unwrap();
        assert_eq!(
            apply(&f.store, &f.target, &current(), &f.public),
            Err("bad_hash")
        );
        assert_eq!(fs::read(&f.target).unwrap(), b"eski");
        assert!(f.store.load().pending.is_none(), "döngü yok");

        let f = fixture("old", "0.1.0-alpha.1");
        assert_eq!(apply(&f.store, &f.target, &current(), &f.public), Ok(false));
        assert_eq!(fs::read(&f.target).unwrap(), b"eski");
    }
}
