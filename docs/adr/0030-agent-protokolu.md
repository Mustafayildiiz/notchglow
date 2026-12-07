# ADR 0030: Agent durumu protokolü ve oturum takibi

- **Tarih:** 2026-12-08
- **Durum:** Kabul edildi
- **İlgili:** A-01..A-05, NF-04, NF-13; SRS 8.1 #7, #14

## Karar

- **Kütüphane önce:** `crates/ng-mod-agent` saf kod (protokol, oturum takibi, Claude Code eşlemesi).
  Named pipe, notch gösterimi ve hook istemcisi sonraki dilimlerde.
- **Protokol:** SRS 8.1 #14'teki satır başına JSON. Satır en çok 8 KiB; `v` 1 ve üstü; kimlikler en çok
  128 karakter; başlık 80, ayrıntı 200 karaktere kırpılır; denetim ve yön karakterleri atılır.
  Hatalı satır yok sayılır (A-04); günlüğe yalnızca red nedeni yazılır.
- **Oturumlar:** (kaynak, oturum) başına bir kayıt, en çok 8. Öne çıkan sıra: onay bekliyor, hata,
  çalışıyor, bitti. Eski `ts`'li mesaj yeni durumu ezmez. Haber gelmeyen oturum düşer: çalışıyor
  30 dk, bekliyor 2 sa, bitti 1 dk, hata 5 dk.
- **Claude Code:** `UserPromptSubmit`/`PreToolUse` çalışıyor, izin bildirimi bekliyor, `Stop` bitti.
  İstem metni ve araç girdisi alınmaz; başlık çalışma klasörünün adıdır.
