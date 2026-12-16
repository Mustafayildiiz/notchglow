# ADR 0046: Alt Görev Çubuğu Mimarisi (Faz 5, `T-01..T-24`)

- **Durum:** Kabul edildi (Faz 5 Dilim 1 uygulandı, 2026-12-16)
- **Kapsam:** `T-01`..`T-18`, `T-20`, `T-22`, `T-23`, `V-06` (`taskbar` boyutları), `V-09`, `S-10`

## Bağlam
NotchGlow Faz 5'te ekranın altında, üst notch'tan tamamen bağımsız kendi görev çubuğunu sunar. Kullanıcı ayarlardan ya da tepsi menüsünden taskbar'ı açıp kapatabilir (`T-14`); varsayılan olarak yeni kurulumda ve yükseltmede `[taskbar] enabled = false` başlar, böylece kullanıcı açıkça açmadan Windows'un kendi görev çubuğuna dokunulmaz.

## Tasarım ve Dilim Planı
1. **Dilim 1 — Çekirdek yapılandırma ve platform güvenlik/altyapı temeli (bu ADR ile tamam):**
   - `ng-core::config::{Taskbar, TaskbarStyle, TaskbarMonitors, PinnedApp}` ve `SettingChange::Taskbar*`: biçim (`Ada` / `Tam genişlik`, `T-08`), görünürlük (`Sabit / Göz atma / Akıllı`, `T-10`), çoklu monitör modu (`T-09`), yükseklik (`40..=72 px`, varsayılan `52`), ikon boyutu (`28..=48 px`, varsayılan `36`), ada alt boşluğu (`0..=24 px`, varsayılan `10`, `V-06`) ve en fazla 40 sabit uygulama.
   - `ng-platform::taskbar`:
     - **`WinTaskbarGuard` (`T-06`, `T-14`, Spike 04):** Gizlemeden önce `Shell_TrayWnd`'nin mevcut `ABS_AUTOHIDE` bayrağını `SAVED_AUTOHIDE`'da saklar, çalışma alanının çift ayrılmasını önlemek için `ABM_SETSTATE(ABS_AUTOHIDE)` açar ve tüm `Shell_TrayWnd` / `Shell_SecondaryTrayWnd` pencerelerini `ShowWindow(SW_HIDE)` ile gizler. Normal kapanışta, `Drop`'ta, `Signal::EndSession` (`WM_ENDSESSION`) anında, panik kancasında (`install_panic_hook`) ve `notchglow.exe --restore-taskbar` kurtarma komutunda eski otomatik gizleme durumuyla eksiksiz geri yükler.
     - **`BottomAppBar` (`T-01`):** Her monitördeki bar penceresi için `SHAppBarMessage(ABM_NEW / ABM_QUERYPOS / ABM_SETPOS / ABM_REMOVE)` ile alttan bağımsız AppBar alanı ayırır.
     - **`TaskbarWinWatch` (`T-02`, `T-06`):** `SetWinEventHook` (`EVENT_OBJECT_CREATE..HIDE`, `NAMECHANGE`, `CLOAKED..UNCLOAKED`, `FOREGROUND`, `MOVESIZEEND`, `MINIMIZESTART..END`) olaylarını 60 ms'lik `TASKBAR_COALESCE_TIMER` üzerinde birleştirir; `HIDDEN_BY_US` açıkken Windows birincil/ikincil çubuğu kendiliğinden yeniden gösterirse (`EVENT_OBJECT_SHOW`) `WM_APP_TASKBAR` ile anında `TaskbarTrayShown` sinyali gönderir; `TaskbarCreated` mesajında `Signal::TaskbarCreated` yayınlar. Sıfır yoklama (`NF-04`).
     - **`enumerate_windows`, `window_icon`, `activate_or_toggle`, `toggle_show_desktop`:** Görünür/cloaked olmayan/uygun `GWL_EXSTYLE` pencereleri (`T-02`), `WM_GETICON` / `GCLP_HICON` / `app_icon::for_path` ile 32bpp PBGRA simge çıkarımı, tek tıkla öne/simgeye geçiş (`T-03`) ve `Win+D` (`SendInput`) masaüstü şeridi (`T-13`).
2. **Dilim 2 — `crates/ng-taskbar` (`#![forbid(unsafe_code)]`, UI, dock büyütme, Ayarlar › Taskbar ve Tepsi anahtarı, uygulandı):**
   - `T-01..T-04`, `T-07..T-10`, `T-13`, `T-14`, `V-06`, `V-09`, `T-24` ("NotchGlow taskbar'ını aç" tepsi satırı).
   - `DockSprings` (`dock.rs`), `visibility` (`Always`/`AutoHide`/`SmartHide`, `bottom_covered`), `layout` (`Island`/`FullWidth`, `PerMonitor`/`AllOnEvery`, 6 px Masaüstünü Göster şeridi) ve `paint` (`Gpu` + `Surface`, tema uyumlu yüzey + grain) D3D11/DComp üzerinden çoklu monitörde render edilir; `Tab::Taskbar` ve `menu::Item::Taskbar` ile canlı senkronize olur. Sabitleme ve sürükle-sırala (`T-23`) sonraki dilime taşındı.
3. **Dilim 3 — DWM thumbnail önizleme, Pencere Yerleşimi ve Sabitleme/Sürükleme (uygulandı):**
   - `ng-platform::taskbar`: `DwmThumbnail` (`DwmRegisterThumbnail`, `DwmQueryThumbnailSourceSize`, `DwmUpdateThumbnailProperties`, `Drop`'ta `DwmUnregisterThumbnail`), `close_window`, `bring_to_front`, DWM gölge kenar boşluğu telafili (`adjust_frame_bounds`) `snap_window_to_rect`.
   - `crates/ng-taskbar::{snap, preview, runtime, paint}` (`T-04`, `T-05`, `T-18`, `T-23`): uygulama ikonu üzerinde `220 ms` bekleme sonrası `NotchGlow.TaskbarPreview` kartı (başlık, **Sabitle / Sabitlemeyi kaldır**, **Kapat**, canlı DWM küçük resmi ve altta 6 etkileşimli düzen küçük resmi), global `Win+Alt+Z` (`HotkeySlot::SnapLayout`, `HOTKEY_SNAP`) ile monitör ortasında 6 düzen seçicisi (`2/2`, `2/1`, `3`, `1+2`, `4`, `1/2/1`) ve yerleştirme sonrası **Snap Assist** (kalan bölgeler için aynı monitördeki açık pencereleri önerme), basılı tutup sürükleyerek sıraya dizme ve adadan dışarı bırakınca sabitlemeyi kaldırma.
4. **Dilim 4 — Denetim Merkezi (`T-11`, `T-17`, `T-20`, `T-22`), Takvim/Bildirim Paneli (`T-12`) ve Taşma Tepsisi (`T-16`):**
   - Wi-Fi / Bluetooth / ses çıkış-giriş / cihaz pilleri / hızlı düğme Düzenle modu / birleşik takvim-bildirim kartı.
5. **Dilim 5 — Başlatıcı (`T-15`, `V-09`) + Faz 5 Çıkış Kapısı Doğrulaması:**
   - Tema uyumlu ışıklı ateş böceği başlatıcı, arama + sabitler + son dosyalar + güç düğmeleri; Explorer yeniden başlatma, uyku/uyanma, DPI/monitör tak-çıkar ve kapanışta Windows görev çubuğu iade testleri.
