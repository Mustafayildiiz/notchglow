// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 05 — `UserNotificationListener` paketsiz (package identity olmayan) bir exe'de
//! çalışıyor mu? (U-01..U-04, NF-12 portable exe kararı)
//!
//! Adımlar ve her birinin sonucu (HRESULT) yazdırılır:
//!   0. Süreçte paket kimliği var mı (`GetCurrentPackageFullName`)
//!   1. `UserNotificationListener::Current()`
//!   2. `GetAccessStatus()`
//!   3. `RequestAccessAsync()` (yalnızca `--request` ile; izin istemi açabilir)
//!   4. `GetNotificationsAsync(Toast)` — yalnızca SAYI yazdırılır (U-04: içerik
//!      okunmaz, yazdırılmaz, diske yazılmaz)
//!   5. `NotificationChanged` olay kaydı
//!
//! Sertifika oluşturulmaz, paket kurulmaz; sistemde kalıcı değişiklik yapılmaz.

use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{NotificationKinds, UserNotificationChangedEventArgs};
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

fn status_name(s: UserNotificationListenerAccessStatus) -> &'static str {
    match s {
        UserNotificationListenerAccessStatus::Allowed => "Allowed",
        UserNotificationListenerAccessStatus::Denied => "Denied",
        UserNotificationListenerAccessStatus::Unspecified => "Unspecified",
        _ => "?",
    }
}

fn report<T>(step: &str, r: &windows::core::Result<T>) {
    match r {
        Ok(_) => println!("| {step} | başarılı | |"),
        Err(e) => println!(
            "| {step} | HATA | 0x{:08X} {} |",
            e.code().0 as u32,
            e.message()
        ),
    }
}

fn main() {
    let request = std::env::args().any(|a| a == "--request");
    // SAFETY: COM/WinRT başlatma; süreç ömrü boyunca açık kalır.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    println!("| Adım | Sonuç | Ayrıntı |");
    println!("| --- | --- | --- |");

    let mut len = 0u32;
    // SAFETY: Yalnızca uzunluk sorgusu; tampon verilmez.
    let rc = unsafe { GetCurrentPackageFullName(&mut len, None) };
    println!(
        "| 0. Paket kimliği | {} | GetCurrentPackageFullName = {} |",
        if rc == APPMODEL_ERROR_NO_PACKAGE {
            "yok"
        } else {
            "var"
        },
        rc.0
    );

    let listener = UserNotificationListener::Current();
    report("1. UserNotificationListener::Current()", &listener);
    let Ok(listener) = listener else { return };

    let st = listener.GetAccessStatus();
    report("2. GetAccessStatus()", &st);
    if let Ok(s) = &st {
        println!("| 2a. Erişim durumu | {} | |", status_name(*s));
    }

    if request {
        let r = listener.RequestAccessAsync().and_then(|op| op.join());
        report("3. RequestAccessAsync()", &r);
        if let Ok(s) = &r {
            println!("| 3a. İstek sonucu | {} | |", status_name(*s));
        }
    } else {
        println!("| 3. RequestAccessAsync() | atlandı | `--request` ile çalıştırılır |");
    }

    let n = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .and_then(|v| v.Size());
    report("4. GetNotificationsAsync(Toast)", &n);
    if let Ok(count) = n {
        println!("| 4a. Bildirim sayısı (içerik okunmadı) | {count} | |");
    }

    let handler =
        TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
            |_, _| Ok(()),
        );
    let reg = listener.NotificationChanged(&handler);
    report("5. NotificationChanged olay kaydı", &reg);
    if let Ok(token) = reg {
        let _ = listener.RemoveNotificationChanged(token);
    }
}
