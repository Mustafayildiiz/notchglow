# 0045 — Ekran görüntüsü aracı (`X-10`, Figma `246:5954` & `248:21412`)

- Tarih: 2026-12-15
- Durum: Kabul

## Bağlam

Faz 4 Dilim 3 kapsamında kullanıcıların notch üzerinden ya da `Win+Alt+S` global kısayoluyla bölge, etkin pencere veya tam ekran yakalayabilmesi (`X-10`), isteğe bağlı `3 sn` / `10 sn` gecikme ve imleç dahil seçeneği kullanabilmesi, yakalamanın hem panoya (`WriteImage`) hem `Pictures\Screenshots` klasörüne PNG olarak kaydedilmesi ve sonrasında 4 sn süreyle `Rafa ekle / Kopyala / Paylaş` hızlı genişleme kartının (`248:21412`) açılması gerekiyor.

## Karar

- **Yakalama motoru (`ng_platform::capture`):**
  - Sıfır ek bağımlılıkla Windows GDI (`GetDC`, `BitBlt`, `GetDIBits`) ve WIC (`IWICImagingFactory` PNG kodlama) kullanılır (`NF-04` uyumlu; yalnızca tetiklendiğinde çalışır).
  - *Bölge (`CaptureMode::Region`):* Tüm sanal ekran dondurulur (`SM_XVIRTUALSCREEN..SM_CYVIRTUALSCREEN`), ayrı bir topmost `NotchGlow.RegionCapture` overlay penceresinde çift tamponlu GDI çizimiyle %50 karartılmış arka plan üzerinde parlak seçili alan + 2 px beyaz çerçeve gösterilir; sol bırakma seçimi (`>= 4×4`) onaylar, sağ tık/`Esc` iptal eder.
  - *Pencere (`CaptureMode::Window`):* `shell::foreground()` (`DWMWA_EXTENDED_FRAME_BOUNDS`) dikdörtgeni yakalanır; yoksa imleçteki monitöre düşer.
  - *Tam ekran (`CaptureMode::FullScreen`):* `GetCursorPos` ile imlecin bulunduğu monitör yakalanır.
  - `include_cursor` açıksa `GetCursorInfo` + `GetIconInfo` + `DrawIconEx` ile imleç doğrudan bellek DC'sine çizilir.
  - Kayıt klasörü `SHGetKnownFolderPath(&FOLDERID_Screenshots)` üzerinden alınır (yedeği `%USERPROFILE%\Pictures\Screenshots`).
- **Arka plan modülü (`ng_mod_shelf::screenshot::ToolsModule`, `#![forbid(unsafe_code)]`):**
  - Yakalama ve gecikme geri sayımı ayrı `ng-capture` iş parçacığında çalışır; geri sayım iptal edilebilir (`CancelCountdown`). Anlık yakalamadan ve geri sayım bitiminden sonra açık notch panelinin görüntüye girmemesi için paneller kapatılıp kısa yerleşme (`140 ms` / `120 ms`) beklenir.
  - Yakalanan PNG `NotchGlow_YYYYAAGG_SSDDss.png` adıyla kaydedilir, `clipboard::write_image_png` (`SELF_SEQ` korumalı) ile panoya konur, `128 px` önizleme üretilir, son 4 yakalama listesi güncellenir ve `Event::Pulse` (`Detail::CaptureToast`) yayınlanır.
- **Notch & Kısayollar (`ng_notch::tools`, `ng_settings`, `ng_render`):**
  - Figma ikonları (`kopyala.svg`, `paylas.svg`, `pencere.svg`, `Icon::ALL` = 72) eklendi.
  - Açık panel `TAB_TOOLS = 6` (`400 × 242`, Figma `246:5954`) üstte iki modlu `Ekran görüntüsü / Ekran kaydı` (`CaptureKind`) seçimini, gecikme (`Yok`, `3 sn`, `10 sn`), İmleç anahtarını, son 4 küçük resmi, kaydetme yolunu ve alt eylem düğmesini (`"Yakala · <alan>"` / `"Kaydet · <alan>"`) sunar.
  - Eylem düğmesinin üzerine gelindiğinde açılan hover menüsü `Bölge / Pencere / Tam ekran` (`CaptureMode`) seçeneklerini sunar; varsayılanlar ekran görüntüsü için `Bölge`, ekran kaydı için `Tam ekran` olup son kullanılan alan tür başına ayrı ayrı `config.toml` içinde hatırlanır (`screenshot_mode`, `record_mode`). Menüden alan seçmek o alanı kaydedip yakalamayı/kaydı hemen başlatır; doğrudan düğmeye tıklamak ise hatırlanan alanla hemen başlatır.
  - Kısa genişleme (`400 × 60`, Figma `248:21412`) 4 sn görünür; fare üzerindeyken panel açılmaz ve süre bekler, düğmeler (`Rafa ekle`, `Kopyala`, `Paylaş`) sonucu yerinde günceller.
  - `HotkeySlot::Screenshot` (varsayılan `Win+Alt+S`) `Ayarlar › Kısayollar` (`S-08`) üzerinden düzenlenebilir ve diğer iki kısayolla çakışma kontrolü yapar.
- **Ekran kaydı (`CaptureKind::Record`, Faz 4 Dilim 5+):**
  - `ng_platform::record::Mp4Writer`: Ek bağımlılık eklemeden Windows Media Foundation (`MFStartup` + `MFCreateSinkWriterFromURL` `MFVideoFormat_H264` çıkış / `MFVideoFormat_RGB32` top-down giriş, önce donanım dönüşümü `MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS` ardından yazılım yedeği) üzerinden 30 fps H.264/MP4 kodlama.
  - Üç alan desteği (`CaptureMode`): `Bölge` (`select_region_rect()`, sürükleme `>= 16×16`), `Pencere` (`RecordTarget::Window`: etkin pencereyi `HWND` üzerinden her karede canlı takip eder, taşınmada güncel konumu yakalar, boyut değişiminde oran koruyarak sığdırır, simge durumunda son kareyi tutar, pencere kapanınca MP4'ü mühürler), `Tam ekran` (`cursor_monitor_rect()`).
  - Dosyalar `FOLDERID_Videos\Captures\NotchGlow_YYYYMMDD_HHMMSS.mp4` altına yazılır; kayıt sürerken `PriorityClass::CriticalTime` ile kapalı/hover hapta kırmızı kayıt noktası + `MM:SS` canlı sayacı görünür, `"Durdur (MM:SS)"` / `Win+Alt+S` veya `Module::shutdown()` ile MP4 başlığı güvenli şekilde mühürlenir ve sonrasında `400×60` bildirim kartı açılır (`ToastCopy`/`ToastShare` dosyayı `CF_HDROP` olarak panoya koyar).
