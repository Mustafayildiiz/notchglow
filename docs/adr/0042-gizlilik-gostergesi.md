# 0042 — Kamera / mikrofon gizlilik göstergesi (N-12)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Kamera veya mikrofon başka bir uygulama tarafından kullanılırken kapalı notch'un sağ ucunda gizlenemeyen bir gösterge noktası gösterilmesi ve noktanın üstüne gelince kullanan uygulamanın listelenmesi gerekiyor (`N-12`; Figma `248:20472`, `248:20519`, `248:20540`).

## Karar

- **Olay kaynağı (`ng_platform::privacy::PrivacyWatch`):** Belgelenmiş Windows kayıt defteri anahtarları `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam` ve `microphone` altında `RegNotifyChangeKeyValue` (`REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET`) ile polling olmadan izlenir (`NF-04`). `LastUsedTimeStart > 0 && LastUsedTimeStop == 0` olan paketli ve `NonPackaged` alt anahtarları etkin sayılır. Uygulama adları kişisel veri sayılabileceği için diske ya da log'a yazılmaz (`NF-09`).
- **Görünürlük (`visibility::decide`):** Kamera veya mikrofon etkinken `Sabit` ve `Akıllı` görünürlük modlarında notch pencere altına gizlenmez; yalnızca tam ekran (`N-07`), kullanıcı gizlemesi (`T-24`) ve `Göz atma` modu gizleyebilir.
- **Çizim (`paint_privacy_dots`):** Kapalı ve hover notch'ta modül içeriklerinden sonra sağ uca 7 px çaplı nokta çizilir (kamera: `color/success`, mikrofon: `color/warning`, arada 4 px boşluk). Boşta modül yokken saat/tarih/pil sola yaslanır; modül içerik varken noktaların arkasında ince gövde halkası bulunur.
- **Hover kartı (`runtime/privacy_rt.rs`):** Fare gizlilik noktasının üstüne gelince açık panel bekleme zamanlayıcısı (`Timer::Dwell`) durdurulur ve notch'un 8 DIP altında tıklamayı geçiren (`PopupWindow::new_click_through`, odak çalmayan; `N-08`) kartta `Kamera · <uygulama>` / `Mikrofon · <uygulama>` satırları listelenir.

## Etkilenen Gereksinimler

- `N-12`, `N-08`, `NF-04`, `NF-09`
