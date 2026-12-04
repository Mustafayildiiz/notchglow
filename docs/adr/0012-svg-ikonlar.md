# ADR 0012: Çizgi ikonları Figma'dan SVG, D2D SVG belgesiyle çizilir

- **Tarih:** 2026-11-29
- **Durum:** Kabul edildi
- **İlgili:** M-02, M-05, V-01; Figma "01 Tasarım Sistemi" `İkon/*`

## Bağlam
Medya paneli (Figma 04) çizgi ikonları kullanır: modül sekmeleri, önceki/oynat/duraklat/sonraki, sözler, aşağı ok, oynatıcı satırları. Figma'daki 97 ikonun açıklaması "Özgün çizgisel ikon, 20x20 ızgara, 1.5 px çizgi, yuvarlak uç". İkonlar projenin kendi çizimidir; harici bir ikon setinden alınmadı, ek lisans notu gerekmez.

## Seçenekler
1. **SVG + `ID2D1DeviceContext5::CreateSvgDocument` (seçilen).** Figma'nın dışa aktardığı SVG olduğu gibi çizilir. Biçim belgelidir (Windows 10 1703+), ek crate gerekmez.
2. Segoe Fluent Icons yazı tipi. Sistem yazı tipidir ama Figma'daki çizimlerle aynı değildir; görsel karşılaştırma kapısını (Faz 1) geçmez.
3. SVG yollarını kendi ayrıştırıcımızla `ID2D1PathGeometry`'ye çevirmek. Ek kod ve bakım yükü getirir, kazancı yoktur.

## Karar
**Kaynak:**
- Ürünün kullandığı ikonlar `crates/ng-render/icons/*.svg`'dedir ve `include_str!` ile gömülür. Şu an 32 ikon var (son eklenenler: goz-kapali, guc, goz-kapali'nın çizgisiz hali olan goz, palet, onay, sol, sag).
- Dışa aktarma `exportAsync({ format: 'SVG_STRING' })` ile yapılır. Biçim yalnızca düz `path` öğeleridir; `defs`, `clipPath` ve `mask` yoktur (test denetler).

**Renk:**
- SVG'deki `stroke="white"` bir yer tutucudur. Belge oluşturulmadan önce temanın rengi ve `stroke-opacity` ile değiştirilir.
- Belgeler (ikon, renk) başına yüzeyde önbelleğe alınır.
- Belgeler cihaza bağlıdır; cihaz kaybında yüzeyle birlikte atılır.

**Çizim:** `Painter::icon(Icon, RectDip, Color)` ikonu 20×20 ızgaradan dikdörtgene ölçekler.

**Desteklenmeyen sistem:** `ID2D1DeviceContext5` yoksa çizim `svg_unavailable` hatası verir. Hedef Windows 11 olduğu için beklenmez.

## Sonuçlar
- Yeni ikon gerektiğinde Figma bileşeni dışa aktarılır, `icons/`'a eklenir ve `Icon` listesine bir satır yazılır.
- `cargo test -p ng-render -- --ignored` bütün ikonların D2D'de çizildiğini doğrular.
