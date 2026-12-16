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
  - Gövde siyah %70, arkasında gerçek masaüstü bulanıklığı (2026-12-04, kullanıcı: Apple Music'in bulanıklığı gibi; önce %92 idi ve opak görünüyordu).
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

  - Notch üste yapışık, iki yanında 8'lik iç bükey "kulak" var (Yüksek Kontrast'ta gövdenin kenar çizgisi kulak yayıyla üst kenara döner). Yüzen ada üstten 8 aşağıda.
  - İç boşluk 16 (`shape/pad-x`).
- **Az kutu ve çerçeve:**
  - Medya düğmelerinin arka planı yok; yalnızca ikon.
  - İlerleme çubuğu 4 px.
  - Sekmeler küçük ikonlardır: seçili olan birincil yazı renginde, diğerleri `text-secondary`in %74'ü (Figma: ikon opaklığı 0,6).

### Temalar (karar 2026-11-30)

Her tema v2 düzenini ve yazısını kullanır, kendi rengini korur. Figma: v2 sayfasında "Temalar — v2" bölümü (5 tema × Koyu/Açık).

| Tema | Koyu | Açık |
|---|---|---|
| Liquid Glass (varsayılan) | siyah cam %70 | beyaz cam %40 |
| Material You | tonal mor yüzey, mor vurgu | açık tonal yüzey |
| Buzlu Cam | buzlu gri cam (#1E1E24 %72) + gren | buzlu açık cam |
| Düz | opak siyah | opak beyaz |
| Yüksek Kontrast | siyah, beyaz kenar, camgöbeği vurgu | beyaz, siyah kenar |

- **Albüm tonu** (`color/album-tint`): her tema ve tonun kendi değeri var. Kodda albüm renginden hesaplanır: koyu tonda açıklık 0,13, açık tonda 0,93.
  - Bu ton, temanın yüzey rengine `fx/album-tint-strength` oranında karışır: Liquid Glass %85, Material You %55, Buzlu Cam %50, Düz %35, Yüksek Kontrast %0 (ton yok). Böylece temalar müzik çalarken de birbirinden ayrışır (kullanıcı kararı 2026-11-30).
  - Saydamlığı Liquid Glass'ta %72 (koyu) ve %45 (açık), Buzlu Cam'da %74 ve %80; notch, süzülen pencere ve ses çubuğu aynı gövdeyi kullanır. Windows'un saydamlık efektleri kapalıysa hepsi opaktır.

## 3. Medya durumları

- **Kapalı** (v2 ana tasarım, kodda böyle): solda dalga 18×14 (x14), ortada saat (Semi Bold 13), sağda kapak 22 (köşe ~5, sağdan 14). Hover 236×40: ortada şarkı adı, kapak 24.
- **Açık medya, sözler, söz bulunamadı, servis hatası:** düzen Figma 04 ekranlarıdır (`44:666`, `44:1286`, `44:1409`, `70:811`), 400 genişliğe uyarlanmış ve v2 biçiminde. Bunların v2 sayfasındaki notch'a bağlı kopyaları "04 · Açık paneller (v2)" bölümünde. Kod bu düzeni izler (`crates/ng-notch/src/panel.rs`); 2026-11-30 karşılaştırmasında 5 tema × 2 tonda fark yok.
  - Açık medya 400×230 (Figma 224 + ses düğmesi): dokuz sekme ikonu (seçili birincil renk, hapsız), kapak 64, başlık ve "sanatçı · oynatıcı", dalga sağda, düz ilerleme ve süreler, oynatıcı seçici (harf kutusu + ok), ortada önceki / oynat-duraklat / sonraki (arka plansız), sağda söz düğmesi.
  - Sözler 400×342: küçük kapak, "Pencereye al", beş satır (etkin kalın), "Sözler: LRCLIB", ilerleme ve kontroller.
- **v2 ana tasarımdaki açık medya/sözler** (`232:53`, `232:107`; kapak 56, sağda oynatıcı adı, seçicisiz) yalnızca biçim referansıdır; düzen olarak uygulanmadı. Düzen değişikliği istenirse önce Figma 04 güncellenir.

### Sözlerin hareketi (kullanıcı 2026-12-02)

- Satırlar yerinden yenisine kayar (240 ms); notch ve süzülen pencere aynı kuralı kullanır.
- Fare tekerleği sözlerde gezdirir (bir çentik iki satır). Görünüm gezilen yerde kalır; senkron sözlerde "Senkronize et" düğmesi çalan satıra döndürür (kullanıcı 2026-12-05; önceki 4 sn'lik kendiliğinden dönüş kaldırıldı).
- Senkron sözlerde satıra tıklamak şarkıyı o satıra sarar (kullanıcı 2026-12-05); notch ve süzülen pencerede aynı. Tıklanan satır ortaya gelir ve oynatıcı oraya sarınca görünüm çalan satırı izler (sarma 4 sn içinde bildirilmezse yine izlemeye dönülür). Düz metinde ve sarmaya izin vermeyen oynatıcıda tıklama bir şey yapmaz. Görünüm değişmez; üstüne gelme vurgusu çizilmedi.
- Gezerken çalan satır nerede görünüyorsa orada vurgulu kalır.
- **"Senkronize et" düğmesi** (Figma `295:31911`, kullanıcı onayı 2026-12-05 "biraz şeffaf olsun, senkronken gözükmesin"): 96×24, köşe 10, vurgu dolgusu %70 (Yüksek Kontrast ve Material You'da tam; yazı karşıtlığı ≥ 4,5:1, kullanıcı kararı 2026-12-05), 11 Semi Bold `color/on-accent` yazı. Yalnızca senkron sözlerde, görünüm çalan satırdan ayrıyken; alttaki satırın yerinde, ortalı. İleri gezilen satır çalmaya başlayınca kendiliğinden kaybolur. Panel kapanınca ya da şarkı değişince gezme bırakılır.
  - Agent türetti: süzülen pencere yalnızca etkin satıra yer bırakacak kadar küçükse düğme kaynak yazısının yerinde; taslakta olmayan temalar aynı kuralla.

### Medya ses çubuğu (M-02, kullanıcı tasarımı `268:32503`, 2026-12-04)

- Figma: v2 sayfasında "Medya ses çubuğu — v2" bölümü (`273:30685`).
- **Ses düğmesi:** açık medya, söz ekranları ve süzülen pencerenin altında ortalı, 93×14: solda küçük hoparlör, yanında o anki sesi gösteren ince çizgi. Sessizken hoparlör çarpılı, çizgi boş. Üstüne gelince ya da çubuk açıkken belirginleşir.
  - İlk hali düz çizgiydi; sesle ilgili olduğu anlaşılmıyordu (kullanıcı 2026-12-04).
  - Yer açmak için açık paneller 6 uzadı: medya 230, sözler 342, söz bulunamadı ve hata 272, seçici en çok 374. Süzülen pencerenin boyu değişmedi; ilerleme ile kontrollerin arası 12 → 4.
- **Çubuk:** 360×36, köşe 18, panelin 9 altında ayrı parça; gövdesi panelle aynı. Solda hoparlör (tıklayınca sessiz), ortada ses izi, sağda yüzde. Dar söz penceresinde pencere kadar geniş; ekranın altında yer yoksa üstte.
- **Açılış:** ses düğmesine tıkla ya da 0,4 sn bekle; düğmeden büyür. **Kapanış:** tekrar tıkla ya da fare çekildikten 1,5 sn sonra. Fare çubuktayken panel açık kalır; panel kapanınca çubuk da kapanır, pencere taşınınca kapanır.
- **Ayar:** tıkla, sürükle ya da tekerlek (çentik başına %5; düğmenin üstünde de). Yalnızca o oynatıcının sesi değişir (Windows ses karıştırıcısı); tarayıcıda bütün sekmeler birlikte değişir.
- Oynatıcının ses oturumu yoksa çubuk soluktur ve yüzde yerine "–" yazar.

### Süzülen söz penceresi (M-07, v2 2026-11-30)

- Figma bileşeni `89:29795`; v2 sayfasında "Süzülen söz penceresi — v2 (5 tema × 2 ton)" bölümü (durum ekranları türetildi).
- 380×296 varsayılan, en az 300×200, köşe 14; her zaman üstte, taşınır (başlık) ve sağ alttan boyutlanır; konum ve boyut hatırlanır.
- Başlık: tutamaç, kapak 22, şarkı adı ve sanatçı, "Notch'a geri dön" ve "Kapat" (ikisi de arka plansız).
- Gövde medya çalarken `color/album-tint`; satırlar (etkin büyük ve kalın), "Sözler: LRCLIB" ilerlemenin üstünde ortalı, ilerleme ve süreler, ortada önceki / oynat-duraklat / sonraki.
- Durumlar: söz bulunamadı (başlık + kaynak yazısı, kontroller duruyor); çalan yok (şarkı bilgisi, ilerleme ve kontroller gizli, gövde temanın yüzey rengi, ortada "Şu an çalan bir şey yok").

### Tepsi simgesi ve menüsü (T-24, 2026-12-04)

- Figma: menü v2 sayfasında `250:132408`, 5 tema × 2 ton `149:27815`; simge `149:27230` (koyu görev çubuğu) ve `149:27289` (açık).
- **Simge:** tek renk piksel ateş böceği; koyu görev çubuğunda beyaz, açıkta #1A1A1A, kanatlar %50.
- **Notch gizliyken (kullanıcı seçimi 2026-12-04, Figma `288:215061` A "Işığı sönük"):** kuyruk %25 opaklıkta, gövde ve kanatlar aynı. Yalnızca kullanıcının gizlemesinde; tam ekran gibi kendiliğinden saklanmada simge değişmez.
- **Sol tık ve sağ tık:** menüyü açar (kullanıcı isteği 2026-12-04). Gizleme ve gösterme menüden yapılır.
- **Menü:** 260 geniş, köşe `radius/card`, gövdesi temanın yüzeyi. Başlıkta logo, ad ve sürüm; satırlar 34.
  - Yalnızca çalışan maddeler gösterilir: "Notch'u gizle" / "Notch'u göster", "Görünüm", "Odak modu", güncelleme satırı ve "Çıkış". "Ayarlar" satırı (S-01) ayarlar penceresini açar; Figma'daki "NotchGlow taskbar'ını aç" özelliği yazılınca eklenir. "Ayarlar" satırı odak ve güncelleme satırlarının altında, ayırıcının üstünde (ikon `genel`); ana sayfa 260×248 (güncelleme satırıyla 284). Yeri kullanıcı onayı 2026-12-06 (Figma'da çizili değildi, kodda türetildi).
  - Türetildi (Figma'da çizili değil): üstüne gelme zemini (birincil renk %6) ve "Notch'u göster" ikonu (çizgisiz göz).
- **Görünüm (kullanıcı onayı 2026-12-04, Figma `286:31126` ve `291:31209`):** gizle/göster satırının altında "Görünüm" satırı; sağda seçili temanın adı (11, ikincil renk) ve ileri oku (%60). Ana sayfa 260×212.
  - Görünüm sayfası 260×381: geri satırı ("Görünüm", yarı kalın), beş tema, ayırıcı, "Koyu" ve "Açık", ayırıcı, "Yüzen ada" ve "Notch". Seçili olanın solunda onay işareti; diğerlerinin yazısı aynı hizada.
  - Seçim hemen uygulanır ve kaydedilir; menü açık kalır ve yeni temanın görünümünü alır. 5 tema × 2 ton temanın değişkenlerinden türetildi (taslakta yalnızca Liquid Glass koyu çizili).

### Güncelleme (S-09; kullanıcı onayı 2026-12-04, Figma `293:31294` ve `250:137810`/`250:137811`)

- **Menü satırı:** "Görünüm"ün altında, ikon `yenile`; ana sayfa "Odak modu" satırının da altında, 260×248 (güncelleme özelliği olmayan derlemede 212).

| Durum | Yazı | Sağda | Tıklama |
|---|---|---|---|
| Henüz denetlenmedi | Güncellemeleri denetle | | denetler |
| Denetleniyor | Denetleniyor… (%60 opaklık) | | yok |
| Güncel | Güncellemeleri denetle | Güncel | yeniden denetler |
| Yeni sürüm | Yeni sürüm | sürüm numarası | indirir |
| İndiriliyor | İndiriliyor… (%60) | %40 | yok |
| Hazır | Yeniden başlat ve güncelle (ikon vurgu renginde) | 6×6 vurgu noktası (üstten 14) | yeniden başlatır |
| Hata | Denetlenemedi | Yeniden dene | yeniden denetler |

- Sağdaki değer 11, ikincil renk. Menü denetim ve indirme sırasında açık kalır.
- **"Hazır" bildirimi:** kısa genişleme, yükseklik 40, genişlik yazıya göre (kısa sürümde 311): logo 16 (x 14, y 12), ileti 13 yarı kalın (x 40, y 11), 10 boşluk, düğme "Yeniden başlat" (yükseklik 28, y 6, iç boşluk 12, köşe 10, vurgu dolgulu), sağda 8.
- 6 s kalır; üstüne gelince bekler ve panele açılmaz. Düğme dışına tıklama paneli açar. Sürüm başına bir kez.
- Yalnızca Liquid Glass koyu çizili; diğer tema ve tonlar temanın değişkenlerinden türetildi. Üstüne gelme zemini ve İngilizce metinler de türetildi.

### Pomodoro (P-01..P-04; kullanıcı onayı 2026-12-05, Figma bölümü `303:32033`)

- **Sekme:** ikinci sekme (zamanlayıcı). Gösterilen modülün sekmesi birincil renkte. Sekme tıklaması paneli değiştirir; panel kapanınca seçim unutulur ve kapalı notch öncelik sırasına döner.
- **Süre ayarı** (400×288): başlık ikon 16 + "Yeni seans" (12, ikincil; y 56). Satırlar 32 (y 84 / 128 / 172): ad 13; sağda eksi 32, değer 56×28 (13 yarı kalın), artı 32 (x 252). Boş süre "— dk" ikincil renkte; odak değeri vurgu renginde. Rozetler 15 / 25 / 45 / 50 dk (y 216, yükseklik 16, 11) yalnızca odak süresini doldurur; seçili olan vurgu dolgulu. "Başlat" (y 244, sağa dayalı) iki süre girilmeden kapalıdır (%40). Seans sayısı 4 gelir. Sınırlar: odak 1–180, mola 1–60, seans 1–12; eksi ve artı birer dakika / seans.
- **Seans** (400×224): başlık "Odak seansı 2/4" ya da "Mola · 2/4 bitti", sağda "Sonraki: mola 5 dk" / "Sonraki: odak 25 dk" / "Son seans". Sayaç 44 yarı kalın (y 84), sağda seans noktaları 10×10, adım 16 (y 103): biten dolu, süren %50, bekleyen iz renginde. İlerleme 360×4 (y 152). Düğmeler (y 178): "Duraklat" / "Devam et" (birincil), "Sıfırla" (ikincil), atla (ikon düğmesi 32).
  - Molada ikon, sayaç, noktalar ve ilerleme `color/success`. Duraklatılınca başlığa "· duraklatıldı" eklenir; sayaç ve ilerleme ek soluklaştırma olmadan `color/text-secondary`.
  - "Odak modu" düğmesi: bölüm "Odak modu".
- **Önceki seans sorusu** (400×204): kart 360×132 (y 56, köşe 14), ikon 20, başlık 15 yarı kalın, iki satır açıklama 13; sağda "İptal et" ve "Devam et". Süresi dolmuşsa "Önceki seansın süresi dolmuş" ve "Molaya geç" / "Odağa geç"; son odaksa yalnızca "Tamam". Soru cevaplanana kadar süre durur.
- **Kapalı ve hover** (220×36 / 236×40): ikon 16 (x 16), "Odak" / "Mola" / "Duraklatıldı" (12, ikincil; x 38), sağda "DD:SS" (13 yarı kalın, sağdan 16). Molada ikon ve süre `color/success`; duraklatılmışta duraklat ikonu ve ikincil süre. Başka bir öğe de varsa (ör. medya) Figma "Birden fazla modül": ikon ve vurgu renginde süre solda, iki nokta (5×5, adım 9) sağda. Bekleyen soru "Duraklatıldı" görünümündedir.
- **Bitiş** (kısa genişleme 240×40): ikon 20 (x 16), başlık 13 yarı kalın ve altında 12 (x 46), sağda "2/4". "Odak bitti / Mola başladı · 5 dk" (kahve, başarı), "Mola bitti / Odak başladı · 25 dk" (zamanlayıcı, birincil), "Seanslar bitti / 4 odak · toplam 100 dk" (onay, başarı; yalnızca kendiliğinden tamamlanan odaklar sayılır). Süre 2 s (bölüm 4).
- **Davranış (kullanıcı kararı 2026-12-05):** evre bitince sıradaki kendiliğinden başlar; son odaktan sonra mola, ayrıca uzun mola yoktur; "Sıfırla" bütün seansı bitirir ve süre ayarına döner; girişler uygulama kapanana kadar kalır. Uygulama kapalıyken süre durur; çökme ya da elektrik kesintisinde geçen süre sayılır.
- **Ses:** Windows ses şemasının bildirim sesi; `config.toml` `[pomodoro] sound = false` ile kapanır (ayar penceresi dilim 4). Bitişte kendiliğinden açılma `[notch] triggers.auto_open` ayarına uyar; ses ondan bağımsızdır.
- Figma'daki taslak ekranlar eksik durumlar için türetildi; kodda ayrıca türetilenler: hover hapı, düğmelerin üstüne gelme katmanı, süresi dolmuş sorunun "Odağa geç" ve "Tamam" biçimleri, İngilizce metinler ve diğer tema ile tonlar (temanın değişkenlerinden).

### Odak modu (F-01..F-06; kullanıcı onayı 2026-12-05, Figma bölümü `310:41641`)

- **Karartma:** aktif uygulamanın dışı `color/focus-scrim` ile kararır (koyu / açık: Liquid Glass %55 / %35, Material You %60 / %40, Buzlu cam %50 / %35, Düz %70 / %45, Yüksek kontrast %85 / %60). Saydamlık efektleri kapalıyken de yarı saydamdır. Görev çubuğu, notch ve "her zaman üstte" pencereler kararmaz.
- **Geçiş (F-04):** yeni etkin pencere hemen parlar, eskisi 240 ms'de kararır; açma ve kapama aynı sürede.
- **Hangi pencere:** iletişim kutusunda uygulamanın tamamı parlak. Başlat, arama, Alt+Tab, görev çubuğu ve bildirimlerde önceki pencere kalır. Masaüstü öne gelince ya da her şey küçültülünce karartma kalkar. Yönetici izinli aktif pencere (ör. Görev Yöneticisi) karartmadaki dikdörtgen delikten parlak görünür (ADR 0021).
- **Kapsam:** varsayılan etkin monitör; `[focus] scope = "all"` bütün monitörler.
- **Beyaz liste (F-03):** `config.toml` `[focus] allow` (ör. `["spotify", "code.exe"]`). Pencere taşınmaz; görünen kısmı karartılmaz.
- **Açma / kapama (F-06):** panel düğmesi, tepsi menüsü, Win + Alt + O (`[focus] hotkey`, boş = kapalı). Açılışta kapalıdır.
- **Pomodoro (F-05, `[focus] auto`, varsayılan açık):** odak evresi açar, mola kapatır, duraklatma değiştirmez; "Sıfırla" ve seans sonu yalnızca kendiliğinden açılanı kapatır; elle kapatılırsa sonraki odak evresi yine açar.
- **Panel düğmesi:** ikon `odak` 16 + yazı 13 yarı kalın, yükseklik 28. Kapalıyken hayalet "Odak modu", açıkken ikincil "Odak açık". Seansta sağa dayalı (y 178), süre ayarında sol altta (x 20, y 244). Önceki seans sorusunda yoktur.
- **Tepsi satırı:** "Görünüm"ün altında, ikon `odak`; sağda kapalıyken kısayol, açıkken "Açık" (11, ikincil).
- **Kısayol bildirimi:** yalnızca kısayoldan açıp kapatınca kısa genişleme 240×40: ikon 20 (x 16), "Odak modu açık" / "Odak modu kapalı" 13 yarı kalın (x 46). `[notch] triggers.auto_open` kapalıysa çıkmaz.
- Kapalı notch odak modunda değişmez.
- Türetildi: diğer tema ve tonlar, düğmenin üstüne gelme katmanı, İngilizce metinler.

### Ayarlar penceresi (S-01..S-05; kullanıcı onayı 2026-12-06, Figma taslak bölümü `319:35476`)

- **Pencere:** sabit 900×640 (çalışma alanına sığdırılır), taşınır, küçültülür, görev çubuğunda ve Alt+Tab'te; büyütme yok. Özel çerçeve: 40'lık başlık şeridi (sürükleme alanı) ve sağda küçült / kapat düğmeleri (46 geniş). Sol gezinme 260 geniş.
- **Renk (V-03):** pencere ve kartlar seçili temanın yüzeyidir (örnekler: 12A Liquid Glass, 13 Material You, 14 Yüksek kontrast); Mica yok. Diğer tema ve tonlar türetildi.
- **Sayfalar:** Genel, Görünüm, Notch, Medya, Odak ve Pomodoro, Gizlilik, Hakkında. Her `config.toml` alanının bir denetimi var. İzgara: satır 80 aralıklı, anahtar 20, açılır liste 180×32.
- **Tema kartı önizlemesi** seçili şekli izler (2026-12-06, kullanıcı isteği): notch üst kenara yapışık, yüzen ada üstten boşluklu; iki yandan 16 pay, köşelere dayanmaz.
- **Açılır liste** pencerenin üstünde açılan katmandır; iletişim kutuları (Sıfırla 400×168, uygulama seçici 400×372, 5 satır) arkayı kilitler. Güvenli düğme odakta açılır.
- **Uygulama seçimi (F-03):** metin kutusu yok; yalnızca açık penceresi olan uygulamalar listelenir.
- **Öncelik (N-09):** yukarı / aşağı düğmeleri ve klavye; yalnızca Etkileşim, Pomodoro, Medya. Figma'daki sürükleme tutamağı çizilmedi.
- **Kısayollar** salt okunur (düzenleme S-08). Beta kanalı satırı ön sürümde açık ve soluktur, açıklama gösterir.
- **Hakkında:** sürüm, güncelleme kartı (duruma göre Denetle / İndir / Yeniden başlat), "Neler yeni" (sürüm sayfası), lisanslar (exe'ye gömülü metin), "GitHub'da aç".
- **Klavye:** Tab / Shift+Tab, oklar, Enter / Boşluk, Esc (liste ya da kutuyu kapatır, pencereyi kapatmaz); odak halkası yalnızca klavyede görünür. UI Automation: her denetim ad ve desenle (Invoke, Toggle, ExpandCollapse, SelectionItem) görünür.
- Eski taslaktaki `win/*` açıklamaları geçersizdir; sahne kodu ve Figma taslağı esas alınır.

### Özelleştirme sayfası (V-06, V-07, S-02; kullanıcı onayı 2026-12-06, Figma `326:669`)
- Gezinmede Görünüm'ün altında "Özelleştirme". Bölümler: Renk (vurgu paleti 8 renk + "+" ile Windows renk seçici, Windows vurgusunu izle, yüzey opaklığı), Cam ve efekt (cam efekti anahtarı, gölge, kenar ışığı, gren, albüm tonu; **kenar ışığı** müzik çalarken notch'un arkasındaki albüm renkli yumuşak ışıktır: Material You, Buzlu cam ve Düz'de varsayılan açık, Liquid Glass ve Yüksek Kontrast'ta kapalı, açılınca %28. Şeklin kenarındaki beyaz gradyan çizgi kaldırıldı — kullanıcı isteği 2026-12-10), Boyut (notch boyutu, köşe yuvarlaklığı), Yazı ve hareket (yazı ölçeği %90/100/110/125, animasyon hızı, hareketi azalt, görünümü sıfırla), Temalarım.
- Boş alan temanın kendi değerini gösterir. Kaydırıcı: iz + tutamak + sağda yüzde; sürüklerken yalnızca pencere güncellenir, bırakınca yazılır. Ok tuşları 5'er adım.
- Temalarım kartı: önizleme kayıtlı şekli izler; sağ üstte sil; "Kaydet" kesik çizgili kutu otomatik ad verir ("Tema N"). "İçe aktar" / "Dışa aktar" `.notchtheme` dosyasıyla çalışır (dışa aktarılan, şimdiki görünümdür).

## 4. Kısa genişleme (anlık olay)

- **Yalnızca olay anında görünür.** Haptan açılır, kısa süre durur (Figma 09: 2 s), sonra kendiliğinden kapanır. Sürekli durum göstermez. Akıllı görünürlük modunda (N-10) bir pencerenin altında gizliyken gelen kısa genişleme de üst kenardan inip gösterir ve bitince geri çekilir (tam ekran N-07 ve kullanıcı gizlemesi hariç).
- **Az yazı:** solda ikon, sağda en fazla kısa bir değer. Mümkünse yalnızca ikon.
- **Düzen kaynağı (Figma `248:20573`, ADR 0041):** yükseklik 40, genişlik içeriğe göre 240–400 DIP (ses ve parlaklık HUD kaydırıcılarında en az 320 DIP), solda 20×20 ikon, ortada başlık ve varsa alt satır veya 4 px kaydırıcı çubuğu (üstüne gelince ya da sürüklerken 6 px ve 14 px tutamak), sağda rozet, 8 px durum noktası (`Kamera kullanılıyor`) veya 24×12 `Bileşen/Pil` (şarj/düşük/kritik/Bluetooth pil). Ses veya parlaklık HUD'unun üstüne gelince bekleme zamanlayıcısı durur ve açık panele açılmaz; kaydırıcı tıklayıp sürüklenebilir veya tekerlekle ±%5 ayarlanabilir, ses ikonu tıklanarak sessize alınabilir. Aynı olay grubundan art arda gelen zıt ya da sürekli olaylar (ör. Caps Lock aç/kapa, ses adımları) sıraya girmeden yerinde güncellenir; farklı gruplar sıraya girer, alt satırda `"Sırada: …"` ve sağda 5 px nokta göstergesi görünür (E-12). Ayarlar › Sistem olayları (`250:133851`) altından olay başına gösterim süresi (`1,0`–`5,0` sn, E-01) ve 10 olay türü anahtarı (E-10) seçilir. Güncelleme (S-09), Pomodoro bitişi (P-03), odak kısayolu (F-06) ve Sistem olayları (`E-02`..`E-09`, `E-13`: ses çıkışı değişimi, kamera açılışı, uyku/kilit dönüşü, `X-04`, `X-07` Bluetooth aygıt bağlama/ayrılma + pil) çalışıyor.

### Gizlilik noktası (N-12; Figma `248:20472`, `248:20519`, `248:20540`, ADR 0042)

- Kamera (`color/success`) ve mikrofon (`color/warning`) etkinken kapalı ve hover notch sağ ucunda 7 px çaplı (arada 4 px) gizlenemeyen nokta görünür. Boşta metin sola yaslanır; modül içerik varken noktalar üst-sağda ince gövde halkasıyla çizilir ve Akıllı modda örtülme altında gizlenmez.
- Noktanın üstüne gelince notch'un 8 DIP altında tıklamayı geçiren (`10` köşe, `SURFACE_RAISED`) kartta `Kamera · <uygulama>` ve `Mikrofon · <uygulama>` satırları açılır.

| Olay | Görünüm (v2) |
|---|---|
| Şarj başladı | yeşil şimşek + "%82". Tam dolma bilgisi yok. |
| Ekran bağlandı | yalnızca ekran ikonu, kapalı boyutta. Ekran bilgisi yok. |
| Kablosuz kulaklık bağlandı | kulaklık ikonu + cihaz adı. "Bağlandı" yazısı yok. |
| Kulaklık bağlantısı kesildi | yalnızca kırmızı, üstü çizili kulaklık ikonu. |
| Metin mesajı | uygulama simgesi; uygulama adı ve altında mesaj, arada boşluk (Figma 03 "Bildirim", 380×70). "Sohbet/Posta" değil, uygulamanın adı. |
| Mobil etkin nokta | yalnızca biri bağlandığında: mavi ikon + bağlanan cihazın adı. Etkin nokta adı yok. |
| Ekran görüntüsü alındı | `64×40` önizleme + başlık + durum ("Panoya kopyalandı" / "Rafa eklendi" / "Paylaşım için kopyalandı") + 32 px yuvarlak düğmeler (`Rafa ekle` / `Kopyala` / `Paylaş`); `400×60` kısa genişleme, 4 sn (`X-10`, Figma `248:21412`). |

## 5. Hareket (kullanıcı şartı 2026-11-30)

- **Kesintisiz açılış:** notch ilk tıklamadan (ya da hover beklemesinden) itibaren tek bir yayla açık hale büyür. Bugünkü "gidip gelerek büyüme" kalkar:
  - Hover'da kısa büyüyüp sonra yeniden hedeflenen iki aşamalı hareket olmaz.
  - Açılış sırasında içerik sönüp yeniden belirmez; gövde ve içerik aynı yayla birlikte büyür.
  - Yay hedefi hareket sürerken değişirse, hareket bulunduğu konum ve hızdan devam eder; başa sarmaz, sıçramaz.
- Kapanış da aynı ilkeyle, tek yayla olur.
- Kullanım sırasında (sekme değiştirme, söz görünümüne geçiş, seçici) panel yüksekliği değişirse de geçiş kesintisizdir.

## 6. Kararlar

- **Açık panel tıklamayla kapanmaz** (2026-11-30, kullanıcı: yanlışlıkla çok kapanıyordu). Panel fare çıkınca 300 ms sonra, kısayolla (Win + Alt + N) ya da tam ekranda gizlenince kapanır. Figma 09'daki "açıkta tıklama → kapalı" akışı geçersiz.

- **Kapalı ada içeriği (B-01, B-02; Figma `248:19868`–`248:19924`):** Ayarlar › Notch › "Boşta görünüm" altından `Saat` (varsayılan), `Tarih` (`Cum, 27 Kas` / `Fri, 27 Nov`), `Pil yüzdesi` (`%82` + 24×12 pil gövdesi `Bileşen/Pil`, şarjda yeşil, ≤%15 kırmızı; pil yoksa `—`) ya da `Boş` seçilir. Boşta Işıl açıksa içerik sağa dayalı, kapalıysa ortalıdır. Zamanlayıcı yalnızca `Saat` (dakika başı) ve `Tarih` (gece yarısı) seçiliyken ve hap görünürken çalışır; pil değişimi `PBT_APMPOWERSTATUSCHANGE` ile olay güdümlüdür. Medya ya da agent etkinken kapalı hap o modülün içeriğini gösterir.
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

### Kısayollar sayfası (S-08; kullanıcı onayı 2026-12-06, Figma `331:822`)
- Gezinmede Gizlilik ile Hakkında arasında "Kısayollar". Bölümler: Global kısayollar (Notch'u aç / kapat, Odak modu; her satırda "Değiştir"), Kurallar (bilgi satırı, "Varsayılan kısayollar" + "Sıfırla").
- Tuş beklerken satır başlığına "(tuş bekleniyor)" eklenir, açıklama "Tuşlara bas · Esc: vazgeç · Delete: kapat" olur ve düğme "Vazgeç"e döner. Çakışma ve geçersiz tuş uyarısı açıklamada kırmızıdır ("Başka bir uygulama kullanıyor", "Bu kısayol öbür işlevde").

### İlk açılış (S-07, S-10; kullanıcı onayı 2026-12-06, Figma "10 İlk açılış")
- 720×520, 5 adım, adım noktaları (etkin 20×6), Atla/Geri hayalet, İleri/Başla/Bitir birincil. Figma'dan çıkarılanlar (yazılmamış özellik): maskot (logo konur), taskbar biçimi ve önizleme şeridi, "sistemi takip et" tonu, bildirim/konum/takvim/agent satırları, olmayan kısayollar (Alt+Boşluk, Ctrl+1…9, Win+Alt+L). Odak kısayolu Win+Alt+O.

### Takvim (C-02, C-04; ADR 0029; Figma `246:2201`, `248:20037`, `248:20059`, `248:20081`)
- Hap 220×36: solda takvim ikonu ve ad (Regular 12), sağda geri sayım (Semi Bold 13). 10 dk altı sarı (`color/warning`), 1 dk altı kırmızı (`color/danger`); ikon da aynı renk.
- Panel 400 geniş: sekmeler, "Bugün · Cuma 27 Kasım" (Semi Bold 13) ve sağda "Güncellendi 20:05" (Medium 11); ana kart 360×72 (r14, `surface-raised`): solda 28 punto geri sayım ve birim, ortada başlık (Semi Bold 15), rozet ve "20:30–22:00 · B-204"; altta en çok 3 satır (ikon, ad, rozet, sağda "Yarın 09:30–10:00"). Yükseklik 174 / 204 / 234 / 264.
- Türetildi: süren etkinlikte yeşil kalan süre; boş ve çevrimdışı durum (`empty()` deseni); "Güncellenemedi".

### Takvim ayarları (C-01, C-03, C-05; Figma `250:134143`)
- Ayarlar › Takvim: "Takvim bağlantıları" başlığı, "Takvim bağlantısı ekle" satırı (Ekle düğmesi; 5 bağlantıda kapalı), her bağlantı için satır (ad, `host/…`, durum rozeti, Sil), "Seçenekler": yenileme sıklığı (15/30/60/120 dk) ve "Notch'u kendiliğinden aç".
- Rozet: 22 yüksek hap, 12 Medium; yeşil (`color/success`) "Güncellendi 14:32", kırmızı (`color/danger`) "Güncellenemedi"; dolgu %20.
- Türetildi (Figma'da yok): ekleme iletişim kutusu 400×224. Adres alanına yazılır ya da Ctrl+V / tıklamayla yapıştırılır; yapıştırılan `host/…` görünür, yazılan açık görünür; geçersizken Ekle kapalı.

### Süzülen pencere: küçültülmüş kontroller ve söz hizası (M-07; Figma `346:75602`, kullanıcı taslağı ve seçimi 2026-12-08)

- Varsayılan: ilerleme, medya düğmeleri ve ses çubuğu gizli; altta ortada çubuk (98 geniş). Söz alanı boşalan yeri kullanır.
- Çubuğa tıklayınca pencere 93 DIP alta uzar (ekran altına taşacaksa yukarı kayar), kontroller çubuğun üstünde açılır; yine tıklayınca kapanır. Açılıp kapanma aşımsız yayla, compositor'da oynar; kapanışta kontroller hemen kaybolur ve yay daha hızlıdır. Saklanan boyut kapalı boyuttur.
- Ayarlar › Medya: "Medya butonlarını küçült" (kapalıyken eski görünüm) ve "Süzülen pencerede söz hizası" (Sola, Ortala, Sağa).

### Agent (A-02, A-03, A-05; ADR 0032; Figma `246:5170`, `248:20103`, `248:20125`, `248:20147`, `248:20331`, `17:225`, `363:43052`)
- Kapalı hap: solda ışık ve durum yazısı, sağda saat; Işıl açıksa solda Işıl, sağda durum ve ışık. Çalışıyor yazısı ikincil renk, onay bekliyor `warning`, bitti `success`. Biten oturumda yanıt teklifi açıkken (Figma `363:43052`) ve üst öncelikli durum `Bitti` iken sağda saatin (Işıl açıksa durum yazısının) yerinde `accent` renginde `Yanıtla · 18s` (yazarken `Yazıyorsun`) ipucu gösterilir.
- Işık 16×16: çalışıyor `accent`, halo opaklığı 0,3↔0, 1,2 sn; onay bekliyor `warning`, 2 sn; bitti `success` onay işareti, 3 sn sonra söner. Nabız 8 kaba adımla çizilir, yalnızca durum sürerken ve görünürken zamanlayıcı kurulur (NF-13); "hareketi azalt"ta halo sabit.
- Onay bekleyen oturum kapalı notch'ta öne geçer (öncelik sınıfı Agent onayı) ve kısa genişleme yapar; çalışan ve biten en düşük sınıftadır.
- Panel (9 sekmenin 8.'si; ADR 0036, Figma `354:42188`): başlık ve rozet yok. Oturum başına 54 yüksekliğinde çerçeveli kart (ışık, proje, "durum · agent", "şimdi / N dk", ok), en çok 4; bekleyenin çerçevesi ve alt yazısı `warning`. Üstüne gelince kart 6 yana ve 32 aşağı büyür (140 ms), ayırıcının altında tek satır bilgi verir. Tıklayınca ayrıntı: ortak başlık (geri, proje, agent, durum), "Şu an" kartı, "Az önce" zaman çizgisi (en çok 4), "Agent'a git". Biten ya da hata veren oturum 2 saat kalır; kartı büyüyünce (40) bilgi satırı yerine "Agent'a git" ve "Kaldır" düğmeleri (26), ayrıntıda aynı ikili (232 + 120) görünür; pencere kapalıysa yalnız "Kaldır" (Figma `355:42612`). Oturum yoksa "Agent bağlı değil" ve bir satır açıklama.
- İzin isteği (ADR 0034, 0036): ortak başlık, sağda `warning` "İzin istiyor"; araç ve isteğin tamamı kartta, "İzin ver" (birincil) ve "Reddet" (ikincil) yan yana, altta kalan saniye ve "Agent'ta yanıtla". Tamamı görünmüyorsa "İzin ver" soluk ve tıklanmaz. Kart köşesi `radius/card`, düğme köşesi `radius/control`; Yüksek Kontrast'ta kartlar çizgili.
- Soru (ADR 0035, 0036): ortak başlık, sağda `warning` "Soru 1/2"; soru metni, en çok dört çerçeveli seçenek kartı (ad ve en çok iki satır açıklama), üstündeki yana büyür. Tek seçimde karta tıklamak yanıttır; çoklu seçimde işaretlenir ve "Gönder (n)" denir. Altta kalan saniye ve "Agent'ta yanıtla". Panel en çok 556 yüksekliğe çıkar.
- Bitince yanıt (ADR 0037, Figma `356:42805`): tek teklif varsa sayfası kendiliğinden açılır: ortak başlık, "Son söylediği" kartı, "Yanıtla" (232, birincil) ve "Gerek yok" (120), altında kalan saniye. Yazarken kutu 3–6 satır (uzun metinde imlecin çevresi), "Gönder" / "Vazgeç", altında tuş ipucu; klavye başka yerdeyse kutu çizgisi soluk ve "Yazmak için kutuya tıkla". Listede teklifli kart `success` çerçeveli, "Bitti · yanıt verebilirsin · N sn". Gönderince ayrıntıda "Gönderdiğin" kartı. Ayar: Notch sekmesi › Agent › "Bitince yanıtla". Aynı projede en çok bir bitmiş kart kalır (kullanıcı isteği 2026-12-10).
- Agent türetti (Figma'da yok): hata durumu (`danger` ışık, Işıl "başarısız" duruşu, "Hata" yazısı); Liquid Glass Koyu dışındaki temalar aynı kurallarla.

### Tekerlekle sayfa gezinmesi (N-11; kullanıcı isteği 2026-12-06)

- Açık notch'ta fare tekerleği Medya ve Pomodoro sayfaları arasında gezdirir: aşağı sonraki, yukarı önceki sayfa. Söz görünümünde tekerlek sözleri, ses çubuğunun üstünde sesi ayarlar.
- Dokunmatik yüzeyin küçük adımları birikir (bir adım 120); geçişten sonra 350 ms bekleme tek kaydırmada birden çok sayfa atlamayı önler. Sayfa değişimi sekme tıklamasıyla aynı yolu kullanır.

### Notch'ta klavyeyle gezinme (V-08; ADR 0028, Figma `128:1898`, `128:2248`)

- Panel Win+Alt+N ile açılınca klavye notch'a geçer; fareyle açılan panel klavye almaz. Tab / Shift+Tab ve ok tuşları öğeler arasında dolaşır, Enter / Boşluk etkinleştirir, Esc kapatıp odağı önceki pencereye verir.
- İlerleme ve ses çubuğunda oklar ayarlar (5 sn, 5 puan), Tab yine geçer. Süzülen söz penceresi açıkken Win+Alt+N klavyeyi ona verir: Geri, Kapat, sözler (oklar kaydırır), ilerleme, kontroller, ses.
- Odak halkası: `color/focus-ring`, 2 px, öğeden 2 px dışta; ilk tuşta belirir, fareyle tıklayınca kaybolur.

### Işıl, piksel maskot (X-03, X-11; kullanıcı onayı 2026-12-06, Figma `141:9283`, `248:20172`)

- Boşta kapalı notch'ta solda (16, dikeyde ortada, 24×22), saat sağda. Ayarlar › Notch › "Boşta Işıl" ile açılıp kapatılır (yeni kurulumda varsayılan kapalı); kapalıyken saat ortada. Medya çalarken yalnızca "Müzikte Işıl" ile dalganın yerinde görünür; iki ayar birbirinden bağımsızdır.
- Durumlar: Boşta (amber kuyruk), Odak (kısa kuyruk, bakış aşağıda), agent: çalışıyor amber, soru mavi, hata kırmızı kuyruk; geniş kuyruk, bakış yanda, yanında kıvılcım (agent renkleri kullanıcı isteği).
- Göz kırpma 4–8 sn'de bir; hareketi azalt açıkken yalnızca statik kareler.
- Müzik çalarken kapalı/hover notch'ta ses dalgasının yerinde Işıl dans eder (iki hücre zıplama, sallanma, kanat; 16 karelik döngü, 14 kare/sn; geçişte gizli, yerleşince belirir). Ayarlar › Medya › "Müzikte Işıl" ile açılır (yeni kurulumda varsayılan kapalı). Kullanıcı isteği 2026-12-06; kareler Figma'da çizili değil, kodda türetildi.

### Raf ve Pano (`R-01..R-04`; ADR 0044; Figma `246:2397`, `246:2623`, `246:2835`, `246:3023`, `250:134384`)

- Panel (`TAB_SHELF = 3`, `Icon::Raf`): üstte `Dosyalar` / `Pano` alt sekmeleri; boş durumda kesik çizgili bırakma kartı (`208` DIP).
- Dosyalar (`246:2397`, `246:2835`, `X-02`): 4 sütunlu 80×88 karolar (`44×52` uzantı rozeti). Dosya OLE `IDropTarget` ile notch veya üst şeridin üzerine sürüklendiğinde (`DragEnter`) notch gizliyse belirir ve doğrudan Raf › Dosyalar sayfasına açılıp alt çubukta 4 bırakma hedefi (**Raf**, **Aç**, **Taşı**, **Paylaş**) sunar. İmleç sürükleme sırasında (`DragOver`) hangi hapın üzerindeyse vurgu rengiyle yanar; bırakıldığında seçili eylem uygulanır (**Raf** hedefine bırakılınca sonrasında **Aç · Taşı · Paylaş · ×** hızlı eylem çubuğu açılır; **Paylaş** sonrasında kısa kopyalandı onayı gösterilir). Tıklama varsayılan uygulamayla açar; kayıp dosyalarda `%45` opaklık + `Uyari` ikonu ve `"Kayıpları temizle"` düğmesi görünür. `"Seç"` düğmesiyle toplu silme başlığı (`"N öğe seçildi"`, `"Vazgeç"`, `"Sil"`) açılır.
- Pano geçmişi (`246:2623`): `WM_CLIPBOARDUPDATE` ile metin, bağlantı ve görseller (`48 px` önizleme veya tür ikonu, göreli zaman, tekli silme `×` ve `"Temizle"`; ek sınır/bilgi notu olmadan) listelenir; tıklama kendi yankısını süzerek panoya geri kopyalar.
- Ayarlar › Raf ve Pano (`250:134384`): pano geçmişi sınırı (`10..=200`, varsayılan `50`), parola yöneticisi içeriklerini atlama (varsayılan açık), görselleri saklama, `"Temizle"` ve `shelf.toml` konum bilgisi.

### Araçlar › Ekran Görüntüsü (`X-10`; ADR 0045; Figma `246:5954`, `248:21412`)

- Açık panel (`TAB_TOOLS = 6`, `Icon::Araclar`, `400×242` DIP): üstte `Ekran görüntüsü / Ekran kaydı` tür seçimi (`CaptureKind`, varsayılan tür `Ekran görüntüsü`), altında `Gecikme` rozetleri (`Yok`, `3 sn`, `10 sn`) ve `İmleç` anahtarı (`40×20`), ortada son 4 yakalama küçük resmi (`84×52`; video öğelerinde kamera rozeti), altta tıklanabilir kayıt klasörü ve `"Yakala · <alan>"` / `"Kaydet · <alan>"` eylem düğmesi (gecikmede `"İptal (N)"`, kayıt sürerken kırmızı `"Durdur (MM:SS)"`).
- Alan Hover Menüsü (`Bölge / Pencere / Tam ekran`): eylem düğmesinin üzerine gelindiğinde (`tools_menu`) düğme üzerinde 3 alanlık bir açılır menü görünür (`CaptureMode`, varsayılanlar: ekran görüntüsünde `Bölge`, kayıtta `Tam ekran`; her iki tür kendi son alanını ayrı ayrı hatırlar). Menüden bir alan seçmek ilgili türün alanını kaydedip hemen başlatır; doğrudan düğmeye tıklamak ise hatırlanan alanla hemen başlatır.
- Yakalama ve Kayıt: `Win+Alt+S` (`Ayarlar › Kısayollar` üzerinden düzenlenebilir) veya panel düğmesiyle başlar. Yakalama öncesi açık panel gizlenir; ekran görüntüleri `FOLDERID_Screenshots` içine PNG + panoya PNG olarak, video kayıtları ise seçili alana göre (`Bölge`: `>= 16×16` seçim; `Pencere`: etkin pencere; `Tam ekran`: etkin monitör) `FOLDERID_Videos\Captures` altına H.264 `.mp4` (`30 fps`, Windows Media Foundation `IMFSinkWriter`) olarak kaydedilir. Kayıt sürerken kapalı/hover hapta kırmızı kayıt noktası + `"Kayıt · MM:SS"` görünür; bitişte `400×60` bildirim kartı 4 sn gösterilir (**Rafa ekle / Kopyala / Paylaş**).

### Uygulama Bildirimleri (`U-01..U-04`; ADR 0007; Figma `248:21238`, `246:5374`, `246:5567`, `250:135169`, `250:135387`)

- Kısa genişleme (`AppNotice`, `380×76` DIP, `4 sn`): solda `32×32` uygulama simgesi veya harf rozeti (`r=8`), üstte başlık (`TYPE_13` SemiBold) + sağda `"şimdi"`, altta en fazla 2 satır gövde metni (`TYPE_12`).
- Açık panel (`TAB_NOTIFY = 8`, `Icon::Zil`):
  - İzin veya kimlik paketi yoksa (`NoIdentity`, `Unspecified`, `Denied`): `400×212` görünümünde ortada `28×28` `Icon::ZilKapali`, başlık, açıklayıcı metin ve `28 px` vurgu hapı düğme (`"Kimlik paketini kaydet"`, `"İzin ver"`, `"Windows ayarlarını aç"`).
  - İzinliyken (`Allowed`): `"Bu oturum"` başlığı, `"Temizle"` düğmesi ve bellek içi son oturum bildirimlerinden en fazla 4 kart (`SURFACE_RAISED`, `r=14`, `52 px` kart yüksekliği; tekerlekle yukarı/aşağı kaydırma; karta tıklama Windows bildirimini kapatır).
- Ayarlar › Bildirimler (`Tab::Notifications`): Windows bildirim erişim durumu (`Verildi` / `Onay bekliyor` / `Verilmedi` / `Kimlik paketi yok`) ve izin/kimlik paketi düğmeleri, görülen uygulamalar için tekil aç/kapa anahtarları (`[notifications].disabled_apps`), ve yalnızca RAM ilkesi bilgi satırı (`U-04`).
