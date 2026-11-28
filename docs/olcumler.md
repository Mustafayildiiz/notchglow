# Ölçümler (NF-01, NF-02, NF-13)

Satırlar `tools/ng-measure` çıktısıdır: `cargo run -p ng-measure --release -- --name <exe> --secs 60 --scenario "<senaryo>"`.

**Yöntem**
- **CPU %** = Δ(çekirdek + kullanıcı zamanı) ÷ (Δduvar saati × mantıksal işlemci sayısı) × 100. Görev Yöneticisi "İşlemler" sekmesiyle aynı ölçek. `GetProcessTimes` ~15,6 ms tık çözünürlüğündedir: 60 s'lik ölçümde tek tık, tek çekirdek ölçeğinde ≈ %0,026 eder.
- **Döngü/s** = Δ`QueryProcessCycleTime` ÷ Δduvar saati. Tık çözünürlüğü yoktur; "gerçekten sıfır mı" sorusunu yanıtlar.
- **Bellek**: son örnekteki `WorkingSetSize` ve `PrivateUsage` (`GetProcessMemoryInfo`), MB = 1024².
- **Kapı (Faz 0, spike 01)**: boşta CPU ≤ %0,05 ve Görev Yöneticisi'nde %0. NF-02 hedefi: < 15 MB.
- Ölçüm sırasında fare ve klavye kullanılmaz; süreç başladıktan en az 10 s sonra başlanır.

| Tarih | Commit | Senaryo | CPU % | Döngü/s | Working set MB | Private MB | Yöntem |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-11-28 | faz-0/iskelet (ilk commit öncesi çalışma ağacı) | app iskeleti boşta (DemoModule, görünür pencere yok, release) | 0.000 | 17077 | 7.70 | 1.07 | ng-measure 60s (GetProcessTimes, QueryProcessCycleTime, GetProcessMemoryInfo); başlatmadan 10 s sonra; 16 mantıksal işlemci |
