// SPDX-License-Identifier: LicenseRef-NotchGlow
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
    // Tasarım v2 (`231:2`, docs/tasarim/arayuz.md).
    for s in Shape::ALL {
        assert_eq!((CLOSED_WIDTH.get(s), CLOSED_HEIGHT.get(s)), (220.0, 36.0));
        assert_eq!((OPEN_WIDTH.get(s), OPEN_HEIGHT.get(s)), (400.0, 168.0));
    }
    assert_eq!(MARGIN_TOP.get(Shape::Notch), 0.0);
    assert_eq!(MARGIN_TOP.get(Shape::YuzenAda), 8.0);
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
        ..Look::default()
    };
    // Tema → Ton ilkeli.
    assert_eq!(
        SURFACE.at(lg(Tone::Koyu)),
        // Siyah cam, arkası bulanık görünür (kullanıcı kararı 2026-12-04).
        Color::rgba(0.0, 0.0, 0.0, 0.7)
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

fn every_look() -> Vec<Look> {
    let mut v = Vec::new();
    for theme in Theme::ALL {
        for tone in Tone::ALL {
            for shape in Shape::ALL {
                v.push(Look {
                    theme,
                    tone,
                    shape,
                    ..Look::default()
                });
            }
        }
    }
    v
}

#[test]
fn default_custom_returns_the_tokens() {
    for l in every_look() {
        assert_eq!(l.accent(), tokens::color::ACCENT.at(l));
        assert_eq!(l.on_accent(), tokens::color::ON_ACCENT.at(l));
        assert_eq!(l.surface(), l.softened(tokens::color::SURFACE.at(l)));
        assert_eq!(l.blur(), tokens::effect::BLUR.at(l));
        assert_eq!(l.shadow(), tokens::fx::SHADOW.at(l));
        assert_eq!(l.rim(), tokens::fx::GLOW_STRENGTH.at(l) > 0.0);
        assert_eq!(l.rim_strength(), tokens::fx::GLOW_STRENGTH.at(l) / 100.0);
        assert_eq!(l.tint(), tokens::fx::ALBUM_TINT_STRENGTH.at(l));
        let grain = if tokens::fx::GRAIN.at(l) {
            tokens::fx::GRAIN_OPACITY.at(l)
        } else {
            0.0
        };
        assert_eq!(l.grain(), grain);
        for k in [
            l.size_scale(),
            l.corner_scale(),
            l.font_scale(),
            l.speed_scale(),
        ] {
            assert_eq!(k, 1.0);
        }
    }
}

#[test]
fn custom_values_override_and_clamp() {
    let l = Look {
        custom: Custom {
            accent: Some([255, 0, 0]),
            surface: Some(45),
            blur: Some(false),
            shadow: Some(false),
            grain: Some(30),
            size: Some(200),
            font: Some(10),
            speed: Some(150),
            ..Custom::default()
        },
        ..Look::default()
    };
    assert_eq!(l.accent(), Color::rgba(1.0, 0.0, 0.0, 1.0));
    assert_eq!(l.surface().a, 0.45);
    assert_eq!(l.blur(), 0.0);
    assert!(!l.shadow());
    assert_eq!(l.grain(), 30.0);
    assert_eq!(l.size_scale(), 1.3);
    assert_eq!(l.font_scale(), 0.9);
    assert_eq!(l.speed_scale(), 1.5);
}

#[test]
fn text_on_any_custom_accent_is_readable() {
    for r in (0..=255u8).step_by(15) {
        for g in (0..=255u8).step_by(15) {
            for b in (0..=255u8).step_by(15) {
                let l = Look {
                    custom: Custom {
                        accent: Some([r, g, b]),
                        ..Custom::default()
                    },
                    ..Look::default()
                };
                assert!(contrast(l.accent(), l.on_accent()) >= 4.5, "{r},{g},{b}");
            }
        }
    }
}
