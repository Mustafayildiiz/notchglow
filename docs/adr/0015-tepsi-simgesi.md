# ADR 0015: Tepsi simgesi uygulamaya ait, menüsü kendi çizimimiz

- **Tarih:** 2026-12-04
- **Durum:** Kabul edildi
- **İlgili:** T-24, NF-06, N-10; Figma v2 `250:132408`, simgeler `149:27230` ve `149:27289`

## Bağlam
NotchGlow'un penceresi ve görev çubuğu düğmesi yok; kapatmak için Görev Yöneticisi gerekiyordu. T-24 bildirim alanında bir simge ve menü ister. Menünün Figma'da 5 tema × 2 tonu çizili.

## Karar
**Simge (`ng_platform::tray`):**
- `Shell_NotifyIconW`, sürüm 4. Simge `uID` ile tanınır. GUID exe yoluna bağlandığı için taşınabilir exe yer değiştirince eklenemez.
- Sahibi uygulamadır, notch değil. Notch bir hata yüzünden durursa sağ tık tek maddeli ("Çıkış") Windows menüsü açar; uygulama her durumda kapatılabilir.
- Gezgin yeniden başlayınca (`TaskbarCreated`) simge yeniden eklenir.
- Sol tık, klavyeyle seçme ve sağ tık aynı işi yapar: menüyü açar (kullanıcı isteği 2026-12-04; SRS T-24'teki "sol tık göster/gizle"nin yerine). Çift tık ve Enter iki olay üretir; menü yeniden açılır, sonuç aynıdır.

**Renk ve boyut:**
- Görev çubuğunun koyu mu açık mı olduğu `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` altındaki `SystemUsesLightTheme` değerinden okunur. Değer Microsoft'un [Windows ayarları başvurusu](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common) sayfasında belgelidir ("Windows" renk kipi). Yoksa açık kabul edilir.
- Değişim `WM_SETTINGCHANGE` (`ImmersiveColorSet`) ile gelir; polling yok.
- Simge dosyası yoktur: 16×16 ızgara kodda durur (`firefly.rs`) ve istenen piksele çizilir. Tam kat olmayan ölçeklerde (%125, %150) hücreler alan payıyla karışır, böylece böcek simetrik kalır.

- Kullanıcı notch'u gizleyince kuyruğun ışığı söner (kullanıcı isteği 2026-12-04). Uygulama her sinyalden sonra `Notch::is_dismissed` değerine bakar; simge yalnızca değişince yeniden çizilir.

**Menü (`ng-notch`: `menu.rs`, `menu_rt.rs`):**
- Notch'la aynı çizim yığını ve gövde kullanılır. Windows menüsü temaları gösteremez.
- Menü penceresi diğerlerinden farklı olarak etkinleşir. Dışarı tıklama ve klavye (oklar, Home, End, Enter, Esc) ancak böyle gelir.
- Gölge, tıklamayı geçiren ayrı penceredir (ADR 0010). İki pencere de yalnızca menü açıkken vardır.

**Gizleme:**
- "Notch'u gizle" her görünürlük modundan önce gelir; göz atma şeridi de kalkar.
- Menüdeki "Notch'u göster" ya da kısayol geri getirir.
- Saklanmaz: uygulama yeniden başlayınca notch görünür.
- Süzülen söz penceresi etkilenmez.

**Görünüm seçimi (ek, 2026-12-04, kullanıcı isteği; şekil aynı gün eklendi):**
- Menüde "Görünüm" satırı aynı pencerede ikinci sayfayı açar: beş tema, koyu/açık ve şekil (yüzen ada ya da notch, V-02). Yana açılan alt menü yoktur; satır, ayarlar penceresine giden tek giriş noktası olarak sonra değiştirilebilir.
- Seçim hemen uygulanır: görünümler ve açıksa süzülen söz penceresi yeniden kurulur, menü yeni temayla açık kalır. Sayfa ya da tema değişince menü penceresi yeniden kurulur; yenisi öne geldikten sonra eskisi bırakılır. Her menü penceresinin ayrı kimliği vardır, eskisinden gelen iletiler yok sayılır.
- Esc ve sol ok tema sayfasından ana sayfaya döner.
- Yazan taraf uygulamadır (`Event::LookChanged`, `config::save_look`). Dosya yazımdan hemen önce yeniden okunur; daha yeni sürümün dosyası yazılmaz. Dosya baştan üretildiği için elle eklenen yorumlar kaybolur.

## Sonuçlar
- Ayarlar penceresi (Faz 2) gelince tema ve tonun asıl yeri orası olur; "Sistemi takip et" tonu da oraya aittir.
- Figma'daki Ayarlar, NotchGlow taskbar'ını aç, Odak modu ve Güncellemeleri denetle maddeleri özellikleri yazılınca `menu.rs` listesine eklenir.
- NotchGlow taskbar'ı (Faz 5) gelince simge yalnızca o kapalıyken gösterilecek.
- Menü ekran okuyucuya kendini tanıtmaz; arayüzün geri kalanı gibi erişilebilirlik işinde ele alınacak.
