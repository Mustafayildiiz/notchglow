// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow platform katmanı. Ürün koddaki `unsafe` yalnızca burada ve `ng-render`
//! içinde bulunur; her blokta `// SAFETY:` açıklaması zorunludur
//! (`clippy::undocumented_unsafe_blocks`).
//!
//! - [`alarm`]: duvar saatine göre tek atımlık uyandırma (P-02, P-03, NF-04)
//! - [`app_icon`]: uygulama ikonu (Shell; M-05 seçici)
//! - [`appwin`]: olağan uygulama penceresi (ayarlar; S-01, S-04)
//! - [`autostart`]: Windows ile başlat (S-05)
//! - [`bluetooth`]: Bluetooth aygıt bağlanma/ayrılma ve pil (E-05, X-07)
//! - [`capture`]: ekran görüntüsü yakalama ve bölge seçimi (X-10)
//! - [`com`]: arka plan iş parçacıkları için COM MTA
//! - [`console`]: yankısız parola okuma (imzalama aracı, ADR 0018)
//! - [`crypto`]: CNG; SHA-256, ECDSA P-256, parola ile saklama (S-09, ADR 0018)
//! - [`dialog`]: renk seçici, dosya aç / kaydet iletişim kutuları (V-06, V-07)
//! - [`desktop`]: pencere sorguları; odak hedefi ve z sırası (F-01, F-03)
//! - [`dpi`]: Per-Monitor V2 DPI farkındalığı (N-06, NF-07)
//! - [`event_loop`]: `GetMessageW` döngüsü ve birleştirilmiş uyandırma (NF-04)
//! - [`guard`]: WndProc için panik yalıtımı (NF-06)
//! - [`http`]: WinHTTP ile bloklayan GET (ADR 0013, NF-08)
//! - [`single_instance`]: tek örnek kilidi
//! - [`sound`]: Windows bildirim sesi (P-03)
//! - [`open`]: klasörü, dosyayı ya da bağlantıyı kullanıcının uygulamasıyla açma
//! - [`uia`]: kendi çizdiğimiz pencerenin UI Automation sağlayıcısı
//! - [`pipe`]: yalnızca aynı kullanıcıya açık yerel isimlendirilmiş kanal
//! - [`power`]: sistem pil yüzdesi, şarj durumu ve güç modu (B-01, E-06)
//! - [`privacy`]: kamera ve mikrofon kullanım izleme (N-12)
//! - [`audio_watch`]: sistem ses düzeyi ve mikrofon durumu (E-03, X-04)
//! - [`brightness`]: ekran parlaklığı ayarı (E-09, X-04)
//! - [`locks`]: Caps Lock / Num Lock izleme; yalnızca kilit tuşları (E-04, E-11)
//! - [`notify`]: uygulama bildirimleri dinleyicisi ve isteğe bağlı kimlik paketi (U-01..U-04, ADR 0007)
//! - [`radio`]: kablosuz radyolar ve Bluetooth durumu (E-05, E-08)
//! - [`record`]: Media Foundation H.264/MP4 ekran kaydı (X-10)
//! - [`wifi`]: Wi-Fi bağlantı olayları (E-07)
//! - [`process`]: süreç CPU / bellek ölçümü ve working set kırpma (NF-01, NF-02)
//! - [`geom`]: piksel dikdörtgeni ve bölge şekli
//! - [`monitor`]: monitör dikdörtgeni ve DPI (N-05, N-06)
//! - [`window`]: topmost, etkinleşmeyen yüzen pencere (N-01, N-08)
//! - [`hotkey`]: global kısayol (N-04)
//! - [`tray`]: Windows bildirim alanı simgesi (T-24, ADR 0015)
//! - [`taskbar`]: alt görev çubuğu platform desteği ve geri yükleme bekçisi (Faz 5, ADR 0046)
//! - [`watch`]: klasör değişim bildirimi (V-04)
//! - [`shell`]: kabuk olayları; ön plan, taşıma, konum (birleştirilmiş), tam ekran (N-05, N-07, N-10)

pub mod a11y;
pub mod alarm;
pub mod app_icon;
pub mod appwin;
pub mod audio;
pub mod audio_watch;
pub mod autostart;
pub mod bluetooth;
pub mod brightness;
pub mod capture;
pub mod clipboard;
pub mod clock;
pub mod com;
pub mod console;
pub mod crypto;
pub mod desktop;
pub mod dialog;
pub mod dpi;
pub mod event_loop;
pub mod geom;
pub mod guard;
pub mod hotkey;
pub mod http;
pub mod jump;
pub mod locks;
pub mod monitor;
pub mod notify;
pub mod open;
pub mod pipe;
pub mod power;
pub mod privacy;
pub mod process;
pub mod radio;
pub mod record;
pub mod shell;
pub mod single_instance;
pub mod sound;
pub mod taskbar;
pub mod tray;
pub mod uia;
pub mod watch;
pub mod wifi;
pub mod window;

mod wide;
