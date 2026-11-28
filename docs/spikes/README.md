# Faz 0 spike'ları — özet

Uygulama sırası 01 → 03 → 02 → 05 → 04 → 06 → 07. Her raporda ne denendiği, ölçümler ve karar bulunur. Ölçüm satırları `docs/olcumler.md` içindedir.

| # | Konu | Sonuç | Karar / ADR |
| --- | --- | --- | --- |
| [01](01-dcomp-pencere.md) | DComp + D2D şeffaf topmost pencere | Boşta CPU **%0,000** (60 s). 144 Hz'de geç kare yok. Compositor animasyonu, uygulama çizimine göre ~160× daha az döngü harcıyor. GPU sürücüsü private WS ~15 MB tutuyor. | Şekil = compositor animasyonu, içerik = waitable swapchain, iGPU. NF-02 ölçütü: ADR 0004 |
| [03](03-tiklama-gecirme.md) | Tıklama geçirme, hover | Pencere bölgesi 5/5 test. `HTTRANSPARENT` başka sürece geçirmiyor. Hover 0 ms açılıyor, 300 ms sonra kapanıyor, titreme yok. | Bölge: açık +8, kapalı +2 DIP. `SetBorderMode(SOFT)`. Topmost'u yeniden uygulama Faz 1'de |
| [02](02-bulaniklik.md) | Arka plan bulanıklığı | DWM Acrylic yalnızca çerçeveli + etkin pencerede çalışıyor. DComp bulanıklığı yalnızca kendi içeriğimize uygulanıyor. WinRT HostBackdrop etkin olmayan pencerede çalışıyor, hap şeklinde kırpılıyor, ek bellek ~1 MB. | ADR 0006 (yalnızca cam arka plan); yedek görünüm ton + gren |
| [05](05-bildirim-dinleyici.md) | UserNotificationListener, paketsiz exe | Liste okunuyor; `NotificationChanged` olayı paket kimliği istiyor. | ADR 0007: isteğe bağlı kimlik paketi (Faz 4) |
| [04](04-gorev-cubugu.md) | Windows görev çubuğunu gizleme | Gizleme ve `TaskbarCreated` sonrası yeniden gizleme (119 ms) çalışıyor; `--restore` ve otomatik zamanlayıcıyla geri yükleme çalışıyor (diğer kancalar tetiklenmedi). Çalışma alanı serbest kalmıyor. | Faz 5 ÖNERİ: `ABM_SETSTATE` otomatik gizleme |
| [06](06-olay-kaynaklari.md) | Caps/Num Lock, uçak modu | Raw Input 4/4, ~1 ms, E-11 süzgeci çalışıyor. Uçak modu belgelenmiş API ile Wi-Fi kapatmadan ayırt edilemiyor. | Raw Input. E-08 = "radyolar kapandı/açıldı" (belgelenmiş API) |
| [07](07-smtc.md) | SMTC | Olay güdümlü, çoklu oynatıcı, kapak 16 ms, oynat/duraklat çalışıyor. `MediaPropertiesChanged` gelmedi. | Ürün kuralları: yeniden abone olma, yeniden okuma, yerel ilerleme |

## SRS'e etkisi (öneriler; SRS'i kullanıcı günceller)
- **NF-02:** ölçüt Görev Yöneticisi "Bellek" (private working set); commit ayrıca raporlanır (ADR 0004).
- **2.3 / 3:** cam temaların arka planı için Windows.UI.Composition eklensin (ADR 0006).
- **5.8:** olay güdümlü bildirim için isteğe bağlı kimlik paketi gerekir (ADR 0007).
- **E-08:** "uçak modu" yerine "kablosuz radyolar kapandı/açıldı" (spike 06, kullanıcı kararı).
