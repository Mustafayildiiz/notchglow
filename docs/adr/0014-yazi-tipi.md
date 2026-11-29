# ADR 0014: Arayüz yazı tipi M PLUS Rounded 1c, exe'ye gömülü

- **Tarih:** 2026-11-29
- **Durum:** Kabul edildi
- **İlgili:** V-01, V-03, NF-02; Figma metin stilleri `Tip/*`

## Bağlam
Faz 1'de metinler Segoe UI Variable ile çiziliyordu; Figma'da ise Inter kullanılıyordu. Kullanıcı elle denemede (2026-11-29) yazı tipini beğenmedi, özellikle şarkı sözlerinde. Kullanıcının önerisi M PLUS Rounded 1c'ydi (Figma'da "Rounded Mplus 1c"). Bu yazı tipinin bütün arayüzde kullanılmasına karar verildi.

**Yazı tipinin özellikleri:**
- **Lisans:** SIL Open Font License 1.1; `fsType 0`, yani gömülebilir.
- **Türkçe:** bütün harfler var (ğ ş ı İ ç ö ü). Yalnızca ₺ yok.
- **Boyut:** tam dosya ağırlık başına ~3,5 MB, çünkü Japonca glifler de içinde.

## Seçenekler
1. **Alt kümesi alınmış dosyaları exe'ye gömmek, DirectWrite'ın bellekteki yükleyicisiyle kullanmak (seçilen).**
   - Kurulum ve sistem yazı tipi yüklemesi gerekmez; taşınabilir tek exe kuralı korunur.
2. Sistem yazı tiplerine yüklemek. Yönetici izni ya da kullanıcı yazı tipi klasörü gerekir; taşınabilirlik bozulur.
3. Tam dosyaları gömmek. Exe'ye ~10 MB eklenir; bellek de artar.

## Karar
**Dosyalar:**
- Regular (400), Medium (500) ve Bold (700) kullanılır.
- Latin, Latin-1, Latin Extended-A ve genel noktalamadan oluşan alt küme alınır; ağırlık başına ~70 KB.
- Dosyalar `crates/ng-render/fonts/` altındadır, `OFL.txt` ve yeniden üretme komutuyla birlikte.

**Yükleme:**
- `IDWriteFactory5::CreateInMemoryFontFileLoader` + `IDWriteFontSetBuilder1::AddFontFile` → `CreateFontCollectionFromFontSet`.
- Hepsi belgelenmiş API'lerdir (Windows 10 1703+).
- Koleksiyon `Gpu` ile kurulur; `Fonts` bırakılınca yükleyicinin kaydı silinir.

**Ağırlık eşlemesi:** 600 (Semi Bold) isteği DirectWrite'ın eşlemesiyle Bold'a düşer. Figma'daki Semi Bold stiller de Bold yapıldı.

**Eksik karakterler:** alt kümede olmayan karakterleri (ör. Japonca ya da Kiril şarkı adları) DirectWrite sistem yedeğiyle çizer.

**Yedek:** koleksiyon kurulamazsa Segoe UI Variable kullanılır ve log'a `font_fallback` yazılır.

**Figma:** sekiz `Tip/*` metin stili Rounded Mplus 1c'ye çevrildi; metinlerin hepsi bu stillere bağlı.

## Sonuçlar
- Exe ~210 KB büyür. DirectWrite yazı tipi verisini kopyaladığı için bellek de benzer miktarda artar; NF-02 yeniden ölçülür.
- Yazı tipi dosyaları OFL'ye, deponun geri kalanı MIT'ye tabidir. README'nin lisans bölümünde belirtildi.
- SRS önerisi: V-01/V-03'e "arayüz yazı tipi M PLUS Rounded 1c" notu.
