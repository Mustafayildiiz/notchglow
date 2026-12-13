# Yazı tipi

Arayüzün yazı tipi **Inter** (tasarım v2, kullanıcı kararı 2026-11-30; ADR 0014 eki). Figma `Tip/*` stilleri de Inter.

- **Kaynak:** google/fonts `ofl/inter` (değişken yazı tipi `Inter[opsz,wght].ttf`). Uygulamaya dört statik kesim gömülür: Regular (400), Medium (500), SemiBold (600), Bold (700); optik boyut 14.
- **Lisans:** SIL Open Font License 1.1 (`OFL.txt`). Copyright 2020 The Inter Project Authors. Yazı tipi dosyaları OFL'ye, deponun geri kalanı "tüm hakları saklıdır" lisansına tabidir (LICENSE).
- **Alt küme:** Latin, Latin-1, Latin Extended-A (Türkçe harflerin hepsi) ve genel noktalama; kesim başına ~100 KB. Alt kümede olmayan karakterler DirectWrite'ın sistem yedeğiyle çizilir.
- **Yeniden üretme** (geliştirme aracı `fonttools`; ürüne girmez): değişken yazı tipinden `fontTools.varLib.instancer` ile `wght` = 400/500/600/700, `opsz` = 14 statik kesimler çıkarılır, sonra aynı Unicode aralıklarıyla alt kümelenir:

```
U+0020-007E,U+00A0-00FF,U+0100-017F,U+0218-021B,U+02C6-02DA,U+2010-2027,U+2030-203A,U+2044,U+20AC,U+2122,U+2190-2193,U+2212,U+266A-266B
```
