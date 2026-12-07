# ADR 0031: Agent adlandırılmış kanalı

- **Tarih:** 2026-12-08
- **Durum:** Kabul edildi
- **İlgili:** A-01, A-03, A-04, NF-04, NF-09; ADR 0030

## Karar

- **Ad:** `\.\pipe\NotchGlow.Agent.<kullanıcı SID>` (`dev` deneme örneği `NotchGlow.Dev.Agent.<SID>`).
  Kanal adları makine genelidir; SID'siz ad hızlı kullanıcı değiştirmede çakışır.
- **Erişim:** korumalı DACL, tek girdi (geçerli kullanıcı); uzak istemci reddedilir; bütünlük etiketi
  eklenmez (düşük bütünlüklü süreçler yazamaz); `FILE_FLAG_FIRST_PIPE_INSTANCE` ile ad önceden
  alınmışsa modül devre dışı kalır.
- **Sunum:** tek örnek, istemciler sırayla; bağlantı başına en çok 2 sn ve 64 KiB; 8 KiB'ı aşan satır
  atılır. Tek yönlüdür, yanıt yazılmaz.
- **Modül:** mesajlar 64'lük kuyrukla UI iş parçacığına geçer; süre dolumu tek alarmla. Bu dilimde
  notch'a bir şey sunulmaz; günlüğe yalnızca öne çıkan durum ve red nedeni yazılır.
