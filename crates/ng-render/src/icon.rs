// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Çizgi ikonları (Figma "İkon/*", ADR 0012). SVG kaynakları `icons/` klasöründedir ve
//! exe'ye gömülür; `Painter::icon` bunları D2D'nin SVG belgesiyle
//! (`ID2D1DeviceContext5::CreateSvgDocument`) çizer.
//!
//! Renk: kaynaklardaki `stroke="white"` bir yer tutucudur; belge oluşturulmadan önce
//! temanın rengiyle değiştirilir. Belgeler (ikon, renk) başına yüzeyde önbelleğe alınır
//! ve cihaz kaybında yüzeyle birlikte atılır.

use std::cell::RefCell;
use std::collections::HashMap;

use ng_theme::Color;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1DeviceContext5, ID2D1SvgDocument,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::Interface;

use crate::error::{RenderError, Result, e};

/// SVG'lerin ızgarası (Figma: 20×20).
pub const GRID: f32 = 20.0;
/// Kaynaklardaki yer tutucu renk özniteliği.
const PLACEHOLDER: &str = "stroke=\"white\"";

macro_rules! icons {
    ($($variant:ident => $file:literal,)*) => {
        /// Figma `İkon/<ad>` bileşenleri (yalnızca ürünün kullandıkları).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($variant,)*
        }

        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$variant,)*];

            /// Figma'daki ad (`İkon/<ad>`).
            pub const fn figma_name(self) -> &'static str {
                match self {
                    $(Icon::$variant => $file,)*
                }
            }

            /// Gömülü SVG kaynağı.
            pub const fn svg(self) -> &'static str {
                match self {
                    $(Icon::$variant => include_str!(concat!("../icons/", $file, ".svg")),)*
                }
            }
        }
    };
}

icons! {
    Muzik => "muzik",
    Zamanlayici => "zamanlayici",
    Takvim => "takvim",
    Raf => "raf",
    Grafik => "grafik",
    Hava => "hava",
    Araclar => "araclar",
    Agent => "agent",
    Zil => "zil",
    Asagi => "asagi",
    Onceki => "onceki",
    Oynat => "oynat",
    Duraklat => "duraklat",
    Sonraki => "sonraki",
    Soz => "soz",
    Dunya => "dunya",
    Kamera => "kamera",
    PencereyeAl => "pencereye-al",
    NotchaDon => "notcha-don",
    Kapat => "kapat",
    Tutamac => "tutamac",
    WifiKapali => "wifi-kapali",
    Yenile => "yenile",
    Ses => "ses",
    SesKapali => "ses-kapali",
    Goz => "goz",
    GozKapali => "goz-kapali",
    Guc => "guc",
    Palet => "palet",
    Onay => "onay",
    Sol => "sol",
    Sag => "sag",
    Kahve => "kahve",
    Atla => "atla",
    Odak => "odak",
    Sifirla => "sifirla",
    Arti => "arti",
    Eksi => "eksi",
    Genel => "genel",
    Gorsel => "gorsel",
    NotchKutu => "notch",
    Kalkan => "kalkan",
    Bilgi => "bilgi",
    Dosya => "dosya",
    Ekran => "ekran",
    Klavye => "klavye",
    Baglanti => "baglanti",
    Yapilacaklar => "yapilacaklar",
    Kod => "kod",
    Kucult => "kucult",
    Asagi2 => "yukari",
    Sarj => "sarj",
    Pil => "pil",
    Uyari => "uyari",
    Caps => "caps",
    Num => "num",
    Bluetooth => "bluetooth",
    Yaprak => "yaprak",
    Denge => "denge",
    Hiz => "hiz",
    Wifi => "wifi",
    Ucak => "ucak",
    Mikrofon => "mikrofon",
    MikrofonKapali => "mikrofon-kapali",
    Parlaklik => "parlaklik",
    Kulaklik => "kulaklik",
    KulaklikKapali => "kulaklik-kapali",
    Surukle => "surukle",
    Metin => "metin",
    Kopyala => "kopyala",
    Paylas => "paylas",
    Pencere => "pencere",
    ZilKapali => "zil-kapali",
}

/// Yüzey başına SVG belgesi önbelleği. `ID2D1DeviceContext5` yoksa (Windows 10 1703
/// öncesi) ikonlar çizilmez ve hata `svg_unavailable` olur.
pub(crate) struct SvgCache {
    ctx: Option<ID2D1DeviceContext5>,
    docs: RefCell<HashMap<(Icon, [u8; 4]), ID2D1SvgDocument>>,
}

impl SvgCache {
    pub(crate) fn new(ctx: &ID2D1DeviceContext) -> Self {
        Self {
            ctx: ctx.cast().ok(),
            docs: RefCell::new(HashMap::new()),
        }
    }

    /// Önbellekteki ya da yeni oluşturulan belge ve onu çizecek bağlam.
    pub(crate) fn get(
        &self,
        icon: Icon,
        c: Color,
    ) -> Result<(ID2D1DeviceContext5, ID2D1SvgDocument)> {
        let ctx = self
            .ctx
            .clone()
            .ok_or(RenderError::new("svg_unavailable", 0))?;
        let key = (icon, color_key(c));
        if let Some(d) = self.docs.borrow().get(&key) {
            return Ok((ctx, d.clone()));
        }
        let text = colored(icon.svg(), c);
        // SAFETY: Bayt dilimi çağrı süresince yaşar; SHCreateMemStream kendi kopyasını
        // tutan bir akış döner.
        let stream = unsafe { SHCreateMemStream(Some(text.as_bytes())) }
            .ok_or(RenderError::new("svg_stream", 0))?;
        // SAFETY: Akış ve bağlam geçerli; görüntü alanı ikon ızgarası.
        let doc = unsafe {
            ctx.CreateSvgDocument(
                &stream,
                D2D_SIZE_F {
                    width: GRID,
                    height: GRID,
                },
            )
        }
        .map_err(e("svg_document"))?;
        self.docs.borrow_mut().insert(key, doc.clone());
        Ok((ctx, doc))
    }
}

/// Rengin önbellek anahtarı (RGBA, 8 bit).
pub(crate) fn color_key(c: Color) -> [u8; 4] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(c.r), q(c.g), q(c.b), q(c.a)]
}

/// Yer tutucu rengi verilen renkle değiştirir (`stroke-opacity` alfa için).
pub(crate) fn colored(svg: &str, c: Color) -> String {
    let [r, g, b, a] = color_key(c);
    let attr = format!(
        "stroke=\"#{r:02x}{g:02x}{b:02x}\" stroke-opacity=\"{:.3}\"",
        f32::from(a) / 255.0
    );
    svg.replace(PLACEHOLDER, &attr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_placeholder_and_plain_paths() {
        for i in Icon::ALL {
            let s = i.svg();
            assert!(s.starts_with("<svg"), "{}", i.figma_name());
            assert!(s.contains(PLACEHOLDER), "{}", i.figma_name());
            assert!(s.contains("viewBox=\"0 0 20 20\""), "{}", i.figma_name());
            // D2D SVG alt kümesiyle sınanan biçim: yalnızca düz path.
            for bad in ["<defs", "clipPath", "<mask", "<image", "<text"] {
                assert!(!s.contains(bad), "{} içinde {bad}", i.figma_name());
            }
        }
        assert_eq!(Icon::ALL.len(), 73);
    }

    #[test]
    fn colored_replaces_every_placeholder() {
        let s = colored(Icon::Muzik.svg(), Color::rgba(1.0, 0.5, 0.0, 0.6));
        assert!(!s.contains(PLACEHOLDER));
        assert_eq!(
            s.matches("stroke=\"#ff8000\" stroke-opacity=\"0.600\"")
                .count(),
            3
        );
        assert_eq!(
            color_key(Color::rgba(2.0, -1.0, 0.5, 1.0)),
            [255, 0, 128, 255]
        );
    }
}
