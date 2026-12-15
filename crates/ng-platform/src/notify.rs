// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Windows uygulama bildirimleri dinleyicisi ve isteğe bağlı sparse kimlik paketi
//! (`U-01..U-04`, ADR 0007, spike 05).
//!
//! - Paket kimliği yoksa (`APPMODEL_ERROR_NO_PACKAGE`) polling yapılmaz (`NF-04`).
//! - Paket kimliği ve bildirim izni varsa `UserNotificationListener::NotificationChanged`
//!   üzerinden gerçek zamanlı olay alınır.
//! - Gizlilik (`U-04`): bildirim başlığı/metni yalnızca RAM'deki olay iletisi olarak üst
//!   katmana aktarılır, hiçbir zaman log'a veya diske yazılmaz.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use ng_core::{NotifyAccess, logging};
use windows::ApplicationModel::Package;
use windows::Foundation::{Size, TypedEventHandler, Uri};
use windows::Management::Deployment::{AddPackageOptions, PackageManager};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, UserNotification,
    UserNotificationChangedEventArgs, UserNotificationChangedKind,
};
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::HSTRING;

use crate::clipboard::decode_png_thumb;

/// Sparse MSIX kimlik paketi adı (`app/notchglow/notchglow.manifest` ile birebir).
pub const IDENTITY_PACKAGE_NAME: &str = "NotchGlow.Identity";
/// Sparse MSIX yayıncı kimliği.
pub const IDENTITY_PUBLISHER: &str = "CN=NotchGlow";
/// Exe yanında beklenen isteğe bağlı sparse MSIX dosya adı.
pub const IDENTITY_MSIX_FILE: &str = "NotchGlow.Identity.msix";

const MAX_LOGO_BYTES: u32 = 512 * 1024;
const LOGO_THUMB_SIDE: u32 = 64;
const MAX_TEXT_CHARS: usize = 240;

#[derive(Debug, Clone)]
pub struct RawNotification {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub at_secs: u64,
    pub icon: Option<(u32, u32, Vec<u8>)>,
}

#[derive(Debug, Clone)]
pub enum NotifyEvent {
    Status(NotifyAccess),
    SeededApps(Vec<(String, String)>),
    Added(RawNotification),
    Removed(u32),
    IdentityChanged(bool),
}

enum WatchCmd {
    Changed(UserNotificationChangedKind, u32),
    RequestAccess,
    Dismiss(u32),
    RegisterIdentity,
    UnregisterIdentity,
    Shutdown,
}

/// Sürecin Windows paket kimliğine sahip olup olmadığını döner (ADR 0007).
pub fn has_package_identity() -> bool {
    let mut len = 0u32;
    // SAFETY: Yalnızca uzunluk sorgusu; tampon geçilmez.
    let rc = unsafe { GetCurrentPackageFullName(&mut len, None) };
    rc != APPMODEL_ERROR_NO_PACKAGE
}

/// Windows Ayarları › Gizlilik ve güvenlik › Bildirimler sayfasını açar (`U-02`).
pub fn open_windows_notification_settings() -> bool {
    crate::open::open("ms-settings:privacy-notifications")
}

/// Çalışan exe'nin yanında `NotchGlow.Identity.msix` dosyası varsa yolunu döner.
pub fn identity_msix_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join(IDENTITY_MSIX_FILE);
    candidate.is_file().then_some(candidate)
}

pub struct NotifyWatch {
    cmd_tx: Sender<WatchCmd>,
    thread: Option<JoinHandle<()>>,
}

impl NotifyWatch {
    pub fn start(on_event: impl Fn(NotifyEvent) + Send + Sync + 'static) -> Option<Self> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let worker_tx = cmd_tx.clone();
        let cb: Arc<dyn Fn(NotifyEvent) + Send + Sync> = Arc::new(on_event);
        let thread = std::thread::Builder::new()
            .name("ng-notify".into())
            .spawn(move || run_worker(worker_tx, cmd_rx, &*cb))
            .ok()?;
        Some(Self {
            cmd_tx,
            thread: Some(thread),
        })
    }

    pub fn request_access(&self) {
        let _ = self.cmd_tx.send(WatchCmd::RequestAccess);
    }

    pub fn dismiss(&self, id: u32) {
        let _ = self.cmd_tx.send(WatchCmd::Dismiss(id));
    }

    pub fn register_identity(&self) {
        let _ = self.cmd_tx.send(WatchCmd::RegisterIdentity);
    }

    pub fn unregister_identity(&self) {
        let _ = self.cmd_tx.send(WatchCmd::UnregisterIdentity);
    }
}

impl Drop for NotifyWatch {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WatchCmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run_worker(
    self_tx: Sender<WatchCmd>,
    rx: mpsc::Receiver<WatchCmd>,
    emit: &(dyn Fn(NotifyEvent) + Send + Sync),
) {
    // SAFETY: Arka plan iş parçacığında WinRT MTA oturumu açılır; çıkışta `CoUninitialize` ile kapanır.
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();

    let mut listener: Option<UserNotificationListener> = None;
    let mut token: Option<i64> = None;
    let mut access = NotifyAccess::NoIdentity;

    if has_package_identity() {
        match UserNotificationListener::Current() {
            Ok(l) => {
                access = query_access(&l);
                if access == NotifyAccess::Allowed {
                    token = subscribe(&l, self_tx.clone());
                    seed_apps(&l, emit);
                }
                listener = Some(l);
            }
            Err(_) => {
                logging::warn("notify", "listener_unavailable");
            }
        }
    }
    emit(NotifyEvent::Status(access));

    while let Ok(cmd) = rx.recv() {
        match cmd {
            WatchCmd::Shutdown => break,
            WatchCmd::Changed(kind, id) => match kind {
                UserNotificationChangedKind::Added => {
                    if let Some(l) = &listener
                        && let Ok(un) = l.GetNotification(id)
                        && let Some(raw) = read_notification(&un)
                    {
                        emit(NotifyEvent::Added(raw));
                    }
                }
                UserNotificationChangedKind::Removed => emit(NotifyEvent::Removed(id)),
                _ => {}
            },
            WatchCmd::RequestAccess => {
                if let Some(l) = &listener {
                    if let Ok(op) = l.RequestAccessAsync() {
                        let _ = op.join();
                    }
                    access = query_access(l);
                    if access == NotifyAccess::Allowed && token.is_none() {
                        token = subscribe(l, self_tx.clone());
                        seed_apps(l, emit);
                    }
                    emit(NotifyEvent::Status(access));
                } else {
                    emit(NotifyEvent::Status(NotifyAccess::NoIdentity));
                }
            }
            WatchCmd::Dismiss(id) => {
                if let Some(l) = &listener
                    && access == NotifyAccess::Allowed
                {
                    let _ = l.RemoveNotification(id);
                }
            }
            WatchCmd::RegisterIdentity => {
                let ok = register_sparse_identity();
                emit(NotifyEvent::IdentityChanged(ok));
            }
            WatchCmd::UnregisterIdentity => {
                let removed = unregister_sparse_identity();
                emit(NotifyEvent::IdentityChanged(!removed));
            }
        }
    }

    if let (Some(l), Some(t)) = (&listener, token) {
        let _ = l.RemoveNotificationChanged(t);
    }
    drop(listener);
    if com_ok {
        // SAFETY: `CoInitializeEx` bu iş parçacığında başarılı olmuştu.
        unsafe { CoUninitialize() };
    }
}

fn query_access(l: &UserNotificationListener) -> NotifyAccess {
    match l.GetAccessStatus() {
        Ok(UserNotificationListenerAccessStatus::Allowed) => NotifyAccess::Allowed,
        Ok(UserNotificationListenerAccessStatus::Denied) => NotifyAccess::Denied,
        _ => NotifyAccess::Unspecified,
    }
}

fn subscribe(l: &UserNotificationListener, tx: Sender<WatchCmd>) -> Option<i64> {
    let handler =
        TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
            move |_, args| {
                if let Some(args) = args.as_ref()
                    && let (Ok(kind), Ok(id)) = (args.ChangeKind(), args.UserNotificationId())
                {
                    let _ = tx.send(WatchCmd::Changed(kind, id));
                }
                Ok(())
            },
        );
    match l.NotificationChanged(&handler) {
        Ok(token) => Some(token),
        Err(_) => {
            logging::warn("notify", "listener_subscribe_failed");
            None
        }
    }
}

fn seed_apps(l: &UserNotificationListener, emit: &(dyn Fn(NotifyEvent) + Send + Sync)) {
    let Ok(op) = l.GetNotificationsAsync(NotificationKinds::Toast) else {
        return;
    };
    let Ok(list) = op.join() else {
        return;
    };
    let Ok(count) = list.Size() else {
        return;
    };
    let mut apps = Vec::new();
    for i in 0..count {
        let Ok(un) = list.GetAt(i) else { continue };
        let Ok(info) = un.AppInfo() else { continue };
        let app_id = info
            .AppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let app_name = info
            .DisplayInfo()
            .and_then(|d| d.DisplayName())
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        if !app_id.trim().is_empty() || !app_name.trim().is_empty() {
            apps.push((app_id, app_name));
        }
    }
    if !apps.is_empty() {
        emit(NotifyEvent::SeededApps(apps));
    }
}

fn read_notification(un: &UserNotification) -> Option<RawNotification> {
    let id = un.Id().ok()?;
    let info = un.AppInfo().ok();
    let app_id = info
        .as_ref()
        .and_then(|a| a.AppUserModelId().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let display = info.as_ref().and_then(|a| a.DisplayInfo().ok());
    let app_name = display
        .as_ref()
        .and_then(|d| d.DisplayName().ok())
        .map(|s| s.to_string_lossy())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| short_app_label(&app_id));

    let lines = read_toast_lines(un);
    let (title, body) = split_toast_lines(&lines);
    if title.is_empty() && body.is_empty() {
        return None;
    }

    let at_secs = un
        .CreationTime()
        .ok()
        .and_then(|dt| filetime_to_unix_secs(dt.UniversalTime))
        .unwrap_or_else(now_secs);

    let icon = display.as_ref().and_then(read_app_logo);
    Some(RawNotification {
        id,
        app_id: if app_id.trim().is_empty() {
            app_name.clone()
        } else {
            app_id
        },
        app_name,
        title,
        body,
        at_secs,
        icon,
    })
}

fn read_toast_lines(un: &UserNotification) -> Vec<String> {
    let Ok(notif) = un.Notification() else {
        return Vec::new();
    };
    let Ok(visual) = notif.Visual() else {
        return Vec::new();
    };
    let Ok(tpl) = KnownNotificationBindings::ToastGeneric() else {
        return Vec::new();
    };
    let Ok(binding) = visual.GetBinding(&tpl) else {
        return Vec::new();
    };
    let Ok(texts) = binding.GetTextElements() else {
        return Vec::new();
    };
    let Ok(len) = texts.Size() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        if let Ok(t) = texts.GetAt(i)
            && let Ok(s) = t.Text()
        {
            out.push(s.to_string_lossy());
        }
    }
    out
}

fn read_app_logo(
    display: &windows::ApplicationModel::AppDisplayInfo,
) -> Option<(u32, u32, Vec<u8>)> {
    let stream_ref = display
        .GetLogo(Size {
            Width: 32.0,
            Height: 32.0,
        })
        .ok()?;
    let stream = stream_ref.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok()?;
    if size == 0 || size > MAX_LOGO_BYTES {
        return None;
    }
    let buf = Buffer::Create(size).ok()?;
    let read = stream
        .ReadAsync(&buf, size, InputStreamOptions::None)
        .ok()?
        .join()
        .ok()?;
    let n = read.Length().ok()? as usize;
    let reader = DataReader::FromBuffer(&read).ok()?;
    let mut bytes = vec![0u8; n];
    reader.ReadBytes(&mut bytes).ok()?;
    decode_png_thumb(&bytes, LOGO_THUMB_SIDE)
}

fn register_sparse_identity() -> bool {
    let Some(msix_path) = identity_msix_path() else {
        logging::warn("notify", "identity_msix_missing");
        return false;
    };
    let Some(ext_dir) = msix_path.parent() else {
        return false;
    };
    let Some(msix_uri) = path_to_uri(&msix_path) else {
        return false;
    };
    let Some(ext_uri) = path_to_uri(ext_dir) else {
        return false;
    };
    let Ok(pm) = PackageManager::new() else {
        return false;
    };
    let Ok(opts) = AddPackageOptions::new() else {
        return false;
    };
    if opts.SetExternalLocationUri(&ext_uri).is_err() {
        return false;
    }
    if run_add_package(&pm, &msix_uri, &opts) {
        logging::info("notify", "identity_registered");
        return true;
    }
    if opts.SetAllowUnsigned(true).is_ok() && run_add_package(&pm, &msix_uri, &opts) {
        logging::info("notify", "identity_registered_unsigned");
        return true;
    }
    logging::warn("notify", "identity_register_failed");
    false
}

fn run_add_package(pm: &PackageManager, uri: &Uri, opts: &AddPackageOptions) -> bool {
    let Ok(op) = pm.AddPackageByUriAsync(uri, opts) else {
        return false;
    };
    op.join()
        .is_ok_and(|res| res.IsRegistered().unwrap_or(true))
}

fn unregister_sparse_identity() -> bool {
    let Ok(pm) = PackageManager::new() else {
        return false;
    };
    let Ok(pkgs) = pm.FindPackagesByUserSecurityIdNamePublisher(
        &HSTRING::new(),
        &HSTRING::from(IDENTITY_PACKAGE_NAME),
        &HSTRING::from(IDENTITY_PUBLISHER),
    ) else {
        return false;
    };
    let mut removed = false;
    let Ok(it) = pkgs.First() else {
        return false;
    };
    while it.HasCurrent().unwrap_or(false) {
        if let Ok(pkg) = it.Current()
            && remove_package(&pm, &pkg)
        {
            removed = true;
        }
        if !it.MoveNext().unwrap_or(false) {
            break;
        }
    }
    if removed {
        logging::info("notify", "identity_unregistered");
    }
    removed
}

fn remove_package(pm: &PackageManager, pkg: &Package) -> bool {
    let Ok(id) = pkg.Id() else {
        return false;
    };
    let Ok(full) = id.FullName() else {
        return false;
    };
    pm.RemovePackageAsync(&full)
        .and_then(|op| op.join())
        .is_ok()
}

fn path_to_uri(path: &Path) -> Option<Uri> {
    let raw = path.to_string_lossy();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).replace('\\', "/");
    let url = format!("file:///{clean}");
    Uri::CreateUri(&HSTRING::from(url)).ok()
}

fn short_app_label(app_id: &str) -> String {
    let trimmed = app_id.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let seg = trimmed
        .rsplit(['!', '\\', '/'])
        .find(|s| !s.is_empty())
        .unwrap_or(trimmed);
    seg.strip_suffix(".exe").unwrap_or(seg).to_owned()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn clamp_chars(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Bildirim şablonundaki metin öğelerini tek satır başlık ve birleştirilmiş gövdeye böler.
pub fn split_toast_lines(lines: &[String]) -> (String, String) {
    let non_empty: Vec<String> = lines
        .iter()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect();
    let Some(first) = non_empty.first() else {
        return (String::new(), String::new());
    };
    let title = clamp_chars(first, MAX_TEXT_CHARS);
    let body = if non_empty.len() > 1 {
        clamp_chars(&non_empty[1..].join(" "), MAX_TEXT_CHARS)
    } else {
        String::new()
    };
    (title, body)
}

/// WinRT `DateTime::UniversalTime` (1601-01-01'den beri 100 ns tick) değerini Unix saniyesine çevirir.
pub fn filetime_to_unix_secs(universal_time: i64) -> Option<u64> {
    const EPOCH_DIFF_TICKS: i64 = 116_444_736_000_000_000;
    const TICKS_PER_SEC: i64 = 10_000_000;
    if universal_time <= EPOCH_DIFF_TICKS {
        return None;
    }
    u64::try_from((universal_time - EPOCH_DIFF_TICKS) / TICKS_PER_SEC).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_toast_lines_joins_body_and_drops_blanks() {
        let lines = vec![
            "   ".into(),
            "  Ayşe   Yılmaz  ".into(),
            "".into(),
            "Akşam geliyor musun?".into(),
            "Not: 19:00".into(),
        ];
        let (title, body) = split_toast_lines(&lines);
        assert_eq!(title, "Ayşe Yılmaz");
        assert_eq!(body, "Akşam geliyor musun? Not: 19:00");

        let empty = split_toast_lines(&["   ".into()]);
        assert_eq!(empty, (String::new(), String::new()));
    }

    #[test]
    fn filetime_to_unix_secs_converts_epoch_and_rejects_underflow() {
        // 2026-12-15 00:00:00 UTC ≈ 1_797_292_800 Unix s
        let unix = 1_797_292_800i64;
        let ft = unix * 10_000_000 + 116_444_736_000_000_000;
        assert_eq!(filetime_to_unix_secs(ft), Some(1_797_292_800));
        assert_eq!(filetime_to_unix_secs(0), None);
        assert_eq!(filetime_to_unix_secs(116_444_736_000_000_000), None);
    }
}
