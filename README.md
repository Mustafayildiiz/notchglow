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
  <a href="LICENSE"><img alt="Lisans: MIT" src="https://img.shields.io/badge/lisans-MIT-informational"></a>
  <img alt="Durum: tasarım" src="https://img.shields.io/badge/durum-tasar%C4%B1m-orange">
  <img alt="Platform: Windows 11" src="https://img.shields.io/badge/platform-Windows%2011-blue">
</p>

> **Durum:** Proje tasarım aşamasında. Gereksinimler (SRS) ve arayüz tasarımı hazır, kod henüz yazılmadı. İlk çalışan sürüm geldiğinde Releases sayfasında yayımlanacak.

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

1. **v1:** Notch iskeleti ve animasyon, medya, odak modu, Pomodoro, ayarlar penceresi.
2. Ada taskbar, başlatıcı, denetim merkezi.
3. Takvim, raf, sistem durumu, sistem olayları.
4. Agent durumu, uygulama bildirimleri, mini araçlar.
5. Eklenti altyapısı.

## Tasarım

Arayüzün tamamı (tüm temalar, notch ve taskbar ekranları, ayarlar, ilk açılış, prototip ve animasyonlar) Figma'da tasarlandı. Ekran görüntüleri geliştirme ilerledikçe bu depoya eklenecek.

## Katkı

Proje henüz erken aşamada. Fikir, hata bildirimi ve öneriler için [Issues](https://github.com/Mustafayildiiz/notchglow/issues) açabilirsin.

## Lisans

[MIT](LICENSE)

Arayüz yazı tipi M PLUS Rounded 1c, SIL Open Font License 1.1 ile dağıtılır ([`crates/ng-render/fonts/OFL.txt`](crates/ng-render/fonts/OFL.txt)).

---

<details>
<summary><b>English</b></summary>

**NotchGlow** brings a live notch to the top of your Windows 11 screen and a floating island taskbar to the bottom. It shows media, lyrics, Pomodoro, calendar, a shelf for files and clipboard, system events and agent status, and comes with five themes (Liquid Glass, Material You, Frosted Glass, Flat, High Contrast). It is built in Rust with Direct2D and DirectComposition, uses close to 0% CPU when idle, collects no telemetry and ships as a single portable `.exe`.

The project is in the design phase: requirements and the full UI design are done, implementation has not started yet. Licensed under MIT.
</details>
