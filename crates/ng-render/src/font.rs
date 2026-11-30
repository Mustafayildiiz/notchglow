// SPDX-License-Identifier: MIT
//! Gömülü yazı tipi: M PLUS Rounded 1c (Regular, Medium, Bold, ExtraBold; Latin + Türkçe alt kümesi,
//! OFL 1.1; ADR 0014). DirectWrite'ın bellekteki yazı tipi yükleyicisiyle bir koleksiyon
//! kurulur; sistem yazı tiplerine yüklenmez. Kurulamazsa çizim Segoe UI Variable'a düşer.

use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFactory5, IDWriteFontCollection, IDWriteInMemoryFontFileLoader,
};
use windows::core::{Interface, PCWSTR, w};

/// Gömülü ailenin adı (yazı tipi dosyalarındaki aile; Figma'da da bu ad).
pub(crate) const FAMILY: PCWSTR = w!("Rounded Mplus 1c");
/// Yedek: sistemin arayüz yazı tipi.
pub(crate) const FALLBACK: PCWSTR = w!("Segoe UI Variable");

const FILES: [&[u8]; 4] = [
    include_bytes!("../fonts/MPLUSRounded1c-Regular.ttf"),
    include_bytes!("../fonts/MPLUSRounded1c-Medium.ttf"),
    include_bytes!("../fonts/MPLUSRounded1c-Bold.ttf"),
    include_bytes!("../fonts/MPLUSRounded1c-ExtraBold.ttf"),
];

/// Gömülü yazı tipi koleksiyonu. Bırakılınca yükleyicinin kaydı silinir.
pub(crate) struct Fonts {
    dwrite: IDWriteFactory,
    loader: IDWriteInMemoryFontFileLoader,
    pub collection: IDWriteFontCollection,
}

impl Fonts {
    /// `IDWriteFactory5` yoksa (Windows 10 1703 öncesi) ya da kurulum başarısızsa `None`.
    pub(crate) fn new(dwrite: &IDWriteFactory) -> Option<Self> {
        let f5: IDWriteFactory5 = dwrite.cast().ok()?;
        // SAFETY: Fabrika geçerli; yükleyici kaydedilir ve `Fonts` bırakılınca kaydı silinir.
        // Yazı tipi verisi `'static` gömülü bayttır; sahip nesnesi verilmediği için
        // DirectWrite veriyi kopyalar. Bütün nesneler bu yapıda yaşar.
        unsafe {
            let loader = f5.CreateInMemoryFontFileLoader().ok()?;
            dwrite.RegisterFontFileLoader(&loader).ok()?;
            let built = (|| -> windows::core::Result<IDWriteFontCollection> {
                let builder = f5.CreateFontSetBuilder()?;
                for data in FILES {
                    let file = loader.CreateInMemoryFontFileReference(
                        dwrite,
                        data.as_ptr().cast(),
                        data.len() as u32,
                        None,
                    )?;
                    builder.AddFontFile(&file)?;
                }
                let set = builder.CreateFontSet()?;
                f5.CreateFontCollectionFromFontSet(&set)?.cast()
            })();
            match built {
                Ok(collection) => Some(Self {
                    dwrite: dwrite.clone(),
                    loader,
                    collection,
                }),
                Err(_) => {
                    let _ = dwrite.UnregisterFontFileLoader(&loader);
                    None
                }
            }
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: Yükleyici `new`'de bu fabrikaya kaydedildi; yalnızca burada bir kez silinir.
        let _ = unsafe { self.dwrite.UnregisterFontFileLoader(&self.loader) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT, DWriteCreateFactory,
    };

    #[test]
    fn embedded_family_has_four_weights_and_turkish_glyphs() {
        // SAFETY: Paylaşılan fabrika; çıkışlar yerel.
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let fonts = Fonts::new(&dwrite).expect("gömülü yazı tipi kurulmalı");
        // SAFETY: Koleksiyon geçerli; arama ve sorgular salt okunur, çıkışlar yerel.
        unsafe {
            let mut index = 0u32;
            let mut exists = windows::core::BOOL(0);
            fonts
                .collection
                .FindFamilyName(FAMILY, &mut index, &mut exists)
                .unwrap();
            assert!(exists.as_bool(), "aile adı bulunmalı");
            let family = fonts.collection.GetFontFamily(index).unwrap();
            // Eğik benzetimler de sayılabilir; en az dört gerçek ağırlık.
            assert!(family.GetFontCount() >= 4);
            for (want, got) in [(400, 400), (500, 500), (600, 700), (700, 700), (800, 800)] {
                let f = family
                    .GetFirstMatchingFont(
                        DWRITE_FONT_WEIGHT(want),
                        DWRITE_FONT_STRETCH_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                    )
                    .unwrap();
                assert_eq!(f.GetWeight().0, got, "istenen {want}");
                for ch in "ğĞşŞıİçÇöÖüÜ".chars() {
                    assert!(f.HasCharacter(ch as u32).unwrap().as_bool(), "{ch}");
                }
            }
        }
    }
}
