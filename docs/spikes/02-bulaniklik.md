# Spike 02: Arka plan bulanıklığı (Liquid Glass / Buzlu Cam)

- **Tarih:** 2026-11-28
- **SRS:** V-05 (V-01 Liquid Glass ve Buzlu Cam temaları), NF-01, NF-02
- **Kod:** `spikes/02-bulaniklik/`. Kullanım: `spike-02-blur --way backdrop|backdrop-region|gauss|grain --size open|closed --auto <png>`. Tanı varyantları ortam değişkenleriyle seçilir: `NG_ACTIVATE=1`, `NG_FRAME=1`, `NG_NO_NRB=1`.
- **Görüntüler (ADR 0005):** ayrı süreçte açılan renkli şeritli desen penceresinin üstünde, yalnızca desen alanı yakalandı: `docs/gorsel/spike02-*.png`.
- **Durum:** Ölçümler tamam. **Karar kullanıcıda** (durup sorma koşulu: izinli yığınla şekilli gerçek bulanıklık mümkün değil).

## Soru
Notch'un arkasındaki masaüstü, izinli çizim yığınıyla (D3D11 + D2D + DComp) ve belgelenmiş DWM öznitelikleriyle hap/panel şeklinde bulanıklaştırılabilir mi?

## Ne denendi ve sonuç

| Yol | Görüntü | Sonuç |
| --- | --- | --- |
| DWM `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW` (Acrylic) + `DwmExtendFrameIntoClientArea(-1)` + `DWMWCP_ROUND`, `WS_POPUP` | `spike02-backdrop-acik.png`, `-kapali.png` | **Bulanıklık yok.** Opak koyu gri yedek renk ve DWM gölgesi. |
| Aynısı + `SetWindowRgn` (hap/panel şekli) | `spike02-backdrop-region-*.png` | Aynı: bulanıklık yok. |
| Aynısı, pencere gerçek tıklamayla **etkinleştirildi** | (silindi, öncekiyle aynı) | Bulanıklık yok. Popup pencerede Acrylic hiç çizilmiyor. |
| `WS_EX_NOREDIRECTIONBITMAP` olmadan | (silindi, aynı) | Bulanıklık yok. |
| **Çerçeveli** pencere (`WS_CAPTION \| WS_THICKFRAME`, `WM_NCCALCSIZE` 0) + **etkin** | `spike02-cerceveli-etkin.png` | **Bulanıklık var.** Ancak DWM başlık şeridi kalıyor ve köşe ~8 px. |
| Çerçeveli + **etkin değil** | `spike02-cerceveli-etkinsiz.png` | Bulanıklık yok; opak yedek renk. |
| DComp `IDCompositionGaussianBlurEffect` (σ = 6) | `spike02-gauss-acik.png` | Yalnızca **kendi içeriğimizi** bulanıklaştırıyor; arkadaki şeritler keskin. Masaüstüne erişim yok (beklenen sınır doğrulandı). |
| **Yedek:** yarı saydam ton (%78) + 128² gren dokusu | `spike02-grain-acik.png` | Çalışıyor. Bulanıklık yok, arka plan ton altında seçilebiliyor. |

**Köşe:** `DWMWA_WINDOW_CORNER_PREFERENCE` yalnızca DEFAULT / DONOTROUND / ROUND / ROUNDSMALL değerlerini alıyor ve yarıçap sabit (~8 px). Kapalı hap 17 DIP, açık panel 28 DIP ister; DWM köşesi hap şekline uymuyor (`spike02-backdrop-kapali.png`).

**Ortam:** Windows "Saydamlık efektleri" açık (`EnableTransparency = 1`), cihaz prizde (güç tasarrufu yedek rengi tetiklemiyor).

## Ölçüm

| Durum | CPU % | Döngü/s | WS MB | Private WS MB | Commit MB |
| --- | --- | --- | --- | --- | --- |
| Gren yedeği, açık panel, boşta 20 s | 0,000 | 64 K | 37,1 | 16,9 | 26,9 |
| DComp Gauss, açık panel, boşta 20 s | 0,000 | 72 K | 35,4 | 15,4 | 24,5 |

Gren dokusu private WS'e ~1,5 MB ekliyor (spike 01 düz dolguya göre). Animasyon sonrası kırpmayla (ADR 0004) bu da düşer.

## Sonuç
1. **DWM sistem arka planı notch için kullanılamaz.**
   - Acrylic yalnızca çerçeveli **ve** etkin pencerede çiziliyor.
   - Notch hiç etkinleşmemeli (`WS_EX_NOACTIVATE`, odak çalmamalı) ve çerçevesiz olmalı.
   - Köşe yarıçapı hap şekline uymuyor.
2. **DComp efektleri masaüstünü bulanıklaştıramaz;** yalnızca kendi görsel ağacımıza uygulanıyor.
3. **İzinli yığınla şekilli gerçek bulanıklık mümkün değil.** Belgelenmiş ama izinli yığın dışında kalan yol Windows.UI.Composition'dır:
   - WinRT "Visual Layer": `Compositor.CreateHostBackdropBrush` + `ICompositorDesktopInterop::CreateDesktopWindowTarget`.
   - Bu yolun etkin olmayan pencerede çalışıp çalışmadığı ve bellek maliyeti **denenmedi**; izin gerektiriyor.
   - Belgelenmemiş `SetWindowCompositionAttribute` (ACCENT_ENABLE_ACRYLICBLURBEHIND) değişmez kural gereği **kullanılmaz**.
4. **Yedek görünüm (ton + gren) hazır** ve NF-01 bütçesini aşmıyor.

## Karar
Kullanıcıya soruldu; yanıt bu bölüme ve ADR'ye işlenecek.
