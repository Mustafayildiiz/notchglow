# ADR 0007: Uygulama bildirimleri için isteğe bağlı kimlik paketi

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi (kullanıcı onayı 2026-11-28)
- **İlgili:** U-01..U-04, NF-12, NF-04, spike 05

## Bağlam
Spike 05: paketsiz exe `UserNotificationListener` ile o anki bildirim listesini okuyabiliyor, ama `NotificationChanged` olayına kaydolamıyor (`0x80070490`). Olay güdümlü bildirim almak paket kimliği gerektiriyor. Kimlik olmadan tek yol polling; NF-04 bunu yasaklıyor.

## Karar
- NotchGlow taşınabilir exe olarak kalır (NF-12).
- Uygulama bildirimleri (U-01..U-04) **isteğe bağlı** bir kimlik paketiyle çalışır: harici konumlu sparse MSIX, exe'ye kimlik verir.
- Kullanıcı özelliği açmak istediğinde paket tek seferlik kaydedilir. Kayıtlı değilse özellik kapalı kalır ve Ayarlar'da nedeni gösterilir (U-02).
- Paket CI'da gizli değişkenlerdeki sertifikayla imzalanır; anahtar depoya girmez.
- Polling yapılmaz.

## Açık noktalar (Faz 4)
- Sertifikanın kullanıcı makinesinde güvenilir olması: genel bir kod imzalama sertifikası mı, kullanıcının elle güvendiği bir sertifika mı?
- Kayıt ve kaldırma akışı: Ayarlar'dan; yönetici yetkisi gerekmemeli.
- Paket kimliği verildiğinde diğer API'lerin (ör. bildirim gönderme, başlangıç görevi) davranışı.

## SRS önerisi (kullanıcı günceller)
SRS 5.8 araştırma bulgularına şu eklenebilir: "Prototip sonucu: olay güdümlü dinleme paket kimliği gerektiriyor; özellik isteğe bağlı kimlik paketiyle sunulur, taşınabilir exe korunur."

## Uygulama eki (Faz 4, U-01..U-04)
- `app/notchglow/notchglow.manifest` (`RT_MANIFEST`, `app/notchglow/build.rs`) taşınılabilir `.exe` içine `msix:application` bağlama alanını ekler.
- İsteğe bağlı sparse MSIX manifesti `tools/identity/AppxManifest.xml` ve öz-imzalı kurulum scripti `tools/identity/setup-identity.ps1` (`notchglow-identity.msix` üretip `Add-AppxPackage -ExternalLocation` ile kaydeder) eklendi.
- Kimlik paketi kayıtlı değilse (`NotifyAccess::NoIdentity`) veya erişim verilmemişse (`Unspecified`/`Denied`) bildirim modülü kapanmaz; Ayarlar › Bildirimler ve `TAB_NOTIFY` sekmesinde nedeni ve tek tıkla eylem düğmesi gösterilir (`U-02`).
- Polling yapılmaz (`NF-04`); bildirim metinleri diske veya günlüğe yazılmaz (`U-04`). Yalnızca kapatılan uygulama kimlikleri `config.toml` › `[notifications].disabled_apps` altında tutulur (`U-03`).
