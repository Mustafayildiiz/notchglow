# 0038 — Lisans: tüm hakları saklıdır

- Tarih: 2026-12-13
- Durum: Kabul
- Değiştirir: ilk MIT kararı (README, `Cargo.toml`, ADR 0014 sonuçları)

## Bağlam

Proje MIT ile yayımlanıyordu. Kullanıcı kodun kendi izni olmadan alınmasını istemiyor; MIT bunu engellemez.

## Karar

- `LICENSE`: "Tüm hakları saklıdır". Kodu izinsiz kopyalamak, değiştirmek, dağıtmak yasak; depoyu görüntülemek ve Issues açmak serbest; resmi Releases exe'si kişisel kullanım için serbest. Depo herkese açık kalır (güncelleyici GitHub Releases'ı herkese açık okur, ADR 0018).
- Her `.rs`, `.toml`, `.yml`, `.ps1` başlığı `SPDX-License-Identifier: LicenseRef-NotchGlow`. `tools/ng-tokens` üretilen dosyanın başlığını bu değerle yazar.
- `Cargo.toml` `license = "LicenseRef-NotchGlow"`; `deny.toml` `[licenses.private] ignore = true` (kendi crate'lerimiz yayımlanmaz, `publish = false`). Üçüncü taraf izin listesi (MIT, Apache-2.0, Unicode-3.0) aynı.
- Üçüncü taraf bileşenler (Rust kütüphaneleri, Inter OFL) kendi lisanslarında kalır; `THIRD-PARTY-LICENSES.txt` bunu söyler.
- Arayüzde Ayarlar › Hakkında lisans satırı "Tüm hakları saklıdır" yazar.

## Sonuçlar ve sınırlar

- Telif hakkı yalnızca kullanıcıdadır (depoda başka katkıcı yok); bu yüzden tek başına lisans değiştirebildi. Dışarıdan kod katkısı kabul edilmeden önce katkı sözleşmesi gerekir.
- **Geri alınamaz kısım:** `v0.1.0-alpha.1`–`v0.3.0-alpha.1` MIT ile yayımlanmıştı. O sürümleri ve kaynaklarını (etiketler, geçmiş commit'ler) alanlar MIT hakkıyla kullanmaya devam edebilir; yeni lisans yalnızca 2026-12-13'ten sonrasını bağlar. Gerçek bir hukuki görüş değildir; ticari kaygı varsa avukata danışılmalı.
- Eski sürüm notları ve yayımlanmış `LICENSE.txt` dosyaları değiştirilmez.
- SRS ve Obsidian'daki "MIT" ifadeleri kullanıcıda güncellenecek öneridir (SRS değiştirilmez).
