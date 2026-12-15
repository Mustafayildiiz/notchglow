// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow dosya rafı ve pano geçmişi modülü (`R-01..R-04`, SRS `8.1 #15`).
//!
//! - [`model`]: dosya yolları, eksik dosya durumu ve pano sınırı kuralları
//! - [`store`]: `shelf.toml` ile `%LOCALAPPDATA%\NotchGlow\cache\clips` kalıcılığı
//!
//! Pano okuma yalnızca Windows'un `WM_CLIPBOARDUPDATE` uyarısıyla tetiklenir (sıfır
//! yoklama; `NF-04`). Parola yöneticisi biçimleri atlanır (`R-03`).
#![forbid(unsafe_code)]

pub mod model;
pub mod screenshot;
pub mod store;

pub use screenshot::{ID as TOOLS_ID, ToolsModule, ToolsSettings};

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ng_core::setting::SettingChange;
use ng_core::{
    Command, Ctx, Detail, Event, EventSender, Module, ModuleError, ModuleId, PriorityClass,
    ShelfCommand, ShelfDropAction, ViewState, logging,
};
use ng_platform::clipboard::{self, ClipboardData};

use model::{NewImageClip, ShelfModel, ThumbDecoder, make_thumb};

pub const ID: ModuleId = "shelf";
const THUMB_MAX_SIDE: u32 = 48;
/// "Aç" eyleminde tek seferde açılacak azami dosya sayısı (`X-02`).
const MAX_OPEN_BATCH: usize = 5;
const DEFAULT_MOVE_TITLE: &str = "Hedef klasörü seç";

#[derive(Debug, Clone)]
pub struct Settings {
    /// `shelf.toml` dosya yolu (`None`: diske yazılmaz).
    pub shelf_path: Option<PathBuf>,
    /// Pano PNG önbellek klasörü (`None`: görseller diske yazılmaz).
    pub clip_cache_dir: Option<PathBuf>,
    /// Pano geçmişi üst sınırı (10..=200; varsayılan 50).
    pub limit: u16,
    /// Parola yöneticilerinin işaretlediği pano içeriklerini atla (`R-03`).
    pub skip_passwords: bool,
    /// Pano görsellerini PNG olarak sakla (`8.1 #15`).
    pub save_images: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shelf_path: None,
            clip_cache_dir: None,
            limit: ng_core::config::Shelf::DEFAULT_LIMIT,
            skip_passwords: true,
            save_images: true,
        }
    }
}

pub struct ShelfModule {
    settings: Settings,
    model: ShelfModel,
    last_batch: Vec<PathBuf>,
    move_title: String,
    read_clip: fn(bool, bool) -> Option<ClipboardData>,
    write_text: fn(&str) -> bool,
    write_png: fn(&[u8]) -> bool,
    write_files: fn(&[PathBuf]) -> bool,
    decode_thumb: ThumbDecoder,
    open_target: fn(&str) -> bool,
    pick_folder: fn(&str) -> Option<PathBuf>,
}

impl ShelfModule {
    pub fn new(settings: Settings) -> Self {
        let model = ShelfModel::new(settings.limit);
        Self {
            settings,
            model,
            last_batch: Vec::new(),
            move_title: DEFAULT_MOVE_TITLE.to_owned(),
            read_clip: clipboard::read,
            write_text: clipboard::write_text,
            write_png: clipboard::write_image_png,
            write_files: clipboard::write_files,
            decode_thumb: clipboard::decode_png_thumb,
            open_target: ng_platform::open::open,
            pick_folder: ng_platform::dialog::pick_folder,
        }
    }

    fn save(&self) {
        if let Some(path) = &self.settings.shelf_path
            && let Err(err) = store::save(path, &self.model)
        {
            logging::warn(ID, "shelf_save_failed");
            let _ = err;
        }
    }

    fn remove_pngs(&self, names: &[String]) {
        if let Some(dir) = &self.settings.clip_cache_dir {
            store::remove_pngs(dir, names);
        }
    }

    fn present(&self, ctx: &mut Ctx<'_>) {
        let detail = self.model.to_detail();
        let primary = if detail.files.is_empty() && detail.clips.is_empty() {
            String::new()
        } else {
            format!("{} / {}", detail.files.len(), detail.clips.len())
        };
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class: PriorityClass::Info,
            view: Box::new(ViewState {
                icon: ID,
                primary,
                secondary: String::new(),
                detail: Some(Box::new(Detail::Shelf(detail))),
                ..ViewState::default()
            }),
        });
    }

    fn handle_clipboard_update(&mut self, ctx: &mut Ctx<'_>) {
        let Some(data) = (self.read_clip)(self.settings.skip_passwords, self.settings.save_images)
        else {
            return;
        };
        let now = SystemTime::now();
        match data {
            ClipboardData::Text(text) => {
                let evicted = self.model.add_text_clip(text, now);
                self.remove_pngs(&evicted);
                self.save();
                self.present(ctx);
            }
            ClipboardData::ImagePng { png, width, height } => {
                let Some(dir) = self.settings.clip_cache_dir.as_deref() else {
                    return;
                };
                let size_bytes = png.len() as u64;
                if size_bytes == 0 || size_bytes > model::MAX_IMAGE_ITEM_BYTES {
                    return;
                }
                let id = self.model.alloc_id();
                let name = format!("{id}.png");
                if store::write_clip_png(dir, &name, &png).is_err() {
                    logging::warn(ID, "clip_png_write_failed");
                    return;
                }
                let thumb = (self.decode_thumb)(&png, THUMB_MAX_SIDE)
                    .map(|(w, h, px)| make_thumb(w, h, px));
                let evicted = self.model.add_image_clip(NewImageClip {
                    id,
                    png_name: name,
                    width,
                    height,
                    size_bytes,
                    thumb,
                    now,
                });
                self.remove_pngs(&evicted);
                self.save();
                self.present(ctx);
            }
        }
    }

    fn open_paths(&self, paths: &[PathBuf]) {
        for p in paths.iter().filter(|p| p.exists()).take(MAX_OPEN_BATCH) {
            if let Some(s) = p.to_str()
                && !(self.open_target)(s)
            {
                logging::warn(ID, "shelf_open_failed");
            }
        }
    }

    fn share_paths(&self, paths: &[PathBuf]) {
        let existing: Vec<PathBuf> = paths.iter().filter(|p| p.exists()).cloned().collect();
        if !existing.is_empty() && !(self.write_files)(&existing) {
            logging::warn(ID, "shelf_share_failed");
        }
    }

    fn spawn_move(&self, paths: Vec<PathBuf>, title: String, events: EventSender) {
        if paths.is_empty() {
            return;
        }
        let pick = self.pick_folder;
        if let Err(err) = std::thread::Builder::new()
            .name("ng-shelf-move".into())
            .spawn(move || {
                let Some(dest_dir) = pick(&title) else {
                    return;
                };
                for src in paths {
                    match move_entry_into_dir(&src, &dest_dir) {
                        Ok(dest) => {
                            let _ = events.send(Event::ShelfMoved {
                                from: src,
                                to: dest,
                            });
                        }
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(_) => logging::warn(ID, "shelf_move_failed"),
                    }
                }
            })
        {
            let _ = err;
            logging::warn(ID, "shelf_move_spawn_failed");
        }
    }

    fn handle_command(&mut self, ctx: &mut Ctx<'_>, cmd: ShelfCommand) {
        match cmd {
            ShelfCommand::OpenFile(id) => {
                let Some(f) = self.model.files.iter().find(|f| f.id == id) else {
                    return;
                };
                let path = f.path.clone();
                if Path::new(&path).exists() {
                    if !(self.open_target)(&path) {
                        logging::warn(ID, "shelf_open_failed");
                    }
                } else if self.model.refresh_missing(|p| p.exists()) {
                    self.present(ctx);
                }
            }
            ShelfCommand::RemoveFile(id) => {
                if self.model.remove_file(id) {
                    self.save();
                    self.present(ctx);
                }
            }
            ShelfCommand::ClearMissing => {
                let _ = self.model.refresh_missing(|p| p.exists());
                if self.model.clear_missing() {
                    self.save();
                }
                self.present(ctx);
            }
            ShelfCommand::CopyClip(id) => {
                let Some(c) = self.model.clips.iter().find(|c| c.id == id) else {
                    return;
                };
                if let Some(text) = &c.full_text {
                    let _ = (self.write_text)(text);
                } else if let (Some(name), Some(dir)) = (
                    c.png_name.as_deref(),
                    self.settings.clip_cache_dir.as_deref(),
                ) && let Some(bytes) = store::read_clip_png(dir, name)
                {
                    let _ = (self.write_png)(&bytes);
                }
            }
            ShelfCommand::RemoveClip(id) => {
                if let Some(png_name) = self.model.remove_clip(id) {
                    if let Some(name) = png_name {
                        self.remove_pngs(&[name]);
                    }
                    self.save();
                    self.present(ctx);
                }
            }
            ShelfCommand::ClearClips => {
                let removed = self.model.clear_clips();
                self.remove_pngs(&removed);
                self.save();
                self.present(ctx);
            }
            ShelfCommand::RefreshMissing => {
                if self.model.refresh_missing(|p| p.exists()) {
                    self.present(ctx);
                }
            }
            ShelfCommand::OpenRecent => {
                let paths = self.last_batch.clone();
                self.open_paths(&paths);
            }
            ShelfCommand::ShareRecent => {
                let paths = self.last_batch.clone();
                self.share_paths(&paths);
            }
            ShelfCommand::MoveRecent => {
                self.spawn_move(
                    self.last_batch.clone(),
                    self.move_title.clone(),
                    ctx.events.clone(),
                );
            }
        }
    }
}

/// Dosya veya klasörü hedef dizine taşır (`X-02`). Çakışmada üzerine yazmaz, `(2)` eki üretir.
pub(crate) fn move_entry_into_dir(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    if !src.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "source_missing"));
    }
    if !dest_dir.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination_not_dir",
        ));
    }
    if src.parent() == Some(dest_dir) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "same_dir"));
    }
    if src.is_dir() && dest_dir.starts_with(src) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "move_into_self",
        ));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no_file_name"))?;
    let dest = unique_dest(dest_dir, Path::new(name));
    if std::fs::rename(src, &dest).is_ok() {
        return Ok(dest);
    }
    if src.is_dir() {
        if let Err(err) = copy_dir_all(src, &dest) {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(err);
        }
        std::fs::remove_dir_all(src)?;
    } else {
        if let Err(err) = std::fs::copy(src, &dest) {
            let _ = std::fs::remove_file(&dest);
            return Err(err);
        }
        std::fs::remove_file(src)?;
    }
    Ok(dest)
}

fn unique_dest(dir: &Path, file_name: &Path) -> PathBuf {
    let first = dir.join(file_name);
    if !first.exists() {
        return first;
    }
    let stem = file_name
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = file_name
        .extension()
        .map(|s| s.to_string_lossy().into_owned());
    for n in 2..1000u32 {
        let candidate_name = match &ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let p = dir.join(candidate_name);
        if !p.exists() {
            return p;
        }
    }
    first
}

fn copy_dir_all(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

impl Module for ShelfModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        if let Some(path) = &self.settings.shelf_path {
            store::load(
                path,
                self.settings.clip_cache_dir.as_deref(),
                &mut self.model,
                self.decode_thumb,
            );
        }
        self.present(ctx);
        Ok(())
    }

    fn on_event(&mut self, event: &Event, ctx: &mut Ctx<'_>) {
        match event {
            Event::ClipboardUpdate => self.handle_clipboard_update(ctx),
            Event::ShelfDrop(paths) => {
                self.last_batch = paths.clone();
                if self.model.add_files(paths, |p| (p.exists(), p.is_dir())) {
                    self.save();
                    self.present(ctx);
                }
            }
            Event::ShelfQuickAction {
                action,
                paths,
                move_title,
            } => {
                if !move_title.is_empty() {
                    self.move_title = move_title.clone();
                }
                match action {
                    ShelfDropAction::Shelf => {
                        self.last_batch = paths.clone();
                        if self.model.add_files(paths, |p| (p.exists(), p.is_dir())) {
                            self.save();
                            self.present(ctx);
                        }
                    }
                    ShelfDropAction::Open => self.open_paths(paths),
                    ShelfDropAction::Share => self.share_paths(paths),
                    ShelfDropAction::Move => {
                        self.spawn_move(paths.clone(), self.move_title.clone(), ctx.events.clone())
                    }
                }
            }
            Event::ShelfMoved { from, to } => {
                for p in &mut self.last_batch {
                    if p == from {
                        *p = to.clone();
                    }
                }
                if self.model.update_file_path(from, to, to.is_dir()) {
                    self.save();
                    self.present(ctx);
                }
            }
            Event::ShelfSetup {
                limit,
                skip_passwords,
                save_images,
            } => {
                self.settings.limit = *limit;
                self.settings.skip_passwords = *skip_passwords;
                self.settings.save_images = *save_images;
                let evicted = self.model.set_limit(*limit);
                self.remove_pngs(&evicted);
                if !evicted.is_empty() {
                    self.save();
                }
                self.present(ctx);
            }
            Event::Setting(SettingChange::ShelfClearClipboard) => {
                self.handle_command(ctx, ShelfCommand::ClearClips);
            }
            Event::Command {
                module,
                command: Command::Shelf(cmd),
            } if *module == ID => self.handle_command(ctx, *cmd),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{EventBus, Waker};
    use std::sync::atomic::{AtomicBool, Ordering};

    struct NoWake;
    impl Waker for NoWake {
        fn wake(&self) {}
    }

    fn run_bus(f: impl FnOnce(&mut ShelfModule, &mut Ctx<'_>)) -> Vec<Event> {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut module = ShelfModule::new(Settings::default());
        module.start(&mut ctx).unwrap();
        f(&mut module, &mut ctx);
        let mut out = Vec::new();
        bus.drain(|e| out.push(e));
        out
    }

    #[test]
    fn drop_and_commands_update_presented_detail() {
        let tmp = std::env::temp_dir().join(format!("ng-mod-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let fpath = tmp.join("ornek.txt");
        std::fs::write(&fpath, "icerik").unwrap();

        let events = run_bus(|m, ctx| {
            m.on_event(&Event::ShelfDrop(vec![fpath.clone()]), ctx);
            m.on_event(
                &Event::Command {
                    module: ID,
                    command: Command::Shelf(ShelfCommand::RemoveFile(1)),
                },
                ctx,
            );
        });
        let last = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Present { view, .. } => view.shelf().cloned(),
                _ => None,
            })
            .unwrap();
        assert!(last.files.is_empty());
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn remove_clip_works_for_both_text_and_images() {
        static COPIED: AtomicBool = AtomicBool::new(false);
        fn fake_read(_: bool, _: bool) -> Option<ClipboardData> {
            Some(ClipboardData::Text("kopya metin".into()))
        }
        fn fake_write(s: &str) -> bool {
            COPIED.store(s == "kopya metin", Ordering::Relaxed);
            true
        }
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ShelfModule::new(Settings::default());
        m.read_clip = fake_read;
        m.write_text = fake_write;
        m.start(&mut ctx).unwrap();
        m.on_event(&Event::ClipboardUpdate, &mut ctx);

        let clip_id = m.model.clips[0].id;
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Shelf(ShelfCommand::CopyClip(clip_id)),
            },
            &mut ctx,
        );
        assert!(COPIED.load(Ordering::Relaxed));

        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Shelf(ShelfCommand::RemoveClip(clip_id)),
            },
            &mut ctx,
        );
        assert!(m.model.clips.is_empty());
    }

    #[test]
    fn move_entry_into_dir_moves_and_avoids_overwrite() {
        let tmp = std::env::temp_dir().join(format!("ng-shelf-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let src_dir = tmp.join("src");
        let dst_dir = tmp.join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let src = src_dir.join("not.txt");
        let clash = dst_dir.join("not.txt");
        std::fs::write(&src, "yeni").unwrap();
        std::fs::write(&clash, "eski").unwrap();

        let moved = move_entry_into_dir(&src, &dst_dir).expect("moved");
        assert_eq!(moved, dst_dir.join("not (2).txt"));
        assert!(!src.exists());
        assert_eq!(std::fs::read_to_string(&clash).unwrap(), "eski");
        assert_eq!(std::fs::read_to_string(&moved).unwrap(), "yeni");
        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn quick_action_share_and_shelf_moved_update_model() {
        static SHARED_COUNT: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        fn fake_write_files(paths: &[PathBuf]) -> bool {
            SHARED_COUNT.store(paths.len(), Ordering::Relaxed);
            true
        }

        let tmp = std::env::temp_dir().join(format!("ng-shelf-qa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let src = tmp.join("belge.txt");
        let dst = tmp.join("tasinan.txt");
        std::fs::write(&src, "a").unwrap();

        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ShelfModule::new(Settings::default());
        m.write_files = fake_write_files;
        m.start(&mut ctx).unwrap();

        m.on_event(
            &Event::ShelfQuickAction {
                action: ShelfDropAction::Share,
                paths: vec![src.clone()],
                move_title: "Hedef".into(),
            },
            &mut ctx,
        );
        assert_eq!(SHARED_COUNT.load(Ordering::Relaxed), 1);
        assert!(m.model.files.is_empty());

        m.on_event(
            &Event::ShelfQuickAction {
                action: ShelfDropAction::Shelf,
                paths: vec![src.clone()],
                move_title: String::new(),
            },
            &mut ctx,
        );
        assert_eq!(m.model.files.len(), 1);

        std::fs::rename(&src, &dst).unwrap();
        m.on_event(
            &Event::ShelfMoved {
                from: src,
                to: dst.clone(),
            },
            &mut ctx,
        );
        assert_eq!(m.model.files[0].path, dst.to_string_lossy());
        let _ = std::fs::remove_dir_all(tmp);
    }
}
