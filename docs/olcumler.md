# Ölçümler (NF-01, NF-02, NF-13)

Satırlar `tools/ng-measure` çıktısıdır: `cargo run -p ng-measure --release -- --name <exe> --secs 60 --scenario "<senaryo>"`.

**Yöntem**
- **CPU %** = Δ(çekirdek + kullanıcı zamanı) ÷ (Δduvar saati × mantıksal işlemci sayısı) × 100. Görev Yöneticisi "İşlemler" sekmesiyle aynı ölçek. `GetProcessTimes` ~15,6 ms tık çözünürlüğündedir: 60 s'lik ölçümde tek tık, tek çekirdek ölçeğinde ≈ %0,026 eder.
- **Döngü/s** = Δ`QueryProcessCycleTime` ÷ Δduvar saati. Tık çözünürlüğü yoktur; "gerçekten sıfır mı" sorusunu yanıtlar.
- **Bellek** (son örnek, MB = 1024²):
  - *Working set*: `WorkingSetSize` (paylaşılan DLL sayfaları dahil).
  - *Private WS*: `QueryWorkingSet` ile paylaşılmayan sayfalar. **Görev Yöneticisi'nin "Bellek" sütunu budur; NF-02 bu değerle değerlendirilir, hedef boşta < 15 MB; animasyon sonrası working set kırpılır** (ADR 0004, kabul edildi).
  - *Commit*: `PrivateUsage` (ayrılmış özel bellek; RAM'de olmayabilir).
- **Kapı (Faz 0, spike 01)**: boşta CPU ≤ %0,05 ve Görev Yöneticisi'nde %0. NF-02 hedefi: < 15 MB. Görev Yöneticisi eşdeğeri doğrulandı (aşağıdaki WMI satırı).
- Ölçüm sırasında fare ve klavye kullanılmaz; süreç başladıktan en az 10 s sonra başlanır.

| Tarih | Commit | Senaryo | CPU % | Döngü/s | Working set MB | Private WS MB | Commit MB | Yöntem |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-11-28 | faz-0/iskelet (ilk commit öncesi çalışma ağacı) | app iskeleti boşta (DemoModule, görünür pencere yok, release) | 0.000 | 17077 | 7.70 | — | 1.07 | ng-measure 60s; başlatmadan 10 s sonra |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod A, boşta 60 s (demo: 6 aç/kapa) | 0.010 | 19673504 | 47.41 | — | 29.05 | ng-measure 60s; 30 s tekrarında %0,000 / 52 645 döngü/s → gürültü |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, boşta 60 s | 0.000 | 44854 | 35.49 | — | 24.56 | ng-measure 60s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod C, boşta 60 s | 0.000 | 45754 | 44.78 | — | 28.36 | ng-measure 60s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, boşta, varsayılan bağdaştırıcı (iGPU) | 0.000 | 53571 | 35.57 | 15.38 | 24.73 | ng-measure 30s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, `--gpu max` (RX 6700S) | 0.000 | 68422 | 59.97 | 32.11 | 48.88 | ng-measure 30s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, `--st` (tek iş parçacıklı D3D) | 0.000 | 47993 | 35.54 | 15.36 | 24.57 | ng-measure 30s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, `--trim` (animasyon sonrası working set kırpma) | 0.000 | 77207 | 2.31 | 0.98 | 25.11 | ng-measure 30s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, kırpma + 4 animasyon daha | 0.000 | 84606 | 5.59 | 1.82 | 24.47 | ng-measure 30s; ilk kare 1,97 ms, geç kare 0 |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod A, sürekli animasyon (500 ms'de bir) | 0.723 | 229348492 | 35.54 | 15.43 | 24.72 | ng-measure 30s |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod B, sürekli animasyon | 0.000* | 235445998 | 35.73 | 15.56 | 24.88 | ng-measure 30s; *tık tabanlı sayaç vsync'e hizalı işi kaçırıyor, döngü sayısına bakın |
| 2026-11-28 | 4ac1224+spike-01 | spike 01 mod C, sürekli animasyon | 0.003 | 1425045 | 35.62 | 15.59 | 24.58 | ng-measure 30s; uygulama kare üretmiyor |
| 2026-11-28 | d657f6d+spike-03 | spike 03 bölge yolu (hover izleme kurulu), boşta | 0.000 | 49260 | 35.46 | 15.30 | 24.36 | ng-measure 30s |
| 2026-11-28 | a4e2d4c+spike-02 | spike 02 gren yedeği (açık panel), boşta | 0.000 | 64052 | 37.11 | 16.88 | 26.86 | ng-measure 20s |
| 2026-11-28 | a4e2d4c+spike-02 | spike 02 DComp Gauss (açık panel), boşta | 0.000 | 72403 | 35.38 | 15.38 | 24.46 | ng-measure 20s |
| 2026-11-28 | 0637580+spike-02b | spike 02b WinRT HostBackdrop (D3D yok), açık panel, boşta | 0.003 | 76888 | 11.34 | 1.20 | 1.78 | ng-measure 30s |
| 2026-11-28 | 0637580+spike-02b | spike 02b WinRT HostBackdrop + DComp/D2D içerik, boşta | 0.003 | 62951 | 37.71 | 15.74 | 24.89 | ng-measure 30s |
| 2026-11-28 | 517d9b0+spike-07 | spike 07 SMTC, müzik çalarken 90 s dinleme (kapak çözülmüş) | 0.002 | 641703 | — | 1.62 | 2.45 | süreç içi örnek (QueryProcessCycleTime, GetProcessTimes); D3D yok |
| 2026-11-28 | spike-07 ucu | spike 01 mod C boşta — Görev Yöneticisi eşdeğeri (`Win32_PerfFormattedData_PerfProc_Process`, Ayrıntılar sekmesinin kaynağı) | 0 (30/30 örnek) | — | — | 15.70 | — | 30 × 1 s WMI örneği; kırpma yok |
| 2026-11-28 | ec15aaa | **notchglow.exe** (release) Faz 1 adım 2 dilim 1: statik kapalı hap (Liquid Glass, Koyu, Yüzen Ada; D3D11 iGPU + D2D + DComp), boşta, 2 s sonra kırpma | 0.000 | 43342 | 2.25 | 0.94 | 28.80 | ng-measure 60s; başlatmadan 12 s sonra; tepe WS 48,42 MB (kırpmadan önce) |
| 2026-11-28 | 2db6fa7 | **notchglow.exe** (release) dilim 2: 6 aç/kapa (compositor clip animasyonu) sonrası kapalı, boşta, kırpma sonrası | 0.000 | 81388 | 2.18 | 0.76 | 24.89 | ng-measure 60s; başlatmadan 14 s sonra; tepe WS 36,89 MB |
| 2026-11-28 | c599779 | **notchglow.exe** dilim 3a: + efekt penceresi (dış gölge), 4 aç/kapa sonrası kapalı, boşta, kırpma sonrası | 0.000 | 91337 | 2.22 | 0.90 | 38.24 | ng-measure 60s; commit +13 MB (ikinci swapchain + D2D efektleri; ADR 0010) |
| 2026-11-28 | 4450270 | **notchglow.exe** dilim 4: + WinRT cam (HostBackdrop, Liquid Glass Koyu) + efekt penceresi, 4 aç/kapa sonrası kapalı, boşta, kırpma sonrası | 0.000 | 70336 | 2.26 | 0.88 | 37.68 | ng-measure 60s |
| 2026-11-28 | 6822288 | **notchglow.exe** dilim 5: Liquid Glass Koyu tam kabuk (cam + kenar ışığı + iç gölge + metin perdesi + gölge), 4 aç/kapa sonrası kapalı, boşta, kırpma sonrası | 0.000 | 84390 | 2.41 | 0.98 | 54.46 | ng-measure 60s; commit artışı D2D efekt kaynakları (iç gölge, gradyan) |
| 2026-11-28 | 6822288 | **notchglow.exe** dilim 5: Buzlu Cam Koyu (cam + gren), 4 aç/kapa sonrası kapalı, boşta, kırpma sonrası | 0.000 | 88787 | 2.24 | 0.91 | 42.59 | ng-measure 60s |
| 2026-11-28 | c8c2649 | **notchglow.exe** dilim 5: Liquid Glass Koyu tam kabuk, **40** aç/kapa sonrası kapalı, boşta, kırpma sonrası (commit büyüme denetimi: 4 aç/kapada 54,46 → 40'ta 55,34 MB, düzlükte) | 0.000 | 81647 | 0.73 | 0.30 | 55.34 | ng-measure 30s |
| 2026-11-28 | 77e5310 | **notchglow.exe** adım 3 ürün varsayılanı (dev özelliği yok): Akıllı görünürlük + Aktif monitör, 4 kanca kurulu; ön plan penceresi notch'u örtüyor (`hidden_covered`), boşta | 0.000 | 64107 | 2.58 | 1.08 | 37.08 | ng-measure 60s; başlatmadan 15 s sonra |
| 2026-11-28 | 77e5310 | adım 3: Liquid Glass Koyu, sabit görünürlük, 4 aç/kapa (gölge akışı, açılış/kapanış yayları) sonrası kapalı, boşta | 0.000 | 83959 | 2.41 | 0.98 | 53.48 | ng-measure 60s |
| 2026-11-28 | 77e5310 | adım 3: N-05 **her monitörde** (2 monitör, 6 pencere, paylaşılan GPU), Liquid Glass, sabit görünürlük, 4 aç/kapa sonrası boşta | 0.000 | 95729 | 2.59 | 1.08 | 54.82 | ng-measure 60s; tek monitöre göre commit +1,3 MB |
| 2026-11-28 | 77e5310 | adım 3: Akıllı mod, ön plandaki test penceresi üst kenarda sürükleniyor (382 hareket / 10 s; LOCATIONCHANGE, notch'u örtüp açıyor) | 0.059 | 16482661 | 0.80 | 0.25 | 37.71 | ng-measure 10s; yük senaryosu, boşta değil |
| 2026-11-28 | 77e5310 | adım 3: Akıllı mod, gizli (konum kancası açık), kullanıcı bilgisayarı kullanırken | 0.000 | 57809 | 2.62 | 1.12 | 37.02 | ng-measure 30s |
| 2026-11-28 | 77e5310 | adım 3: sabit görünürlük, Liquid Glass görünür (konum kancası yok), kullanıcı bilgisayarı kullanırken | 0.026 | 10166488 | 2.16 | 0.86 | 54.36 | ng-measure 30s; yöntem dışı (fare/klavye kullanıldı); kapı ölçümü dokunulmadan tekrarlanacak |
| 2026-11-28 | 77e5310 | adım 3 ürün varsayılanı, tekrar, kullanıcı bilgisayarı kullanırken (görünürlük geçişi yok) | 0.018 | 7531034 | 2.62 | 1.10 | 37.06 | ng-measure 60s; yöntem dışı; kapı ölçümü dokunulmadan tekrarlanacak |
| 2026-11-28 | 45d6cda | **adım 3 kapı**: notchglow.exe ürün varsayılanı (Akıllı + Aktif monitör, 4 kanca), kullanıcı dokunmadan, boşta | 0.000 | 56789 | 2.58 | 1.08 | 33.90 | ng-measure 60s; başlatmadan 15 s sonra; ölçüm sırasında olay yok |
| 2026-11-28 | 45d6cda | **adım 3 kapı**: Liquid Glass Koyu görünür (sabit), 4 aç/kapa sonrası, kullanıcı dokunmadan, boşta | 0.000 | 103339 | 2.41 | 0.98 | 43.22 | ng-measure 60s; önceki %0,018–0,026 ölçümleri kullanıcı etkinliğindendi |
| 2026-11-29 | 1a594d7 | adım 4 erken bellek: ürün varsayılanı + medya modülü (bir oturum, duraklatılmış), pencere 368'lik panele göre; her zaman çizelgesi olayında tam okuma | 0.003 | 2563317 | 9.90 | 3.25 | 54.10 | ng-measure 60s; kullanıcı bilgisayarı kullanırken |
| 2026-11-29 | 88935e1 | adım 4: aynı, zaman çizelgesi olayında yalnızca o oturumun çizelgesi okunur | 0.000 | 399306 | 5.38 | 1.78 | 32.29 | ng-measure 60s; kullanıcı bilgisayarı kullanırken; kapı ölçümü kullanıcı dokunmadan yapılacak |
| 2026-11-29 | ff4917c | **adım 4 kapı 1**: ürün varsayılanı (Akıllı + Aktif), medya oturumu yok, kullanıcı dokunmadan | 0.000 | 127540 | 3.44 | 1.29 | 32.09 | ng-measure 60s; başlatmadan 15 s sonra |
| 2026-11-29 | ff4917c | **adım 4 kapı 2**: sabit görünür (Liquid Glass), Spotify duraklatılmış (dalga durgun), dokunmadan | 0.000 | 395260 | 5.88 | 2.17 | 57.91 | ng-measure 60s; geliştirici derlemesi `--config` |
| 2026-11-29 | ff4917c | **adım 4 kapı 3**: sabit görünür (Liquid Glass), Spotify çalıyor (dalga canlı, ilerleme akıyor), dokunmadan | 0.002 | 440559 | 6.05 | 2.25 | 46.10 | ng-measure 60s; geliştirici derlemesi `--config` |
| 2026-11-29 | ff4917c | **adım 4 kapı 4**: ürün varsayılanı (Akıllı), tarayıcıda video oynuyor, dokunmadan | 0.002 | 402081 | 5.66 | 2.02 | 32.50 | ng-measure 60s |
| 2026-11-29 | ff4917c | adım 4 dayanıklılık: aynı, sonraki 240 s (kullanıcı bilgisayarı kullanabildi) | 0.001 | 238680 | 7.54 | 2.45 | 32.59 | ng-measure 240s; commit sabit, Private WS +0,4 MB |
| 2026-11-29 | 8f504c2 | adım 5 erken bellek (NF-02): açık panel söz görünümü, sahte medya, gerçek LRCLIB HTTPS isteğinden sonra (WinHTTP + Schannel yüklü; sonuç bulunamadı) | 0.000 | 22015 | 9.55 | 3.04 | 56.18 | ng-measure 15s; geliştirici derlemesi `--fake-media --lyrics --state open`; önbellek önceden silindi |
| 2026-12-04 | 06b69a2 | **sözler dalı kapı 1**: ürün derlemesi, varsayılan ayar | 0.000 | 501627 | 6.66 | 2.60 | 41.79 | ng-measure 60s; başlatmadan 18 s sonra; tepe WS 73,08 MB (kırpmadan önce); kullanıcı bilgisayarı kullanabildi |
| 2026-12-04 | 06b69a2 | **sözler dalı kapı 2**: Liquid Glass görünür (sabit), kapalı, dalga durgun | 0.000 | 191635 | 9.41 | 2.92 | 38.69 | ng-measure 60s; geliştirici derlemesi, sahte medya çalıyor; kullanıcı bilgisayarı kullanabildi |
| 2026-12-04 | 06b69a2 | açık panel, senkron sözler (satır ve süre zamanlayıcıları) | 0.007 | 3158474 | 8.84 | 2.86 | 41.51 | ng-measure 45s; geliştirici derlemesi, sahte medya çalıyor; kullanıcı bilgisayarı kullanabildi; boşta değil |
| 2026-12-04 | 06b69a2 | süzülen söz penceresi açık (cam, senkron sözler), notch kapalı | 0.011 | 7505537 | 11.66 | 4.32 | 44.35 | ng-measure 45s; geliştirici derlemesi, sahte medya çalıyor; kullanıcı bilgisayarı kullanabildi; boşta değil |
| 2026-12-04 | 06b69a2 | süzülen söz penceresi ve ses çubuğu açık | 0.017 | 6974605 | 11.10 | 3.97 | 41.28 | ng-measure 45s; geliştirici derlemesi, sahte medya çalıyor; kullanıcı bilgisayarı kullanabildi; boşta değil |
| 2026-12-04 | 06b69a2 | 40 aç/kapa sonrası kapalı (birikme denetimi) | 0.000 | 62579 | 1.21 | 0.55 | 41.59 | ng-measure 45s; commit büyümedi |
| 2026-12-05 | d7eeb50 | **Faz 1 kapanış**: ürün derlemesi, kullanıcının ayarı, notch kapalı, kullanıcı dokunmadan | 0.000 | 540354 | 10.75 | 3.40 | 46.90 | ng-measure 60s; başlatmadan dakikalar sonra; tepe WS 74,19 MB (kırpmadan önce); tek monitör |
| 2026-12-05 | f9c4410 | canlı ayar (V-04): boşta, geliştirici derlemesi, geçici ayar, notch pencere altında gizli | 0.005 | 1432450 | 6.84 | 2.55 | 41.70 | ng-measure 60s; açılıştan 20 s sonra |
| 2026-12-05 | f9c4410 | canlı ayar: 29 ayar değişimi sonrası boşta | 0.000 | 281158 | 3.27 | 1.21 | 44.11 | ng-measure 60s |
| 2026-12-05 | f9c4410 | canlı ayar birikme denetimi: açılış / 50 / 150 / 250 değişim sonrası | 0.000 | — | 6.33 / 2.48 / 2.52 / 2.50 | 2.32 / 0.88 / 0.91 / 0.89 | 41.61 / 43.77 / 43.97 / 44.02 | ng-measure 5s; commit ilk değişimlerde ~2 MB artıp sabit kalıyor |
| 2026-12-05 | faz-2/pomodoro (commit öncesi çalışma ağacı) | Pomodoro boşta (seans yok), kapalı notch | 0.000 | 147516 | 8.02 | 2.53 | 37.26 | `dev` özellikli release, `--no-media`, `--pomodoro`; Liquid Glass sabit; ng-measure 120s |
| 2026-12-05 | faz-2/pomodoro (commit öncesi çalışma ağacı) | Pomodoro çalışıyor, kapalı notch (saniyede bir) | 0.007 | 3410588 | 9.09 | 3.07 | 37.73 | `dev` özellikli release, `--no-media`, `--pomodoro`; Liquid Glass sabit; ng-measure 120s |
| 2026-12-05 | faz-2/pomodoro (commit öncesi çalışma ağacı) | Pomodoro duraklatılmış, kapalı notch | 0.000 | 70017 | 2.88 | 1.23 | 39.66 | `dev` özellikli release, `--no-media`, `--pomodoro`; Liquid Glass sabit; ng-measure 60s |
| 2026-12-05 | faz-2/pomodoro (commit öncesi çalışma ağacı) | Pomodoro çalışıyor, açık panel (saniyede bir) | 0.023 | 6331258 | 9.77 | 3.50 | 40.34 | `dev` özellikli release, `--no-media`, `--pomodoro`; Liquid Glass sabit; ng-measure 60s |
| 2026-12-13 | `faz-3/agent-antigravity-klavye` (`2d281d9` üstü) | **NF-13:** agent çalışıyor ışığı (Antigravity `PreToolUse`, sabit kapalı notch, 8 adım/1,2 s nabız) | 0.052 | 31183574 | 7.94 | 2.62 | 38.92 | `dev` özellikli release, `--no-media`; ng-measure 30s (`--pid`), başlangıçtan 13 s sonra |
| 2026-12-14 | `364bf94` | **Faz 3 kapanış:** ürün derlemesi (tüm modüller etkin), boşta | 0.020 | 5051703 | 2.64 | 0.91 | 51.62 | ng-measure 60s; tepe WS 87,41 MB |
| 2026-12-16 | `bc45c5d` | **Faz 4 kapanış:** ürün derlemesi (tüm modüller etkin), boşta | 0.026 | 17457208 | 2.40 | 1.16 | 53.43 | ng-measure 60s; tepe WS 80,83 MB |

## DWM yükü (adım 4, 2026-11-29)
- **Yöntem:** `dwm.exe` yönetici izni olmadan açılamadığı için `ng-measure` ölçemiyor. Bunun yerine WMI `Win32_PerfFormattedData_PerfProc_Process` (`PercentProcessorTime`) ~1 s arayla 18–55 kez örneklendi.
- **Değerler** tek çekirdek ölçeğindedir (%100 = bir mantıksal işlemci; 16 işlemcide toplamın 1/16'sı). Ölçüm sırasında kullanıcı dokunmadı.
- Notch'un kendi süreci bütün satırlarda ~%0 kaldı. Yük DWM'de: notch görünürken compositor'u her karede çizmeye zorlayan iki şey var.

| Durum | DWM % (tek çekirdek) |
| --- | --- |
| Notch kapalı (süreç yok) | 0,00 |
| Düz tema, görünür, dalga durgun | 0,28 |
| Liquid Glass, görünür, `--no-glass` (ton yedeği) | 0,00 |
| Liquid Glass, görünür, cam açık, dalga durgun | 6,4–15,2 |
| Düz tema, görünür, dalga canlı (Spotify çalıyor) | 16,9 |
| Liquid Glass, görünür, cam açık, dalga canlı | 25,9–31,1 |

**Sonuçlar (kullanıcıya soruldu):**
- **Canlı ses dalgası (M-03):** sürekli bir compositor animasyonudur; DWM'e tek çekirdeğin ~%17'si kadar yük getirir.
- **Cam bulanıklığı (HostBackdropBrush, ADR 0006):** notch görünürken, içerik durgun olsa da DWM'e %6–15 yük getirir. Bu adım 2'den beri vardır; daha önce ölçülmemişti.

**Kullanıcı kararları (2026-11-29):**
- **Ses dalgası kısa oynar:** çalma başlayınca, şarkı değişince ve fare notch'a gelince 5 s (`WAVE_BURST`); açık panelde sürekli.
- **Cam şimdilik kalır:** görsel ince ayar turunda yeniden ölçülecek.

**Doğrulama:**
- **Dalga durgunken:** kısa oynama sonrası kapalı notch'ta dalga durgun kalır. Durgun dalgada DWM %0,28'dir (yukarıdaki dokunulmadan ölçüm).
- **Uygulama sonrası tekrar ölçüm:** sonuç net değil. Arka planda tarayıcı videosu oynarken DWM taban çizgisi notch yokken bile %19–25'ti.

## DWM yükü (sözler dalı, 2026-12-04, `06b69a2`)
Aynı yöntem, 20 örnek, tek çekirdek ölçeği. Kullanıcı bilgisayarı kullanabildiği için değerler kabadır: NotchGlow yokken baştaki taban %10,9 (ortanca 14), sondaki taban %0.

| Durum | Ortalama % | Ortanca % |
| --- | --- | --- |
| Ürün derlemesi, varsayılan ayar | 0,4 | 0 |
| Liquid Glass görünür, cam açık, kapalı, dalga durgun | 0,0 | 0 |
| Açık panel, sözler (dalga canlı) | 10,9 | 10 |
| Süzülen söz penceresi (cam) | 2,1 | 0 |
| Süzülen söz penceresi ve ses çubuğu | 7,2 | 5 |
| 40 aç/kapa sonrası kapalı | 0,0 | 0 |

- 2026-11-29'da görünür cam, içerik durgunken %6–15 ölçülmüştü; bu ölçümde %0. Cam yükü arkadaki pencere değiştikçe oluşur, bu yüzden arkada video oynarken yine artabilir.
- Açık panelin yükü canlı ses dalgasındandır ve panel kapanınca biter (kullanıcı kararı 2026-11-29).

## DWM yükü (Pomodoro dalı, 2026-12-05)
2026-11-29 yöntemi (WMI), 20 örnek, tek çekirdek ölçeği; Liquid Glass görünür ve sabit, medya yok. Kullanıcı bilgisayarı kullanabildiği için değerler kabadır.

| Durum | Ortalama % (iki tur) | Ortanca % |
| --- | --- | --- |
| NotchGlow yok (üç tur) | 0,5 / 0,0 / 0,0 | 0 |
| Seans yok, kapalı notch | 0,0 / 0,2 | 0 |
| Pomodoro çalışıyor, kapalı notch (saniyede bir) | 0,0 / 0,0 | 0 |

- Saniyelik yeniden çizim DWM'de ölçülebilir yük getirmedi; kapalı hapta dakika:saniye kalır.

## Odak modu (`faz-2/odak`, 2026-12-05, `fab80a9`)
`ng-measure` 60 s, başlatmadan 12 s sonra; Liquid Glass Koyu, sabit görünürlük, medya yok. DWM: WMI, 20 örnek, tek çekirdek ölçeği; kullanıcı masaüstünde başka uygulamalar açıkken, kabadır.

| Tarih | Sürüm | Senaryo | CPU % | Döngü/s | WS MB | Özel WS MB | Özel bellek MB | Yöntem |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-05 | fab80a9 | odak kapalı, boşta | 0.000 | 390754 | 8.07 | 2.54 | 37.05 | ng-measure 60s |
| 2026-12-05 | fab80a9 | odak açık, boşta | 0.000 | 235623 | 7.86 | 2.45 | 37.82 | ng-measure 60s |

| Durum | DWM ortalama % | Ortanca % |
| --- | --- | --- |
| NotchGlow yok (önce / sonra) | 0,3 / 0,0 | 0 |
| Odak kapalı | 6,6 | 5 |
| Odak açık | 5,6 | 5 |

- Karartma boşta işlemci eklemedi; özel bellek farkı +0,8 MB. DWM'de odak açık, kapalıdan yüksek ölçülmedi.
- Bu değerler aynı gün Pomodoro dalında ölçülen ~%0'dan yüksek olduğu için `origin/main` ile dönüşümlü karşılaştırıldı (aynı ayar, `dev` özellikli release, odak kapalı, 20 örnek):

| Tur | `origin/main` ortalama / ortanca % | `faz-2/odak` ortalama / ortanca % |
| --- | --- | --- |
| 1 | 3,3 / 0 | 7,4 / 8 |
| 2 | 2,0 / 0 | 2,3 / 0 |
| 3 | 2,3 / 0 | 6,6 / 5 |
| 4 | 3,0 / 3 | 4,3 / 5 |
| 5 | 2,1 / 0 | 2,5 / 3 |
| Ortalama | 2,5 | 4,6 |

- NotchGlow yokken aynı oturumlarda %0,0–0,3. Dal ortalaması daha yüksek, ama aralıklar örtüşüyor (iki turda neredeyse eşit) ve odak kapalıyken kodda pencere ya da ek kanca kurulmuyor (`focus_update` hemen döner). Sonuç kesin değil; sakin masaüstünde yeniden ölçülmeli.
