# ADR 0021: Odak modunun karartma penceresi

- **Tarih:** 2026-12-05
- **Durum:** Kabul edildi
- **İlgili:** F-01..F-06, N-07, NF-02, NF-04, S-06, V-03, ADR 0008, ADR 0011

## Bağlam
Aktif pencerenin dışı karartılmalı; başka süreçlerin pencerelerine dokunulmamalı, tıklamalar geçmeli, boşta işlemci ve ek bellek en az olmalıdır.

## Karar
- **Odak modu `ng-notch` içindedir**, ayrı modül değildir: GPU cihazını, temayı ve kabuk kancalarını paylaşır; ikinci bir D3D cihazı belleği artırırdı.
- **Yerleştirme:** arka plandaki süreçte `HWND_TOP` etkisiz kaldığı için "her zaman üstte" pencere aktifken karartma önce topmost yapılıp geri alınır. Ön plan bildirimi z sırası oturmadan gelebildiği için geçişin sonunda delikler ve sıra bir kez yeniden okunur.
- **Karartma aktif uygulamanın hemen altındaki, topmost olmayan, tıklamaları geçiren penceredir** (`PopupWindow::new_dim`, `place_after`). Yalnızca kendi penceremizin z sırası değişir. Sahipli pencerelerde çapa sahip zincirinin en altıdır; "her zaman üstte" bir pencere aktifse karartma topmost olmayanların en üstüne konur. Görev çubuğu, notch ve diğer topmost pencereler kararmaz.
- **Yönetici izinli aktif pencere** (ör. Görev Yöneticisi): Windows, karartmanın onun hemen altına konmasına izin vermez (kullanıcı denemesi 2026-12-05: günlükte `focus_window`, önceki uygulama da parlak kalıyordu). Bu durumda karartma topmost olmayanların en üstüne konur ve pencerenin dikdörtgeni delik açılır (`focus_cover`, `focus::window_holes`). Sonuç: köşe yuvarlaklarında birkaç piksel parlak kalır; pencere sürüklenirken delik kısa gecikmeyle izler.
- **Ekran boyunda arabellek yoktur:** 8×8 tek renkli swapchain compositor'da monitör boyuna büyütülür (`ng_render::Scrim`).
- **Geçiş (F-04) iki katmanın opaklık animasyonudur** (240 ms). Yeni pencere hemen parlar; eskisi yeni katman belirirken kararır. Sönen katman `(1 − t) / (1 − α·t)` eğrisiyle iner, toplam karanlık sabit kalır.
- **Beyaz liste (F-03) pencere bölgesinde deliktir:** listedeki sürecin, üstündeki listede olmayan pencerelerin örtmediği kısmı bölgeden çıkarılır. Eşleşme süreç dosyasının adıyladır (`[focus] allow`; UWP'de barındırılan uygulamanın adı).
- **Olaylar:** ön plan, taşıma, küçültme kancaları; odak açıkken konum kancası; yalnızca listedeki süreçler için kapanma/gösterme/gizleme ve konum kancaları. Polling yok; kapalıyken pencere de kanca da yoktur.
- **Pomodoro (F-05)** sunum olaylarındaki evreden izlenir; odak evresi açar, mola kapatır, sıfırlama yalnızca kendiliğinden açılanı kapatır.
- **Ayar:** `[focus]` `scope = "active" | "all"`, `auto`, `allow`, `hotkey` (varsayılan `Win+Alt+O`, boş = kapalı; `Win+Alt+F` kullanıcının makinesinde başka programda kayıtlı olduğu için 2026-12-05'te değiştirildi). Açılışta odak modu kapalıdır.

## Sonuçlar
- Karartmanın birleştirme yükü uygulamada değil DWM'dedir; ölçümde `dwm.exe` de izlenir.
- Beyaz listedeki bir uygulamanın, o sırada izlenmeyen yeni penceresi ancak sonraki pencere olayında delik açar.
- Aynı süreçten sahipsiz ikinci pencere aktif pencere sayılmaz, kararır.
