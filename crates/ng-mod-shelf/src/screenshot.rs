// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ekran görüntüsü aracı modülü (`X-10`, Figma `246:5954` & `248:21412`).
//!
//! Bölge / Pencere / Tam ekran yakalama, gecikmeli geri sayım, PNG kaydı, panoya
//! kopyalama ve yakalama sonrası 4 sn kısa genişleme kartını (`Rafa ekle / Kopyala / Paylaş`)
//! yönetir. Polling yoktur (`NF-04`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use ng_core::config::{CaptureKind, CaptureMode, Screenshot as ScreenshotConfig};
use ng_core::setting::SettingChange;
use ng_core::{
    CaptureToast, CaptureToastStatus, Command, Ctx, Detail, Event, EventSender, ImageHandle,
    Module, ModuleError, ModuleId, PriorityClass, ScreenshotDetail, ScreenshotItem, ToolsCommand,
    ViewState, logging,
};
use ng_platform::capture::{self, CapturedImage};
use ng_platform::clipboard;
use ng_platform::geom::RectPx;
use ng_platform::record::{self, RecordTarget, RecordedVideo};

use crate::model::make_thumb;

pub const ID: ModuleId = "tools";
const MAX_RECENT: usize = 4;
const THUMB_MAX_SIDE: u32 = 128;
const INSTANT_SETTLE_DELAY: Duration = Duration::from_millis(140);

#[derive(Debug, Clone)]
pub struct ToolsSettings {
    pub save_dir: Option<PathBuf>,
    pub video_dir: Option<PathBuf>,
    pub config: ScreenshotConfig,
}

impl Default for ToolsSettings {
    fn default() -> Self {
        Self {
            save_dir: capture::screenshots_dir(),
            video_dir: capture::videos_dir(),
            config: ScreenshotConfig::default(),
        }
    }
}

struct LastShot {
    path: PathBuf,
    png: Vec<u8>,
    thumb: Option<ImageHandle>,
    is_video: bool,
    status: CaptureToastStatus,
}

type CaptureHook = fn(CaptureMode, bool) -> Option<CapturedImage>;
type EncodeHook = fn(&CapturedImage) -> Option<Vec<u8>>;
type ThumbHook = fn(&[u8], u32) -> Option<(u32, u32, Vec<u8>)>;
type SelectRegionHook = fn() -> Option<RectPx>;
type RecordHook =
    fn(RecordTarget, &Path, bool, &AtomicBool, &mut dyn FnMut(u32)) -> Option<RecordedVideo>;

pub struct ToolsModule {
    settings: ToolsSettings,
    countdown: Option<u8>,
    recording_secs: Option<u32>,
    recent: Vec<ScreenshotItem>,
    last_shot: Option<LastShot>,
    capturing: Arc<AtomicBool>,
    cancel_flag: Option<Arc<AtomicBool>>,
    stop_record: Option<Arc<AtomicBool>>,
    record_thread: Option<std::thread::JoinHandle<()>>,
    capture_fn: CaptureHook,
    select_region_fn: SelectRegionHook,
    record_fn: RecordHook,
    encode_fn: EncodeHook,
    thumb_fn: ThumbHook,
    write_png: fn(&[u8]) -> bool,
    write_files: fn(&[PathBuf]) -> bool,
    open_target: fn(&str) -> bool,
}

impl ToolsModule {
    pub fn new(settings: ToolsSettings) -> Self {
        Self {
            settings,
            countdown: None,
            recording_secs: None,
            recent: Vec::new(),
            last_shot: None,
            capturing: Arc::new(AtomicBool::new(false)),
            cancel_flag: None,
            stop_record: None,
            record_thread: None,
            capture_fn: run_platform_capture,
            select_region_fn: capture::select_region_rect,
            record_fn: run_platform_record,
            encode_fn: capture::encode_bgra_to_png,
            thumb_fn: clipboard::decode_png_thumb,
            write_png: clipboard::write_image_png,
            write_files: clipboard::write_files,
            open_target: ng_platform::open::open,
        }
    }

    fn save_label(&self) -> String {
        let dir = if self.settings.config.kind == CaptureKind::Record {
            self.settings.video_dir.as_deref()
        } else {
            self.settings.save_dir.as_deref()
        };
        let Some(dir) = dir else {
            return String::new();
        };
        short_dir_label(dir)
    }

    fn present(&self, ctx: &mut Ctx<'_>) {
        let detail = ScreenshotDetail {
            kind: self.settings.config.kind,
            mode: self.settings.config.active_mode(),
            delay_secs: self.settings.config.delay_secs,
            include_cursor: self.settings.config.include_cursor,
            countdown: self.countdown,
            recording_secs: self.recording_secs,
            save_label: self.save_label(),
            recent: self.recent.clone(),
        };
        let class = if self.recording_secs.is_some() {
            PriorityClass::CriticalTime
        } else {
            PriorityClass::Info
        };
        let _ = ctx.events.send(Event::Present {
            module: ID,
            class,
            view: Box::new(ViewState {
                icon: ID,
                detail: Some(Box::new(Detail::Tools(detail))),
                ..ViewState::default()
            }),
        });
    }

    fn emit_toast(&self, ctx: &mut Ctx<'_>) {
        let Some(last) = &self.last_shot else {
            return;
        };
        let toast = CaptureToast {
            path: last.path.to_string_lossy().into_owned(),
            thumb: last.thumb.clone(),
            is_video: last.is_video,
            status: last.status,
        };
        let _ = ctx.events.send(Event::Pulse {
            module: ID,
            view: Box::new(ViewState {
                icon: ID,
                detail: Some(Box::new(Detail::CaptureToast(toast))),
                ..ViewState::default()
            }),
        });
    }

    fn start_capture(&mut self, ctx: &mut Ctx<'_>) {
        if self.recording_secs.is_some() {
            self.stop_recording();
            return;
        }
        if self.settings.config.kind == CaptureKind::Record {
            self.start_recording(ctx);
            return;
        }
        if self.capturing.swap(true, Ordering::AcqRel) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel));
        let delay = self.settings.config.delay_secs;
        let mode = self.settings.config.screenshot_mode;
        let include_cursor = self.settings.config.include_cursor;
        let save_dir = self.settings.save_dir.clone();
        let capturing = Arc::clone(&self.capturing);
        let events = ctx.events.clone();
        let capture_fn = self.capture_fn;
        let encode_fn = self.encode_fn;
        let thumb_fn = self.thumb_fn;
        let write_png = self.write_png;

        if delay > 0 {
            self.countdown = Some(delay);
            self.present(ctx);
        }

        if let Err(err) = std::thread::Builder::new()
            .name("ng-capture".into())
            .spawn(move || {
                run_capture_worker(WorkerArgs {
                    mode,
                    delay,
                    include_cursor,
                    save_dir,
                    cancel,
                    capturing,
                    events,
                    capture_fn,
                    encode_fn,
                    thumb_fn,
                    write_png,
                });
            })
        {
            let _ = err;
            self.capturing.store(false, Ordering::Release);
            self.countdown = None;
            self.cancel_flag = None;
            self.present(ctx);
            logging::warn(ID, "capture_spawn_failed");
        }
    }

    fn stop_recording(&mut self) {
        if let Some(flag) = &self.stop_record {
            flag.store(true, Ordering::Release);
        }
    }

    fn start_recording(&mut self, ctx: &mut Ctx<'_>) {
        if self.capturing.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(prev) = self.record_thread.take()
            && prev.is_finished()
        {
            let _ = prev.join();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel));
        self.stop_record = Some(Arc::clone(&stop));

        let delay = self.settings.config.delay_secs;
        let area = self.settings.config.record_mode;
        let include_cursor = self.settings.config.include_cursor;
        let video_dir = self.settings.video_dir.clone();
        let capturing = Arc::clone(&self.capturing);
        let events = ctx.events.clone();
        let select_region_fn = self.select_region_fn;
        let record_fn = self.record_fn;
        let thumb_fn = self.thumb_fn;

        if delay > 0 {
            self.countdown = Some(delay);
            self.present(ctx);
        }

        match std::thread::Builder::new()
            .name("ng-record".into())
            .spawn(move || {
                run_record_worker(RecordWorkerArgs {
                    area,
                    delay,
                    include_cursor,
                    video_dir,
                    cancel,
                    stop,
                    capturing,
                    events,
                    select_region_fn,
                    record_fn,
                    thumb_fn,
                });
            }) {
            Ok(handle) => self.record_thread = Some(handle),
            Err(_) => {
                self.capturing.store(false, Ordering::Release);
                self.countdown = None;
                self.cancel_flag = None;
                self.stop_record = None;
                self.present(ctx);
                logging::warn(ID, "record_spawn_failed");
            }
        }
    }

    fn cancel_countdown(&mut self, ctx: &mut Ctx<'_>) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Release);
        }
        self.countdown = None;
        self.present(ctx);
    }

    fn handle_command(&mut self, ctx: &mut Ctx<'_>, cmd: ToolsCommand) {
        match cmd {
            ToolsCommand::SetKind(k) => {
                self.settings.config.kind = k;
                let _ = ctx
                    .events
                    .send(Event::Setting(SettingChange::ScreenshotKind(k)));
                self.present(ctx);
            }
            ToolsCommand::SetMode(m) => {
                self.settings.config.set_active_mode(m);
                let _ = ctx
                    .events
                    .send(Event::Setting(SettingChange::ScreenshotMode(m)));
                self.present(ctx);
            }
            ToolsCommand::CaptureWith(m) => {
                self.settings.config.set_active_mode(m);
                let _ = ctx
                    .events
                    .send(Event::Setting(SettingChange::ScreenshotMode(m)));
                self.present(ctx);
                self.start_capture(ctx);
            }
            ToolsCommand::SetDelay(secs) => {
                self.settings.config.delay_secs = ScreenshotConfig::clamp_delay(secs);
                self.present(ctx);
            }
            ToolsCommand::ToggleCursor => {
                self.settings.config.include_cursor = !self.settings.config.include_cursor;
                self.present(ctx);
            }
            ToolsCommand::Capture => self.start_capture(ctx),
            ToolsCommand::StopRecording => self.stop_recording(),
            ToolsCommand::CancelCountdown => self.cancel_countdown(ctx),
            ToolsCommand::OpenRecent(idx) => {
                if let Some(item) = self.recent.get(idx)
                    && !(self.open_target)(&item.path)
                {
                    logging::warn(ID, "capture_open_failed");
                }
            }
            ToolsCommand::OpenFolder => {
                let dir = if self.settings.config.kind == CaptureKind::Record {
                    &self.settings.video_dir
                } else {
                    &self.settings.save_dir
                };
                if let Some(dir) = dir {
                    let _ = std::fs::create_dir_all(dir);
                    if let Some(s) = dir.to_str()
                        && !(self.open_target)(s)
                    {
                        logging::warn(ID, "capture_folder_failed");
                    }
                }
            }
            ToolsCommand::ToastAddToShelf => {
                let path = self.last_shot.as_ref().map(|s| s.path.clone());
                if let Some(path) = path {
                    let _ = ctx.events.send(Event::ShelfDrop(vec![path]));
                    if let Some(last) = self.last_shot.as_mut() {
                        last.status = CaptureToastStatus::AddedToShelf;
                    }
                    self.emit_toast(ctx);
                }
            }
            ToolsCommand::ToastCopy => {
                let target = self
                    .last_shot
                    .as_ref()
                    .map(|s| (s.is_video, s.path.clone(), s.png.clone()));
                if let Some((is_video, path, png)) = target {
                    let ok = if is_video {
                        (self.write_files)(&[path])
                    } else {
                        (self.write_png)(&png)
                    };
                    if ok {
                        if let Some(last) = self.last_shot.as_mut() {
                            last.status = CaptureToastStatus::Copied;
                        }
                        self.emit_toast(ctx);
                    }
                }
            }
            ToolsCommand::ToastShare => {
                let path = self.last_shot.as_ref().map(|s| s.path.clone());
                if let Some(path) = path
                    && (self.write_files)(&[path])
                {
                    if let Some(last) = self.last_shot.as_mut() {
                        last.status = CaptureToastStatus::Shared;
                    }
                    self.emit_toast(ctx);
                }
            }
        }
    }
}

struct WorkerArgs {
    mode: CaptureMode,
    delay: u8,
    include_cursor: bool,
    save_dir: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
    capturing: Arc<AtomicBool>,
    events: EventSender,
    capture_fn: CaptureHook,
    encode_fn: EncodeHook,
    thumb_fn: ThumbHook,
    write_png: fn(&[u8]) -> bool,
}

fn run_capture_worker(args: WorkerArgs) {
    if args.delay > 0 {
        for rem in (1..=args.delay).rev() {
            let _ = args.events.send(Event::ScreenshotCountdown(Some(rem)));
            for _ in 0..10 {
                if args.cancel.load(Ordering::Acquire) {
                    let _ = args.events.send(Event::ScreenshotCountdown(None));
                    args.capturing.store(false, Ordering::Release);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = args.events.send(Event::ScreenshotCountdown(None));
        std::thread::sleep(Duration::from_millis(120));
    } else {
        // Açık panelin kapanması için kısa bekleme; kendi penceremiz görüntüye girmesin.
        std::thread::sleep(INSTANT_SETTLE_DELAY);
    }

    let captured = (args.capture_fn)(args.mode, args.include_cursor);
    if let Some(img) = captured
        && let Some(png) = (args.encode_fn)(&img)
    {
        let _ = (args.write_png)(&png);
        let path = save_capture_png(args.save_dir.as_deref(), &png);
        let thumb = (args.thumb_fn)(&png, THUMB_MAX_SIDE).map(|(w, h, px)| make_thumb(w, h, px));
        if let Some(path) = path {
            let _ = args.events.send(Event::ScreenshotCaptured {
                path,
                png,
                width: img.width,
                height: img.height,
                thumb,
            });
        }
    }
    args.capturing.store(false, Ordering::Release);
}

fn run_platform_capture(mode: CaptureMode, include_cursor: bool) -> Option<CapturedImage> {
    match mode {
        CaptureMode::Region => capture::select_region_and_capture(include_cursor),
        CaptureMode::Window => capture::capture_foreground_window(include_cursor),
        CaptureMode::FullScreen => capture::capture_screen_at_cursor(include_cursor),
    }
}

fn run_platform_record(
    target: RecordTarget,
    path: &Path,
    include_cursor: bool,
    stop: &AtomicBool,
    on_tick: &mut dyn FnMut(u32),
) -> Option<RecordedVideo> {
    record::record_target_to_mp4(target, path, include_cursor, 30, stop, on_tick)
}

struct RecordWorkerArgs {
    area: CaptureMode,
    delay: u8,
    include_cursor: bool,
    video_dir: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    capturing: Arc<AtomicBool>,
    events: EventSender,
    select_region_fn: SelectRegionHook,
    record_fn: RecordHook,
    thumb_fn: ThumbHook,
}

fn run_record_worker(args: RecordWorkerArgs) {
    if args.delay > 0 {
        for rem in (1..=args.delay).rev() {
            let _ = args.events.send(Event::ScreenshotCountdown(Some(rem)));
            for _ in 0..10 {
                if args.cancel.load(Ordering::Acquire) {
                    let _ = args.events.send(Event::ScreenshotCountdown(None));
                    args.capturing.store(false, Ordering::Release);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = args.events.send(Event::ScreenshotCountdown(None));
        std::thread::sleep(Duration::from_millis(120));
    } else {
        std::thread::sleep(INSTANT_SETTLE_DELAY);
    }

    let target = match args.area {
        CaptureMode::Region => (args.select_region_fn)().map(RecordTarget::Rect),
        CaptureMode::Window => capture::foreground_window_target()
            .map(|(hwnd, initial)| RecordTarget::Window { hwnd, initial })
            .or_else(|| capture::cursor_monitor_rect().map(RecordTarget::Rect)),
        CaptureMode::FullScreen => capture::cursor_monitor_rect().map(RecordTarget::Rect),
    };
    let Some(target) = target else {
        args.capturing.store(false, Ordering::Release);
        return;
    };
    let Some(path) = reserve_video_path(args.video_dir.as_deref()) else {
        args.capturing.store(false, Ordering::Release);
        return;
    };

    let _ = args.events.send(Event::RecordingTick(Some(0)));
    let events_tick = args.events.clone();
    let recorded = (args.record_fn)(
        target,
        &path,
        args.include_cursor,
        &args.stop,
        &mut |secs| {
            let _ = events_tick.send(Event::RecordingTick(Some(secs)));
        },
    );
    let _ = args.events.send(Event::RecordingTick(None));

    if let Some(rec) = recorded {
        let thumb = rec
            .first_frame_png
            .as_deref()
            .and_then(|png| (args.thumb_fn)(png, THUMB_MAX_SIDE))
            .map(|(w, h, px)| make_thumb(w, h, px));
        let _ = args.events.send(Event::RecordingFinished {
            path,
            width: rec.width,
            height: rec.height,
            thumb,
        });
    }
    args.capturing.store(false, Ordering::Release);
}

fn reserve_video_path(dir: Option<&Path>) -> Option<PathBuf> {
    let base = dir.map(Path::to_path_buf)?;
    if std::fs::create_dir_all(&base).is_err() {
        logging::warn(ID, "record_dir_failed");
        return None;
    }
    let stamp = ng_platform::clock::local_stamp();
    for suffix in 0..100u32 {
        let name = if suffix == 0 {
            format!("NotchGlow_{stamp}.mp4")
        } else {
            format!("NotchGlow_{stamp}_{suffix}.mp4")
        };
        let path = base.join(name);
        if !path.exists() {
            return Some(path);
        }
    }
    None
}

fn save_capture_png(dir: Option<&Path>, png: &[u8]) -> Option<PathBuf> {
    let base = dir.map(Path::to_path_buf)?;
    if std::fs::create_dir_all(&base).is_err() {
        logging::warn(ID, "capture_dir_failed");
        return None;
    }
    let stamp = ng_platform::clock::local_stamp();
    for suffix in 0..100u32 {
        let name = if suffix == 0 {
            format!("NotchGlow_{stamp}.png")
        } else {
            format!("NotchGlow_{stamp}_{suffix}.png")
        };
        let path = base.join(name);
        if !path.exists() {
            if std::fs::write(&path, png).is_err() {
                logging::warn(ID, "capture_write_failed");
                return None;
            }
            return Some(path);
        }
    }
    None
}

fn load_recent_from_dir(dir: &Path, thumb_fn: ThumbHook) -> Vec<ScreenshotItem> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            let is_png = p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("png"));
            if !is_png {
                return None;
            }
            let modified = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some((modified, p))
        })
        .collect();
    files.sort_by_key(|a| std::cmp::Reverse(a.0));
    files
        .into_iter()
        .take(MAX_RECENT)
        .filter_map(|(_, path)| {
            let bytes = std::fs::read(&path).ok()?;
            let (w, h, px) = thumb_fn(&bytes, THUMB_MAX_SIDE)?;
            Some(ScreenshotItem {
                path: path.to_string_lossy().into_owned(),
                thumb: Some(make_thumb(w, h, px)),
                width: w,
                height: h,
                is_video: false,
            })
        })
        .collect()
}

fn short_dir_label(dir: &Path) -> String {
    let comps: Vec<String> = dir
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    match comps.as_slice() {
        [] => dir.to_string_lossy().into_owned(),
        [only] => only.clone(),
        rest => format!("{}\\{}", rest[rest.len() - 2], rest[rest.len() - 1]),
    }
}

impl Module for ToolsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        if let Some(dir) = self.settings.save_dir.as_deref() {
            self.recent = load_recent_from_dir(dir, self.thumb_fn);
        }
        self.present(ctx);
        Ok(())
    }

    fn on_event(&mut self, event: &Event, ctx: &mut Ctx<'_>) {
        match event {
            Event::ScreenshotTrigger => self.start_capture(ctx),
            Event::ScreenshotCountdown(rem) => {
                if self.countdown != *rem {
                    self.countdown = *rem;
                    self.present(ctx);
                }
            }
            Event::ScreenshotCaptured {
                path,
                png,
                width,
                height,
                thumb,
            } => {
                self.countdown = None;
                self.cancel_flag = None;
                let item = ScreenshotItem {
                    path: path.to_string_lossy().into_owned(),
                    thumb: thumb.clone(),
                    width: *width,
                    height: *height,
                    is_video: false,
                };
                self.recent
                    .retain(|r| !r.path.eq_ignore_ascii_case(&item.path));
                self.recent.insert(0, item);
                self.recent.truncate(MAX_RECENT);
                self.last_shot = Some(LastShot {
                    path: path.clone(),
                    png: png.clone(),
                    thumb: thumb.clone(),
                    is_video: false,
                    status: CaptureToastStatus::Copied,
                });
                self.present(ctx);
                self.emit_toast(ctx);
            }
            Event::RecordingTick(secs) => {
                if *secs != self.recording_secs {
                    if secs.is_some() {
                        self.countdown = None;
                    } else {
                        self.stop_record = None;
                    }
                    self.recording_secs = *secs;
                    self.present(ctx);
                }
            }
            Event::RecordingFinished {
                path,
                width,
                height,
                thumb,
            } => {
                self.countdown = None;
                self.cancel_flag = None;
                self.stop_record = None;
                self.recording_secs = None;
                let item = ScreenshotItem {
                    path: path.to_string_lossy().into_owned(),
                    thumb: thumb.clone(),
                    width: *width,
                    height: *height,
                    is_video: true,
                };
                self.recent
                    .retain(|r| !r.path.eq_ignore_ascii_case(&item.path));
                self.recent.insert(0, item);
                self.recent.truncate(MAX_RECENT);
                self.last_shot = Some(LastShot {
                    path: path.clone(),
                    png: Vec::new(),
                    thumb: thumb.clone(),
                    is_video: true,
                    status: CaptureToastStatus::Saved,
                });
                self.present(ctx);
                self.emit_toast(ctx);
            }
            Event::ScreenshotSetup {
                kind,
                screenshot_mode,
                record_mode,
                delay_secs,
                include_cursor,
            } => {
                self.settings.config.kind = *kind;
                self.settings.config.screenshot_mode = *screenshot_mode;
                self.settings.config.record_mode = *record_mode;
                self.settings.config.delay_secs = ScreenshotConfig::clamp_delay(*delay_secs);
                self.settings.config.include_cursor = *include_cursor;
                self.present(ctx);
            }
            Event::Setting(SettingChange::ScreenshotKind(k)) => {
                self.settings.config.kind = *k;
                self.present(ctx);
            }
            Event::Setting(SettingChange::ScreenshotMode(m)) => {
                self.settings.config.set_active_mode(*m);
                self.present(ctx);
            }
            Event::Setting(SettingChange::ScreenshotDelay(d)) => {
                self.settings.config.delay_secs = ScreenshotConfig::clamp_delay(*d);
                self.present(ctx);
            }
            Event::Setting(SettingChange::ScreenshotCursor(on)) => {
                self.settings.config.include_cursor = *on;
                self.present(ctx);
            }
            Event::Command {
                module,
                command: Command::Tools(cmd),
            } if *module == ID => self.handle_command(ctx, *cmd),
            _ => {}
        }
    }

    fn shutdown(&mut self) {
        self.stop_recording();
        if let Some(handle) = self.record_thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{EventBus, Waker};
    use std::sync::atomic::AtomicBool;

    struct NoWake;
    impl Waker for NoWake {
        fn wake(&self) {}
    }

    #[test]
    fn capture_event_updates_recent_and_emits_toast() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ToolsModule::new(ToolsSettings {
            save_dir: None,
            video_dir: None,
            config: ScreenshotConfig::default(),
        });
        m.start(&mut ctx).unwrap();

        let thumb = Some(make_thumb(2, 2, vec![255; 16]));
        m.on_event(
            &Event::ScreenshotCaptured {
                path: PathBuf::from(r"C:\Temp\shot1.png"),
                png: vec![1, 2, 3],
                width: 800,
                height: 600,
                thumb,
            },
            &mut ctx,
        );

        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        let detail = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Present { view, .. } => view.tools().cloned(),
                _ => None,
            })
            .expect("tools present");
        assert_eq!(detail.recent.len(), 1);
        assert_eq!(detail.recent[0].width, 800);

        let toast = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Pulse { view, .. } => view.capture_toast().cloned(),
                _ => None,
            })
            .expect("capture toast");
        assert_eq!(toast.status, CaptureToastStatus::Copied);
    }

    #[test]
    fn toast_actions_add_to_shelf_and_share() {
        static SHARED: AtomicBool = AtomicBool::new(false);
        fn fake_share(paths: &[PathBuf]) -> bool {
            SHARED.store(paths.len() == 1, Ordering::Relaxed);
            true
        }

        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ToolsModule::new(ToolsSettings {
            save_dir: None,
            video_dir: None,
            config: ScreenshotConfig::default(),
        });
        m.write_files = fake_share;
        m.start(&mut ctx).unwrap();
        m.on_event(
            &Event::ScreenshotCaptured {
                path: PathBuf::from(r"C:\Temp\shot.png"),
                png: vec![9, 9],
                width: 100,
                height: 100,
                thumb: None,
            },
            &mut ctx,
        );
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::ToastAddToShelf),
            },
            &mut ctx,
        );
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::ToastShare),
            },
            &mut ctx,
        );

        assert!(SHARED.load(Ordering::Relaxed));
        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        assert!(events.iter().any(
            |e| matches!(e, Event::ShelfDrop(p) if p == &[PathBuf::from(r"C:\Temp\shot.png")])
        ));
        let last_status = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Pulse { view, .. } => view.capture_toast().map(|t| t.status),
                _ => None,
            })
            .unwrap();
        assert_eq!(last_status, CaptureToastStatus::Shared);
    }

    #[test]
    fn recording_lifecycle_updates_state_and_emits_video_toast() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ToolsModule::new(ToolsSettings {
            save_dir: None,
            video_dir: None,
            config: ScreenshotConfig::default(),
        });
        m.start(&mut ctx).unwrap();

        m.on_event(&Event::RecordingTick(Some(0)), &mut ctx);
        m.on_event(&Event::RecordingTick(Some(12)), &mut ctx);
        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        let active = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Present { class, view, .. } => Some((*class, view.tools().cloned()?)),
                _ => None,
            })
            .expect("recording present");
        assert_eq!(active.0, PriorityClass::CriticalTime);
        assert_eq!(active.1.recording_secs, Some(12));

        let thumb = Some(make_thumb(2, 2, vec![255; 16]));
        m.on_event(
            &Event::RecordingFinished {
                path: PathBuf::from(r"C:\Temp\rec.mp4"),
                width: 1280,
                height: 720,
                thumb,
            },
            &mut ctx,
        );
        events.clear();
        bus.drain(|e| events.push(e));
        let finished = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Present { class, view, .. } => Some((*class, view.tools().cloned()?)),
                _ => None,
            })
            .expect("finished present");
        assert_eq!(finished.0, PriorityClass::Info);
        assert_eq!(finished.1.recording_secs, None);
        assert_eq!(finished.1.recent.len(), 1);
        assert!(finished.1.recent[0].is_video);

        let toast = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Pulse { view, .. } => view.capture_toast().cloned(),
                _ => None,
            })
            .expect("video toast");
        assert!(toast.is_video);
        assert_eq!(toast.status, CaptureToastStatus::Saved);
    }

    #[test]
    fn kinds_remember_independent_default_and_last_used_areas() {
        let bus = EventBus::new(Box::new(NoWake));
        let tx = bus.sender();
        let mut ctx = Ctx { events: &tx };
        let mut m = ToolsModule::new(ToolsSettings {
            save_dir: None,
            video_dir: None,
            config: ScreenshotConfig::default(),
        });
        m.start(&mut ctx).unwrap();

        let latest_detail = |events: &[Event]| {
            events
                .iter()
                .rev()
                .find_map(|e| match e {
                    Event::Present { view, .. } => view.tools().cloned(),
                    _ => None,
                })
                .expect("detail")
        };

        let mut events = Vec::new();
        bus.drain(|e| events.push(e));
        let d0 = latest_detail(&events);
        assert_eq!(d0.kind, CaptureKind::Screenshot);
        assert_eq!(d0.mode, CaptureMode::Region);

        // Ekran görüntüsünde Pencere seç, ardından Kayıt türüne geç -> varsayılan Tam ekran.
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::SetMode(CaptureMode::Window)),
            },
            &mut ctx,
        );
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::SetKind(CaptureKind::Record)),
            },
            &mut ctx,
        );
        events.clear();
        bus.drain(|e| events.push(e));
        let d_rec = latest_detail(&events);
        assert_eq!(d_rec.kind, CaptureKind::Record);
        assert_eq!(d_rec.mode, CaptureMode::FullScreen);

        // Kayıt için Bölge seç, geri Ekran görüntüsüne dön -> Pencere hatırlanır.
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::CaptureWith(CaptureMode::Region)),
            },
            &mut ctx,
        );
        m.on_event(&Event::RecordingTick(None), &mut ctx);
        m.on_event(
            &Event::Command {
                module: ID,
                command: Command::Tools(ToolsCommand::SetKind(CaptureKind::Screenshot)),
            },
            &mut ctx,
        );
        events.clear();
        bus.drain(|e| events.push(e));
        let d_back = latest_detail(&events);
        assert_eq!(d_back.kind, CaptureKind::Screenshot);
        assert_eq!(d_back.mode, CaptureMode::Window);
        assert_eq!(m.settings.config.record_mode, CaptureMode::Region);
    }
}
