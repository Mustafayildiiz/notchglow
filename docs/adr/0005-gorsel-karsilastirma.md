# ADR 0005: Görsel karşılaştırmalar nötr arka planla alınır

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi (kullanıcı onayı 2026-11-28)

## Bağlam
Notch yarı saydam ve topmost bir penceredir. Ekran görüntüsü alındığında arkasındaki ekran içeriği (editör, mesajlar, belgeler) de görüntüye girer. Depo herkese açıktır.

## Karar
- `docs/gorsel/` altındaki görüntüler, notch'un arkasına geçici olarak açılan düz renkli (nötr) bir pencereyle alınır. Yalnızca bu pencerenin kapladığı bölge yakalanır.
- Nötr arka plan rengi tema tonuna göre seçilir: Koyu ton için koyu gri, Açık ton için açık gri. Figma karşılaştırma çerçeveleriyle aynı zemin kullanılır.
- Kişisel ekran içeriği içeren hiçbir görüntü depoya girmez.

## Sonuçlar
- Görsel karşılaştırma aracı Faz 1'de `ng-render` ile birlikte yazılır.
- Spike 01 görüntüleri bu nedenle depoya konmadı.

## Ek (2026-11-28, Faz 1 adım 2)
- Figma karşılaştırma çerçeveleri düz gri değil, sentetik bir "Duvar kağıdı" kullanıyor. Figma'da doğrulandı: doğrusal gradyan + iki bulanık elips; görsel (IMAGE) dolgu yok. Cam temalarının (bulanık arka plan) adil karşılaştırılması için bu görsel (`docs/gorsel/faz1/figma/zemin-duvar-kagidi.png`) zemin olarak kullanılır. Görsel bir tasarım varlığıdır, kişisel içerik değildir.
- Araçlar:
  - `tools/gorsel/karsilastir.ps1`: her tema × şekil için uygulamayı `--look` ile başlatır ve yalnızca zemin penceresinin bölgesini yakalar.
  - `tools/gorsel/yan-yana.ps1`: Figma ve uygulama görüntülerini yan yana koyan sayfayı üretir.
- Kadraj Figma çerçevesiyle aynıdır: 300×96 DIP; %125 ölçekte 375×120 px.
