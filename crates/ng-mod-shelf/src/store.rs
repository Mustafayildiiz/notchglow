// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Raf ve pano kalıcılığı (`%APPDATA%\NotchGlow\shelf.toml` ve
//! `%LOCALAPPDATA%\NotchGlow\cache\clips\<id>.png`).
//!
//! Pano içerikleri log'lara yazılmaz (`NF-11`).

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ng_core::ClipKind;
use serde::{Deserialize, Serialize};

use crate::model::{
    ClipEntry, FileEntry, MAX_IMAGE_ITEM_BYTES, ShelfModel, ThumbDecoder, make_thumb,
    secs_since_epoch, system_time_from_secs,
};

const THUMB_MAX_SIDE: u32 = 48;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredShelf {
    files: Vec<StoredFile>,
    clips: Vec<StoredClip>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredFile {
    id: u64,
    path: String,
    name: String,
    ext: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredClip {
    id: u64,
    kind: String,
    preview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    full_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    png_name: Option<String>,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    at_secs: u64,
}

pub fn load(
    shelf_path: &Path,
    cache_dir: Option<&Path>,
    model: &mut ShelfModel,
    decode_thumb: ThumbDecoder,
) {
    let Ok(text) = fs::read_to_string(shelf_path) else {
        return;
    };
    let Ok(stored) = toml::from_str::<StoredShelf>(&text) else {
        return;
    };

    for f in stored.files {
        if f.path.trim().is_empty() {
            continue;
        }
        let missing = !Path::new(&f.path).exists();
        model.files.push(FileEntry {
            id: f.id,
            path: f.path,
            name: f.name,
            ext: f.ext,
            missing,
        });
    }

    for c in stored.clips {
        let kind = match c.kind.as_str() {
            "link" => ClipKind::Link,
            "image" => ClipKind::Image,
            _ => ClipKind::Text,
        };
        let mut thumb = None;
        if kind == ClipKind::Image {
            let Some(name) = c.png_name.as_deref() else {
                continue;
            };
            let Some(dir) = cache_dir else {
                continue;
            };
            let png_path = clip_png_path(dir, name);
            let Ok(bytes) = fs::read(&png_path) else {
                continue;
            };
            if bytes.len() as u64 > MAX_IMAGE_ITEM_BYTES {
                continue;
            }
            thumb = decode_thumb(&bytes, THUMB_MAX_SIDE).map(|(w, h, px)| make_thumb(w, h, px));
        }
        model.clips.push(ClipEntry {
            id: c.id,
            kind,
            preview: c.preview,
            full_text: c.full_text,
            png_name: c.png_name,
            width: c.width,
            height: c.height,
            size_bytes: c.size_bytes,
            thumb,
            at: system_time_from_secs(c.at_secs),
        });
    }

    model.sync_next_id();
    let evicted = model.enforce_caps();
    if let Some(dir) = cache_dir {
        remove_pngs(dir, &evicted);
        prune_orphans(dir, model);
    }
}

pub fn save(shelf_path: &Path, model: &ShelfModel) -> io::Result<()> {
    if let Some(dir) = shelf_path.parent() {
        fs::create_dir_all(dir)?;
    }
    let stored = StoredShelf {
        files: model
            .files
            .iter()
            .map(|f| StoredFile {
                id: f.id,
                path: f.path.clone(),
                name: f.name.clone(),
                ext: f.ext.clone(),
            })
            .collect(),
        clips: model
            .clips
            .iter()
            .map(|c| StoredClip {
                id: c.id,
                kind: match c.kind {
                    ClipKind::Text => "text".to_owned(),
                    ClipKind::Link => "link".to_owned(),
                    ClipKind::Image => "image".to_owned(),
                },
                preview: c.preview.clone(),
                full_text: c.full_text.clone(),
                png_name: c.png_name.clone(),
                width: c.width,
                height: c.height,
                size_bytes: c.size_bytes,
                at_secs: secs_since_epoch(c.at),
            })
            .collect(),
    };
    let text = toml::to_string_pretty(&stored).map_err(io::Error::other)?;
    let tmp = shelf_path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, shelf_path)?;
    Ok(())
}

pub fn write_clip_png(dir: &Path, name: &str, png: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = clip_png_path(dir, name);
    let tmp = path.with_extension("png.tmp");
    fs::write(&tmp, png)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn read_clip_png(dir: &Path, name: &str) -> Option<Vec<u8>> {
    fs::read(clip_png_path(dir, name)).ok()
}

pub fn remove_pngs(dir: &Path, names: &[String]) {
    for name in names {
        let _ = fs::remove_file(clip_png_path(dir, name));
    }
}

fn clip_png_path(dir: &Path, name: &str) -> PathBuf {
    let clean = Path::new(name)
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("clip.png"));
    dir.join(clean)
}

fn prune_orphans(dir: &Path, model: &ShelfModel) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let keep: HashSet<&str> = model
        .clips
        .iter()
        .filter_map(|c| c.png_name.as_deref())
        .collect();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("png")
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
            && !keep.contains(name)
        {
            let _ = fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NewImageClip;
    use std::time::{Duration, UNIX_EPOCH};

    fn test_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-shelf-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_and_load_roundtrip_and_cleans_orphans() {
        let root = test_dir("roundtrip");
        let shelf_path = root.join("shelf.toml");
        let cache = root.join("clips");
        let file_target = root.join("belge.txt");
        fs::write(&file_target, "merhaba").unwrap();

        let mut model = ShelfModel::new(20);
        model.add_files(std::slice::from_ref(&file_target), |p| {
            (p.exists(), p.is_dir())
        });
        model.add_text_clip("Örnek metin".into(), UNIX_EPOCH + Duration::from_secs(500));

        let img_id = model.alloc_id();
        let img_name = format!("{img_id}.png");
        write_clip_png(&cache, &img_name, &[1, 2, 3, 4]).unwrap();
        write_clip_png(&cache, "9999.png", &[9, 9]).unwrap(); // yetim
        model.add_image_clip(NewImageClip {
            id: img_id,
            png_name: img_name.clone(),
            width: 10,
            height: 10,
            size_bytes: 4,
            thumb: None,
            now: UNIX_EPOCH + Duration::from_secs(600),
        });
        save(&shelf_path, &model).unwrap();

        let mut reloaded = ShelfModel::new(20);
        load(&shelf_path, Some(&cache), &mut reloaded, |_, _| None);
        assert_eq!(reloaded.files.len(), 1);
        assert!(!reloaded.files[0].missing);
        assert_eq!(reloaded.clips.len(), 2);
        assert!(!cache.join("9999.png").exists(), "yetim PNG silinmeli");
        assert!(cache.join(img_name).exists());

        let _ = fs::remove_dir_all(root);
    }
}
