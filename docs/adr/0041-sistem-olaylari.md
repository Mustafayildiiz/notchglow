# 0041 — Sistem olayları ve HUD birleştirme (E-01..E-12, X-04)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Faz 3 Dilim 4a kapsamında şarj/pil, Caps/Num Lock, pil güç modu ve ekran takma/çıkarma olaylarının polling olmadan notch'ta kısa genişlemeyle (`Pulse`) gösterilmesi, olay başına gösterim süresinin ayarlanabilmesi ve her türün Ayarlar › Sistem olayları altından ayrı ayrı kapatılabilmesi gerekiyor.

## Karar

- **Modül sınırı (`ng-mod-system`):** `#![forbid(unsafe_code)]`. `SystemTracker` platform sinyallerinden (`Battery`, `LockKey`, `PowerMode`, monitör sayısı, parlaklık, Core Audio ses/mikrofon, Win32 WLAN ve WinRT `Radio`) saf `ViewState` (`Detail::System(SystemNotice)`) üretir; ağ, dosya ve log yoktur. İlk değerler başlangıç (baseline) sayılır, olay çıkarmaz.
- **Ses ve mikrofon HUD (`E-03`, `X-04`):** `ng_platform::audio_watch::AudioWatch`, arka plan MTA iş parçacığında `IMMDeviceEnumerator`, `IAudioEndpointVolumeCallback` ve `IMMNotificationClient` ile varsayılan çıkış (`eRender`) ve giriş (`eCapture`) aygıtlarını polling olmadan dinler; ses yüzde çubuğu (320 DIP HUD kaydırıcı) ya da sessize alma durumu çıkarır.
- **Ekran parlaklığı HUD (`E-09`, `X-04`):** `RegisterPowerSettingNotification` ile `GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS` dinlenir; yalnızca değişiklikte 320 DIP parlaklık kaydırıcısı gösterilir. Ekran takma/çıkarma `WM_DISPLAYCHANGE` sonrası `monitor::all().len()` karşılaştırmasıyla çalışır.
- **Wi-Fi (`E-07`):** `ng_platform::wifi::WifiWatch` Win32 `WlanRegisterNotification` (`WLAN_NOTIFICATION_SOURCE_ACM`) ile bağlanma/kopma olaylarını alır. Ağ adı yalnızca ekranda göstermek için geçici olarak taşınır, diske ya da log'a yazılmaz (`E-11`, `NF-09`).
- **Bluetooth radyo ve kablosuz radyolar (`E-05`, `E-08`, spike 06):** `ng_platform::radio::RadioWatch`, `Windows.Devices.Radios::Radio` üzerinden Bluetooth radyo değişimlerini ve tüm kablosuz radyoların kapanıp/açılmasını (`AllOff`) polling olmadan üretir. Cihaz bağlama/pil (`X-07`) ayrı dilimde ele alınır.
- **Şarj ve pil (`E-02`):** `WM_POWERBROADCAST` (`PBT_APMPOWERSTATUSCHANGE`) sinyali ile `GetSystemPowerStatus` okunur. Şarja takılma/çıkarılma ve şarjda değilken %20 (düşük) / %10 (kritik) eşikleri bildirilir; her eşik şarj olup eşiğin üstüne çıkılana dek bir kez yanar.
- **Caps Lock / Num Lock (`E-04`, `E-11`, spike 06):** Alçak düzey kanca yerine Raw Input (`RIDEV_INPUTSINK`) kullanılır. Tek giriş noktası `ng_platform::locks::filter_vk` fonksiyonudur; `VK_CAPITAL` / `VK_NUMLOCK` tuşa basılışı dışındaki bütün tuşlar orada anında atılır, saklanmaz, loglanmaz ve dışarı çıkmaz. Ayar kapalıyken Raw Input kaydı tamamen kaldırılır (`RIDEV_REMOVE`).
- **Güç modu (`E-06`):** `RegisterPowerSettingNotification` ile `GUID_POWER_SAVING_STATUS` ve `GUID_POWERSCHEME_PERSONALITY` dinlenir; pil tasarrufu açıksa her zaman `Saver`, değilse şema kişiliği (`Balanced` / `Performance`) seçilir. Kaydın düşmesi (`Drop`) bildirimleri kapatır.
- **Ekran takma/çıkarma (`E-09`):** `WM_DISPLAYCHANGE` sonrası `monitor::all().len()` önceki monitör sayısıyla karşılaştırılır; yalnızca sayı artınca (yalnız ikon) ya da azalınca (ekran ayrıldı) bildirim çıkar, çözünürlük değişimi sessiz geçilir.
- **Süre, kuyruk ve aynı grup birleştirme (`E-01`, `E-12`):** Gösterim süresi `[system_events] duration_ms` (1000..=5000 ms, varsayılan 2000 ms; Ayarlar'da `1,0`–`5,0` sn). Her `SystemNotice` bir `SystemGroup` taşır: aynı gruptan art arda gelen olaylar (ör. Caps Lock aç/kapa veya ses/parlaklık adımları) kuyruğa yeni öğe eklemez; etkin veya kuyruktaki aynı grubu yerinde günceller ve gösterim zamanlayıcısını yeniler. Farklı gruplar kuyruğa girer, alt satırda `"Sırada: …"` ve sağda en çok 3 nokta gösterilir; sıradaki olaylar en az 1500 ms görünür.
