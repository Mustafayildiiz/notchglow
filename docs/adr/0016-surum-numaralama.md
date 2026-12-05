# ADR 0016: Sürüm numaralama ve yayın

- **Tarih:** 2026-12-04
- **Durum:** Kabul edildi
- **İlgili:** NF-12, S-09, SRS 8.2 "sürüm numaralama düzeni"

## Bağlam
Kullanıcı her sürümde exe'nin GitHub Releases'ta, sürüm numarasıyla yayımlanmasını istedi (2026-12-04). Ürün henüz geliştirme aşamasında.

## Karar
**Numara:** SemVer. Tek kaynak kök `Cargo.toml` içindeki çalışma alanı sürümüdür; menü ve söz servisine giden User-Agent oradan okur.
- Faz 1 sürerken `0.1.0-alpha.N`; her yayında N bir artar.
- Faz 1 tamamlanınca gerekirse `0.1.0-beta.N`, sonra `0.1.0`. Faz 2 sürerken `0.2.0-…`. v1 (Faz 1 ve 2) `1.0.0`.
- Ön sürüm adları yalnızca `alpha`, `beta`, `rc` (metin olarak bu sırayla karşılaştırılır) ve numaradan önce nokta: `alpha.10`, `alpha.9`'dan büyüktür.

**Yayın:**
1. Sürüm numarası ve `docs/surum-notlari/<sürüm>.md` aynı PR'da `main`'e girer.
2. `main`'deki commit `v<sürüm>` ile etiketlenir. CI etiketi Cargo sürümüyle karşılaştırır, exe'yi derler ve taslak sürüm açar.
3. Taslaktaki exe kullanıcının bilgisayarında imzalanır ve `.sig` dosyası taslağa yüklenir (ADR 0018). İmzasız sürümü kurulu uygulamalar görmez.
4. Taslak yayımlanır; `-` içeren sürümler "pre-release" işaretlenir.
- Her yayın (etiket ve yayımlama) ayrıca kullanıcı onayı ister.

**Dosyalar:** `NotchGlow-<sürüm>-x64.exe`, aynı adla `.sha256` ve `.sig`, `LICENSE.txt`, `Inter-OFL.txt`, `THIRD-PARTY-LICENSES.txt`.

**Taşınabilirlik:** Yayın derlemesi C çalışma zamanını exe'ye gömer (`crt-static`); CI `vcruntime` bağlantısı görürse durur.

## Sonuçlar
- Exe Authenticode imzasızdır; SmartScreen uyarır. Güncelleme imzası ayrıdır (ADR 0018).
- GitHub'ın `releases/latest` adresi ön sürümleri vermez; güncelleme denetimi sürüm listesini okur.
- Bağımlılıkların lisans metinleri `THIRD-PARTY-LICENSES.txt` dosyasındadır; `cargo run -p ng-notices` üretir, bağımlılık değişip dosya eskirse test kalır.
