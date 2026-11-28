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
