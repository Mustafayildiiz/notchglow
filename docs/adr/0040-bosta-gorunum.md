# 0040 — Boşta görünüm seçenekleri (B-01, B-02)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Boşta kapalı notch bugüne kadar yalnızca yerel saati (`SS:DD`) gösteriyordu. SRS `B-01` kullanıcıya kapalı hap içeriğini Saat, Tarih, Pil yüzdesi ve Boş hap arasından seçme olanağı verir; `B-02` ve `NF-04` ise zamanlayıcının yalnızca saat/tarih görünürken çalışmasını şart koşar.

## Karar

- **Ayar (`[notch] idle_content`):** `clock` (varsayılan), `date`, `battery`, `empty` değerleri hoşgörülü TOML okuma ve `SettingChange::IdleContent` ile Ayarlar › Notch altından canlı değiştirilir.
- **Görünüm (Figma `248:19868`–`248:19924`):**
  - `Clock`: `SS:DD` (`Inter` Semi Bold 13, `color/text-primary`).
  - `Date`: `i18n` kısa gün ve ay adlarıyla `"Cum, 27 Kas"` / `"Fri, 27 Nov"` (`Inter` Semi Bold 13, `color/text-primary`).
  - `Battery`: yüzde + 24×12 pil gövdesi (`Bileşen/Pil`; yüzde `Inter` Regular 12 `color/text-secondary`, doluluk şarjda `color/success`, %15 ve altında `color/danger`, diğer durumlarda `color/text-primary`; masaüstünde pil yoksa `"—"`).
  - `Empty`: metin ve pil çizilmez.
  - Boşta Işıl açıksa solda Işıl, seçilen içerik sağa dayalı kalır; kapalıysa içerik ortalanır.
- **Zamanlayıcı ve olay güdümlü pil (`B-02`, `NF-04`):**
  - `Clock` görünürken tek atımlık dakika sınırı zamanlayıcısı (`until_next_minute`).
  - `Date` görünürken tek atımlık gece yarısı zamanlayıcısı (`until_next_day`).
  - `Battery` ve `Empty` modlarında dakika zamanlayıcısı hiç kurulmaz; pil değişimleri yalnızca Windows'un `WM_POWERBROADCAST` (`PBT_APMPOWERSTATUSCHANGE`, `0x0A`) bildirimiyle okunup yeniden çizilir (`ng-platform::power`).
