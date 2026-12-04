# ADR 0010: Gölge ve parıltı, tıklama geçiren ayrı bir efekt penceresinde

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** N-08, V-01, X-01, NF-01, NF-02; spike 03 (pencere bölgesi kararını tamamlar)

## Bağlam
Spike 03'te tıklamayı geçirmek için pencere bölgesi (`SetWindowRgn`) seçildi. Bölge, şeklin yalnızca 2 DIP (kapalı) veya 8 DIP (açık) dışına kadar uzanıyor. Ama bölge yalnızca fareyi değil, DWM'nin çizdiği içeriği de sert kırpıyor.

Figma'daki kapalı notch bileşenlerinde ölçülen efektler (23 bileşen):

| Efekt | Değer | Şeklin dışına taşma |
| --- | --- | --- |
| Dış gölge | yarıçap 24, y +8, %28 | yanlara ~24 DIP, aşağı ~32 DIP |
| Parıltı katmanı (X-01) | 190×34 dolgu + LAYER_BLUR 22 | ~22 DIP |
| İç gölge (kenar ışığı) | yarıçap 2 | yok |

Bölge bu efektleri keser. Bölgeyi genişletmek de olmaz: o zaman notch'un çevresindeki boş alan tıklamaları yutar (N-08). Spike 03'e göre `HTTRANSPARENT` tıklamayı başka bir sürece geçirmiyor.

## Seçenekler
1. **Efektler ayrı bir pencerede (önerilen).**
   - Pencere stili: `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP`, topmost, notch penceresinin hemen altında.
   - Bölge yok; içerik kendi DComp hedefinden gelir.
2. **Taşan efektleri kırp veya bırak.** Görsel sapma olur; Figma karşılaştırması (Faz 1 kapısı) zayıflar.

## Doğrulama (2026-11-28, `notchglow.exe`)
- Nötr arka planla yakalandı: gölge çiziliyor ve bölge payının dışına taşıyor.
- Tıklama denemesi, başka bir süreçteki pencere alttayken yapıldı:
  - Gölge alanına (hapın 25 px altı) yapılan tıklama alttaki pencereye geçti (1/1).
  - Hapın kendisine yapılan tıklama geçmedi (0/1); notch aldı ve açıldı.
- Ölçüm (4 aç/kapadan sonra boşta, kırpma sonrası):
  - CPU %0,000
  - Görev Yöneticisi "Bellek" 0,90 MB
  - Commit 38,2 MB (+13 MB): ikinci swapchain ve D2D efekt kaynakları. Bu RAM değil, sayfa dosyası karşılığı; NF-02 ölçütü değil (ADR 0004) ama raporlanır.

## Karar
- Seçenek 1 kabul edildi.
- **Pencere API'si:** `ng_platform::window::PopupWindow::new_click_through` ve `place_below`.
- **Çizim:**
  - Gölge: `ng_render::Painter::drop_shadow`. D2D Shadow efekti kullanılır; σ = Figma yarıçapı / 2.
  - Parıltı: `glow` (Gauss bulanıklığı).
  - Gölge saydam dolgunun arkasında görünmez (Figma varsayılanı); bu yüzden şeklin içi `cut_out` ile silinir.
- **Pencere payı:** efekt penceresi notch penceresinden yanlara ve aşağıya 40 DIP büyüktür.
- **Animasyon sırasında:** gölge animasyon başında temizlenir ve yerleşince hedef şekle göre yeniden çizilir. Gölgenin şekille birlikte akması (DComp opaklık/ölçek animasyonu) adım 3'te ele alınır; o zamana kadar bu kabul edilen bir görsel sapmadır.
- **Fare:** fare yalnızca notch penceresinin bölgesinde alınır; spike 03 kararı değişmez.

## Sonuçlar
- Notch başına iki pencere ve iki swapchain var. Boşta CPU ve Görev Yöneticisi belleği değişmiyor; commit artıyor.
- N-05 "her monitörde ayrı notch" kipinde pencere sayısı iki katına çıkar. Adım 3'te ölçülür.

## Ek (2026-11-28, adım 3): gölge animasyonla akar
- Geçiş başında gölge **hedef** şekle göre çizilir. Efekt penceresinin kök visual'ının opaklığı (`IDCompositionEffectGroup`) compositor'da 0'da tutulur, yay oturma süresinin son %40'ında doğrusal olarak 1'e çıkar (`Surface::fade_in`). Uygulama kare üretmez.
- Önceki gölge geçişin başında kaybolur. Çapraz geçiş ikinci bir visual ister; gerek görülmedi.
- Kenar çizgisi ve kenar ışığı (2026-11-28, iki kullanıcı denemesi sonrası): DComp içeriği sabit bir görüntü olduğu için şeklin kenarındaki çizgi clip animasyonunu izleyemiyordu (önce animasyonda yoktu, sonra yayın sonunda belirdi; ikisi de sırıttı). Kenar artık notch penceresinin WinRT katmanında bir `ShapeVisual` çizgisidir: cam clip'iyle aynı yaydan canlanan yuvarlak dikdörtgen geometri üzerinde kenar çizgisi + gradyan kenar ışığı. Her aşamada şekli izler, uygulama kare üretmez. Çizgi kenarda ortalanır; gövde opaksa iç yarısı içeriğin altında kaldığı için iki kat kalın çizilir. Figma'daki kenar ışığı iç gölgesi şimdilik yok (ince ayar).
- N-05 "her monitörde" kipi ölçüldü: 2 monitör, 6 pencere; boşta CPU %0,000, Görev Yöneticisi "Bellek" 1,08 MB, commit 54,8 MB (tek monitöre göre +1,3 MB; GPU ve kompozitör paylaşılıyor).

## Ek 2 (2026-11-29, görsel tur 3): içerik geçişte görünür
**Sorun.** Kullanıcı denemesinde yay boyunca yalnızca gövde dolgusu çiziliyordu. İçerik ancak yerleşince geliyordu, panel büyürken ve küçülürken "kararıyordu".

**Katman sırası** (notch penceresinin DComp ağacı):
1. **Dolgu:** yüzey rengi + gren + metin perdesi, pencerenin tamamı boyunda bir DComp yüzeyi. Gövdenin clip'ini paylaşır. Yalnızca tema, ton ya da cam durumu değişince çizilir.
2. **Gövde:** içerik swapchain'i, yalnızca içerik. Bir efekt grubuyla opaklığı canlanır.
3. **Süsler:** dalga, ilerleme, söz katmanı. Gövdenin çocuğudurlar, onunla birlikte solarlar.

**Geçiş.**
1. Eski içerik compositor'da 90 ms'de söner.
2. 100 ms sonra tek atımlık bir zamanlayıcıyla yeni içerik hedef yerleşimle çizilir ve 180 ms'de belirir (Figma 09: içerik opaklığı gecikmeli). Bu sırada clip yayla açılır ya da kapanır.
3. Süsler yerleşince 120 ms'de belirir.

Uygulama geçiş başına bir kez çizer; ara kareleri compositor üretir.

**Yaylar.** Aşımsız yaylara geçildi:
- açılış 260/30
- kapanış 340/34
- kısa genişleme 380/34

## Ek 3 (2026-11-29, görsel tur 4): ortak öğe geçişi
**Sorun.** Kullanıcı söndür/belirt geçişini (Ek 2) de istemedi: "düğmeler ışınlanıyor". Öğelerin eski yerlerinden yenilerine hareket etmesi isteniyor (Dynamic Island gibi).

**Sahne.** Her görünüm, kimlikli öğelerden ve onların dikdörtgenlerinden oluşan bir sahnedir:
- kapak, başlık, alt başlık, dalga
- sekmeler, ilerleme, seçici, önceki / oynat / sonraki, sözler düğmesi, pencereye al
- söz satırları, kaynak, durum, boş durum

Sahne `ng_notch::paint::scene` ile üretilir; ölçüler `panel.rs`'tendir.

**Geçiş** (`ng_render::transition`):
- Geçişin başında eski ve yeni içerik pencere boyunda iki DComp yüzeyine birer kez çizilir. Süsler (dalga, ilerleme, söz satırları) bu yüzeylere durgun çizilir.
- Her öğe bu yüzeylerden birinin, öğenin dikdörtgenine kırpılmış bir visual'ıdır. Rolü:
  - **Taşınan:** iki sahnede de var. Eski dikdörtgeninden yenisine clip'le aynı yayla kayar ve ölçeklenir (kapak 22 → 64, kontroller aşağı).
  - **Biçim değiştiren:** metin. Eski hali kayarak söner, yeni hali kayarak belirir.
  - **Giren:** belirir.
  - **Çıkan:** söner.
- Gövde içeriği geçiş boyunca gizlidir. Yerleşince tek seferde çizilir, geçiş katmanı aynı commit'te bırakılır.
- Uygulama geçiş başına iki kez çizer; ara kareleri compositor üretir.

**Bilinen sınır.** Yay sürerken yeni bir geçiş başlarsa öğeler son yerleşmiş sahneden başlar; küçük bir sıçrama olabilir. Gerekirse öğe başına hareket durumu tutulur.

## Ek 4 (2026-11-30): kesintisiz açılış

**Sorun.** Kullanıcı: "notch genişletilirken yazılar gidiyor, arka plan kalıyor, sonra geri geliyor"; sözlerde de aynısı. Kare kaydı (nötr zeminde, ~14 ms aralıkla) nedenleri gösterdi:
- Giren öğeler (sekmeler, kontroller, ilerleme, söz satırları) yayın ilk 350 ms'inde gizliydi.
- Metinlerde eski hal yenisi gelmeden sönüyor, ayrıca yeni boyuta ölçeklenip bulanık bir kopya bırakıyordu.
- Süsler (dalga, ilerleme, söz katmanı) yerleşince sönüp 120 ms'de yeniden beliriyordu.
- Hedef şeklin gölgesi ilk karede panelin son boyunda soluk bir zemin olarak görünüyordu.
- Hover tetikleyicisinde hap önce Hover'a büyüyor, sonra açığa yeniden hedefleniyordu; sözlerde panel önce "yükleniyor" boyunda açılıp satırlar gelince ikinci kez büyüyordu.

**Karar.**
- Giren öğeler yayın başında 120 ms'de belirir; büyüyen clip onları zaten kademeli açar.
- Metinler ölçeklenmez, yalnızca kayar; yeni hal 100 ms'de belirirken eski hal 20 ms sonra 80 ms'de söner.
- Merkezi 80 DIP'ten çok yer değiştiren ortak öğe uçmaz: eski yerinde söner, yeni yerinde belirir (v2'de kapak kapalıda sağda, açıkta solda).
- Süsler yerleşince olduğu gibi görünür kalır.
- Gölge (ve notch kulakları) yay boyunca gizli; yerleşince yeni şekle göre çizilip 140 ms'de belirir.
- Hover tetikleyicisinde ara büyüme yok: bekleme ya da tıklamayla kapalıdan açığa tek yay (`state::Machine`). Açık panel tıklamayla kapanmaz.
- Sözler yüklenirken satır yerleşimi kullanılır; bulunamazsa bir kez küçülür.

**Bilinen sınır** (Ek 3'teki) sürüyor: yay sürerken hedef değişirse öğeler son yerleşmiş sahneden başlar.

## Ek 5 (2026-12-04): küçülürken kalan gölge
Kullanıcı: notch küçülürken "bazen görünmez bir arka plan" kalıyordu. Desenli zeminde kare kaydıyla yakalandı: eski panelin gölgesi küçülme boyunca ekranda kalıyor, yerleşince kayboluyordu (24 kapanışta 1).
- **Neden:** biten belirme animasyonundan sonra verilen sabit `SetOpacity2(0)` bazen uygulanmıyor; özelliğin önceki sabit değeri de 0 olduğu için DComp'un değişikliği yok saydığı düşünülüyor.
- **Çözüm:** gölge sabit değerle değil, 40 ms'lik bir sönme animasyonuyla gizlenir (`Surface::fade_out`).
- Ayrıca yerleşmiş durumda yeni veri (şarkı, süre) gelince gölge sönüp yeniden belirmiyor; yalnızca şekil ya da renk değişince yeniden çiziliyor.
