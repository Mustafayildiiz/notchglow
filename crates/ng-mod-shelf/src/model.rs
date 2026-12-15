// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Raf ve pano durum modeli (saf iş mantığı; `R-01..R-04`, SRS `8.1 #15`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ng_core::config::Shelf as ShelfConfig;
use ng_core::{ClipItem, ClipKind, ImageHandle, ShelfDetail, ShelfFile};

/// Yeni görsel pano öğesi eklemek için girdi.
pub struct NewImageClip {
    pub id: u64,
    pub png_name: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub thumb: Option<ImageHandle>,
    pub now: SystemTime,
}

/// Küçük PNG önizlemesi çözücü işlev imzası (`(genişlik, yükseklik, PBGRA pikseller)`).
pub type ThumbDecoder = fn(&[u8], u32) -> Option<(u32, u32, Vec<u8>)>;

/// Önbellekte tutulan tüm görsellerin toplam boyut sınırı (100 MB, SRS 8.1 #15).
pub const MAX_IMAGE_CACHE_BYTES: u64 = 100 * 1024 * 1024;
/// Tek görsel için azami PNG boyutu (4 MB, SRS 8.1 #15).
pub const MAX_IMAGE_ITEM_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub id: u64,
    pub path: String,
    pub name: String,
    pub ext: String,
    pub missing: bool,
}

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub id: u64,
    pub kind: ClipKind,
    pub preview: String,
    pub full_text: Option<String>,
    pub png_name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub thumb: Option<ImageHandle>,
    pub at: SystemTime,
}

#[derive(Debug)]
pub struct ShelfModel {
    pub files: Vec<FileEntry>,
    pub clips: Vec<ClipEntry>,
    pub limit: u16,
    next_id: u64,
}

impl Default for ShelfModel {
    fn default() -> Self {
        Self::new(ShelfConfig::DEFAULT_LIMIT)
    }
}

impl ShelfModel {
    pub fn new(limit: u16) -> Self {
        Self {
            files: Vec::new(),
            clips: Vec::new(),
            limit: ShelfConfig::clamp_limit(limit),
            next_id: 1,
        }
    }

    /// Yüklenen kayıtlardan sonra kimlik sayacını güvenli biçimde ileri sarar.
    pub fn sync_next_id(&mut self) {
        let max_file = self.files.iter().map(|f| f.id).max().unwrap_or(0);
        let max_clip = self.clips.iter().map(|c| c.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(max_file.max(max_clip) + 1);
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn set_limit(&mut self, limit: u16) -> Vec<String> {
        self.limit = ShelfConfig::clamp_limit(limit);
        self.enforce_caps()
    }

    /// Sürüklenen dosya/klasör yollarını ekler (`R-01`: içerik kopyalanmaz, yalnızca yol).
    /// Yinelenen yollar yeniden eklenmez. Değişiklik olduysa `true`.
    pub fn add_files<F>(&mut self, paths: &[PathBuf], exists_fn: F) -> bool
    where
        F: Fn(&Path) -> (bool, bool), // (exists, is_dir)
    {
        let mut changed = false;
        for raw in paths {
            let path_str = raw.to_string_lossy().trim().to_owned();
            if path_str.is_empty() {
                continue;
            }
            if self
                .files
                .iter()
                .any(|f| f.path.eq_ignore_ascii_case(&path_str))
            {
                continue;
            }
            let (exists, is_dir) = exists_fn(raw);
            let name = display_name(raw, &path_str);
            let ext = if is_dir {
                "DIR".to_owned()
            } else {
                raw.extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_uppercase())
                    .unwrap_or_default()
            };
            let id = self.alloc_id();
            self.files.push(FileEntry {
                id,
                path: path_str,
                name,
                ext,
                missing: !exists,
            });
            changed = true;
        }
        changed
    }

    pub fn remove_file(&mut self, id: u64) -> bool {
        let before = self.files.len();
        self.files.retain(|f| f.id != id);
        self.files.len() != before
    }

    /// Taşınan bir dosya/klasörün raftaki yolunu günceller ve eksik işaretini temizler (`X-02`).
    pub fn update_file_path(&mut self, from: &Path, to: &Path, is_dir: bool) -> bool {
        let from_str = from.to_string_lossy();
        let to_str = to.to_string_lossy().trim().to_owned();
        if to_str.is_empty() {
            return false;
        }
        let mut changed = false;
        for f in &mut self.files {
            if f.path.eq_ignore_ascii_case(from_str.as_ref()) {
                f.path = to_str.clone();
                f.name = display_name(to, &to_str);
                f.ext = if is_dir {
                    "DIR".to_owned()
                } else {
                    to.extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_uppercase())
                        .unwrap_or_default()
                };
                f.missing = false;
                changed = true;
            }
        }
        changed
    }

    /// Kayıp dosya durumlarını (`R-04`) verilen varlık yoklamasıyla günceller.
    pub fn refresh_missing<F>(&mut self, exists_fn: F) -> bool
    where
        F: Fn(&Path) -> bool,
    {
        let mut changed = false;
        for f in &mut self.files {
            let missing = !exists_fn(Path::new(&f.path));
            if f.missing != missing {
                f.missing = missing;
                changed = true;
            }
        }
        changed
    }

    pub fn clear_missing(&mut self) -> bool {
        let before = self.files.len();
        self.files.retain(|f| !f.missing);
        self.files.len() != before
    }

    /// Metin veya URL pano öğesi ekler. Varsa eski kopyayı en üste taşır.
    pub fn add_text_clip(&mut self, text: String, now: SystemTime) -> Vec<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let kind = classify_text(trimmed);
        let preview = text_preview(kind, trimmed);

        let mut removed = Vec::new();
        if let Some(pos) = self
            .clips
            .iter()
            .position(|c| c.full_text.as_deref() == Some(text.as_str()))
        {
            let mut item = self.clips.remove(pos);
            item.at = now;
            item.kind = kind;
            item.preview = preview;
            self.clips.insert(0, item);
            return removed;
        }

        let id = self.alloc_id();
        self.clips.insert(
            0,
            ClipEntry {
                id,
                kind,
                preview,
                full_text: Some(text),
                png_name: None,
                width: 0,
                height: 0,
                size_bytes: 0,
                thumb: None,
                at: now,
            },
        );
        removed.extend(self.enforce_caps());
        removed
    }

    /// Görsel pano öğesi ekler (önceden verilen kimlikle PNG adı bağlanır).
    pub fn add_image_clip(&mut self, img: NewImageClip) -> Vec<String> {
        if img.size_bytes == 0 || img.size_bytes > MAX_IMAGE_ITEM_BYTES {
            return Vec::new();
        }
        self.next_id = self.next_id.max(img.id + 1);
        let preview = format!("{}×{}", img.width, img.height);
        self.clips.insert(
            0,
            ClipEntry {
                id: img.id,
                kind: ClipKind::Image,
                preview,
                full_text: None,
                png_name: Some(img.png_name),
                width: img.width,
                height: img.height,
                size_bytes: img.size_bytes,
                thumb: img.thumb,
                at: img.now,
            },
        );
        self.enforce_caps()
    }

    /// `Some(png_name)`: öğe bulundu ve silindi; `None`: kimlik bulunamadı.
    pub fn remove_clip(&mut self, id: u64) -> Option<Option<String>> {
        let pos = self.clips.iter().position(|c| c.id == id)?;
        Some(self.clips.remove(pos).png_name)
    }

    pub fn clear_clips(&mut self) -> Vec<String> {
        self.clips.drain(..).filter_map(|c| c.png_name).collect()
    }

    /// Sayı sınırı (`self.limit`) ve 100 MB toplam görsel önbellek sınırını uygular.
    /// Silinen görsellerin dosya adlarını döner.
    pub fn enforce_caps(&mut self) -> Vec<String> {
        let mut evicted = Vec::new();
        let cap = usize::from(self.limit);
        while self.clips.len() > cap {
            if let Some(item) = self.clips.pop()
                && let Some(name) = item.png_name
            {
                evicted.push(name);
            }
        }
        let mut total_img: u64 = self
            .clips
            .iter()
            .filter(|c| c.png_name.is_some())
            .map(|c| c.size_bytes)
            .sum();
        while total_img > MAX_IMAGE_CACHE_BYTES {
            let Some(pos) = self.clips.iter().rposition(|c| c.png_name.is_some()) else {
                break;
            };
            let item = self.clips.remove(pos);
            total_img = total_img.saturating_sub(item.size_bytes);
            if let Some(name) = item.png_name {
                evicted.push(name);
            }
        }
        evicted
    }

    pub fn to_detail(&self) -> ShelfDetail {
        ShelfDetail {
            files: self
                .files
                .iter()
                .map(|f| ShelfFile {
                    id: f.id,
                    path: f.path.clone(),
                    name: f.name.clone(),
                    ext: f.ext.clone(),
                    missing: f.missing,
                })
                .collect(),
            clips: self
                .clips
                .iter()
                .map(|c| ClipItem {
                    id: c.id,
                    kind: c.kind,
                    preview: c.preview.clone(),
                    size_bytes: c.size_bytes,
                    thumb: c.thumb.clone(),
                    at: c.at,
                })
                .collect(),
            clip_limit: self.limit,
        }
    }
}

pub fn make_thumb(width: u32, height: u32, pixels: Vec<u8>) -> ImageHandle {
    ImageHandle {
        width,
        height,
        pixels: Arc::from(pixels),
    }
}

pub fn secs_since_epoch(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn system_time_from_secs(secs: u64) -> SystemTime {
    UNIX_EPOCH + std::time::Duration::from_secs(secs)
}

fn display_name(raw: &Path, fallback: &str) -> String {
    raw.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| fallback.to_owned(), str::to_owned)
}

fn classify_text(trimmed: &str) -> ClipKind {
    if !trimmed.contains(char::is_whitespace)
        && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
    {
        ClipKind::Link
    } else {
        ClipKind::Text
    }
}

fn text_preview(kind: ClipKind, trimmed: &str) -> String {
    let source = match kind {
        ClipKind::Link => trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed),
        _ => trimmed
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or(trimmed),
    };
    truncate_chars(source, 72)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_store_paths_dedup_and_detect_missing() {
        let mut m = ShelfModel::default();
        let added = m.add_files(
            &[
                PathBuf::from(r"C:\Docs\report.pdf"),
                PathBuf::from(r"c:\docs\report.pdf"),
                PathBuf::from(r"C:\Work\Notes"),
            ],
            |p| {
                if p.to_string_lossy().contains("Notes") {
                    (true, true)
                } else {
                    (true, false)
                }
            },
        );
        assert!(added);
        assert_eq!(m.files.len(), 2);
        assert_eq!(m.files[0].name, "report.pdf");
        assert_eq!(m.files[0].ext, "PDF");
        assert_eq!(m.files[1].ext, "DIR");
        assert!(!m.files[0].missing);

        // İlk dosya silinmiş olsun (`R-04`).
        let changed = m.refresh_missing(|p| p.to_string_lossy().contains("Notes"));
        assert!(changed);
        assert!(m.files[0].missing);
        assert!(!m.files[1].missing);

        assert!(m.clear_missing());
        assert_eq!(m.files.len(), 1);
        assert_eq!(m.files[0].name, "Notes");
    }

    #[test]
    fn clips_dedup_classify_links_and_enforce_limit() {
        let mut m = ShelfModel::new(10);
        let t0 = UNIX_EPOCH + std::time::Duration::from_secs(1_000);
        m.add_text_clip("https://notchglow.app/docs".into(), t0);
        assert_eq!(m.clips[0].kind, ClipKind::Link);
        assert_eq!(m.clips[0].preview, "notchglow.app/docs");

        for i in 0..12 {
            m.add_text_clip(format!("satır {i}"), t0 + std::time::Duration::from_secs(i));
        }
        assert_eq!(m.clips.len(), 10);
        assert_eq!(m.clips[0].preview, "satır 11");

        // Yinelenen öğe en üste taşınır, toplam sayı artmaz.
        m.add_text_clip("satır 5".into(), t0 + std::time::Duration::from_secs(50));
        assert_eq!(m.clips.len(), 10);
        assert_eq!(m.clips[0].preview, "satır 5");
    }

    #[test]
    fn image_cache_cap_evicts_oldest_images_beyond_100mb() {
        let mut m = ShelfModel::new(50);
        let t0 = UNIX_EPOCH + std::time::Duration::from_secs(1_000);
        // 30 * 4 MB = 120 MB > 100 MB -> 5 eski görsel (~20 MB) temizlenmeli.
        let mut evicted_total = Vec::new();
        for i in 1..=30u64 {
            let ev = m.add_image_clip(NewImageClip {
                id: i,
                png_name: format!("{i}.png"),
                width: 1920,
                height: 1080,
                size_bytes: MAX_IMAGE_ITEM_BYTES,
                thumb: None,
                now: t0 + std::time::Duration::from_secs(i),
            });
            evicted_total.extend(ev);
        }
        assert_eq!(evicted_total.len(), 5);
        assert_eq!(evicted_total[0], "1.png");
        assert_eq!(m.clips.len(), 25);
        let bytes: u64 = m.clips.iter().map(|c| c.size_bytes).sum();
        assert!(bytes <= MAX_IMAGE_CACHE_BYTES);
    }

    #[test]
    fn update_file_path_updates_entry_and_clears_missing() {
        let mut m = ShelfModel::default();
        m.add_files(&[PathBuf::from(r"C:\A\rapor.txt")], |_| (false, false));
        assert!(m.files[0].missing);

        assert!(m.update_file_path(
            Path::new(r"c:\a\rapor.txt"),
            Path::new(r"D:\Yeni\rapor (2).md"),
            false,
        ));
        assert_eq!(m.files[0].path, r"D:\Yeni\rapor (2).md");
        assert_eq!(m.files[0].name, "rapor (2).md");
        assert_eq!(m.files[0].ext, "MD");
        assert!(!m.files[0].missing);
    }
}
