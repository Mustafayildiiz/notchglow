# 0037 — Biten oturuma notch'tan yanıt yazma

- Tarih: 2026-12-10
- Durum: Kabul

## Bağlam

Kullanıcı notch'tan agent'a mesaj yazmak istiyor. Claude Code'da açık bir oturuma dışarıdan mesaj atmanın
tek doğrudan yolu "channels"dır; araştırma önizlemesindedir ve geliştirici bayrağı ister. `Stop` hook'u ise
`{"decision":"block","reason":…}` döndürerek Claude'u yeni metinle sürdürebilir. Kullanıcı bu yolu seçti
(2026-12-10), taslağı onayladı (Figma `356:42805`).

## Karar

- **Ayrı argüman:** `Stop` hook'u `--agent-reply` ile çalışır, **eşzamanlıdır**. Durum hook'u (`--agent-hook`)
  değişmez ve hiçbir zaman bekletmez.
- **Aynı kanal:** teklif soru-yanıt kanalından gider (ADR 0034, sunucu doğrulaması dahil).
- **Süre:** 20 sn teklif; "Yanıtla"ya basınca durur, üst sınır 10 dk. Hook `timeout`'u bunun üstünde (630).
- **Görünürlük:** teklif sürerken, sorulardaki gibi, bir pencerenin altında kalan notch görünür ve açılışta
  Agent sayfası gelir. Kapalı hapta da (en yüksek öncelikli ışık `Bitti` iken) saatin yerinde `Yanıtla · N s` /
  `Yazıyorsun` ipucu görünür ve kalan saniye yalnızca hap görünürken saniyede bir güncellenir (Figma `363:43052`).
- **Beklemeden geçer:** NotchGlow kapalıysa, notch gizliyse, ayar kapalıysa, agent'ın penceresi zaten
  öndeyse ya da "Gerek yok" / "Vazgeç" denirse hook çıktısız biter.
- **Taslak modülde:** yazım durumu ve düzenleme agent modülündedir (saf, testli); notch yalnız tuş iletir.
- **Klavye:** notch etkinleşmeyen penceredir. Klavye yalnız "Yanıtla"ya ya da kutuya tıklanınca alınır,
  gönderince önceki pencereye döner. Yazarken panel fare çıkınca kapanmaz; kısayolla kapatmak teklifi bırakır.
- **Gizlilik:** agent'ın son sözü (en çok 160 karakter, sonu) ve yanıt bellekte tutulur, log'a yazılmaz
  (NF-09). Tuşlar yalnız yazma kutusu açıkken okunur (E-11).
- **Yığılma:** aynı agent'ın aynı projesinde en çok bir bitmiş kart kalır. Zaten çalışmakta olan paralel
  oturum ve yanıt bekleyen teklif korunur.

## Kurulum

`Stop`, komut `notchglow.exe --agent-reply`, eşzamanlı, `timeout` 630, `statusMessage` "NotchGlow'da yanıt bekleniyor". Ayar dosyasına kullanıcı kendisi ekler.

## Bilinen sınırlar

- Pencere önde değilken her bitiş en çok 20 sn gecikir; bu sırada Claude "çalışıyor" görünür.
- Bekleme sırasında terminale yazılan mesaj sıraya girer; notch bunu göremez.
- Claude yanıtı kullanıcı mesajı olarak değil, hook geri bildirimi olarak görür.
- Araç kullanmadan art arda 8 hook devamından sonra Claude Code turu kendisi bitirir.
- "Pencere önde" uygulama düzeyindedir: masaüstü uygulamasında başka bir oturuma bakılıyor olsa da teklif
  gelmez.
- Girdi yöntemi (IME) aday penceresi konumlandırılmaz; imleç yukarı/aşağı hareket etmez.
