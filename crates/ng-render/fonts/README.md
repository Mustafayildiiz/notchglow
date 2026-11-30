# Yazı tipi

Arayüzün yazı tipi **M PLUS Rounded 1c** (Figma'da "Rounded Mplus 1c"; kullanıcı kararı 2026-11-29, ADR 0014).

- **Kaynak:** google/fonts `ofl/mplusrounded1c`. Kullanılan ağırlıklar: Regular (400), Medium (500), Bold (700), ExtraBold (800; yeni tasarımda şarkı adları, 2026-11-30).
- **Lisans:** SIL Open Font License 1.1 (`OFL.txt`). Copyright 2016 The Rounded M+ Project Authors. Yazı tipi dosyaları OFL'ye, deponun geri kalanı MIT'ye tabidir.
- **Alt küme:** exe'ye yalnızca Latin, Latin-1, Latin Extended-A (Türkçe harflerin hepsi) ve genel noktalama gömülür; ağırlık başına ~70 KB. Alt kümede olmayan karakterler (ör. Japonca ya da Kiril şarkı adları) DirectWrite'ın sistem yedeğiyle çizilir.
- **Yeniden üretme** (geliştirme aracı `fonttools`; ürüne girmez):

```
pyftsubset MPLUSRounded1c-<Ağırlık>.ttf \
  --unicodes="U+0020-007E,U+00A0-00FF,U+0100-017F,U+0218-021B,U+02C6-02DA,U+2010-2027,U+2030-203A,U+2044,U+20AC,U+2122,U+2190-2193,U+2212,U+266A-266B" \
  --layout-features='*' --name-IDs='*' --name-languages='*' \
  --output-file=MPLUSRounded1c-<Ağırlık>.ttf
```
