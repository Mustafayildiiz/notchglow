# Spike 03: Tıklama geçirme ve hover histerezisi

- **Tarih:** 2026-11-28
- **SRS:** N-08, N-04 (hover), SRS 8.3 "hover sınırında titreme"
- **Kod:** `spikes/03-tiklama-gecirme/`. Otomatik test: `spike-03-hit --hit region|transparent|sensor --auto`. Görüntü almak için `NG_SHOT_DIR=docs/gorsel` ortam değişkeni verilir.
- **Makine:** spike 01 ile aynı (144 Hz, %125 ölçek)

## Soru
Notch penceresi açık panel boyutunda (436×176 DIP: panel + 8 DIP histerezis payı) dururken:
- yalnızca görünen şeklin içinde fare olayı alabilir mi?
- şeklin dışındaki tıklamaları altındaki **başka süreçteki** pencereye geçirebilir mi?
- hover ile açma/kapama polling olmadan ve titremeden yapılabilir mi?

## Ne denendi
Görsel yol spike 01 mod C (compositor animasyonu). Yay 300/26/1. Fare olayları `WM_MOUSEMOVE`, `TrackMouseEvent(TME_LEAVE)` ve `WM_MOUSELEAVE` ile alınır; polling yok.

| Yol | Nasıl |
| --- | --- |
| **(a) region** | `SetWindowRgn(CreateRoundRectRgn)`. Açılırken bölge hemen açık şekil + 8 DIP paya büyür; kapanış yerleşince (600 ms) kapalı şekil + 2 DIP'e küçülür. Animasyon karesi başına güncelleme yok. |
| **(b) transparent** | `WM_NCHITTEST` şekil dışında `HTTRANSPARENT` döner. |
| **(c) sensor** | Görsel pencere `WS_EX_LAYERED \| WS_EX_TRANSPARENT` (tümüyle tıklama geçirir). Fare olaylarını şekil boyutunda, alfa 1/255 bir algılayıcı pencere alır. |

**Histerezis:**
- Açma: imleç şeklin içine girer girmez, 0 ms gecikme.
- Kapama: imleç ayrıldıktan 300 ms sonra, yeniden girilirse iptal edilir.
- Açıkken isabet alanı paneli 8 DIP aşar.

HWND'yi animasyon boyunca yeniden boyutlandırma yolu denenmedi. Compositor animasyonuyla (spike 01 kararı) çelişir ve kare başına `SetWindowPos` gerektirir. Bölge yolu aynı sonucu kare başına iş yapmadan veriyor.

**Otomatik test:**
- Notch'un altına **ayrı bir süreçte** gri (nötr) bir hedef pencere açılır.
- Her durum için `WindowFromPoint` sorgulanır ve `SendInput` ile gerçek tıklama gönderilir.
- Tıklamayı kimin aldığı sayılır.
- Kenarda 1 px'lik 20 imleç hareketiyle titreme ölçülür.
- İmleç sonunda eski yerine konur.

## Ölçüm

| Durum | Beklenen | (a) region | (b) transparent | (c) sensor |
| --- | --- | --- | --- | --- |
| Kapalı, hap dışı (panel alanı) | hedef | ✓ | ✗ (kimse almadı) | ✓ |
| Hap ortası (hover → açılır) | notch | ✓ | ✓ | ✓ |
| Açık, panel alanı | notch | ✓ | ✓ | ✓ |
| Açık, kenarın 4 px dışı (histerezis payı) | notch | ✓ | ✓ | ✓ |
| Kapandıktan sonra panel alanı | hedef | ✓ | ✗ (kimse almadı) | ✓ |

| Ölçü | (a) region | (c) sensor |
| --- | --- | --- |
| İmleç girişinden açma komutuna | 0,01 ms | 0,01 ms |
| İmleç ayrıldıktan sonra kapanma komutu | 329–335 ms | 325 ms |
| Kenarda 20 × 1 px titreme sırasında aç/kapa | 2 (1 açılış + 1 kapanış) | 2 |
| İsabet alanı güncellemesi | 0,66–1,28 ms (durum değişiminde bir kez) | 1,95–2,95 ms |
| Boşta, 30 s | CPU %0,000; 49 K döngü/s; private WS 15,3 MB | — |

**Görsel** (ADR 0005, yalnızca nötr hedef pencerenin alanı): `docs/gorsel/spike03-region-kapali.png` ve `docs/gorsel/spike03-region-acik.png`.

## Bulgular
1. **`HTTRANSPARENT` başka süreçteki pencereye tıklama geçirmez.** Tıklama hiçbir pencereye ulaşmadı. Bu yol elendi.
2. **Pencere bölgesi DComp içeriğini de kırpar.** GDI bölgesi kenar yumuşatmasız olduğu için, bölge sınırı hapın kenarıyla çakışınca kenar tırtıklı görünür. Çözüm: kapalı hapta bölge 2 DIP büyük tutulur; yumuşak kenar bölgenin içinde kalır.
3. **DComp `RectangleClip` varsayılan olarak yumuşatılmaz.** `IDCompositionVisual::SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)` gerekir. Bu, spike 01 mod C için de geçerli; ürün kodunda clip'li her visual'a uygulanır.
4. **Z-sırası riski:** ilk test koşusunda hedef pencere de topmost'tu. Tıklamayı alınca (`WS_EX_NOACTIVATE` olmasına rağmen) z-sırasında notch'un üstüne çıktı. Ürün etkisi: başka bir topmost uygulamanın penceresine tıklanırsa o pencere notch'u örtebilir. Ürün `EVENT_SYSTEM_FOREGROUND` / z-sırası olaylarında notch'u yeniden en üste almalı. Olay güdümlüdür, polling gerekmez. Faz 1'de N-01 kapsamında ele alınacak.
5. Histerezis titremeyi önlüyor: kenarda 1 px salınımda yalnızca bir açılış, imleç uzaklaşınca bir kapanış.

## Karar
- **Ürün yolu (a) pencere bölgesi.** Durum değişiminde bir kez güncellenir:
  - açılırken açık şekil + 8 DIP
  - kapanış yerleşince kapalı şekil + 2 DIP
- **(c) algılayıcı yedek yol olarak kalır.** Çalışıyor ama ikinci bir pencere ve iki kat güncelleme maliyeti getiriyor. İleride bölgenin yetmediği bir durum çıkarsa (ör. şekilli olmayan gölge alanı) kullanılabilir.
- Clip'li bütün DComp visual'larında `SetBorderMode(SOFT)` kullanılır.
- Notch topmost konumunu olay güdümlü olarak yeniden uygular (Faz 1, N-01).
- **SRS değişikliği gerekmiyor.** N-08 belgelenmiş API'lerle karşılanıyor.

## Sınırlar
- **Ekranlar:** tek monitör, %125 ölçek. Karma DPI ve monitör değişimi Faz 1'de (N-05, N-06) ele alınacak.
- **Kapanış sırasında yutulan tıklamalar:** kapanma animasyonu süresince (~0,46 s) açık panelin kapladığı alan tıklamaları yutmaya devam eder. Kabul edilebilir bulundu.
- **Dokunmatik ve kalem:** girdi denenmedi.
