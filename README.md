<p align="center">
  <img src="docs/img/kapak.png" alt="NotchGlow: Windows 11 için notch ve ada taskbar" width="100%">
</p>

<p align="center">
  <img src="docs/img/simge.png" alt="NotchGlow simgesi" width="96">
</p>

<h1 align="center">NotchGlow</h1>

<p align="center">
  Windows 11 için ekranın üstünde canlı bir <b>notch</b>, altında yüzen bir <b>ada taskbar</b>.<br>
  Hafif, açık kaynak, Rust ile yazılıyor.
</p>

<p align="center">
  <a href="LICENSE"><img alt="Lisans: Tüm hakları saklıdır" src="https://img.shields.io/badge/lisans-t%C3%BCm%20haklar%C4%B1%20sakl%C4%B1-informational"></a>
  <img alt="Durum: geliştirme" src="https://img.shields.io/badge/durum-geli%C5%9Ftirme-orange">
  <img alt="Platform: Windows 11" src="https://img.shields.io/badge/platform-Windows%2011-blue">
</p>

> **Durum:** Geliştirme sürüyor (Faz 1). Notch, tema motoru, medya kontrolleri, şarkı sözleri ve bildirim alanı simgesi çalışıyor; aşağıda anlatılanların geri kalanı yol haritasında. Alfa sürümleri [Releases](https://github.com/Mustafayildiiz/notchglow/releases) sayfasında.

## Ne yapar?

**Notch (ekranın üstü)**
- Boştayken küçük bir hap: saat ve maskot **Işıl**, kendi ışığını taşıyan piksel bir ateş böceği.
- Üzerine gelince ya da bir olay olunca yaylı bir animasyonla açılır: medya kontrolü, şarkı sözleri, Pomodoro, takvim, raf (pano ve dosyalar), sistem durumu, agent durumu.
- Sistem olayları için kısa bildirimler: ses, parlaklık, şarj, Bluetooth, Caps Lock, Wi-Fi, gizlilik noktası (kamera ve mikrofon).
- Görünürlük modları: Sabit, Göz atma, Akıllı (tam ekranda kendini gizler).

**Ada taskbar (ekranın altı)**
- Uygulamalar, sistem alanı ve saat tek bir yüzen hapta. İstenirse tam genişlik.
- Başlatıcı ve arama, macOS tarzı modüler denetim merkezi (Wi-Fi, Bluetooth, ses, parlaklık, gece ışığı, mobil etkin nokta…), takvim ve bildirim paneli.
- Pencere önizlemesi, pencere yerleşimi, sanal masaüstleri, çoklu monitör desteği.
- İstenirse tamamen kapatılabilir; o zaman Windows'un kendi görev çubuğu geri gelir ve NotchGlow bildirim alanında küçük bir simge olarak kalır.

**Görünüm**
- Beş tema: **Liquid Glass**, **Material You**, **Buzlu Cam**, **Düz** ve **Yüksek Kontrast**. Her biri koyu ve açık tonda.
- İki notch şekli: **Yüzen Ada** (varsayılan) ve klasik **Notch**.
- Renk, cam efekti, boyut, köşe ve yazı ayarları; temalarını kaydet, içe ve dışa aktar.

**İlkeler**
- Boştayken yaklaşık %0 CPU, düşük bellek hedefi (v1 için 15 MB altı).
- Telemetri yok. Ağa yalnızca senin açtığın özellikler çıkar (takvim aboneliği, şarkı sözü servisi, güncelleme denetimi).
- Kurulum yok: tek, taşınabilir bir `.exe`.

## Teknoloji

| Konu | Seçim |
| --- | --- |
| Dil | Rust ([`windows`](https://crates.io/crates/windows) crate) |
| Çizim | Direct2D, DirectWrite, DirectComposition |
| Medya | Windows sistem medya oturumları (SMTC) |
| Takvim | ICS bağlantısı (OAuth yok) |
| Agent durumu | Yerel named pipe (ör. Claude Code hook'ları) |
| Hedef | Windows 11 22H2 ve üzeri, x64 |

## Yol haritası

1. **Faz 1:** notch, tema ve şekil motoru, medya, şarkı sözleri, tepsi simgesi, güncelleme denetimi.
2. **Faz 2 (v1):** odak modu, Pomodoro, ayarlar penceresi, ilk açılış, maskot animasyonları, erişilebilirlik.
3. **Faz 3:** sistem olayları, boşta görünüm, toplantı geri sayımı, agent durumu.
4. **Faz 4:** uygulama bildirimleri, raf ve pano, ekran görüntüsü aracı.
5. **Faz 5:** ada taskbar, başlatıcı, denetim merkezi.
6. **Faz 6:** hava durumu, sistem grafikleri, mini araçlar, temalarım.

## Tasarım

Arayüzün tamamı (tüm temalar, notch ve taskbar ekranları, ayarlar, ilk açılış, prototip ve animasyonlar) Figma'da tasarlandı. Ekran görüntüleri geliştirme ilerledikçe bu depoya eklenecek.

## Katkı

Proje henüz erken aşamada. Fikir, hata bildirimi ve öneriler için [Issues](https://github.com/Mustafayildiiz/notchglow/issues) açabilirsin.

## Lisans

[Tüm hakları saklıdır](LICENSE). Kaynak kodu görüntüleyebilirsin; izinsiz kopyalamak, değiştirmek ya da dağıtmak yasaktır. Derlenmiş exe'yi kişisel kullanım için indirip çalıştırabilirsin. v0.3.0-alpha.1 ve öncesi MIT ile yayımlanmıştı; o kopyaların hakları değişmez.

Arayüz yazı tipi Inter, SIL Open Font License 1.1 ile dağıtılır ([`crates/ng-render/fonts/OFL.txt`](crates/ng-render/fonts/OFL.txt)).

---

<details>
<summary><b>English</b></summary>

**NotchGlow** brings a live notch to the top of your Windows 11 screen and a floating island taskbar to the bottom. It shows media, lyrics, Pomodoro, calendar, a shelf for files and clipboard, system events and agent status, and comes with five themes (Liquid Glass, Material You, Frosted Glass, Flat, High Contrast). It is built in Rust with Direct2D and DirectComposition, uses close to 0% CPU when idle, collects no telemetry and ships as a single portable `.exe`.

The project is in early development: the notch, themes, media controls, lyrics and the tray icon work today; the rest is on the roadmap. Alpha builds are on the [Releases](https://github.com/Mustafayildiiz/notchglow/releases) page. All rights reserved (see [LICENSE](LICENSE)); releases up to v0.3.0-alpha.1 were published under MIT.
</details>
