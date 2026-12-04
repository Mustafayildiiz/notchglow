# ADR 0017: Ekran yakalamadan gizleme pencere oluşturulurken uygulanır

- **Tarih:** 2026-12-04
- **Durum:** Kabul edildi
- **İlgili:** S-06, M-07, ADR 0005

## Bağlam
S-06: açıkken notch ve overlay pencereleri ekran görüntüsünde, kayıtta ve paylaşımda görünmez; varsayılan kapalı. NotchGlow pencereleri sık yeniden kurulur (monitör, tema, menü sayfası, süzülen pencere, ses çubuğu).

## Karar
- Belgelenmiş `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` kullanılır.
- Ayar `ng_platform::window::set_hide_from_capture` ile ilk pencereden önce verilir ve her `PopupWindow` oluşurken uygulanır. Tek tek pencere listesi tutulmaz; yeni pencere türü de kendiliğinden kapsanır.
- Uygulanamazsa pencere yine gösterilir ve `capture / hide_failed` günlüğe yazılır.
- Açma yeri şimdilik `config.toml`: `[general] hide_from_capture = true`, uygulama yeniden başlatılınca geçerli olur. Anahtar Faz 2'de ayarlar penceresine gelir.

## Sonuçlar
- Kullanıcının kendi ekran görüntüsünde de NotchGlow görünmez (SRS 8.1 #16).
- Bildirim alanı simgesi Windows görev çubuğuna aittir, gizlenmez.
- Bu bir güvenlik sınırı değildir; Windows belgesi de içerik koruma garantisi vermez.
- Yedek "Çıkış" menüsü (notch başlamazsa) Windows'un kendi menüsüdür, gizlenmez.
- Doğrulama (GDI ekran kopyasıyla; Ekran Alıntısı Aracı, toplantı paylaşımı ve OBS denenmedi): notch, gölgesi, tepsi menüsü ve gölgesi, süzülen pencere ve ses çubuğu açıkken ayar kapalıyken yakalamada görünüyor, açıkken yakalanan ekran boş zeminle aynı. Pencere testi: `cargo test -p ng-platform -- --ignored hidden_from_capture`.
