# İkonlar

Figma "01 Tasarım Sistemi" sayfasındaki `İkon/*` bileşenlerinden SVG olarak dışa aktarıldı (dosya `eRwVevpPYdMpgEi7iVfiBt`).
- Bileşen açıklaması: "Özgün çizgisel ikon, 20x20 ızgara, 1.5 px çizgi, yuvarlak uç". Projenin kendi çizimidir; lisansı deponun lisansıdır (tüm hakları saklıdır).
- `atla.svg`: üçgenler Figma dışa aktarımından 1 birim sağdadır (göz ortası; kullanıcı isteği 2026-12-05). Yenilerken korunur.
- Renk: `stroke="white"` bir yer tutucudur. `ng_render::icon` çizimden önce temanın rengiyle değiştirir.
- Yenilerken dışa aktarma ayarı: `exportAsync({ format: 'SVG_STRING', svgIdAttribute: false })`.
  - D2D SVG alt kümesi (`ID2D1SvgDocument`) `defs` veya `clipPath` gerektirmeyen düz `path` öğeleriyle sınanmıştır.
