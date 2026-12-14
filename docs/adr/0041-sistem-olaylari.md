# 0041 — Sistem olayları temeli (E-01, E-02, E-04, E-06, E-09, E-10, E-11, E-12)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Faz 3 Dilim 4a kapsamında şarj/pil, Caps/Num Lock, pil güç modu ve ekran takma/çıkarma olaylarının polling olmadan notch'ta kısa genişlemeyle (`Pulse`) gösterilmesi, olay başına gösterim süresinin ayarlanabilmesi ve her türün Ayarlar › Sistem olayları altından ayrı ayrı kapatılabilmesi gerekiyor.

## Karar

- **Modül sınırı (`ng-mod-system`):** `#![forbid(unsafe_code)]`. `SystemTracker` platform sinyallerinden (`Battery`, `LockKey`, `PowerMode`, monitör sayısı) saf `ViewState` (`Detail::System(SystemNotice)`) üretir; ağ, dosya ve log yoktur. İlk değerler başlangıç (baseline) sayılır, olay çıkarmaz.
- **Şarj ve pil (`E-02`):** `WM_POWERBROADCAST` (`PBT_APMPOWERSTATUSCHANGE`) sinyali ile `GetSystemPowerStatus` okunur. Şarja takılma/çıkarılma ve şarjda değilken %20 (düşük) / %10 (kritik) eşikleri bildirilir; her eşik şarj olup eşiğin üstüne çıkılana dek bir kez yanar.
- **Caps Lock / Num Lock (`E-04`, `E-11`, spike 06):** Alçak düzey kanca yerine Raw Input (`RIDEV_INPUTSINK`) kullanılır. Tek giriş noktası `ng_platform::locks::filter_vk` fonksiyonudur; `VK_CAPITAL` / `VK_NUMLOCK` tuşa basılışı dışındaki bütün tuşlar orada anında atılır, saklanmaz, loglanmaz ve dışarı çıkmaz. Ayar kapalıyken Raw Input kaydı tamamen kaldırılır (`RIDEV_REMOVE`).
- **Güç modu (`E-06`):** `RegisterPowerSettingNotification` ile `GUID_POWER_SAVING_STATUS` ve `GUID_POWERSCHEME_PERSONALITY` dinlenir; pil tasarrufu açıksa her zaman `Saver`, değilse şema kişiliği (`Balanced` / `Performance`) seçilir. Kaydın düşmesi (`Drop`) bildirimleri kapatır.
- **Ekran takma/çıkarma (`E-09`):** `WM_DISPLAYCHANGE` sonrası `monitor::all().len()` önceki monitör sayısıyla karşılaştırılır; yalnızca sayı artınca (yalnız ikon) ya da azalınca (ekran ayrıldı) bildirim çıkar, çözünürlük değişimi sessiz geçilir.
- **Süre ve kuyruk (`E-01`, `E-12`):** Gösterim süresi `[system_events] duration_ms` (1000..=5000 ms, varsayılan 2000 ms; Ayarlar'da `1,0`–`5,0` sn). Kuyrukta bekleyen olay varsa alt satırda `"Sırada: …"` ve sağda en çok 3 nokta gösterilir; sıradaki olaylar en az 1500 ms görünür.
