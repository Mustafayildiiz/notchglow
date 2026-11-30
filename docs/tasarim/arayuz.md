# Arayüz tasarım kaynağı

Arayüzün ölçüleri ve davranışı için tek geçerli kaynak bu dosyadır. Burada yazmayan bir şey için Figma'ya bak. Figma'da da yoksa uydurma, kullanıcıya sor.

## 1. Geçerli tasarım

- **Figma sayfası:** "Yeni Sayfa Arayüz Düzenleri", düğüm `216:2`.
  - Dosya: https://www.figma.com/design/eRwVevpPYdMpgEi7iVfiBt
- **Ölçek ×1,6** (karar: 2026-11-30, kullanıcı).
  - Bu sayfadaki masaüstü çerçeveleri 960×540. Kullanıcının ekranı 1536×960 DIP (1920×1200, %125).
  - Taslaktaki oranın ekranda aynen görünmesi için Figma'da okunan her ölçü **1,6 ile çarpılarak** DIP'e çevrilir: konum, boyut, köşe yarıçapı, yazı boyutu, ses dalgası çubukları.
  - Sonuç en yakın tam sayıya yuvarlanır.
  - Kullanıcı ileride çerçeveleri 1536×960'a büyütürse çarpan 1 olur. O zaman bu bölüm güncellenir.
- **Eski sayfalar arşivdir:** 02 kapalı, 04 açık panel, 08 medya yok, sözler sayfaları, süzülen pencere.
  - Ölçüleri artık geçerli değil: 190×38, 206×42, 420×168, 420×224, 420×368.
  - Yalnızca yeni sayfada çizilmemiş bir durum için yön verirler (bölüm 5'e bak). Ölçüleri yine de kopyalanmaz.

## 2. Ölçüler (DIP, ×1,6 uygulanmış)

### Kapalı ada

Tüm kapalı durumlarda gövde **224×42**, köşe **11**, üstten **16** aşağıda.

**Görünüm** (Figma `218:5340`):
- Dolgu: `rgba(6,4,16,0.6)`.
- Kenar: 1 px `rgba(18,20,26,0.55)`.
- Yazı: M PLUS Rounded 1c ExtraBold, 16 px, beyaz, ortalı.

| Durum | Figma | İçerik |
|---|---|---|
| Boşta, saat | `216:295` / `218:5014` | ortada saat, örn. "20:14" |
| Boşta, tarih | `218:4859` | ortada tarih, örn. "Pzt, 30 Kas" |
| Boşta, pil | `218:5014` | "%82" + pil ikonu 38×19, birlikte ortada |
| Boşta, boş hap | `218:5177` | içerik yok |
| Medya çalıyor | `218:5334` | kapak 30 (x13, dikeyde ortalı, köşe 8); altında aynı kapaktan 34'lük bulanık gölge (%25, blur 3); ortada şarkı adı; ses dalgası 48×22 (x163 y11) |
| Medya + saat | `218:5506` | kapak ve dalga aynı, ortada şarkı adı yerine saat |
| Notch (yarım ada) şekli | `218:465` | üste yapışık gövde 237×42 |

### Açık panel, medya

Panel **384×192**, üstten **16** aşağıda. Figma'da düğüm `218:6161`.

| Öğe | Konum ve boyut |
|---|---|
| Üst sekme çubuğu | x35 y11, 323×24 |
| Oynatıcı göstergesi | x14 y58, 14×40, dikey (bölüm 5) |
| Kapak | 61×61, x32 y48, köşe 16 |
| Şarkı adı | x98 y64; ExtraBold 16 px, beyaz |
| Sanatçı – albüm | x98 y82; Medium 13 px, beyaz %30 |
| Ses dalgası | 48×35, x318 y59 |
| Geçen süre | x13 y110; Medium 18 px, `color/text-secondary` |
| İlerleme çubuğu | x70 y110, 242×32 satırında |
| Toplam süre | x328 y110 |
| Kontrol çubuğu | x18 y138, 350×43 (önceki, oynat/duraklat, sonraki, söz düğmesi; oynatıcı çipi yok) |

Yazı boyutlarında Figma değerleri ×1,6 alındı: 10 → 16, 8 → 13, 11 → 18.

### Kodlama notları

- Yazı tipi: M PLUS Rounded 1c (ADR 0014). Boyutlar Figma'dan ×1,6.
- Ölçüler kodda sabit yazılmaz:
  - Önce Figma'daki Ölçü/Şekil değişkenleri bu değerlere güncellenir (`shape/closed-*`, `shape/hover-*`, `shape/open-*`, `shape/short-*`).
  - Sonra `cargo run -p ng-tokens` ile token'lar yeniden üretilir.
  - Figma değişkenleri değişmeden kodda sayı uydurma.

## 3. Kısa genişleme (anlık olay)

- **Yalnızca olay anında görünür.** Haptan açılır, kısa bir süre durur (Figma 09: 2 s), sonra kendiliğinden kapanır.
- Sürekli durum göstermez. Olay olmadan kısa genişleme yoktur.
- **Az yazı.** Her olayda en fazla bir ikon ve bir kısa metin bulunur. Mümkünse yalnızca ikon kullanılır.

| Olay | Gösterilir mi | Görünüm |
|---|---|---|
| Şarj başladı | evet | şarj ikonu + yüzde. **Tam dolma bilgisi / süresi yok.** |
| Ekran bağlandı | evet | yalnızca ekran ikonu. **Ekran bilgisi (çözünürlük, ad, Hz) yok.** |
| Kablosuz kulaklık bağlandı | evet | kulaklık ikonu + cihaz adı. **"Bağlandı" yazısı yok.** |
| Kablosuz kulaklık bağlantısı kesildi | evet | kesik/üstü çizili kulaklık ikonu. **"Bağlantı kesildi" yazısı yok.** |
| Metin mesajı | evet | **uygulama adı** (WhatsApp, Outlook…; "Sohbet"/"Posta" değil) + mesaj içeriği. İkisi arasında belirgin boşluk var; şu anki aralık fazla dar. |
| Mobil etkin nokta | **yalnızca biri bağlandığında** | etkin nokta ikonu. **Etkin nokta adı yok.** |
| Ekran görüntüsü alındı | evet | küçük önizleme / ikon. **Görüntü boyutu yok.** |


## 4. Çalışma yöntemi (agent için)

1. Bir seferde **tek durum** yapılır: önce kapalı, sonra hover, sonra açık medya, sonra kısa genişlemeler.
2. Her durumdan sonra `tools/gorsel/karsilastir.ps1` ile ekran görüntüsü alınır ve Figma'daki karşılığıyla yan yana gösterilir.
3. **Kullanıcı onaylamadan sonraki duruma geçilmez.**
4. Figma'dan okurken önce `get_metadata` ile düğüm ve ölçüler alınır, sonra `get_design_context` ile renk, yarıçap ve yazı stili alınır. Hepsi ×1,6 uygulanarak kullanılır.

## 5. Kararlar (2026-11-30, kullanıcı)

- **Hover:** gövde kapalı halden biraz büyür ve **237×45** olur. Üst boşluk değişmez.
- **Kapalı ada içeriği:** saat, tarih ya da pil **ayardan seçilir**, varsayılan saattir.
  - Medya çalarken medya görünümü öndedir. Ayarda saat seçiliyse "medya + saat" düzeni kullanılır.
- **Kısa genişleme boyutu:** yana ve biraz aşağı uzar, ölçüsü yaklaşık **320×58**.
  - İki satırlık içerik (örn. uygulama adı + mesaj) buna sığar.
  - Tek satırlık olaylar da aynı yüksekliği kullanır ve dikeyde ortalanır.
- **Artık katmanlar:** açık paneldeki "İz" ve "Dolgu" katmanları ile yinelenen çerçeve `218:6294` artıktır ve yok sayılır. Geçerli panel `218:6161`'dir.
- **Oynatıcı değiştirici = sol gösterge** (`218:6285`, "Masaüstü göstergesi"):
  - Alttaki oynatıcı çipi/seçicisi kaldırılır. Yerine kapağın solundaki küçük dikey gösterge kullanılır, çünkü daha kompakt.
  - Her medya oturumu bir işarettir. Etkin oturum uzun çubuk, diğerleri noktadır.
  - Bir işarete tıklayınca o oynatıcıya geçilir. Tek oturum varken gösterge gizlenir.
  - Görünüşü agent düzenleyebilir, ama bu mantık korunur. Uygulanan tasarım kullanıcıya gösterilir.
- **Eksik paneller** (medya yok, sözler, gerekirse oynatıcı listesi): agent bunları yeni stile uyarlar.
  - Genişlik 384, yazı ve köşe dili `218:6161` ile aynı olur.
  - Önerilen tasarım kodlanmadan önce kullanıcıya gösterilir. Eski 420'lik ölçüler kopyalanmaz.
- **Kulaklık bağlandı:** ikon ve cihaz adı gösterilir (örn. "AirPods Pro"). "Bağlandı" yazısı yoktur.

Yeni bir belirsizlik çıkarsa buraya "Açık soru" olarak ekle ve kullanıcıya sor.
