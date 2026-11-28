# ADR 0009: Tema token'ları Figma'dan üretilir, üretilmiş kod depoya girer

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** V-01, V-02, V-03, V-05; kural: token adları Figma değişken adlarıyla birebir

## Bağlam
Görünüm değerleri Figma'daki 5 değişken koleksiyonunda tutuluyor: Tema (5 mod), Ton (Koyu/Açık), Şekil (Notch/Yüzen Ada), Hareket, Ölçü. Toplam 219 değişken vardı (2026-11-28 adım 3 ile 223: kapanış ve kısa genişleme yayları). Bunların koda nasıl aktarılacağına karar vermek gerekiyor.

- Tema'daki renkler Ton koleksiyonundaki ilkellere alias'lı (ör. `color/surface` → `lg/surface`). Ton içinde de alias var (`lg/focus-ring` → `lg/accent`). Yani bir rengin değeri hem temaya hem tona bağlı.
- Değerleri elle kopyalamak hem birebir ad kuralını bozar hem de tasarımla zamanla ayrışır.
- `build.rs` ile derleme anında üretmek ürün derlemesine JSON bağımlılığı ekler ve üretilen kod incelemede görünmez.

## Karar
1. **Döküm.** `crates/ng-theme/figma/export.js` salt okunur bir Figma betiğidir. Çıktısı `crates/ng-theme/tokens/figma-variables.json` dosyasına yazılır.
   - Alias'lar kimlik yerine `koleksiyon + ad` olarak yazılır, çünkü kimlikler dosyaya özeldir.
   - Sayılar 4 ondalığa yuvarlanır.
2. **Üretici.** `tools/ng-tokens` (kütüphane + `cargo run -p ng-tokens`) JSON'dan `crates/ng-theme/src/generated.rs` dosyasını üretir. Bu dosya depoya girer.
   - `--check` seçeneği yalnızca denetler, yazmaz.
   - `serde_json` yalnızca bu araçta ve `ng-theme`'in test bağımlılığında kullanılır; exe'ye girmez.
3. **Kayma testi.** `ng-theme` testi, JSON'dan yeniden ürettiği çıktıyı `generated.rs` ile bayt bayt karşılaştırır.
   - Satır sonları `.gitattributes` ile LF'ye sabitlenir.
   - Dosyada CRLF varsa test bunu ayrı ve açık bir mesajla bildirir.
   - `generated.rs` `#[rustfmt::skip]` ile biçimlendirmenin dışında tutulur.
4. **Çözümleme.** Her token, 5 tema × 2 ton × 2 şekil = 20 birleşimin hepsinde çözülür.
   - Tablo türü, değeri etkileyen koleksiyonlardan çıkar: `ByTheme`, `ByTone`, `ByThemeTone`, `ByShape` veya düz sabit. Değerler tesadüfen eşit olsa bile tür bağlılığa göre belirlenir.
   - Okuma `Look { theme, tone, shape }` ile yapılır: `tokens::color::SURFACE.at(look)`.
5. **Ad kuralı.**
   - `/` modül yoludur; son parça sabitin adıdır.
   - `-`, boşluk ve Türkçe harfler ASCII SCREAMING_SNAKE'e çevrilir.
   - Rakamla başlayan sabitin önüne üst parçanın adı gelir: `space/1` → `space::SPACE_1`.
   - Anahtar kelime olan modül ham tanımlayıcı olur: `type/11` → `r#type::TYPE_11`.
   - Ad çakışması hata verir.
6. **Kapsam.**
   - Ton ilkelleri (`lg/`, `my/`, `bc/`, `duz/`, `hc/`, `brand/<tema>/`) yalnızca Tema üzerinden okunur. Ton'dan doğrudan yalnızca temadan bağımsız `win/` rolleri dışa aktarılır.
   - Hiçbir yerden kullanılmayan bir Ton değişkeni hata verir; hiçbir değer sessizce düşmez.
   - `doc/` değişkenleri yalnızca Figma belge çerçeveleri içindir, üretilmez.
7. **Hatalar.** Şu durumların her biri üretimi durdurur: çözülmemiş veya döngüsel alias, silinmiş bir hedefe alias, tür uyuşmazlığı, bilinmeyen koleksiyon, değişmiş mod listesi. Figma'ya yeni bir tema eklenirse `ng_theme::Theme` enum'u ve üretici birlikte güncellenir.
8. **Material You** (kullanıcı kararı, 2026-11-28): Faz 1'de Figma'daki sabit palet kullanılır. Windows vurgu rengini izleme Faz 2'de S-02 ile gelir. Albüm rengi yalnızca X-01 parıltısında kullanılır.

## Sonuçlar
- Figma'da bir değer değişince akış şöyle: `export.js` → JSON → `cargo run -p ng-tokens` → incelenebilir diff.
- Figma ile kod arasındaki fark CI'da kayma testiyle yakalanır.
- Ölçüler (`shape/*`) ve yay değerleri (`spring/*`) tek kaynaktan gelir. `ng-anim`'in varsayılan yay değerleri bir testle bunlara bağlıdır.
- Yazı tipi Figma'da Inter, kodda Segoe UI Variable. Bu bir token değildir; görsel karşılaştırmada kabul edilen sapmadır (Faz 1 adım 2).
