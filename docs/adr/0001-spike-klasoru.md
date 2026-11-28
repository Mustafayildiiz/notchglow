# ADR 0001: Spike'lar ayrı crate'lerde

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** Faz 0 spike 01–07

## Bağlam
Faz 0'da yedi riskli varsayım (DirectComposition çizimi, bulanıklık, tıklama geçirme, görev çubuğunu gizleme, bildirim dinleyici, uçak modu ve kilit tuşları, SMTC) atılabilir denemelerle doğrulanacak. Ürün kuralı: `unsafe` yalnızca `ng-platform` ve `ng-render` içinde bulunur.

## Karar
- Her spike `spikes/NN-ad/` altında `spike-NN-ad` adlı ayrı bir bin crate'tir. Workspace üyesidir, böylece CI onu da derler; ama ürün crate'leri spike'lara bağımlı olamaz.
- Spike'larda `unsafe` serbesttir. `// SAFETY:` açıklaması yine yazılır, ama clippy sıkı denetimi uygulanmaz.
- CI'da sıkı clippy `--exclude "spike-*"` ile yalnızca ürün crate'lerine uygulanır. Spike'lar ayrı bir adımda yalnızca uyarı modunda denetlenir.
- Her spike `docs/spikes/NN-ad.md` raporuyla biter: ne denendi, ölçüm, karar.
- Kalıcı olacak kod spike'tan kopyalanmaz; ilgili ürün crate'inde kurallara uygun biçimde yeniden yazılır.

## Sonuçlar
- Ürün kodundaki `unsafe` sınırı anlamını korur.
- Spike kodu deneme hızında yazılabilir, CI'ı kırmaz.
