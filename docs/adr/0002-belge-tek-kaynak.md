# ADR 0002: Belgelerde konu bazlı tek kaynak

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi

## Bağlam
Proje iki yerde belgeleniyor: herkese açık GitHub deposu ve geliştiricinin yerel Obsidian kasası. Aynı içeriğin iki kopyası zamanla ayrışır. Obsidian'ı tek kaynak yapmak da olmaz, çünkü depoyu okuyan biri kasaya erişemez.

## Karar
Her konunun tek bir kaynağı vardır:

| Konu | Kaynak | Diğer taraf |
| --- | --- | --- |
| Spike raporları, ölçümler, izlenebilirlik, ADR'ler, CLAUDE.md | Depo (`docs/`) | Obsidian kısa özet + GitHub bağlantısı verir |
| SRS | Claude Docs canlı belgesi (+ Obsidian kopyası) | Depo yalnızca kimliklere atıf yapar |
| Yol haritası, değişiklik günlüğü, TODO, kararlar | Obsidian | Depo kopyalamaz |

Kullanıcı oturumdayken faz planı depoya (`docs/plan/`) yazılmaz; plan Obsidian yol haritasında yaşar. Yalnızca kullanıcı yokken plan `docs/plan/faz-N.md` olarak kaydedilir.

## Sonuçlar
- Aynı tablo iki yerde elle güncellenmez.
- Obsidian notları depodaki teknik ayrıntıya bağlantı verir.
