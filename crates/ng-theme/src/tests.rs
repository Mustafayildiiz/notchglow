// SPDX-License-Identifier: MIT
//! ng-theme testleri: kayma, mod sırası, bilinen değerler (V-01..V-05).

use super::*;

const JSON: &str = include_str!("../tokens/figma-variables.json");
const GENERATED: &str = include_str!("generated.rs");

#[test]
fn generated_matches_figma_json() {
    assert!(
        !GENERATED.contains('\r'),
        "generated.rs satır sonu CRLF; .gitattributes (`*.rs text eol=lf`) ve git ayarlarına bakın"
    );
    let fresh = ng_tokens::generate(JSON).expect("figma-variables.json üretilemedi");
    assert!(
        fresh == GENERATED,
        "generated.rs, figma-variables.json ile uyumsuz; `cargo run -p ng-tokens` çalıştırın"
    );
}

#[test]
fn mode_order_matches_generator() {
    let themes: Vec<&str> = Theme::ALL.iter().map(|t| t.figma_name()).collect();
    assert_eq!(themes, ng_tokens::THEME_MODES);
    let tones: Vec<&str> = Tone::ALL.iter().map(|t| t.figma_name()).collect();
    assert_eq!(tones, ng_tokens::TONE_MODES);
    let shapes: Vec<&str> = Shape::ALL.iter().map(|s| s.figma_name()).collect();
    assert_eq!(shapes, ng_tokens::SHAPE_MODES);
    for (i, t) in Theme::ALL.iter().enumerate() {
        assert_eq!(t.index(), i);
    }
}

#[test]
fn defaults_follow_srs() {
    // V-02: varsayılan şekil yüzen ada.
    assert_eq!(Shape::default(), Shape::YuzenAda);
    // V-01: beş tema.
    assert_eq!(Theme::ALL.len(), 5);
}

#[test]
fn spring_matches_ng_anim_default() {
    let p = ng_anim::SpringParams::DEFAULT;
    assert_eq!(f64::from(tokens::spring::STIFFNESS), p.stiffness);
    assert_eq!(f64::from(tokens::spring::DAMPING), p.damping);
    assert_eq!(f64::from(tokens::spring::MASS), p.mass);
}

#[test]
fn close_and_short_springs() {
    // Figma Hareket: kapanış k 340 / c 34, kısa genişleme k 380 / c 34; kütle ortak.
    use tokens::spring::*;
    assert_eq!((CLOSE_STIFFNESS, CLOSE_DAMPING), (340.0, 34.0));
    assert_eq!((SHORT_STIFFNESS, SHORT_DAMPING), (380.0, 34.0));
    let zeta = |k: f32, c: f32| c / (2.0 * (k * MASS).sqrt());
    // Aşımsıza yakın (kullanıcı isteği 2026-11-29: geçişler "gidip gelmesin").
    assert!((zeta(CLOSE_STIFFNESS, CLOSE_DAMPING) - 0.92).abs() < 0.01);
    assert!((zeta(SHORT_STIFFNESS, SHORT_DAMPING) - 0.87).abs() < 0.01);
    assert!(zeta(STIFFNESS, DAMPING) > 0.9);
}

#[test]
fn shape_sizes() {
    use tokens::shape::*;
    // Yeni tasarım `216:2` ×1,6 (docs/tasarim/arayuz.md): yüzen ada 224×42, notch
    // (yarım ada) 237×42. Açık panel sonraki adımda.
    assert_eq!(
        (
            CLOSED_WIDTH.get(Shape::YuzenAda),
            CLOSED_HEIGHT.get(Shape::YuzenAda)
        ),
        (224.0, 42.0)
    );
    assert_eq!(
        (
            CLOSED_WIDTH.get(Shape::Notch),
            CLOSED_HEIGHT.get(Shape::Notch)
        ),
        (237.0, 42.0)
    );
    for s in Shape::ALL {
        assert_eq!((OPEN_WIDTH.get(s), OPEN_HEIGHT.get(s)), (420.0, 168.0));
    }
    assert_eq!(MARGIN_TOP.get(Shape::Notch), 0.0);
    assert_eq!(MARGIN_TOP.get(Shape::YuzenAda), 16.0);
    // Notch üst kenara yapışık: üst köşeler düz.
    assert_eq!(CLOSED_RADIUS_TOP.get(Shape::Notch), 0.0);
    assert!(CLOSED_RADIUS_TOP.get(Shape::YuzenAda) > 0.0);
}

#[test]
fn alias_chains_resolve() {
    use tokens::color::*;
    let lg = |tone| Look {
        theme: Theme::LiquidGlass,
        tone,
        shape: Shape::YuzenAda,
    };
    // Tema → Ton ilkeli.
    assert_eq!(
        SURFACE.at(lg(Tone::Koyu)),
        // Yeni tasarım `218:5340`: #060410 %60 (kullanıcı kararı 2026-11-30).
        Color::rgba(0.0235, 0.0157, 0.0627, 0.6)
    );
    // Tema → Ton → Ton (`lg/focus-ring` → `lg/accent`).
    assert_eq!(FOCUS_RING.at(lg(Tone::Koyu)), ACCENT.at(lg(Tone::Koyu)));
    // Yüksek Kontrast'ta odak halkası vurgudan ayrı (sarı).
    assert_eq!(
        FOCUS_RING.get(Theme::YuksekKontrast, Tone::Koyu),
        Color::rgba(1.0, 1.0, 0.0, 1.0)
    );
    // Düz temada simge gözü yüzey rengidir (Figma alias'ı).
    assert_eq!(
        tokens::brand::EYE.get(Theme::Duz, Tone::Acik),
        SURFACE.get(Theme::Duz, Tone::Acik)
    );
}

#[test]
fn glass_flags() {
    use tokens::effect::BLUR;
    use tokens::fx::*;
    // ADR 0006: bulanık arka plan katmanı `effect/blur > 0` olan temalarda kullanılır
    // (Liquid Glass ve Buzlu Cam). `fx/glass` arka plan değil, cam parlaması katmanıdır.
    let backdrop: Vec<Theme> = Theme::ALL
        .into_iter()
        .filter(|t| BLUR.get(*t) > 0.0)
        .collect();
    assert_eq!(backdrop, [Theme::LiquidGlass, Theme::BuzluCam]);
    assert!(GLASS.get(Theme::LiquidGlass) && !GLASS.get(Theme::BuzluCam));
    assert!(GRAIN.get(Theme::BuzluCam));
    assert!(!GLASS.get(Theme::Duz) && !GLASS.get(Theme::YuksekKontrast));
}

#[test]
fn measure_and_window_tokens() {
    assert_eq!(tokens::space::SPACE_4, 16.0);
    assert_eq!(tokens::r#type::TYPE_13, 13.0);
    assert_eq!(tokens::radius::FULL, 999.0);
    assert_eq!(tokens::radius::CARD.get(Theme::MaterialYou), 16.0);
    assert_eq!(
        tokens::win::BG.get(Tone::Koyu),
        Color::rgba(0.125, 0.125, 0.125, 1.0)
    );
}
