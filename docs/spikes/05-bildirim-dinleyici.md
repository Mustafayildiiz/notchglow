# Spike 05: UserNotificationListener paketsiz exe'de

- **Tarih:** 2026-11-28
- **SRS:** U-01..U-04, NF-12 (taşınabilir exe), NF-04 (polling yok), SRS 5.8 ve 8.3
- **Kod:** `spikes/05-bildirim-dinleyici/`. `spike-05-notify [--request]` çalıştırılır; `--request` ile izin istemi denenir.
- **Kapsam:** Sertifika oluşturulmadı, paket kurulmadı; sistemde kalıcı değişiklik yapılmadı. Bildirim içeriği okunmadı, yalnızca sayısı alındı (U-04).

## Soru
Paket kimliği olmayan taşınabilir bir exe, Windows'un bildirim dinleyicisiyle başka uygulamaların bildirimlerini olay güdümlü alabilir mi?

## Sonuç

| Adım | Sonuç | Ayrıntı |
| --- | --- | --- |
| 0. Paket kimliği | yok | `GetCurrentPackageFullName` = 15700 (`APPMODEL_ERROR_NO_PACKAGE`) |
| 1. `UserNotificationListener::Current()` | başarılı | |
| 2. `GetAccessStatus()` | başarılı: **Allowed** | Kullanıcıya özel bir onay istemi gösterilmeden |
| 3. `RequestAccessAsync()` | atlandı | Durum zaten Allowed |
| 4. `GetNotificationsAsync(Toast)` | başarılı | 24 bildirim (yalnızca sayı) |
| 5. `NotificationChanged` olay kaydı | **HATA** | `0x80070490` "Eleman bulunamadı" |

## Bulgular
1. Paketsiz exe, **o anki** bildirimlerin listesini okuyabiliyor.
2. **Yeni bildirim geldiğinde haber alma (olay) paketsiz exe'de çalışmıyor.** Belgelenmiş alternatif olan `UserNotificationChangedTrigger` arka plan görevi de paket kimliği ister.
3. Kimlik olmadan bildirimleri yakalamanın tek yolu `GetNotificationsAsync`'i belirli aralıklarla sorgulamaktır. Bu polling'dir ve **NF-04 ile yasaktır**.
4. Paketsiz uygulamada izin, uygulama başına bir istem yerine Windows Ayarları > Gizlilik > Bildirimler'deki genel anahtarla yönetiliyor. U-02'deki "kullanıcıdan izin istenir" adımı uygulama içi bir açıklama + Ayarlar bağlantısı olarak tasarlanmalı.

## Seçenekler (SRS kararını etkiler, kullanıcıya soruldu)

**A. İsteğe bağlı kimlik paketi.** Taşınabilir exe aynen kalır. Bildirim özelliğini isteyen kullanıcı, harici konumlu küçük bir "sparse" paket kaydeder ([Microsoft belgesi](https://learn.microsoft.com/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps)).
- Paket imzalı olmalı: CI gizli anahtarıyla imzalanır.
- Kayıt bir kez yapılır; yönetici yetkisi gerekmez, ama sertifikanın güvenilir olması gerekir.
- NF-12 bozulmaz; U yalnızca kayıt yapılınca çalışır.

**B. Polling istisnası.** Bildirim özelliği açıkken düşük frekanslı sorgu yapılır (ör. 2 s). NF-04'ü çiğner, boşta CPU %0 hedefini (NF-01) zayıflatır. Önerilmez.

**C. U özelliğini bırakmak / ertelemek.** SRS 5.8 "nihai karar prototipten sonra" diyor; bu prototip, kimlik olmadan olay güdümlü çalışmadığını gösterdi.

**Öneri:** A. U zaten Faz 4'te; paket imzalama ve kayıt akışı o fazda ayrıntılandırılır.

## Karar
**A. İsteğe bağlı kimlik paketi** (kullanıcı onayı 2026-11-28; ADR 0007).
- Taşınabilir exe ve NF-12 korunur.
- Bildirim özelliği yalnızca kullanıcı tek seferlik kaydı yaptığında açılır.
- Polling yapılmaz.
- Paket CI'da imzalanır; kayıt ve imzalama akışı Faz 4'te ayrıntılandırılır.
