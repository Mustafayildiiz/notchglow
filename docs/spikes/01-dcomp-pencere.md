# Spike 01: Şeffaf topmost DirectComposition + Direct2D penceresi

- **Tarih:** 2026-11-28
- **SRS:** N-01, N-02, N-03, NF-01, NF-02, NF-03, NF-13
- **Kod:** `spikes/01-dcomp-pencere/` (ölçüm betiği `olc.sh`)
- **Makine:** Windows 11 (10.0.26300), 16 mantıksal işlemci, AMD Radeon iGPU + RX 6700S dGPU, birincil ekran 144 Hz, ölçek %125

## Soru
Kapalı hap ↔ açık panel geçişini yaylı animasyonla çizen bir pencere boşta %0 CPU ile çalışabilir mi? Kare üretiminin en ucuz yolu hangisi ve bellek maliyeti ne?

## Ne denendi
- **Pencere:** `WS_EX_NOREDIRECTIONBITMAP | TOPMOST | TOOLWINDOW | NOACTIVATE`, `WS_POPUP`, Per-Monitor V2 DPI.
- **Zincir:** D3D11 (BGRA) → DXGI composition swapchain (B8G8R8A8, premultiplied alpha, flip-sequential, 2 tampon) → D2D DeviceContext → DComp target/visual.
- **Ölçüler:** Yüzen Ada (Figma: kapalı 190×34, açık 420×168, üst boşluk 14). Açık köşe yarıçapı 28 varsayıldı. Yay 300/26/1 (`ng-anim`).
- **Üç kare yolu:**
  - **A:** Her karede `DCompositionWaitForCompositorClock`, ardından D2D çizim + `Present(0)`.
  - **B:** Waitable swapchain (`SetMaximumFrameLatency(1)`), `MsgWaitForMultipleObjectsEx` ile bekleme, `Present(1)`.
  - **C:** İçerik açık boyutta bir kez çizilir. Yay kübik Hermite parçalarına (1/60 s) çevrilip `IDCompositionAnimation::AddCubic` ile `IDCompositionRectangleClip`'in sol, sağ, alt ve 8 köşe yarıçapına bağlanır. Animasyonu compositor yürütür.
- **Boşta döngü:** her üç yolda da yalnızca `GetMessageW`. Animasyon bitince (`is_settled`) kare üretimi durur.
- **Bellek deneyleri:** bağdaştırıcı seçimi (`EnumAdapterByGpuPreference`), `D3D11_CREATE_DEVICE_SINGLETHREADED`, animasyon sonrası `SetProcessWorkingSetSizeEx(-1, -1)`.

## Ölçüm
Ayrıntılı satırlar `docs/olcumler.md` içinde.

| Durum | CPU % (tık) | Döngü/s | WS MB | Private WS MB | Commit MB |
| --- | --- | --- | --- | --- | --- |
| Mod A, boşta 60 s | 0,010 → tekrarında 0,000 | 19,7 M → 52 K | 47,4 | — | 29,1 |
| Mod B, boşta 60 s | **0,000** | 45 K | 35,5 | — | 24,6 |
| Mod C, boşta 60 s | **0,000** | 46 K | 44,8 | — | 28,4 |
| Mod B, iGPU (varsayılan), 30 s | 0,000 | 54 K | 35,6 | 15,4 | 24,7 |
| Mod B, dGPU, 30 s | 0,000 | 68 K | 60,0 | 32,1 | 48,9 |
| Mod B, `--st` | 0,000 | 48 K | 35,5 | 15,4 | 24,6 |
| Mod B, animasyon sonrası kırpma | 0,000 | 77 K | **2,3** | **0,98** | 25,1 |
| Kırpma + 4 animasyon daha | 0,000 | 85 K | 5,6 | 1,8 | 24,5 |
| Mod A, sürekli animasyon | 0,723 | 229 M | — | — | — |
| Mod B, sürekli animasyon | 0,000* | 235 M | — | — | — |
| Mod C, sürekli animasyon | 0,003 | **1,4 M** | — | — | — |

**Kare düzgünlüğü (NF-03):** A ve B'de 144 Hz'de 456/456 kare zamanında. Medyan kare aralığı 6,94 ms, en büyüğü 7,36 ms, geç kare (> 1,5× medyan) 0. Kırpmadan sonraki ilk tetikte tetikten ilk kareye 1,97 ms (normalde 0,5 ms).

**Yöntem bulgusu:** `GetProcessTimes` tık tabanlıdır. Vsync'e hizalı kısa işler tık gelmeden uykuya geçtiği için CPU zamanına yazılmayabilir: mod B'de %0,000 görünüyor ama gerçekte saniyede 235 M döngü harcıyor. Animasyon maliyetini karşılaştırırken **döngü/s** kullanılmalı. Boşta durumda ise iki ölçüt de sıfıra yakındır (~50 K döngü/s ≈ bir çekirdeğin %0,001'i).

## Karar
1. **Kapı sağlandı (NF-01).** B ve C yollarında boşta CPU %0,000 (60 s) ölçüldü; döngü sayısı da önemsiz. Mod A'nın ilk ölçümdeki %0,010'u tekrarlanmadı.
2. **Ürün kare yolu (karma):**
   - **Şekil geçişleri** (hap ↔ panel, kısa genişleme, köşe yarıçapı, opaklık) **C** ile yapılır: compositor animasyonu (`IDCompositionAnimation` + `RectangleClip`/transform/opacity). Uygulama kare üretmez; B'ye göre ~160 kat daha az döngü harcar (NF-13).
   - **İçerik animasyonları** (ses dalgası, ilerleme, metin değişimi) **B** ile yapılır: waitable swapchain ve yalnızca içerik değişirken çizim.
   - A'nın B'ye üstünlüğü yok ve yalnızca Windows 11'de var; kullanılmayacak.
3. **Bağdaştırıcı:** D3D cihazı her zaman `DXGI_GPU_PREFERENCE_MINIMUM_POWER` ile seçilir. dGPU belleği iki katına çıkarır ve hibrit sistemlerde dGPU'yu uyandırır.
4. `D3D11_CREATE_DEVICE_SINGLETHREADED` belleği değiştirmedi. Tek UI iş parçacığı olduğu için yine de kullanılabilir (zararsız).
5. **Bellek (NF-02): kullanıcı kararı gerekiyor.** D3D + D2D + DComp yığını, AMD iGPU sürücüsüyle boşta private WS 15,4 MB, commit 25 MB tutuyor. Sürücünün payı uygulamanın kendisinden (iskelet: 1 MB) çok büyük.
   - Animasyon bittikten sonra working set kırpılırsa (`SetProcessWorkingSetSizeEx(-1, -1)`, belgelenmiş API) Görev Yöneticisi'nde görünen bellek 1–2 MB'a iner. Bedeli: sonraki ilk kare +1,5 ms, geç kare yok.
   - Commit (ayrılmış bellek) ise 25 MB'ın altına inmiyor.
   - Seçenekler ve öneri: ADR 0004 (önerildi, onay bekliyor).

## Sınırlar ve açık noktalar
- **Tıklama:** pencere açık boyutta olduğu için şeffaf alan tıklamaları yutuyor. Bu spike 03'ün konusu.
- **DPI:** `WM_DPICHANGED` ve monitör değişimi bu spike'ta ele alınmadı (Faz 1, N-05/N-06).
- **Görsel karşılaştırma:** spike'ta Figma'yla karşılaştırılacak tema çizimi yok. Ekran görüntüleri arka planda kişisel ekran içeriği göründüğü için depoya konmadı; Faz 1'de nötr arka plan penceresiyle alınacak.
- **Kapsam:** ölçümler tek bir makinede yapıldı (AMD). NVIDIA/Intel sürücülerinde bellek farklı olabilir; CI'da GPU yok.
