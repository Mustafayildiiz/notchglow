# ADR 0022: Ayarlar penceresi

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** S-01, S-03, S-04, S-05, S-06, S-09, V-01..V-04, N-04, N-05, N-09..N-11, M-08, F-02, F-03, NF-01, NF-02, ADR 0019

## Bağlam
SRS S-01 yerel Win32 kontrolleri der; ancak 5 tema (V-03) belgelenmiş yollarla yerel kontrollere uygulanamaz. Pencere yalnızca açıkken bellekte olmalı (S-04) ve boşta işlemci harcamamalıdır (NF-01).

## Karar
- **Kendi D2D çizimimiz** (`ng-settings`): pencerenin içeriği tek bir öğe listesidir (`Scene`). Çizim, isabet, klavye ve UI Automation aynı listeden gelir; görünür ve erişilebilir olan hep aynıdır. Düzen ve girdi saftır, `unsafe` yoktur (`#![forbid(unsafe_code)]`); testle sınanır.
- **Pencere** `ng-platform::appwin`: özel çerçeve (`WM_NCCALCSIZE`, ince DWM çerçevesi, yuvarlak köşe), görev çubuğunda ve Alt+Tab'te, büyütme yok, 900×640 (çalışma alanına sığdırılır). Pencere yordamı olayları kuyruğa koyar ve uyandırır; pencereye yeniden girilmez.
- **Sahibi `main`'dir**, notch değil: notch yeniden kurulunca ayar penceresi kapanmaz. Kendi `Gpu` nesnesini açılışta kurar, kapanışta bırakır; zamanlayıcısı yoktur, yalnızca girdi ve ayar değişikliği çizdirir.
- **Tek yazma yolu (ADR 0019):** pencere ayar yazmaz; `SettingChange` (tek alan, `ng-core::setting`) olarak `Event::Setting` gönderir, `main` `ConfigFile::update` ile yazar ve uygular. Yazılamazsa değişiklik o oturumda geçerli kalır. Dosyayı elle değiştirmek de pencereyi yeniler.
- **UI Automation:** `ng-platform::uia`, `ProviderOptions_UseComThreading` (çağrılar UI iş parçacığına gelir), kökün altında düz ağaç (düğme, anahtar, açılır liste, öğe, metin); eylemler kuyruğa girer. Ağaç pencereyle birlikte kurulur ve bırakılır. Kendi kendine sınama (PowerShell UIA istemcisi): sekme seçildi, anahtar `TogglePattern` ile değişti, `config.toml`'a yazıldı.
- **Windows ile başlat:** kaynak gerçek kayıt defteridir (`HKCU\...\Run`, değer `NotchGlow`); `config.toml`'da yoktur. `StartupApproved` okunmaz (Ayarlar > Uygulamalar'dan kapatma bilinmez). Açılışta yalnızca var olan girdinin yolu bu exe'ye çekilir, girdi oluşturulmaz. `dev` derlemesi ve `--config` ile çalışırken kayıt defterine dokunulmaz (satır değiştirilemez görünür).
- **Beta kanalı:** `[update] beta` (varsayılan kapalı). Ön sürüm çalışırken anahtar açık ve soluk görünür, ön sürümler zaten alınır.
- **İzin listesi:** metin kutusu yoktur; uygulama, açık penceresi olan uygulamalardan seçilir (`desktop::apps`). Öncelik (N-09) yukarı/aşağı düğmeleri ve klavyeyle, yalnızca Etkileşim, Pomodoro ve Medya; sürükleme yok.
- **Kısayollar** salt okunur gösterilir; düzenleme S-08 ile gelir.
- **Dev:** `--settings [sayfa]` pencereyi açık başlatır; `--config` ile ayrı tek örnek kilidi kullanılır (kullanıcının çalışan uygulaması kapatılmadan denenir).

## Sonuçlar
- Pencere kapalıyken ek bellek ve iş parçacığı yoktur (dev yapısında 2026-12-06: private bayt 66 → 42 MB, iş parçacığı 45 → 28, boşta CPU %0,00; `docs/izlenebilirlik.md` S-04).
- Yeni ayar alanı eklemek: `Config`, `SettingChange` + `apply`, sayfa satırı, `tr.ftl`/`en.ftl`.
- `uiautomationcore.dll` içe aktarımı açılış süresini etkilerse `/DELAYLOAD` ile ertelenir (NF-02 ölçümü).
