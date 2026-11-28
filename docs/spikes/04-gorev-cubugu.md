# Spike 04: Windows görev çubuğunu gizleme ve Explorer yeniden başlaması

- **Tarih:** 2026-11-28
- **SRS:** T-06, T-14, NF-05, SRS 8.3 (Explorer etkileşimi riski)
- **Kod:** `spikes/04-gorev-cubugu/`. Kullanım: `spike-04-taskbar --restore` ve `spike-04-taskbar --hide --watchdog N`.
- **Makine:** 2 monitör (birincil + ikincil görev çubuğu), kullanıcının gerçek oturumu (kullanıcı onayıyla)

## Güvenlik sırası
1. **Önce geri yükleme yolu test edildi.** `--restore` görev çubukları görünürken çalıştırıldı: 2 pencere bulundu, `SW_SHOWNA` zararsız, çalışma alanı değişmedi.
2. **Gizlemeden önce koşulsuz geri açma zamanlayıcısı kuruldu** (40 s; yalnızca spike'ta). Ek güvenceler:
   - `SetConsoleCtrlHandler` (Ctrl+C / konsol kapatma)
   - panik kancası
   - `WM_ENDSESSION`
3. Gizlendikten 4 s sonra Explorer yeniden başlatıldı (`taskkill /f /im explorer.exe` + `explorer.exe`).
4. Zamanlayıcı görev çubuklarını geri getirdi. Bağımsız `--restore` kontrolüyle görünür oldukları doğrulandı.

## Yöntem
- Pencereler `EnumWindows` ile sınıf adına göre bulunur: `Shell_TrayWnd` (birincil) ve `Shell_SecondaryTrayWnd` (her ikincil monitör). Gizleme `ShowWindow(SW_HIDE)`, gösterme `ShowWindow(SW_SHOWNA)` ile yapılır.
- `RegisterWindowMessageW("TaskbarCreated")` yayını gizli bir üst düzey pencereyle dinlenir; mesaj-yalnız pencere yayın almaz.

## Ölçüm (zaman çizelgesi)

| t | Olay |
| --- | --- |
| 0,024 s | 2 pencere gizlendi. Birincil hemen `görünür=false`; ikincil ilk sorguda hâlâ `görünür=true` (aşağıda not). |
| ~4 s | Explorer sonlandırıldı ve yeniden başlatıldı |
| 10,004 s | `TaskbarCreated` alındı (Explorer başlangıcından ~6 s sonra) |
| 10,123 s | Yeni pencereler yeniden gizlendi (**119 ms**) |
| 11,620 s | 1,5 s sonraki kontrol: yeni birincil ve ikincil çubuk gizli |
| 40,023 s | Otomatik zamanlayıcı geri yükledi; ikisi de görünür |

Birincil çalışma alanı (DPI farkında olmayan süreçten): her aşamada `0,0 – 1536×912`. **Gizlemek çalışma alanını değiştirmiyor.**

## Bulgular
1. **T-06 karşılanabiliyor:** gizleme ve `TaskbarCreated` sonrası yeniden gizleme çalışıyor, ikincil monitör çubukları dahil.
2. **Kısa görünme:** Explorer yeniden başlarken görev çubuğu `TaskbarCreated` gelene kadar (~6 s) ve sonrasında 119 ms görünüyor. Explorer'ın başlangıcı yavaş olduğu için bu süre bizim elimizde değil.
3. **İkincil çubuk zamanlaması:** gizlemeden hemen sonraki sorguda ikincil çubuk görünür göründü. Explorer'ın ikincil çubukları kendi kendine yeniden göstermesine karşı ürün, bu pencerelerin görünürlük olaylarını izleyip yeniden gizlemeli. Bunun için `SetWinEventHook(EVENT_OBJECT_SHOW)` kullanılır; olay güdümlüdür, polling değildir (Faz 5).
4. **Çalışma alanı serbest kalmıyor:** gizlenen görev çubuğunun ayırdığı alan (birincil monitörde alt ~48 DIP) ayrılmış kalıyor. NotchGlow taskbar'ı kendi AppBar alanını da ayırınca (T-01) altta çift boşluk oluşur.
   - **ÖNERİ (Faz 5):** belgelenmiş `SHAppBarMessage(ABM_SETSTATE, ABS_AUTOHIDE)` ile Windows görev çubuğu otomatik gizlemeye alınır, böylece alanı serbest kalır. Bu, kullanıcının ayarını değiştirir; T-14'te ve çıkışta eski durum geri yüklenmelidir.
   - Bu spike'ta denenmedi.
5. **Belgelenmemiş sözleşme riski:** sınıf adları (`Shell_TrayWnd`, `Shell_SecondaryTrayWnd`) belgelenmiş bir API sözleşmesi değil; `TaskbarCreated` ve `ShowWindow` belgelenmiş. Bu, SRS 8.3'teki "kırılgan" riskiyle uyumlu. Windows sürüm güncellemelerinde Faz 5 test listesine eklenir.
6. **Geri yükleme güvencesi:** yalnızca `--restore` yolu ve otomatik zamanlayıcı fiilen denendi, ikisi de çalıştı. Ctrl+C işleyicisi, panik kancası ve `WM_ENDSESSION` kodda var ama bu spike'ta **tetiklenmedi**; Faz 5'te test listesine eklenir. Uygulama çökerse görev çubuğu kendiliğinden geri gelmez; Explorer'ı yeniden başlatmak her zaman geri getirir.

## Karar
- T-06/T-14 yolu: `EnumWindows` + sınıf adı + `ShowWindow(SW_HIDE / SW_SHOWNA)`; `TaskbarCreated` ile yeniden gizleme; `EVENT_OBJECT_SHOW` ile gizli tutma (Faz 5).
- **Ürün güvenceleri:** panik kancası, oturum kapanışı, normal çıkış ve T-14'te geri yükleme. Ayrıca "Görev çubuğunu geri getir" kurtarma komutu: `notchglow.exe --restore-taskbar`.
- **SRS değişikliği gerekmiyor.** Çalışma alanı konusu Faz 5'te ÖNERİ olarak ele alınacak.
