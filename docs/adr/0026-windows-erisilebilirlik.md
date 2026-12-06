# ADR 0026: Windows Yüksek Kontrast ve animasyon ayarına uyum

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** V-08, V-01, S-02, ADR 0023

## Bağlam
V-08: Windows Yüksek Kontrast açıksa tema otomatik Yüksek Kontrast olmalı; Windows'un "Animasyon efektleri" kapalıysa hareket azaltılmalı.

## Karar
- **Okuma:** `ng-platform::a11y` yalnızca okur: `SPI_GETHIGHCONTRAST` ve `SPI_GETCLIENTAREAANIMATION`. Okunamazsa Yüksek Kontrast kapalı, animasyon açık sayılır.
- **Değişim olay güdümlüdür:** döngü penceresi `WM_SETTINGCHANGE` (`SPI_SETHIGHCONTRAST`, `SPI_SETCLIENTAREAANIMATION`) alınca `Signal::Accessibility`, oradan `Event::AccessibilityChanged`. Polling yok.
- **Ayar dosyasına yazılmaz:** `main::shown()` etkin yapılandırmayı üretir (Windows vurgusuyla aynı yol, ADR 0023): Yüksek Kontrast açıkken `notch.theme` Yüksek Kontrast görünür, animasyonlar kapalıyken `reduce_motion` açık görünür. Kullanıcının seçtiği tema ve ayar dosyada korunur; Windows ayarı kapanınca eskisine döner.
- **Ayar penceresi:** etkin yapılandırmayı gösterir; Yüksek Kontrast açıkken tema kartı Yüksek Kontrast seçili görünür, başka tema seçimi dosyaya yazılır ama Windows ayarı kapanana dek görünmez.

## Sonuçlar
- Açık notch'ta klavyeyle gezinme (notch penceresi etkinleşmiyor, boyalı öğeler odaklanmıyor) ayrı iş olarak kaldı. Ayar penceresi ve tepsi menüsü klavyeyle tam gezilir.
