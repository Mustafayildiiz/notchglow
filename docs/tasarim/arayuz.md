# Arayüz tasarım kaynağı

Arayüzün görünümü ve davranışı için tek geçerli kaynak bu dosyadır. Burada yazmayan bir şey için Figma'ya bak. Figma'da da yoksa uydurma, kullanıcıya sor.

## 1. Geçerli tasarım: v2 (karar 2026-11-30, kullanıcı)

- **Biçim kaynağı:** Figma sayfası "Tasarım v2 (2026-11-30)", düğüm `231:2`.
  - Dosya: https://www.figma.com/design/eRwVevpPYdMpgEi7iVfiBt
  - Kapalı, hover, açık medya, sözler ve kısa genişlemeler.
- **Diğer modüller ve ekranlar** sayfa 02–12'de kalır: pomodoro, raf, sistem, hava, taskbar, ayarlar, ilk açılış.
  - Düzenleri değişmez.
  - Yalnızca biçimleri v2 ile tutarlıdır: yazı tipi, renk, köşe ve şekil değişkenleri ortak.
- **Ölçek 1:1.** Figma'daki ölçüler doğrudan DIP'tir; çarpan yok.
  - Eski "Yeni Sayfa Arayüz Düzenleri" (`216:2`, ×1,6) ve ×2 kararları geçersiz.
- **Esinlenme:** iPhone Dynamic Island, NotchNook, Alcove, boring.notch, DynamicWin. Kullanıcı örneği: üste bağlı notch, albüm renkli zemin, solda dalga, ortada saat, sağda kapak.

## 2. Biçim dili

- **Yazı tipi:** Inter (OFL), uygulamaya gömülü. Figma `Tip/*` stilleri Inter'dir.

  | Kullanım | Kesim | Boyut |
  |---|---|---|
  | Etiket | Medium | 11 |
  | Yardımcı | Regular | 12 |
  | Gövde | Regular | 13 |
  | Gövde vurgulu, başlık, büyük yazılar | Semi Bold | 13, 15, 20, 28, 44 |

  - 13 ve üstünde harf aralığı −%1.
  - M PLUS Rounded 1c kaldırıldı.
- **Renk (Liquid Glass Koyu, varsayılan):**
  - Gövde siyah (%92).
  - Medya çalarken zemin albüm renginin koyu bir tonu (X-01; parıltının yerini alır, `[media] glow` bunu açıp kapatır).
  - Yazı beyaz: birincil %100, ikincil %60, soluk %35. İz %20.
  - Kenar neredeyse görünmez (%6), metin perdesi yok.
  - Diğer temalar kendi paletlerini korur.
- **Şekil (`Şekil` değişkenleri):**

  | Durum | Boyut | Notch köşesi (üst/alt) | Yüzen Ada köşesi |
  |---|---|---|---|
  | Kapalı | 220×36 | 0/14 | 18 |
  | Hover | 236×40 | 0/16 | 20 |
  | Açık | 400 genişlik, yükseklik içeriğe göre | 0/28 | 28 |
  | Kısa genişleme | 40 yükseklik, en az 240 genişlik | 0/16 | 20 |

  - Notch üste yapışık, iki yanında 8'lik iç bükey "kulak" var. Yüzen ada üstten 8 aşağıda.
  - İç boşluk 16 (`shape/pad-x`).
- **Az kutu ve çerçeve:**
  - Medya düğmelerinin arka planı yok; yalnızca ikon.
  - İlerleme çubuğu 4 px.
  - Sekmeler küçük ikonlardır: etkin olan beyaz, diğerleri %38.

### Temalar (karar 2026-11-30)

Her tema v2 düzenini ve yazısını kullanır, kendi rengini korur. Figma: v2 sayfasında "Temalar — v2" bölümü (5 tema × Koyu/Açık).

| Tema | Koyu | Açık |
|---|---|---|
| Liquid Glass (varsayılan) | siyah cam %92 | beyaz cam %55 |
| Material You | tonal mor yüzey, mor vurgu | açık tonal yüzey |
| Buzlu Cam | buzlu gri cam (#1E1E24 %72) + gren | buzlu açık cam |
| Düz | opak siyah | opak beyaz |
| Yüksek Kontrast | siyah, beyaz kenar, camgöbeği vurgu | beyaz, siyah kenar |

- **Albüm tonu** (`color/album-tint`): her tema ve tonun kendi değeri var. Kodda albüm renginden hesaplanır: koyu tonda açıklık 0,13, açık tonda 0,93.
  - Bu ton, temanın yüzey rengine `fx/album-tint-strength` oranında karışır: Liquid Glass %85, Material You %55, Buzlu Cam %50, Düz %35, Yüksek Kontrast %0 (ton yok). Böylece temalar müzik çalarken de birbirinden ayrışır (kullanıcı kararı 2026-11-30).

## 3. Medya durumları (v2 düğümleri)

- **Kapalı:** solda dalga 18×14 (x14), ortada saat (Semi Bold 13), sağda kapak 22 (köşe 5, sağdan 14).
- **Hover:** ortada şarkı adı; kapak 24.
- **Açık medya** (400×196):
  - sekme ikonları y14
  - kapak 56 (köşe 12) x20 y44; şarkı adı Semi Bold 15 x90 y51; sanatçı Regular 13 %60 x90 y72; dalga sağ üstte
  - süreler Medium 11 %50 y116; iz x60 y122, 280×4
  - kontroller y147–150: önceki 24, oynat/duraklat 30, sonraki 24, ortalı
  - solda söz düğmesi, sağda oynatıcı adı (11, %40)
- **Sözler** (400×236):
  - küçük kapak 36 ve başlık
  - satırlar: etkin Semi Bold 18 beyaz, komşular Medium 14 %32, uzak satır %16
  - ilerleme y198, "LRCLIB" 9 %25

## 4. Kısa genişleme (anlık olay)

- **Yalnızca olay anında görünür.** Haptan açılır, kısa süre durur (Figma 09: 2 s), sonra kendiliğinden kapanır. Sürekli durum göstermez.
- **Az yazı:** solda ikon, sağda en fazla kısa bir değer. Mümkünse yalnızca ikon.

| Olay | Görünüm (v2) |
|---|---|
| Şarj başladı | yeşil şimşek + "%82". Tam dolma bilgisi yok. |
| Ekran bağlandı | yalnızca ekran ikonu, kapalı boyutta. Ekran bilgisi yok. |
| Kablosuz kulaklık bağlandı | kulaklık ikonu + cihaz adı. "Bağlandı" yazısı yok. |
| Kulaklık bağlantısı kesildi | yalnızca kırmızı, üstü çizili kulaklık ikonu. |
| Metin mesajı | 340×58: uygulama simgesi; uygulama adı (12, %55) ve altında mesaj (13). "Sohbet/Posta" değil, uygulamanın adı. |
| Mobil etkin nokta | yalnızca biri bağlandığında: mavi ikon + bağlanan cihazın adı. Etkin nokta adı yok. |
| Ekran görüntüsü alındı | ikon + küçük önizleme. Görüntü boyutu yok. |

## 5. Hareket (kullanıcı şartı 2026-11-30)

- **Kesintisiz açılış:** notch ilk tıklamadan (ya da hover beklemesinden) itibaren tek bir yayla açık hale büyür. Bugünkü "gidip gelerek büyüme" kalkar:
  - Hover'da kısa büyüyüp sonra yeniden hedeflenen iki aşamalı hareket olmaz.
  - Açılış sırasında içerik sönüp yeniden belirmez; gövde ve içerik aynı yayla birlikte büyür.
  - Yay hedefi hareket sürerken değişirse, hareket bulunduğu konum ve hızdan devam eder; başa sarmaz, sıçramaz.
- Kapanış da aynı ilkeyle, tek yayla olur.
- Kullanım sırasında (sekme değiştirme, söz görünümüne geçiş, seçici) panel yüksekliği değişirse de geçiş kesintisizdir.

## 6. Kararlar

- **Açık panel tıklamayla kapanmaz** (2026-11-30, kullanıcı: yanlışlıkla çok kapanıyordu). Panel fare çıkınca 300 ms sonra, kısayolla (Win + Alt + N) ya da tam ekranda gizlenince kapanır. Figma 09'daki "açıkta tıklama → kapalı" akışı geçersiz.

- **Kapalı ada içeriği** ayardan seçilir: saat, tarih ya da pil; varsayılan saat. Medya çalarken solda dalga, sağda kapak eklenir.
- **Tab çubuğu:** dokuz modülün ikonu çizilir. Henüz olmayan modüller soluk ve tıklanamaz.
- **Süzülen söz penceresi** v2 biçimiyle yazılacak (sözler dalı, dilim 7).

## 7. Çalışma yöntemi (agent için)

1. Bir seferde tek durum yapılır.
2. Her durumdan sonra `tools/gorsel/karsilastir.ps1` ile görüntü alınır ve Figma'yla yan yana gösterilir.
3. Kullanıcı onaylamadan sonraki duruma geçilmez.
4. Ölçüler kodda uydurulmaz. Önce Figma değişkenleri değişir, sonra `cargo run -p ng-tokens` çalıştırılır.
5. **Eksik durumlar (kullanıcı kararı 2026-11-30):** Figma'da her tema ve tonda her durum çizili değil. Eksik bir ekranla karşılaşınca agent bunu fark eder ve o ekranı ilgili temaya uygun biçimde kendisi türetir. Kaynakları:
   - aynı durumun başka temadaki çizimi
   - temanın değişkenleri: renk, ton, albüm tonu
   - v2 biçim dili

   Türetilen ekran karşılaştırma görüntüsünde "türetildi" diye belirtilir. Bu durumda kullanıcıya ayrıca sormak gerekmez.

Yeni bir belirsizlik çıkarsa buraya "Açık soru" olarak ekle ve kullanıcıya sor.
