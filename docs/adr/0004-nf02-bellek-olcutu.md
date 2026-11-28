# ADR 0004: NF-02 bellek ölçütü ve boşta working set kırpma

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi (kullanıcı onayı 2026-11-28)
- **İlgili:** NF-02, NF-01, spike 01

## Bağlam
NF-02 der ki: "v1'de boşta çalışan süreç için hedef bellek 15 MB'ın altındadır (ölçüm sonrası güncellenir)." Hangi bellek ölçütünün kastedildiği yazmıyor.

Spike 01 ölçümleri (AMD iGPU, %125 ölçek):

| Ölçüt | Uygulama iskeleti (GPU yok) | DComp + D2D pencere | + animasyon sonrası kırpma |
| --- | --- | --- | --- |
| Görev Yöneticisi "Bellek" (private working set) | ~1 MB | 15,4 MB | 1,0–1,8 MB |
| Working set (paylaşılan DLL'ler dahil) | 7,7 MB | 35,5 MB | 2,3–5,6 MB |
| Commit (PrivateUsage) | 1,1 MB | 24,6 MB | 24,5 MB |

Bellek GPU sürücüsünün kullanıcı modu bileşeninden geliyor; uygulamanın kendi payı ~1 MB. dGPU seçilirse değerler iki katına çıkıyor.

## Seçenekler
1. **Ölçüt = Görev Yöneticisi "Bellek" (private working set) + animasyon sonrası kırpma (önerilen).**
   - Bir animasyon bittikten ve notch boşta kaldıktan ~2 s sonra `SetProcessWorkingSetSizeEx(GetCurrentProcess(), -1, -1)` çağrılır. Belgelenmiş bir API'dir.
   - Görev Yöneticisi'nde 1–2 MB görünür; hedef rahatça tutar.
   - Bedeli: sonraki ilk kare +1,5 ms (soft page fault), geç kare 0.
   - Commit 25 MB kalır. Bu, RAM'de değil sayfa dosyası karşılığında ayrılmış bellektir.
2. **Ölçüt = private working set, kırpma yok.** 15,4 MB ile sınırda; notch içeriği (kapak, metin, tema) eklendikçe aşılır. NF-02 "~20 MB" olarak güncellenir.
3. **Ölçüt = commit.** D3D yığınıyla < 15 MB mümkün değil (yalnızca sürücü ~24 MB). NF-02 "~30 MB" olarak güncellenir.
4. **GPU yığınını boştayken bırakmak.** Notch uzun süre boşta kalınca D3D/D2D/DComp cihazları yok edilir. Kapalı hap başka bir yolla gösterilmeye devam etmek zorunda olduğu için karmaşık bir yol; ilk hover'da cihaz yeniden kurulur (~50–100 ms gecikme tahmini, ölçülmedi). Önerilmez.

## Öneri
Seçenek 1.
- NF-02 metni şöyle netleştirilebilir: "Boşta Görev Yöneticisi 'Bellek' (private working set) < 15 MB; commit ayrıca raporlanır."
- `ng-measure` üç değeri de yazar; `docs/olcumler.md` her fazda üçünü de kaydeder.

## Karar
Seçenek 1 kabul edildi.
- NF-02, Görev Yöneticisi "Bellek" sütunuyla (private working set) değerlendirilir. Hedef: boşta < 15 MB.
- Bir animasyon bittikten ve notch boşta kaldıktan sonra working set kırpılır (`SetProcessWorkingSetSizeEx(-1, -1)`). Uygulama yeri: `ng-platform` (Faz 1).
- Working set ve commit her ölçümde ayrıca raporlanır.
- SRS önerisi (kullanıcı günceller): NF-02 metni "Boşta Görev Yöneticisi 'Bellek' (private working set) < 15 MB; commit ayrıca raporlanır" olarak netleştirilebilir.
