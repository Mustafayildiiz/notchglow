# ADR 0033: Claude Code hook istemcisi

- **Tarih:** 2026-12-10
- **Durum:** Kabul edildi
- **İlgili:** A-01, A-04, NF-09; ADR 0030, 0031

## Karar

- **Aynı exe:** `notchglow.exe --agent-hook` standart girdideki hook olayını okur, protokol satırına
  çevirip kanala yazar ve çıkar. Ayrı bir araç ya da betik dağıtılmaz.
- **Zararsızlık:** hiçbir çıktı yazmaz, her durumda 0 ile çıkar; NotchGlow kapalıysa hemen vazgeçer,
  kanal meşgulse en çok 1 sn dener. Bu dilimde izin kararı vermez.
- **Olaylar:** `UserPromptSubmit`, `PreToolUse`, `PostToolUse` çalışıyor; izin `Notification`'ı onay
  bekliyor; `Stop` bitti. İstem metni, araç girdisi ve dosya içeriği yollanmaz.
- **Kurulum:** Claude Code ayar dosyasına hook eklemek kullanıcının onayıyla yapılır; uygulama
  bu dosyaya kendiliğinden yazmaz.
