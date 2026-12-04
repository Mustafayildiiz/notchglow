# ADR 0018: Güncelleme: kendi imza anahtarı, GitHub sürümleri, exe değiştirme

- **Tarih:** 2026-12-04
- **Durum:** Kabul edildi
- **İlgili:** S-09, NF-04, NF-06, NF-08, NF-09; ADR 0013, 0015, 0016; Figma v2 `293:31294`, `250:137810`

## Bağlam
S-09 günde bir denetim, arka planda indirme, imza ve SHA-256 doğrulaması ve taşınabilir exe'nin yeniden başlatmada değiştirilmesini ister. Exe Authenticode imzalı değil.

Kullanıcı kararları (2026-12-04):
- Güncelleme imzası kendi anahtarımızla (ECDSA P-256, Windows CNG). Özel anahtar yalnızca kullanıcının bilgisayarında durur; CI'ya ve depoya girmez.
- Authenticode şimdilik yok.

## Karar
**İmzalı bildirim (`NotchGlow-<sürüm>-x64.exe.sig`):** düz metin; sürüm, dosya adı, SHA-256, boyut ve imza. İmza bu satırların hepsini kapsar.
- Uygulama yalnızca imzadaki sürüme güvenir. Etiket ve GitHub API yanıtı aday seçmeye yarar; imzalı sürüm etiketle aynı değilse ya da çalışandan yeni değilse güncelleme yapılmaz. Eski, imzalı bir exe yeni gibi sunulamaz.
- İmzası olmayan sürüm yok sayılır. İmzası tutmayan sürüm "Denetlenemedi" gösterir ve log'a sabit bir tür yazılır.
- Açık anahtar `app/notchglow/update-key.pub` dosyasından exe'ye gömülür. Dosya boşsa derlemede güncelleme özelliği yoktur: modül kaydedilmez, menüde satır çıkmaz.

**Denetim (`ng-mod-update`):**
- Sürüm listesi okunur; `releases/latest` ön sürümleri vermez. Çalışan sürüm ön sürümse ön sürümler de alınır. Kararlı sürümde beta kanalı henüz açılamaz (ayarlar penceresiyle).
- Kendiliğinden denetim günde bir, açılışta gecikmişse 20 s sonra; başarısızsa bir saat sonra. Yeni sürüm arka planda indirilir.
- `[update] check = false` kendiliğinden denetimi kapatır (NF-08). Menüden elle denetim kullanıcının isteğidir ve çalışır; elle denetim indirmez, "Yeni sürüm" satırına tıklayınca indirir.
- Bekleme güncelleme iş parçacığında tek bir zaman aşımlı alımdır (polling yok). `TimerRegistry` kullanılmaz, çünkü o yalnızca modül ekrandayken çalışır; bu NF-04 kuralının sınırlı istisnasıdır. Uyku süresi beklemeye sayılmayabilir; denetim o kadar gecikir.
- Ağ: `api.github.com` (liste), `github.com` ve yönlendirdiği `release-assets.githubusercontent.com` (dosyalar). İsteklerde yalnızca ürün adı ve sürümü (User-Agent) gider.

**Uygulama:**
- İndirilen dosyalar ve kayıt `%LOCALAPPDATA%\NotchGlow\update\` altındadır.
- Bekleyen sürüm yalnızca kaydedildiği exe yolunda ve uygulamadan hemen önce imza, boyut ve özet yeniden doğrulanarak uygulanır.
- Yeni dosya hedefin klasörüne `.new` olarak yazılır, çalışan exe `.old` yapılır (önceki `.old` silinir), `.new` yerine geçer. İkinci adım olmazsa eski exe geri alınır.
- Kayıt değiştirmeden önce silinir: bozuk bir sürüm yeniden başlatma döngüsüne giremez.
- Uygulama "Yeniden başlat"ta hemen, tıklanmazsa sonraki açılışta olur. Yeni exe, tek örnek kilidi bırakıldıktan sonra başlatılır.
- Klasöre yazılamıyorsa (ör. `Program Files`) indirme yapılmaz.

**Arayüz:** tepsi menüsünde bir güncelleme satırı; hazır olunca sürüm başına bir kez, 6 s süren, "Yeniden başlat" düğmeli notch bildirimi. Bildirim üstüne gelince panele açılmaz. Tam ekranda, gizliyken ya da "olay gelince açılma" kapalıyken gösterilmez.

**Yayın adımı (ADR 0016'ya ek):**
1. Bir kez: `cargo run -p ng-sign -- keygen <depo dışında bir yol>`; `update-key.pub` commit edilir.
2. Her sürümde: CI taslağı açar; taslaktaki exe indirilir, `cargo run -p ng-sign -- sign <exe> <sürüm> <anahtar>` ile imzalanır, `.sig` taslağa yüklenir ve taslak yayımlanır.

## Sonuçlar ve sınırlar
- GitHub hesabını ya da deposunu ele geçiren biri tek başına güncelleme yükletemez, çünkü imza anahtarı orada değil. Ancak imzalanan exe CI'ın derlediğidir: iş akışı ya da kaynak kod kurcalanmışsa ve kullanıcı taslağı fark etmeden imzalarsa zararlı sürüm dağıtılır. İmzalamadan önce aracın gösterdiği etiket commit'i denetlenmelidir. Tekrarlanabilir derleme yok.
- Özel anahtar ya da parola kaybolursa kurulu kopyalar güncelleme alamaz; yeni anahtarlı sürüm elle indirilir. Anahtar sızarsa geri çağırma düzeni yoktur.
- Güncelleyicisi olan ilk sürüm elle indirilmelidir (`0.1.0-alpha.1` güncelleme denetlemez).
- Exe yerinde değiştirildiği için dosya adında sürüm varsa (`NotchGlow-<sürüm>-x64.exe`) ad eski kalır.
- Yeni sürüm açılışta çökerse kendiliğinden geri dönülmez; `.old` dosyası elle geri adlandırılır.
- SmartScreen: indirilen güncelleme dosyasında "internetten geldi" işareti olmadığı için uyarı beklenmez; ilk elle indirmede uyarı sürer.
