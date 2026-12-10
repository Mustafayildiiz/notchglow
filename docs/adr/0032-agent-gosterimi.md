# ADR 0032: Agent'ın notch'ta gösterimi

- **Tarih:** 2026-12-09
- **Durum:** Kabul edildi
- **İlgili:** A-02, A-03, A-05, NF-04, NF-13; ADR 0030, 0031

## Karar

- **Sunum:** modül oturumları `Detail::Agent` ile sunar. Onay bekleyen ya da hatalı oturum "Agent
  onayı" sınıfında, diğerleri "Bilgi" sınıfındadır. Işık sönükken (hepsi bitmiş ve 3 sn geçmiş)
  görünüm boştadır: kapalı notch'ta yer tutmaz, yalnızca Agent sekmesinde listelenir. Oturum
  kalmayınca sunum geri çekilir.
- **Kısa genişleme:** öne çıkan durum "onay bekliyor"a geçince tek `Pulse` yollanır.
- **Işık:** Figma "Bileşen/Agent Işığı". Nabız duvar saatine değil süreç saatine bağlı 8 kaba
  adımdır; çizimi yenileyen tek atımlık zamanlayıcı yalnızca ışık yanarken ve hap ya da panel
  görünürken kurulur. Hareketi azalt açıksa halo sabittir. Bitmiş ışığın sönmesi modülün tek
  alarmıyla gelir.
- **Işıl:** ışık yanarken duruşunu alır (çalışıyor, soru, hata); biten için değişmez.
- **Panel:** yalnızca sekmeler tıklanır. Agent onayı notch'tan verilmez (Figma açıklaması).
- **Sonraya:** "Terminale git" düğmesi, "Agent bağlı değil" ekranı, hook istemcisi.
