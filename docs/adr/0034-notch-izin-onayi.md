# ADR 0034: Notch'tan izin onayı

- **Tarih:** 2026-12-10
- **Durum:** Kabul edildi (kullanıcı onayı, Figma taslağı `349:38233`)
- **İlgili:** A-01, A-02, NF-09; ADR 0031, 0033

## Bağlam

Gösterim tek başına az işe yarıyor: onay bekleyen agent için yine terminale gitmek gerekiyor. Claude Code'un
`PermissionRequest` hook'u çıktısıyla izin verebiliyor ya da reddedebiliyor. Bu, yerel bir kanaldan komut
çalıştırma yetkisi anlamına gelir.

## Karar

- **Ayrı kanal:** durum kanalı tek yönlü kalır. Sorular `…Agent.<SID>.Ask` kanalından gider: çift yönlü,
  aynı anda 4 bekleyen, yalnızca aynı kullanıcı, uzaktan bağlantı kapalı.
- **Sunucu doğrulaması:** hook istemcisi, kanalı açan sürecin kendisiyle aynı exe olduğunu denetler;
  değilse soruyu yollamaz. Hook komutu bu yüzden çalışan uygulamanın exe'sini göstermelidir.
- **Yalnızca tıklamayla:** izin yalnız "İzin ver" tıklamasıyla verilir. "Her zaman izin ver" yoktur.
  Soru ekrana geldikten sonraki 600 ms tıklama sayılmaz; sıradaki soru öne geçince süre baştan başlar.
  Bekleyen soru varken panel Agent sayfasında açılır.
- **Tamamı görünmeyen onaylanmaz:** "İzin ver" yalnız `Bash`, `PowerShell`, `WebFetch` ve `Read` için,
  metin 140 birime sığıyorsa ve yalnız görünür ASCII ile Latin harflerinden oluşuyorsa açıktır. Dosya
  yazan araçlar, uzun komut, korumasız çalıştırma, başka karakterler ve art arda boşluk terminale kalır. Satır sonları görünür işaretle gösterilir; metin
  karta sığana kadar küçülür.
- **Varsayılan terminal:** 55 sn yanıt yoksa, uygulama kapalıysa ya da kanal doluysa hook hiçbir çıktı
  yazmaz; soruyu Claude Code'un kendisi sorar.
- **Log:** yalnız `ask_allowed`, `ask_denied`, `ask_to_terminal`; komut metni yazılmaz.

## Klavye

İzin düğmeleri notch'ta klavyeyle gezinmeye (V-08) bilerek eklenmedi: yanlışlıkla Enter onay vermesin.

## Kurulum

`PermissionRequest` hook'u durum hook'larından ayrıdır: **eşzamanlı** olmalıdır (`async` olursa karar yok
sayılır) ve `timeout` en az 60 sn olmalıdır. Ayar dosyasına ekleme kullanıcının onayıyla yapılır.

## Bilinen sınırlar

- Hook beklerken terminaldeki iznin de görünüp görünmediği belgelenmemiş; denemeyle bakılacak.
- Aynı oturumdan 2 sn'den sonra gelen ilerleme haberi (ör. paralel bir aracın bitişi) bekleyen soruyu
  terminale bırakır. İlk 2 sn içindeki haberler sorunun kendi hook'ları sayılıp yok sayılır.
- Aynı kullanıcı adına çalışan başka bir süreç soru kanalına sahte soru yazabilir; yanıt yalnız o sürece
  döner, bir şey çalıştırmaz.
