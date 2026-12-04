# ADR 0006: Cam temaların bulanık arka planı için Windows.UI.Composition

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi (kullanıcı onayı 2026-11-28)
- **İlgili:** V-01, V-05, V-06, NF-01, NF-02, spike 02 / 02b

## Bağlam
Liquid Glass ve Buzlu Cam temaları, notch'un arkasındaki masaüstünün bulanık görünmesini ister. Spike 02'de izinli yığının (D3D11 + D2D + DWrite + DComp + DWM öznitelikleri) bunu sağlayamadığı görüldü:
- DWM Acrylic yalnızca çerçeveli ve etkin pencerede çiziliyor; köşe yarıçapı sabit ~8 px.
- DComp efektleri yalnızca kendi içeriğimize uygulanıyor.

Spike 02b'de Windows.UI.Composition `CreateHostBackdropBrush` + `DWMWA_USE_HOSTBACKDROPBRUSH` (ikisi de belgelenmiş) sonuçları:
- etkin olmayan pencerede çalışıyor,
- hap şeklinde yumuşak kenarlı kırpılıyor,
- aynı HWND'de DComp içerik hedefiyle birlikte çalışıyor,
- boşta CPU %0,003, ek bellek ~1 MB.

## Karar
- Windows.UI.Composition **yalnızca cam temaların arka plan katmanı** için kullanılır:
  - `DesktopWindowTarget` (topmost olmayan, altta)
  - `ContainerVisual` + geometrik clip
  - HostBackdropBrush + ton
- Bütün içerik, metin, görsel ve şekil animasyonları D2D / DWrite / DComp'ta kalır. DComp hedefi topmost'tur, üstte durur.
- Arka plan katmanının şekil animasyonu, DComp clip'iyle aynı yay parametrelerinden üretilen kare animasyonlarıyla (`ScalarKeyFrameAnimation`) eşlenir. Ayrıntı Faz 1'de.
- **Kod yeri:** `ng-render` (unsafe ve interop orada). WinRT `DispatcherQueue` UI iş parçacığında bir kez oluşturulur.
- **Düz, Material You ve Yüksek Kontrast** temaları arka plan katmanı kullanmaz.
- Saydamlık efektleri kapalıysa (`EnableTransparency = 0`) veya güç tasarrufu açıksa, cam temalar spike 02'deki yedek görünüme (ton + gren) düşer.
- Bulanıklık miktarı sistem tarafından sabittir. V-06'daki "bulanıklık yoğunluğu" ton ve opaklık karışımıyla uygulanır.

## SRS önerisi (kullanıcı günceller)
SRS 2.3 ve 3'teki "Çizim Direct2D, DirectWrite ve DirectComposition ile yapılır" ifadesine şu ek önerilir: "Cam temaların bulanık arka planı için Windows.UI.Composition (HostBackdropBrush) kullanılır."

## Sonuçlar
- Çizim yığınına ikinci bir kompozitör API'si girer, ama yalnızca tek bir katman için.
- Spike 02b, D3D gerektirmeyen kompozitörle boşta belleğin 1–2 MB olduğunu gösterdi. Bu yönün araştırılması ayrıca onay gerektirir; şimdilik yalnızca not edildi.

## Ek 1 (2026-12-04): cam katmanı yalnızca bulanıklık, renk dolguda
Kullanıcı isteği: yüzen ada tamamen opak görünüyordu, süzülen söz penceresinin saydamlığı ve Apple Music'in bulanıklığı istendi.

**Neden opaktı:** camın kendi tonu (%92 siyah) ile medya çalarken gövde dolgusu (%94 albüm tonu) üst üste biniyordu; arkadaki masaüstünden ~%0,5 kalıyordu.

**Karar:**
- WinRT katmanında ton yok; yalnızca HostBackdropBrush. Gövde rengi ve saydamlığı tek yerde, DComp dolgusunda (`Style::body`) çizilir.
- Liquid Glass Koyu: `color/surface` %92 → %70, `color/album-tint` %94 → %72. Açık tonda albüm tonu %80 → %62. Figma değişkenleri de değişti. Buzlu Cam zaten %72–78'di.
- Süzülen söz penceresi de aynı cam katmanını ve aynı dolguyu kullanır.
- Saydamlık efektleri kapalıysa iki pencere de tam opaktır.

## Ek 2 (2026-12-04): açık tonda daha saydam cam
Kullanıcı isteği: açık temada saydamlık az geliyordu.

- Liquid Glass Açık: `color/surface` %55 → %40, `color/album-tint` %62 → %45. Figma değişkenleri de değişti. Koyu ton ve diğer temalar aynı.
- Bedeli okunurluk: simsiyah zeminde ana yazının karşıtlığı yaklaşık 5,6:1'den 3,2:1'e, ikincil yazınınki 3,6:1'den 2,4:1'e iner (sRGB harmanı, `color/surface` üzerinden hesap). Orta tonlu zeminde (0,35 gri) 6,8:1 ve 4,0:1'dir. Çok koyu duvar kâğıdında ikincil yazı zayıf kalırsa değer yükseltilir.
- Buzlu Cam Açık (%78 / %80) değişmedi.
