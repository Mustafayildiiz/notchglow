# İzlenebilirlik

SRS rev 52 → durum → dosya/test. Durumlar: planlandı / yapılıyor / tamam / ertelendi / kapsam dışı.
Faz numaraları proje notlarındaki Geliştirme Yol Haritası ve SRS 8.1 #17 ile uyumludur; T-19 SRS rev 52 gereği Faz 6.

| Kimlik | Öncelik | Faz | Durum | Dosya / test |
| --- | --- | --- | --- | --- |
| N-01 | Z | 1 | yapıldı | spike 01, 03; crates/ng-platform/src/window.rs (topmost, `reassert_topmost`); crates/ng-notch (`Notch`, `view.rs`; topmost ön plan değişiminde yeniden uygulanır); tasarım v2 (2026-11-30): üste yapışık notch'un iç bükey kulakları (`Painter::notch_ears`), kapalıda saat (`ng_platform::clock`, dakika başında) |
| N-02 | Z | 1 | yapıldı | crates/ng-anim; ng-render `ShapeMotion` + `Surface::animate_clip` (compositor'da hap ↔ panel); kapanış ve kısa genişleme yayları Figma Hareket değişkeni (`tokens::spring::CLOSE_*`, `SHORT_*`); kesintisiz açılış: içerik geçişte kaybolmaz (ADR 0010 eki 4), kare kaydıyla doğrulandı (2026-11-30); küçülürken kalan gölge düzeltildi (ADR 0010 eki 5) |
| N-03 | Z | 1 | yapıldı | ng-anim is_settled; animasyonda uygulama kare üretmez (yalnızca başta ve yerleşince çizim); 6 aç/kapa sonrası boşta %0 (olcumler.md); adım 3: geçişe göre yay, gölge compositor'da belirir (ADR 0010 eki) |
| N-04 | Z | 1 | yapıldı | spike 03 (hover histerezisi); ng-core `config::Triggers` (hover/tıklama/kısayol/otomatik, varsayılan Win+Alt+N), `Event::Pulse` (ADR 0008); ng-notch `state::Machine` (v2: hover tetikleyicisinde ara büyüme yok, 250 ms bekleme ya da tıklamayla tek yayla açılır; açık panel tıklamayla kapanmaz; kapanma 300 ms; kısa genişleme 2 s / kuyruk 1,5 s). SRS N-04 önerisi TODO'da; kullanıcı hover/tıklama ve Win+Alt+N denedi (2026-12-05) |
| N-05 | Z | 1 | ertelendi | ng-core `config::MonitorMode` Aktif (varsayılan) / Sabit (`monitor_device`, boşsa ana) / Her ekran; ng-notch `placement::monitors_for`. SRS önerisi: "yalnızca ana monitör" → "seçilen monitör (varsayılan ana)"; çoklu ekranda deneme NF-07 ile ertelendi (kullanıcı 2026-12-05) |
| N-06 | Z | 1 | ertelendi | ng-platform monitor (etkin DPI), WindowMsg::DpiChanged; ng-render geom (DIP→px), Surface::resize; karışık DPI denemesi NF-07 ile ertelendi (kullanıcı 2026-12-05) |
| N-07 | O | 1 | yapıldı | ng-notch `visibility::decide` (tam ekranda her modda gizli, şerit yok); ng-platform `shell::fullscreen_hint` + `AppBar` (ADR 0011: BUSY yalnızca monitörü kaplayan ön planla); kullanıcı tam ekranda denedi (2026-12-05) |
| N-08 | Z | 1 | yapıldı | spike 03; ng-platform `PopupWindow::set_region` (üst/alt yarıçap), ng-render `ShapeDip::region`; tıklama geçirgenliği için ayrı kullanıcı denemesi bekliyor |
| N-09 | Z | 1 | yapıldı | ADR 0008; ng-core `present::{PriorityClass, PriorityItem}`, `config::Notch::priority` (bilinmeyen atılır, eksik eklenir); ng-notch `priority::Selector` (etkileşim kuralı, tek ana + bir ikincil) |
| M-01 | Z | 1 | yapıldı (kullanıcı denedi 2026-12-05) | `ng-mod-media`: SMTC iş parçacığı (MTA, olay güdümlü, polling yok), yeni oturumlara yeniden abone olma, kapak arka planda `image::decode`; duman testi `cargo test -p ng-mod-media -- --ignored` |
| M-02 | Z | 1 | yapıldı (kullanıcı denedi 2026-12-05) | `Event::Command` → `MediaCommand` (ADR 0008 eki); açık panelde önceki / oynat-duraklat / sonraki (`panel::hit_test`); ses çubuğu (2026-12-04): `ng_platform::audio` (Core Audio oturumları), `MediaCommand::{ReadVolume, SetVolume, SetMuted}` → `Event::Volume` (ADR 0008 eki 4), `ng_notch::volume`, `runtime/volume_rt.rs`; fare çubuğa ya da düğmeye geri geldikçe düzey yeniden okunur (2026-12-05) |
| M-03 | O | 1 | yapıldı | kapalı ve hover'da kapak + ses dalgası; dalga compositor süsü (`ng_render::decor`, `AddRepeat`), uygulama kare üretmez. Kapalıda/hover'da 5 s oynar (çalma başladı, şarkı değişti, fare geldi), açık panelde sürekli: sürekli dalga DWM'e ~%17 tek çekirdek yük getiriyordu (kullanıcı kararı 2026-11-29). `docs/gorsel/faz1/medya-*.png` |
| M-04 | O | 1 | yapıldı (kullanıcı denedi 2026-12-05) | ilerleme dolgusu tek doğrusal compositor parçası; sürükleyerek sarma (`SetCapture`, `WM_CAPTURECHANGED` ile iptal); süre etiketi yalnızca panel açık ve çalarken 1 s; sarmadan sonra çubuk eski konuma sıçramaz: notch hedefi hemen çizer, oynatıcının eski bildirimi en çok 3 s gizlenir (`model::SeekHold`; gerçek oynatıcıda eski konum ~120 ms görünüyordu, 2026-12-05) |
| M-05 | O | 1 | yapıldı (kullanıcı denedi 2026-12-05) | oynatıcı seçici (Figma 44:1138); oturum anahtarı nesne kimliğinden (tarayıcı sekmeleri aynı AUMID) |
| M-06 | Ol | 1 | yapıldı (kullanıcı denedi 2026-12-05) | `ng-mod-lyrics` (LRCLIB `/api/get`, bulunamazsa bir kez `/api/search`; Apple Music ve tarayıcı başlıkları `query.rs` ile temizlenir, ADR 0013 eki 1; WinHTTP `ng_platform::http`, `Windows.Data.Json`, disk önbelleği); istek yalnızca sözler ekrandayken; satırlar kayan katmanda (240 ms) ve tekerlekle gezilir (`ng_notch::scroll`, notch ve pencere ortak); bulunamadı/hata ekranları; ADR 0013, ADR 0008 eki 2; sahte sunucu testleri `crates/ng-mod-lyrics/tests/lrclib.rs`; senkron satıra tıklayınca sarma (kullanıcı isteği 2026-12-05, `Scroll::pick`); "Senkronize et" düğmesi (kullanıcı isteği 2026-12-05, `Scroll::unsynced`; kullanıcı denedi) |
| F-01 | Z | 2 | yapıldı (kullanıcı denemesi 2026-12-05, Görev Yöneticisi geçişi dahil) | ADR 0021; ng-platform `PopupWindow::{new_dim, place_after}`, `desktop`; ng-render `Scrim`; ng-notch `runtime/focus_rt.rs` |
| F-02 | Z | 2 | yapılıyor (etkin monitör denendi; "tüm monitörler" denenmedi) | `[focus] scope` (ng-core `config::FocusScope`), varsayılan etkin monitör; "tüm monitörler" çoklu ekranda denenemedi (NF-07) |
| F-03 | O | 2 | yapıldı (otomatik uygulama denemesi 2026-12-05; kullanıcı denemesi bekliyor) | `[focus] allow`; pencere bölgesinde delik (`ng_notch::focus::holes`), süreç olayları `shell::ProcessWatch` |
| F-04 | Z | 2 | yapıldı (otomatik uygulama denemesi 2026-12-05; kullanıcı denemesi bekliyor) | 240 ms çapraz geçiş (`focus::cross_out`), compositor opaklığı |
| F-05 | O | 2 | yapıldı (kural testle ve panel görüntüsüyle; evre geçişi kullanıcı denemesi bekliyor) | `focus::Auto`, `[focus] auto` |
| F-06 | Z | 2 | yapıldı (otomatik uygulama denemesi 2026-12-05; kullanıcı denemesi bekliyor) | Pomodoro paneli düğmesi, tepsi satırı, `[focus] hotkey` (Win+Alt+O), kısa genişleme |
| P-01 | Z | 2 | yapıldı (kullanıcı denedi 2026-12-05) | `ng-mod-pomodoro` (ADR 0020): süreler boş gelir, iki süre girilmeden başlamaz; 15/25/45/50 rozetleri yalnızca odak; testler `engine::tests`, `ng_notch::pomodoro::tests` |
| P-02 | Z | 2 | yapıldı (kullanıcı denedi 2026-12-05) | kalan süre kapalı ve hover hapında; panelde duraklat / devam, sıfırla, atla; saniyelik tek atımlık zamanlayıcı yalnızca süre akarken ve notch görünürken; `docs/tasarim/arayuz.md` |
| P-03 | O | 2 | yapıldı (ses kulakla denenmedi) | duvar saati alarmı (`ng_platform::alarm`, uykuda geçen süre sayılır), kısa genişleme, sistem bildirim sesi (`ng_platform::sound`), `[pomodoro] sound`; açılma `triggers.auto_open` ayarına uyar |
| P-04 | Ol | 2 | yapıldı (kullanıcı denedi 2026-12-05) | `pomodoro.toml` yalnızca geçişlerde yazılır; düzgün kapanış ve `WM_ENDSESSION` kalan süreyi, çökme bitiş anını bırakır; açılışta "devam / iptal" sorusu; `store::tests`, `tests::running_session_is_offered_again_after_restart` |
| S-01 | Z | 2 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0019, ADR 0022; `ng-settings` (kendi D2D çizimimiz, 7 sayfa: Genel, Görünüm, Notch, Medya, Odak ve Pomodoro, Gizlilik, Hakkında), `ng-core::setting::SettingChange`; tepsi menüsünde "Ayarlar"; tek yazma yolu `ConfigFile::update`. Özelleştirme ve Kısayollar sekmeleri sonraki dilimlerde eklendi (toplam 9 sayfa) |
| S-02 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0023; `ng-render::backdrop::AccentWatch` (`ColorValuesChanged`, polling yok), `shown()` ile etkin renk |
| S-03 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | ng-core i18n (TR/EN); dil `config.toml` ya da ayar penceresinden değişince canlı uygulanır (ADR 0019, ADR 0022) |
| S-04 | O | 2 | yapıldı (ölçüldü) | pencere, D2D yüzeyi ve UI Automation ağacı yalnızca açıkken vardır (ADR 0022); boşta işlemci %0,00, kapanınca private bayt 66 → 42 MB, iş parçacığı 45 → 28 (dev yapısı, 2026-12-06) |
| S-05 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | "Windows ile başlat": `ng-platform::autostart` (HKCU Run; kaynak kayıt defteri, `config.toml`'da yok), Genel sayfasında anahtar |
| S-06 | O | 1 | yapıldı | ADR 0017; `[general] hide_from_capture` (varsayılan kapalı), ng-platform `window::set_hide_from_capture`; notch, gölge, menü, süzülen pencere ve ses çubuğu yakalamada yok (2026-12-04 doğrulandı). Ayarlar penceresindeki anahtar Faz 2; taskbar pencereleri Faz 5; `config.toml` değişince yeniden başlatmadan uygulanır (ADR 0019) |
| V-01 | Z | 1 | yapıldı | crates/ng-theme (ADR 0009); 5 tema × 2 ton, tasarım v2 (Inter, ADR 0014 eki; `docs/tasarim/arayuz.md`); görüntüler `docs/gorsel/yeni-tasarim/v2/`; tema ve ton tepsi menüsünden ya da `config.toml`, ayarlar penceresi Faz 2 |
| V-02 | Z | 1 | yapıldı | ng-theme `Shape` (varsayılan Yüzen Ada); notch/yüzen ada çiziliyor (docs/gorsel/faz1); şekil tepsi menüsünden seçilir ve `config.toml`'a yazılır (ADR 0015), ayarlar penceresi Faz 2 |
| V-03 | Z | 1 | yapıldı | crates/ng-theme: `Look` (tema × ton × şekil birlikte) |
| V-04 | O | 2 | yapıldı | ADR 0019; `config::ConfigFile`, ng-platform `watch::DirWatch`, `Notch::apply_config`; tema ve şekil tepsi menüsünden ve `config.toml` değişince yeniden başlatmadan uygulanır. Ayar penceresi dilim 4 |
| V-05 | Z | 1 | yapıldı | ADR 0006; crates/ng-render/src/backdrop.rs (HostBackdrop, yaya eşli clip, EffectsWatch); notchglow.exe camla boşta %0 / 0,88 MB; gren yedeği dilim 5; cam yalnızca bulanıklık, renk dolguda, süzülen pencere ve ses çubuğu da camlı (ADR 0006 eki 1) |
| C-01 | Z | 3 | yapıldı | ADR 0029; crates/ng-mod-calendar ICS ayrıştırma, saat dilimleri ve yineleme hazır; `Feed` (indirme, webcal→https, atomik önbellek, çevrimdışı açılış) hazır; Ayarlar › Takvim: bağlantıyı panodan ekleme (en çok 5), silme, bağlantı rozeti (Figma `250:134143`) |
| C-02 | Z | 3 | yapıldı | ADR 0029; `Calendar::occurrences/next` (RRULE, EXDATE, RECURRENCE-ID, yaz saati testli); Takvim sekmesi: bugünün başlığı, sıradaki etkinlik ve sonraki 3 satır (Figma `246:2201`) |
| C-03 | O | 3 | yapıldı | ADR 0029; `Feed` 30 dk/5 dk yenileme, "şimdi yenile" komutu; Ayarlar › Takvim'de yenileme sıklığı 15/30/60/120 dk, değişince canlı uygulanır |
| C-04 | Z | 3 | yapıldı | ADR 0029; kapalı notch'ta etkinliğe 60 dk kala hap (ad + geri sayım; 10 dk altı sarı, 1 dk altı kırmızı, Figma `248:20037/59/81`), 5 dk altı "kritik" öncelik; geri sayım tek atımlık zamanlayıcıyla |
| C-05 | O | 3 | yapıldı | ADR 0029; ayar açıkken etkinliğe 10 ve 1 dk kala notch kısa genişler (Pulse, hap); alarm anları 60/10/5/1 dk; Ayarlar › Takvim › "Notch'u kendiliğinden aç" |
| T-01 | Z | 5 | planlandı |  |
| T-02 | Z | 5 | planlandı |  |
| T-03 | Z | 5 | planlandı |  |
| T-04 | O | 5 | planlandı |  |
| T-05 | Ol | 5 | planlandı |  |
| T-06 | Z | 5 | yapılıyor | spike 04 |
| T-07 | O | 5 | planlandı |  |
| R-01 | Z | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0044; `ng_platform::window` (`DragAcceptFiles`, `WM_DROPFILES`), `ng_mod_shelf` (`shelf.toml` yalnızca yol saklar, kopyalamaz), `ng_notch::shelf` 4 sütunlu dosya rafı (Figma `246:2397`, `246:2835`, `246:3023`) |
| R-02 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0044; `AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE` (sıfır yoklama), WIC DIB↔PNG (`4 MB`/öğe, toplam `100 MB`), `10..=200` sınır (varsayılan `50`), kendi yankısını atlayarak geri kopyalama (Figma `246:2623`, `250:134384`) |
| R-03 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0044; `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory == 0`, `Clipboard Viewer Ignore`, `Password`, `org.nspasteboard.ConcealedType` süzgeci ve Ayarlar › Raf ve Pano anahtarı |
| R-04 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0044; raf sekmesi açılışında `RefreshMissing`, kayıp dosya uyarısı (`%45` opaklık + `Uyari` ikonu) ve `"Kayıpları temizle"` / toplu silme |
| Y-01 | O | 6 | planlandı |  |
| Y-02 | Z | 6 | planlandı |  |
| A-01 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0030, 0031, 0033, 0039, 0043; crates/ng-mod-agent protokol, oturum takibi, yerel kanal ve hook istemcisi (`--agent-hook`, Claude Code, Antigravity `PostToolUse` ve Codex `--source codex` / `--codex-notify`); ADR 0034 notch'tan izin onayı (`permission.rs`, soru kanalı); ADR 0035 soruları yanıtlama (`question.rs`, `--agent-ask`); ADR 0036 etkinlik bilgisi; ADR 0037 bitince notch'tan yanıt (`--agent-reply`, `Stop` hook'u, `reply.rs`); `Ask.source` genelleştirildi |
| A-02 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0032, 0039; crates/ng-notch/src/agent.rs (hap, panel, ışık, kapalı hapta yanıt ipucu Figma `363:43052`), crates/ng-mod-agent module; ADR 0036 kart listesi, ayrıntı, "Agent'a git" (agent/pages.rs, ng-platform/jump.rs); ADR 0037 yanıt kutusu (agent/reply.rs), aynı projede tek bitmiş kart; ADR 0039 kart/düğme/seçenek/yanıt klavye gezinmesi ve `color/focus-ring` (`agent::kbd_items`, `agent::focus_rect`, `kbd_rt.rs`) |
| A-03 | Ol | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0030, 0032; oturum takibi ve Agent paneli (en çok 4 satır) |
| A-04 | Z | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0030, 0031, 0039, 0043; crates/ng-mod-agent protokol, oturum takibi, Claude Code, Antigravity (`antigravity.rs`) ve Codex CLI (`codex.rs`, `--source codex` / `--codex-notify`) bağlayıcıları, yerel kanal |
| E-01 | Z | 3 | yapıldı | ADR 0041; `ng-mod-system`, `ng-notch/src/system.rs` kısa genişleme, `[system_events] duration_ms` (1–5 sn) |
| E-02 | O | 3 | yapıldı | ADR 0041; `ng-mod-system::SystemTracker::on_battery` (şarj tak/çıkar, %20/%10 uyarıları, kalan süre), `PBT_APMPOWERSTATUSCHANGE` |
| E-03 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; Core Audio (`ng-platform/src/audio_watch.rs`), `on_volume`/`on_mic`, ses HUD (320 DIP) ve mikrofon açık/kapalı |
| E-04 | O | 3 | yapıldı | ADR 0041; spike 06: Raw Input (`ng-platform/src/locks.rs`), `on_lock` |
| E-05 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; `ng_platform::radio::RadioWatch` (Bluetooth radyo) + `ng_platform::bluetooth::BluetoothWatch` (`BluetoothDevice`/`BluetoothLEDevice` + `ContainerId` tekilleştirme; Figma `248:21022` & `248:21052`) |
| E-06 | O | 3 | yapıldı | ADR 0041; `RegisterPowerSettingNotification` (`GUID_POWER_SAVING_STATUS`, `GUID_POWERSCHEME_PERSONALITY`), `on_power_mode` |
| E-07 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; `ng-platform/src/wifi.rs` (`WlanRegisterNotification`), `on_wifi` (SSID loglanmaz/saklanmaz) |
| E-08 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041, spike 06; `ng-platform/src/radio.rs` (`Radio::StateChanged`), `on_radios_off` |
| E-09 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; `WM_DISPLAYCHANGE` ekran takma/çıkarma + `GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS` parlaklık HUD (`X-04`) |
| E-10 | Z | 3 | yapıldı | ADR 0041; Ayarlar › Sistem olayları 10 anahtar (Figma `250:133851`, `ng-settings`, `SystemToggle`) |
| E-11 | Z | 3 | yapıldı | ADR 0041; `ng_platform::locks::filter_vk` tek giriş noktası (tuş vuruşu/SSID saklanmaz/loglanmaz) |
| E-12 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; `system::coalesce` aynı grup yerinde güncelleme, farklı gruplarda `state::Machine` kuyruğu (`QUEUE_STEP`), nokta göstergesi + `"Sırada: …"` |
| B-01 | Z | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0040; `ng-core::config::IdleContent` (`clock \| date \| battery \| empty`, varsayılan `clock`), `SettingChange::IdleContent`, Ayarlar › Notch › "Boşta görünüm", `ng-platform::power` (`PBT_APMPOWERSTATUSCHANGE`), `ng-notch::paint::paint_idle_pill` (Figma `248:19868`–`248:19924`) |
| B-02 | O | 3 | yapıldı | ADR 0040; `ng-notch::runtime::idle_timer_wait`: zamanlayıcı yalnızca görünürken ve `Saat` (dakika sınırı) ya da `Tarih` (gece yarısı) seçiliyken çalışır; `Pil yüzdesi` ve `Boş` modlarında sıfır zamanlayıcı (NF-04) |
| A-05 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0032; crates/ng-notch/src/agent.rs ışık nabzı, Işıl agent duruşları |
| U-01 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0007; `ng_platform::notify` (`UserNotificationListener`, `ToastGeneric`, uygulama simgesi), `ng_mod_notify::NotifyModule`, `ng_notch::notify` (`AppNotice` `380×76` kısa genişleme + `TAB_NOTIFY = 8` açık panel, Figma `248:21238` / `246:5374`) |
| U-02 | Z | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0007; `NotifyAccess` (`NoIdentity`/`Unspecified`/`Denied`/`Allowed`), `tools/identity/` sparse MSIX + `setup-identity.ps1`, `TAB_NOTIFY` `212` DIP `ZilKapali` kapısı ve Ayarlar › Bildirimler durum/eylem düğmeleri (Figma `246:5567` / `250:135169`) |
| U-03 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0007; `config.toml` `[notifications].disabled_apps`, `SettingChange::NotifyApp`, Ayarlar › Bildirimler › `Uygulamalar` anahtarları (`ng-settings` `Tab::Notifications`, Figma `250:135387`) |
| U-04 | Z | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0007; bildirim başlık/gövde/uygulama içerikleri diske ve günlüğe yazılmaz, yalnızca oturum RAM'inde (`MAX_SESSION_ITEMS = 20`) tutulur |
| X-01 | O | 1 | yapıldı | kapaktan baskın renk (`ng_mod_media::color`); v2 (2026-11-30): gövde albüm tonunda, ton temanın yüzey rengine `fx/album-tint-strength` oranında karışır (`paint::album_tint`); dış parıltı Liquid Glass'ta kapalı (`fx/glow-strength` 0), diğer temalarda duruyor; `[media] glow` ile kapatılır |
| X-02 | O | 4 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0044; `ng_platform` (`DropTarget::DragOver`, `dialog::pick_folder`, `clipboard::write_files` `CF_HDROP`), `ng_mod_shelf` (`ShelfQuickAction`, arka plan taşıma + `ShelfMoved` yol senkronizasyonu), `ng_notch::shelf` 4 bırakma hedefi (`Raf`/`Aç`/`Taşı`/`Paylaş`) ve bırakma sonrası hızlı eylem çubuğu |
| X-03 | D | 2 | kısmen (kullanıcı denemesi bekliyor) | ADR 0027; `firefly::paint_mascot`, `Mood`, `[notch] mascot`. Boşta ve odak çalışıyor; müzikte dalganın yerinde dans (`[media] dancer`); agent durumları (çalışıyor/soru/hata) çizili, kaynak Faz 3 agent modülü |
| X-04 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; Figma `248:20691` & `248:20817` ses ve parlaklık 320 DIP kaydırıcı HUD (`SystemNotice::slider`, tıklama/sürükleme/tekerlek/sessiz etkileşimi, `BrightnessController`) |
| X-05 | D | 6 | planlandı |  |
| X-06 | D | 6 | planlandı |  |
| X-07 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; `ng_platform::bluetooth::query_battery` (`DEVPKEY_Bluetooth_Battery` CfgMgr32 sorgusu, bağlanma anında yüzde + `Bileşen/Pil` rozeti) |
| X-08 | D | 6 | planlandı |  |
| X-09 | D | — | kapsam dışı | SRS 5.9: eklenti SDK v1 ve sonrası dışında |
| N-10 | Z | 1 | yapıldı | ng-core `config::Visibility` (varsayılan Akıllı); ng-notch `visibility::decide` ve `pulse_reveals` (Akıllı modda pencere altında gelen Pulse kısa süreli gösterir; karar tablosu testli); Sabit ve Göz atma modları için kullanıcı denemesi bekliyor |
| N-11 | O | 1 | yapıldı | ng-core `config::OpenScreen` + `open_screen_module`; ng-notch `placement::open_screen` |
| M-07 | O | 1 | yapıldı (kullanıcı denedi 2026-12-05) | süzülen pencere: `ng_platform::window::PopupWindow::new_float` (her zaman üstte, etkinleşmez, başlıktan taşınır, sağ alttan boyutlanır, en az 300×200), `ng_notch::float` (yerleşim, çizim, isabet; 3 test), `runtime/float_rt.rs` (Pencereye al / Notch'a geri dön / Kapat, sözler pencere açıkken istenir, satır zamanlayıcısı); konum `state.toml`; Figma v2 `89:29795` ile 5 tema × 2 ton karşılaştırıldı |
| M-08 | O | 1 | yapıldı | `[lyrics] open_in` = notch / window / last; "last" `state.toml` `lyrics_last` (`ng_core::state`); ayar penceresi Faz 2 |
| T-08 | Z | 5 | planlandı |  |
| T-09 | O | 5 | planlandı |  |
| T-10 | Z | 5 | planlandı |  |
| T-11 | Z | 5 | planlandı |  |
| T-12 | O | 5 | planlandı |  |
| T-13 | O | 5 | planlandı |  |
| T-14 | Z | 5 | yapılıyor | spike 04 (geri yükleme) |
| V-06 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0023; `ng-theme::Custom`, `[custom]`, Özelleştirme sayfası. Görev çubuğu yüksekliği, simge boyutu ve ada alt boşluğu Faz 5'te |
| T-15 | Z | 5 | planlandı |  |
| T-16 | Z | 5 | planlandı |  |
| T-17 | O | 5 | planlandı |  |
| N-12 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0042; `ng_platform::privacy::PrivacyWatch` (`ConsentStore\webcam` + `microphone`, `RegNotifyChangeKeyValue`), `paint_privacy_dots` + `runtime/privacy_rt.rs` hover kartı (ekran paylaşımı kapsam dışı) |
| S-07 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0025; `ng-settings::wizard` (5 adım, 720×520), `SettingsWindow::open_wizard`, `[general] first_run_done`, `SettingChange::FirstRunDone`. Yazılmamış özellikler (taskbar, bildirim/konum/takvim/agent izinleri, maskot, olmayan kısayollar) gösterilmez |
| T-18 | O | 5 | planlandı |  |
| T-19 | O | 6 | planlandı |  |
| T-20 | O | 5 | planlandı |  |
| T-21 | D | 6 | planlandı |  |
| T-22 | O | 5 | planlandı |  |
| T-23 | O | 5 | planlandı |  |
| X-10 | O | 4 | yapıldı (kullanıcı denedi 2026-12-16) | ADR 0045; `Win+Alt+S` (`HotkeySlot::Screenshot`, S-08), `ng_platform::capture` (GDI `BitBlt` + `NotchGlow.RegionCapture` + WIC PNG + canlı `window_frame_state`), `ng_platform::record` (`Mp4Writer` / Windows Media Foundation H.264 MP4, `RecordTarget::Window` canlı taşıma/boyut/kapanış takibi), `ng_mod_shelf::ToolsModule` (2 adımlı `CaptureKind` seçimi + tür başına hatırlanan alan varsayılanları, `0/3/10 sn` gecikme, son 4 öğe), `ng_notch::tools` (`246:5954`, `"Yakala · <alan>"`/`"Kaydet · <alan>"` hover alan menüsü, kapalı hapta canlı `"Kayıt · MM:SS"`, `248:21412` 4 sn kart) |
| E-13 | O | 3 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0041; varsayılan ses çıkışı değişimi (`AudioWatch` + `PKEY_Device_FriendlyName`), kamera açılışı (`PrivacyWatch` + 8 px nokta), uyku/kilit dönüşü (`PBT_APMSUSPEND` / `PBT_APMRESUMEAUTOMATIC` / `WM_WTSSESSION_CHANGE`, 10 sn tekilleştirme). Gece ışığı (belgelenmemiş `CloudStore`) ve mobil etkin nokta (olaysız WinRT) kapsam dışı |
| V-07 | D | 6 | yapıldı (erkenden, Faz 2) | ADR 0023; `[[themes]]`, `.notchtheme` (TOML) içe/dışa aktarma, `ng-platform::dialog` |
| V-08 | Z | 2 | kısmen (kullanıcı denemesi bekliyor) | ADR 0023, ADR 0026, ADR 0028; "Hareketi azalt" ayarı; Windows Yüksek Kontrast açıkken tema otomatik Yüksek Kontrast, Windows animasyonları kapalıysa hareket azalır (`ng-platform::a11y`, `WM_SETTINGCHANGE`, `shown()`); ayar penceresi ve tepsi menüsü klavyeyle tam gezilir. Notch'ta klavye: panel kısayolla açılınca Tab/ok/Enter/Boşluk/Esc ve `color/focus-ring` halkası (`runtime/kbd_rt.rs`). İlerleme ve ses oklarla ayarlanır; süzülen söz penceresi de klavyeyle gezilir. Kalan: UIA (Faz 5) |
| S-08 | O | 2 | yapıldı (kullanıcı denemesi bekliyor) | ADR 0024; Kısayollar sekmesi (`ng-settings`), `SettingChange::{NotchHotkey, FocusHotkey, ResetHotkeys}`, `ng-core::hotkey` (çakışma karşılaştırması, kayıt durumu), `AppWindow::set_key_capture` + `AppMsg::Chord`, `Event::HotkeyCapture` |
| S-09 | O | 1 | yapıldı | ADR 0018; ng-mod-update (sürüm listesi, imzalı bildirim, indirme, exe değiştirme), ng-platform `crypto` ve `http::download`, menü satırı ve notch bildirimi, tools/ng-sign. İlk imzalı sürüm `0.1.0-alpha.2` yayımlandı; gerçek GitHub'dan indirme, imza doğrulama ve exe değiştirme denendi (2026-12-04). Kalan: beta kanalı seçeneği ve Hakkında'dan denetim ayarlar penceresiyle |
| T-24 | Z | 1 | yapıldı | ADR 0015; ng-platform `tray` (simge, koyu/açık, yeniden ekleme), ng-notch `firefly`, `menu`, `menu_rt`. Sol ve sağ tık menü açar (kullanıcı isteği; notch gizliyken simgenin ışığı söner); menüde gizle/göster, tema, ton ve şekil seçimi ("Görünüm" sayfası) (canlı uygulanır, `config.toml`'a yazılır) ve çıkış. "Odak modu" satırı (F-06) ve güncelleme satırı var; Ayarlar ve taskbar maddeleri özellikleriyle eklenecek |
| V-09 | O | 5 | planlandı |  |
| X-11 | D | 2 | kısmen | ADR 0027; göz kırpma (4–8 sn) ve hareketi azalt hazır. Uçuş ve pil %15 animasyonu bildirim/pil modülü gelince |
| S-10 | O | 2 | kısmen (kullanıcı denemesi bekliyor) | ADR 0025; seçimler anında ayar olarak yazılır: gerçek notch ve pencerenin kendisi temalanır. Işıl ve taskbar önizlemesi o modüller gelince |
| NF-01 | — | 0→4 | yapıldı | spike 01: boşta %0,000; tools/ng-measure; adım 3 kapı: ürün varsayılanı (4 kanca) ve görünür notch %0,000; Faz 1 kapanış: %0,000 (d7eeb50); Faz 3 kapanış: ürün derlemesi boşta %0,020 (`364bf94`, `olcumler.md`); Faz 4 kapanış: ürün derlemesi boşta %0,026 (`bc45c5d`, `olcumler.md`) |
| NF-02 | — | 0→4 | yapıldı | ADR 0004; ng-platform `process::trim_working_set`; notchglow.exe statik hap 0,94 MB; adım 3 kapı (45d6cda): ürün varsayılanı 1,08 MB, Liquid Glass görünür 0,98 MB, her monitörde 1,08 MB (olcumler.md); Faz 1 kapanış: private WS 3,40 MB (d7eeb50); Faz 3 kapanış: private WS 0,91 MB (`364bf94`); Faz 4 kapanış: private WS 1,16 MB (`bc45c5d`) |
| NF-03 | — | 1 | yapılıyor | spike 01: 144 Hz, geç kare 0; elle kare denetimi v1 kapısında (Faz 2) |
| NF-04 | — | 0 | yapılıyor | crates/ng-core/src/event.rs, timer.rs; ng-platform/src/event_loop.rs; ayar klasörü değişim bildirimiyle izlenir (ng-platform/src/watch.rs) |
| NF-05 | — | 2 | kısmen (çoklu monitör denenmedi) | Ekran/çözünürlük/DPI değişimi: `WM_DISPLAYCHANGE`/`WM_DPICHANGED` görünümleri yeniden kurar. Uykudan dönüş: `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`) → `Signal::Resume` → `Notch::on_resume` yeniden kurar; sahte mesajla denendi, gerçek uyku denenmedi. Gezgin yeniden başlayınca tepsi simgesi yenilenir (`TaskbarCreated`); notch Gezgin'e bağlı değil. Görev çubuğunu gizleme Faz 5 |
| NF-06 | — | 0 | yapılıyor | crates/ng-core/src/module.rs; ng-platform/src/guard.rs; app: notch `catch_unwind` ile yalıtılır (ADR 0008) |
| NF-07 | — | 1 | ertelendi | Çoklu ekran ve karışık DPI: kullanıcı kararı 2026-12-05, zamanını kullanıcı bildirecek (Faz 1'in bilinen istisnası) |
| NF-08 | — | tümü | yapılıyor | Ağ yalnızca: LRCLIB (sözler ekrandayken, ADR 0013); `api.github.com`, `github.com`, `release-assets.githubusercontent.com` (güncelleme, `[update] check = false` ile kendiliğinden denetim kapanır, ADR 0018). Telemetri yok |
| NF-09 | — | 0 | yapılıyor | crates/ng-core/src/config.rs; `[notch]` alanları hoşgörülü okunur (bozuk değer yalnızca o alanı sıfırlar); çalışırken bozuk ayar dosyası taşınmaz, eski ayar sürer (ADR 0019) |
| NF-10 | — | 0 | yapılıyor | crates/ng-core/src/i18n.rs; i18n/*.ftl |
| NF-11 | — | 0 | yapılıyor | crates/ng-core/src/module.rs, event.rs, present.rs (ADR 0008: `Present`/`Withdraw`/`Pulse`) |
| NF-12 | — | 2 | yapıldı | Tek taşınabilir exe, kurulum yok; ayar ve durum kullanıcı klasöründe (ADR 0007, ADR 0016). Bildirim kimlik paketi isteğe bağlı kalır |
| NF-13 | — | 3 | yapıldı | spike 01 mod C (compositor animasyonu); agent ışığı yalnızca durum sürerken, kaba adımlı (ADR 0032); Antigravity `PreToolUse` nabzı ölçüldü (`docs/olcumler.md`: CPU %0,052, Private WS 2,62 MB, 30 s) |
