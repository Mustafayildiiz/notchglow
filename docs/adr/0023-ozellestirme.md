# ADR 0023: Özelleştirme katmanı ve Temalarım

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** V-06, V-07, S-02, V-08 (hareketi azalt), ADR 0006, ADR 0009, ADR 0019, ADR 0022

## Bağlam
Tema değerleri derleme zamanı sabit tablolardır (`generated.rs`). Kullanıcının vurgu rengi, boyut, köşe, yazı ölçeği ve hız gibi değerleri bunların üzerine bindirilmeli; boş bırakılan alan temanın kendi değeri olmalı.

## Karar
- **Katman:** `ng-theme::Custom` (yalnızca tamsayı ve `Option`; `Look` hâlâ `Copy + Eq + Hash`). Her tüketici token'ı doğrudan değil `look.accent()`, `surface()`, `blur()`, `shadow()`, `rim()`, `grain()`, `tint()`, `size_scale()`, `corner_scale()`, `font_scale()`, `speed_scale()` ile okur. Varsayılan `Custom`'da hepsi token'ın kendisini verir (testli).
- **Ayar:** `[custom]` bölümü (`config::Custom`), her alan tek `SettingChange`; bozuk ya da aralık dışı değer yok sayılır (NF-09). `ResetCustom` yalnızca bu bölümü sıfırlar.
- **Vurgu üstü yazı** özel vurguda WCAG karşıtlığı yüksek olan beyaz ya da siyahtır.
- **Bulanıklık** şiddeti ayarlanamaz (HostBackdropBrush sabit, ADR 0006): satır açma/kapama anahtarıdır ve yalnızca cam temalarda etkindir.
- **Boyut:** notch'un `Layout.scale` ve yüzey DPI'ı `size_scale` ile çarpılır; köşe yarıçapı `corner_scale` ile çarpılır ve şeklin yarı yüksekliğini aşmaz. **Yazı ölçeği** `Gpu::set_text_scale` ile ölçüm ve çizimde tek noktadan uygulanır (notch, menü, ayar penceresi). **Hız:** yay rijitliği s², sönümü s ile çarpılır (sönüm oranı değişmez). **Hareketi azalt:** hız ×8.
- **Windows vurgusu (S-02):** `UISettings.GetColorValue(Accent)`; değişimi `ColorValuesChanged` olayı bildirir, yalnızca renk gerçekten değişince `Event::AccentChanged` gönderilir (polling yok). Aynı `UISettings` nesnesi okunur: her okumada yeni nesne kurmak olayı yeniden tetikleyip işlemciyi tüketiyordu. Uygulama etkin rengi `shown()` ile hesaplar; dosyadaki ayar değişmez.
- **Temalarım (V-07):** `[[themes]]` (en çok 12; ad en çok 24 karakter, denetim karakterleri atılır, tekil yapılır). Kaydet tema+ton+şekil+özelleştirmeyi saklar. `.notchtheme` dosyası yapılandırmayla aynı **TOML** biçimindedir (yeni bağımlılık yok); içe aktarırken boyut sınırı (8 KB) ve alan doğrulaması uygulanır, ad zorunludur.
- **Kipli kutular:** renk seçici ve dosya aç/kaydet (`comdlg32`) **ayrı iş parçacığında** çalışır. Olay döngüsü yeniden girişte bekleyen iletiyi yeniden kuyruğa koyar; kutuyu döngü içinden açmak bekleyen iletiyle sonsuz döngüye ve %100 işlemciye (donma) yol açtı. Sonuç `Event::Setting` olarak döner; aynı anda tek kutu açılır.
- **UIA:** yeni `Role::Slider`, `RangeValuePattern` (`SetValue` kuyruğa girer). Kaydırıcı sürüklenirken değer yalnızca pencerede gösterilir; fare bırakılınca (klavyede her adımda) tek yazım yapılır, notch her pikselde yeniden kurulmaz.

- **Açık ton (kullanıcı 2026-12-06: "aşırı parlıyor"):** yüzey ve kart rengi açık tonda RGB'de %92'ye kısılır (`Look::softened`, `LIGHT_SOFTEN`); alfa ve koyu ton değişmez. Figma token'ları aynı kalır; Figma tarafı sonra hizalanacak.

## Sonuçlar
- Yeni özelleştirme alanı: `Custom`, `config::Custom` (aralık), `SettingChange`, `Look` metodu, sayfa satırı, tr/en metni.
- Kapsam dışı: görev çubuğu yüksekliği, simge boyutu, ada alt boşluğu (Faz 5).
