// SPDX-License-Identifier: LicenseRef-NotchGlow
// @generated: ng-tokens, crates/ng-theme/tokens/figma-variables.json kaynağından.
// ELLE DÜZENLEMEYİN. Yeniden üretmek için: cargo run -p ng-tokens
//
// Tema token'ları (V-01..V-05). Adlar Figma değişken adlarıyla birebir aynıdır:
// `color/surface` → `tokens::color::SURFACE` (ADR 0009).

pub mod brand {
    use crate::{ByThemeTone, Color};

    /// `brand/body` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (body)
    pub const BODY: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0941, 0.1098, 0.1569, 1.0)], // Liquid Glass
        [Color::rgba(0.9098, 0.8706, 0.9725, 1.0), Color::rgba(0.1137, 0.098, 0.1686, 1.0)], // Material You
        [Color::rgba(0.9412, 0.9569, 0.9725, 1.0), Color::rgba(0.102, 0.1098, 0.1255, 1.0)], // Buzlu Cam
        [Color::rgba(0.9216, 0.9216, 0.9216, 1.0), Color::rgba(0.1098, 0.1098, 0.1098, 1.0)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `brand/eye` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (eye)
    pub const EYE: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.0784, 0.0941, 0.1412, 1.0), Color::rgba(0.9608, 0.9686, 0.9882, 1.0)], // Liquid Glass
        [Color::rgba(0.2902, 0.2667, 0.3451, 1.0), Color::rgba(0.9098, 0.8706, 0.9725, 1.0)], // Material You
        [Color::rgba(0.1176, 0.1333, 0.1569, 1.0), Color::rgba(0.9529, 0.9608, 0.9725, 1.0)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `brand/glow` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (glow)
    pub const GLOW: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.4784, 0.7216, 1.0, 0.35), Color::rgba(0.0, 0.4196, 0.8784, 0.25)], // Liquid Glass
        [Color::rgba(0.8157, 0.7373, 1.0, 0.3), Color::rgba(0.4039, 0.3137, 0.6431, 0.25)], // Material You
        [Color::rgba(0.3765, 0.8039, 1.0, 0.3), Color::rgba(0.0, 0.3725, 0.7216, 0.22)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Yüksek Kontrast
    ]);

    /// `brand/rim` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (rim)
    pub const RIM: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.35), Color::rgba(1.0, 1.0, 1.0, 0.9)], // Liquid Glass
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.18), Color::rgba(0.0, 0.0, 0.0, 0.08)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Yüksek Kontrast
    ]);

    /// `brand/tile` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (tile)
    pub const TILE: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.12), Color::rgba(1.0, 1.0, 1.0, 0.55)], // Liquid Glass
        [Color::rgba(0.2902, 0.2667, 0.3451, 1.0), Color::rgba(0.9098, 0.8706, 0.9725, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.08), Color::rgba(1.0, 1.0, 1.0, 0.45)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Yüksek Kontrast
    ]);

    /// `brand/wing` (Tema, Tema × Ton)
    ///
    /// NotchGlow simgesi — temaya özgü marka rengi (wing)
    pub const WING: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.5), Color::rgba(0.0941, 0.1098, 0.1569, 0.35)], // Liquid Glass
        [Color::rgba(0.9098, 0.8706, 0.9725, 0.45), Color::rgba(0.1137, 0.098, 0.1686, 0.35)], // Material You
        [Color::rgba(0.9412, 0.9569, 0.9725, 0.4), Color::rgba(0.102, 0.1098, 0.1255, 0.32)], // Buzlu Cam
        [Color::rgba(0.9216, 0.9216, 0.9216, 0.4), Color::rgba(0.1098, 0.1098, 0.1098, 0.35)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);
}

pub mod color {
    use crate::{ByThemeTone, Color};

    /// `color/accent` (Tema, Tema × Ton)
    pub const ACCENT: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Liquid Glass
        [Color::rgba(0.8157, 0.7373, 1.0, 1.0), Color::rgba(0.4039, 0.3137, 0.6431, 1.0)], // Material You
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Buzlu Cam
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Düz
        [Color::rgba(0.1, 0.92, 1.0, 1.0), Color::rgba(0.22, 0.0, 0.43, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/album-tint` (Tema, Tema × Ton)
    ///
    /// Tasarım v2 (X-01): medya çalarken gövde.
    pub const ALBUM_TINT: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.2078, 0.051, 0.149, 0.72), Color::rgba(0.9686, 0.8941, 0.9373, 0.45)], // Liquid Glass
        [Color::rgba(0.2314, 0.1373, 0.251, 1.0), Color::rgba(0.9608, 0.8667, 0.9373, 1.0)], // Material You
        [Color::rgba(0.2275, 0.1098, 0.1804, 0.74), Color::rgba(0.9569, 0.8863, 0.9255, 0.8)], // Buzlu Cam
        [Color::rgba(0.1647, 0.0392, 0.1176, 1.0), Color::rgba(0.9843, 0.9176, 0.9529, 1.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/danger` (Tema, Tema × Ton)
    pub const DANGER: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 0.45, 0.45, 1.0), Color::rgba(0.82, 0.18, 0.18, 1.0)], // Liquid Glass
        [Color::rgba(0.949, 0.7216, 0.7098, 1.0), Color::rgba(0.702, 0.149, 0.1176, 1.0)], // Material You
        [Color::rgba(1.0, 0.6, 0.6431, 1.0), Color::rgba(0.7686, 0.1686, 0.1098, 1.0)], // Buzlu Cam
        [Color::rgba(1.0, 0.27, 0.23, 1.0), Color::rgba(0.8, 0.1, 0.1, 1.0)], // Düz
        [Color::rgba(1.0, 0.42, 0.42, 1.0), Color::rgba(0.69, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/divider` (Tema, Tema × Ton)
    pub const DIVIDER: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.08), Color::rgba(0.0, 0.0, 0.0, 0.08)], // Liquid Glass
        [Color::rgba(0.2863, 0.2706, 0.3098, 1.0), Color::rgba(0.7922, 0.7686, 0.8157, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.08), Color::rgba(0.0, 0.0, 0.0, 0.08)], // Buzlu Cam
        [Color::rgba(1.0, 1.0, 1.0, 0.1), Color::rgba(0.0, 0.0, 0.0, 0.1)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 0.7), Color::rgba(0.0, 0.0, 0.0, 0.7)], // Yüksek Kontrast
    ]);

    /// `color/focus-ring` (Tema, Tema × Ton)
    ///
    /// Klavye odak halkası (2 px, 2 px dış boşluk).
    pub const FOCUS_RING: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Liquid Glass
        [Color::rgba(0.8157, 0.7373, 1.0, 1.0), Color::rgba(0.4039, 0.3137, 0.6431, 1.0)], // Material You
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Buzlu Cam
        [Color::rgba(0.898, 0.898, 0.9176, 1.0), Color::rgba(0.2275, 0.2275, 0.2353, 1.0)], // Düz
        [Color::rgba(1.0, 1.0, 0.0, 1.0), Color::rgba(0.22, 0.0, 0.43, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/focus-scrim` (Tema, Tema × Ton)
    pub const FOCUS_SCRIM: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.0, 0.0, 0.0, 0.55), Color::rgba(0.0, 0.0, 0.0, 0.35)], // Liquid Glass
        [Color::rgba(0.0, 0.0, 0.0, 0.6), Color::rgba(0.0, 0.0, 0.0, 0.4)], // Material You
        [Color::rgba(0.0, 0.0, 0.0, 0.5), Color::rgba(0.0, 0.0, 0.0, 0.35)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.7), Color::rgba(0.0, 0.0, 0.0, 0.45)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.85), Color::rgba(0.0, 0.0, 0.0, 0.6)], // Yüksek Kontrast
    ]);

    /// `color/on-accent` (Tema, Tema × Ton)
    pub const ON_ACCENT: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.1098, 0.1098, 0.1176, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Liquid Glass
        [Color::rgba(0.2196, 0.1176, 0.4471, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Material You
        [Color::rgba(0.1098, 0.1098, 0.1176, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Buzlu Cam
        [Color::rgba(0.1098, 0.1098, 0.1176, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/shadow` (Tema, Tema × Ton)
    pub const SHADOW: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.0, 0.0, 0.0, 0.28), Color::rgba(0.0, 0.0, 0.0, 0.14)], // Liquid Glass
        [Color::rgba(0.0, 0.0, 0.0, 0.32), Color::rgba(0.0, 0.0, 0.0, 0.16)], // Material You
        [Color::rgba(0.0, 0.0, 0.0, 0.36), Color::rgba(0.0, 0.0, 0.0, 0.14)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(0.0, 0.0, 0.0, 0.0)], // Yüksek Kontrast
    ]);

    /// `color/stroke` (Tema, Tema × Ton)
    pub const STROKE: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.06), Color::rgba(1.0, 1.0, 1.0, 0.85)], // Liquid Glass
        [Color::rgba(0.2902, 0.2667, 0.3451, 1.0), Color::rgba(0.7922, 0.7686, 0.8157, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.12), Color::rgba(0.0, 0.0, 0.0, 0.08)], // Buzlu Cam
        [Color::rgba(1.0, 1.0, 1.0, 0.08), Color::rgba(0.0, 0.0, 0.0, 0.1)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/success` (Tema, Tema × Ton)
    pub const SUCCESS: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.3, 0.85, 0.45, 1.0), Color::rgba(0.08, 0.55, 0.22, 1.0)], // Liquid Glass
        [Color::rgba(0.4902, 0.8627, 0.6039, 1.0), Color::rgba(0.1176, 0.4196, 0.2275, 1.0)], // Material You
        [Color::rgba(0.4235, 0.7961, 0.3725, 1.0), Color::rgba(0.0588, 0.4824, 0.0588, 1.0)], // Buzlu Cam
        [Color::rgba(0.19, 0.82, 0.35, 1.0), Color::rgba(0.05, 0.55, 0.2, 1.0)], // Düz
        [Color::rgba(0.25, 0.95, 0.25, 1.0), Color::rgba(0.0, 0.4, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/surface` (Tema, Tema × Ton)
    pub const SURFACE: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.0, 0.0, 0.0, 0.7), Color::rgba(1.0, 1.0, 1.0, 0.4)], // Liquid Glass
        [Color::rgba(0.1294, 0.1216, 0.149, 1.0), Color::rgba(0.9529, 0.9294, 0.9686, 1.0)], // Material You
        [Color::rgba(0.1176, 0.1176, 0.1412, 0.72), Color::rgba(0.95, 0.95, 0.95, 0.78)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/surface-pressed` (Tema, Tema × Ton)
    pub const SURFACE_PRESSED: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.18), Color::rgba(0.0, 0.0, 0.0, 0.1)], // Liquid Glass
        [Color::rgba(0.2118, 0.2039, 0.2314, 1.0), Color::rgba(0.902, 0.8784, 0.9137, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.04), Color::rgba(0.0, 0.0, 0.0, 0.04)], // Buzlu Cam
        [Color::rgba(0.1412, 0.1412, 0.149, 1.0), Color::rgba(0.898, 0.898, 0.898, 1.0)], // Düz
        [Color::rgba(0.1, 0.1, 0.1, 1.0), Color::rgba(0.9, 0.9, 0.9, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/surface-raised` (Tema, Tema × Ton)
    pub const SURFACE_RAISED: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.08), Color::rgba(0.0, 0.0, 0.0, 0.05)], // Liquid Glass
        [Color::rgba(0.1686, 0.1608, 0.1882, 1.0), Color::rgba(0.9255, 0.902, 0.9412, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.07), Color::rgba(1.0, 1.0, 1.0, 0.7)], // Buzlu Cam
        [Color::rgba(0.0863, 0.0863, 0.0941, 1.0), Color::rgba(0.949, 0.949, 0.949, 1.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/text-disabled` (Tema, Tema × Ton)
    pub const TEXT_DISABLED: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.35), Color::rgba(0.07, 0.07, 0.1, 0.36)], // Liquid Glass
        [Color::rgba(0.902, 0.8784, 0.9137, 0.38), Color::rgba(0.1137, 0.1059, 0.1255, 0.38)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.36), Color::rgba(0.0, 0.0, 0.0, 0.36)], // Buzlu Cam
        [Color::rgba(1.0, 1.0, 1.0, 0.35), Color::rgba(0.0, 0.0, 0.0, 0.35)], // Düz
        [Color::rgba(0.25, 0.95, 0.25, 1.0), Color::rgba(0.38, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/text-primary` (Tema, Tema × Ton)
    pub const TEXT_PRIMARY: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.07, 0.07, 0.1, 1.0)], // Liquid Glass
        [Color::rgba(0.902, 0.8784, 0.9137, 1.0), Color::rgba(0.1137, 0.1059, 0.1255, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 0.9)], // Buzlu Cam
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/text-scrim` (Tema, Tema × Ton)
    pub const TEXT_SCRIM: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(1.0, 1.0, 1.0, 0.35)], // Liquid Glass
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(1.0, 1.0, 1.0, 0.0)], // Material You
        [Color::rgba(0.0, 0.0, 0.0, 0.2), Color::rgba(1.0, 1.0, 1.0, 0.3)], // Buzlu Cam
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(1.0, 1.0, 1.0, 0.0)], // Düz
        [Color::rgba(0.0, 0.0, 0.0, 0.0), Color::rgba(1.0, 1.0, 1.0, 0.0)], // Yüksek Kontrast
    ]);

    /// `color/text-secondary` (Tema, Tema × Ton)
    pub const TEXT_SECONDARY: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.6), Color::rgba(0.07, 0.07, 0.1, 0.7)], // Liquid Glass
        [Color::rgba(0.7922, 0.7686, 0.8157, 1.0), Color::rgba(0.2863, 0.2706, 0.3098, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.77), Color::rgba(0.0, 0.0, 0.0, 0.62)], // Buzlu Cam
        [Color::rgba(0.6314, 0.6314, 0.651, 1.0), Color::rgba(0.3529, 0.3529, 0.3725, 1.0)], // Düz
        [Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(0.0, 0.0, 0.0, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/track` (Tema, Tema × Ton)
    pub const TRACK: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 1.0, 1.0, 0.2), Color::rgba(0.0, 0.0, 0.0, 0.12)], // Liquid Glass
        [Color::rgba(0.2863, 0.2706, 0.3098, 1.0), Color::rgba(0.7922, 0.7686, 0.8157, 1.0)], // Material You
        [Color::rgba(1.0, 1.0, 1.0, 0.22), Color::rgba(0.0, 0.0, 0.0, 0.2)], // Buzlu Cam
        [Color::rgba(1.0, 1.0, 1.0, 0.18), Color::rgba(0.0, 0.0, 0.0, 0.12)], // Düz
        [Color::rgba(0.5, 0.5, 0.5, 1.0), Color::rgba(0.5, 0.5, 0.5, 1.0)], // Yüksek Kontrast
    ]);

    /// `color/warning` (Tema, Tema × Ton)
    pub const WARNING: ByThemeTone<Color> = ByThemeTone([
        [Color::rgba(1.0, 0.76, 0.28, 1.0), Color::rgba(0.7, 0.42, 0.0, 1.0)], // Liquid Glass
        [Color::rgba(0.949, 0.7686, 0.4275, 1.0), Color::rgba(0.4784, 0.349, 0.0, 1.0)], // Material You
        [Color::rgba(0.9882, 0.8824, 0.0, 1.0), Color::rgba(0.6157, 0.3647, 0.0, 1.0)], // Buzlu Cam
        [Color::rgba(1.0, 0.8, 0.0, 1.0), Color::rgba(0.6, 0.4, 0.0, 1.0)], // Düz
        [Color::rgba(1.0, 1.0, 0.0, 1.0), Color::rgba(0.48, 0.3, 0.0, 1.0)], // Yüksek Kontrast
    ]);
}

pub mod control {

    /// `control/height-md` (Ölçü, sabit)
    pub const HEIGHT_MD: f32 = 32.0;

    /// `control/height-sm` (Ölçü, sabit)
    pub const HEIGHT_SM: f32 = 28.0;
}

pub mod dock {

    /// `dock/gap` (Hareket, sabit)
    pub const GAP: f32 = 6.0;

    /// `dock/icon-size` (Hareket, sabit)
    pub const ICON_SIZE: f32 = 44.0;

    /// `dock/influence-radius` (Hareket, sabit)
    pub const INFLUENCE_RADIUS: f32 = 120.0;

    /// `dock/max-scale` (Hareket, sabit)
    pub const MAX_SCALE: f32 = 1.6;
}

pub mod effect {
    use crate::{ByTheme};

    /// `effect/blur` (Tema, Tema)
    pub const BLUR: ByTheme<f32> = ByTheme([40.0, 0.0, 24.0, 0.0, 0.0]);

    /// `effect/shadow-opacity` (Tema, Tema)
    pub const SHADOW_OPACITY: ByTheme<f32> = ByTheme([0.25, 0.3, 0.3, 0.0, 0.0]);
}

pub mod fx {
    use crate::{ByTheme};

    /// `fx/album-tint-strength` (Tema, Tema)
    ///
    /// Tasarım v2: albüm tonunun temanın yüzey rengine karışma oranı (%).
    pub const ALBUM_TINT_STRENGTH: ByTheme<f32> = ByTheme([85.0, 55.0, 50.0, 35.0, 0.0]);

    /// `fx/glass` (Tema, Tema)
    pub const GLASS: ByTheme<bool> = ByTheme([true, false, false, false, false]);

    /// `fx/glow-strength` (Tema, Tema)
    ///
    /// Parıltı katman opaklığı (yüzde, 0–100).
    pub const GLOW_STRENGTH: ByTheme<f32> = ByTheme([0.0, 25.0, 28.0, 20.0, 0.0]);

    /// `fx/grain` (Tema, Tema)
    pub const GRAIN: ByTheme<bool> = ByTheme([false, false, true, false, false]);

    /// `fx/grain-opacity` (Tema, Tema)
    ///
    /// Gren katman opaklığı (yüzde, 0–100).
    pub const GRAIN_OPACITY: ByTheme<f32> = ByTheme([0.0, 0.0, 60.0, 0.0, 0.0]);

    /// `fx/rim` (Tema, Tema)
    pub const RIM: ByTheme<bool> = ByTheme([false, false, false, false, false]);

    /// `fx/shadow` (Tema, Tema)
    pub const SHADOW: ByTheme<bool> = ByTheme([true, true, true, false, false]);
}

pub mod icon {

    /// `icon/lg` (Ölçü, sabit)
    pub const LG: f32 = 24.0;

    /// `icon/md` (Ölçü, sabit)
    pub const MD: f32 = 20.0;

    /// `icon/sm` (Ölçü, sabit)
    pub const SM: f32 = 16.0;
}

pub mod r#type {

    /// `type/11` (Ölçü, sabit)
    pub const TYPE_11: f32 = 11.0;

    /// `type/12` (Ölçü, sabit)
    pub const TYPE_12: f32 = 12.0;

    /// `type/13` (Ölçü, sabit)
    pub const TYPE_13: f32 = 13.0;

    /// `type/15` (Ölçü, sabit)
    pub const TYPE_15: f32 = 15.0;

    /// `type/16` (Ölçü, sabit)
    ///
    /// Yeni tasarım (216:2) ×1,6: şarkı adı 10→16
    pub const TYPE_16: f32 = 16.0;

    /// `type/18` (Ölçü, sabit)
    ///
    /// Yeni tasarım (216:2) ×1,6: süre 11→18
    pub const TYPE_18: f32 = 18.0;

    /// `type/20` (Ölçü, sabit)
    pub const TYPE_20: f32 = 20.0;

    /// `type/28` (Ölçü, sabit)
    pub const TYPE_28: f32 = 28.0;

    /// `type/44` (Ölçü, sabit)
    pub const TYPE_44: f32 = 44.0;
}

pub mod radius {
    use crate::{ByTheme};

    /// `radius/card` (Tema, Tema)
    pub const CARD: ByTheme<f32> = ByTheme([14.0, 16.0, 8.0, 8.0, 6.0]);

    /// `radius/control` (Tema, Tema)
    pub const CONTROL: ByTheme<f32> = ByTheme([10.0, 20.0, 4.0, 6.0, 4.0]);

    /// `radius/full` (Ölçü, sabit)
    pub const FULL: f32 = 999.0;

    /// `radius/inner` (Tema, Tema)
    pub const INNER: ByTheme<f32> = ByTheme([10.0, 12.0, 6.0, 4.0, 4.0]);

    /// `radius/xs` (Ölçü, sabit)
    pub const XS: f32 = 2.0;
}

pub mod shape {
    use crate::{ByShape};

    /// `shape/closed-height` (Şekil, Şekil)
    pub const CLOSED_HEIGHT: ByShape<f32> = ByShape([36.0, 36.0]);

    /// `shape/closed-radius-bottom` (Şekil, Şekil)
    pub const CLOSED_RADIUS_BOTTOM: ByShape<f32> = ByShape([14.0, 18.0]);

    /// `shape/closed-radius-top` (Şekil, Şekil)
    pub const CLOSED_RADIUS_TOP: ByShape<f32> = ByShape([0.0, 18.0]);

    /// `shape/closed-width` (Şekil, Şekil)
    pub const CLOSED_WIDTH: ByShape<f32> = ByShape([220.0, 220.0]);

    /// `shape/hover-height` (Şekil, Şekil)
    pub const HOVER_HEIGHT: ByShape<f32> = ByShape([40.0, 40.0]);

    /// `shape/hover-radius-bottom` (Şekil, Şekil)
    pub const HOVER_RADIUS_BOTTOM: ByShape<f32> = ByShape([16.0, 20.0]);

    /// `shape/hover-radius-top` (Şekil, Şekil)
    pub const HOVER_RADIUS_TOP: ByShape<f32> = ByShape([0.0, 20.0]);

    /// `shape/hover-width` (Şekil, Şekil)
    pub const HOVER_WIDTH: ByShape<f32> = ByShape([236.0, 236.0]);

    /// `shape/margin-top` (Şekil, Şekil)
    pub const MARGIN_TOP: ByShape<f32> = ByShape([0.0, 8.0]);

    /// `shape/open-height` (Şekil, Şekil)
    pub const OPEN_HEIGHT: ByShape<f32> = ByShape([168.0, 168.0]);

    /// `shape/open-radius-bottom` (Şekil, Şekil)
    pub const OPEN_RADIUS_BOTTOM: ByShape<f32> = ByShape([28.0, 28.0]);

    /// `shape/open-radius-top` (Şekil, Şekil)
    pub const OPEN_RADIUS_TOP: ByShape<f32> = ByShape([0.0, 28.0]);

    /// `shape/open-width` (Şekil, Şekil)
    pub const OPEN_WIDTH: ByShape<f32> = ByShape([400.0, 400.0]);

    /// `shape/pad-x` (Şekil, Şekil)
    pub const PAD_X: ByShape<f32> = ByShape([16.0, 16.0]);

    /// `shape/short-height` (Şekil, Şekil)
    pub const SHORT_HEIGHT: ByShape<f32> = ByShape([40.0, 40.0]);

    /// `shape/short-min-width` (Şekil, Şekil)
    pub const SHORT_MIN_WIDTH: ByShape<f32> = ByShape([240.0, 240.0]);

    /// `shape/short-radius-bottom` (Şekil, Şekil)
    pub const SHORT_RADIUS_BOTTOM: ByShape<f32> = ByShape([16.0, 20.0]);

    /// `shape/short-radius-top` (Şekil, Şekil)
    pub const SHORT_RADIUS_TOP: ByShape<f32> = ByShape([0.0, 20.0]);
}

pub mod space {

    /// `space/1` (Ölçü, sabit)
    pub const SPACE_1: f32 = 4.0;

    /// `space/10` (Ölçü, sabit)
    pub const SPACE_10: f32 = 40.0;

    /// `space/12` (Ölçü, sabit)
    pub const SPACE_12: f32 = 48.0;

    /// `space/2` (Ölçü, sabit)
    pub const SPACE_2: f32 = 8.0;

    /// `space/3` (Ölçü, sabit)
    pub const SPACE_3: f32 = 12.0;

    /// `space/4` (Ölçü, sabit)
    pub const SPACE_4: f32 = 16.0;

    /// `space/5` (Ölçü, sabit)
    pub const SPACE_5: f32 = 20.0;

    /// `space/6` (Ölçü, sabit)
    pub const SPACE_6: f32 = 24.0;

    /// `space/8` (Ölçü, sabit)
    pub const SPACE_8: f32 = 32.0;
}

pub mod spring {

    /// `spring/close-damping` (Hareket, sabit)
    ///
    /// Kapanış yayı (Açık → kapalı), Figma 09 (aşımsız, kullanıcı isteği 2026-11-29)
    pub const CLOSE_DAMPING: f32 = 34.0;

    /// `spring/close-stiffness` (Hareket, sabit)
    ///
    /// Kapanış yayı (Açık → kapalı), Figma 09 (aşımsız, kullanıcı isteği 2026-11-29)
    pub const CLOSE_STIFFNESS: f32 = 340.0;

    /// `spring/damping` (Hareket, sabit)
    ///
    /// (aşımsız, kullanıcı isteği 2026-11-29)
    pub const DAMPING: f32 = 30.0;

    /// `spring/mass` (Hareket, sabit)
    pub const MASS: f32 = 1.0;

    /// `spring/reveal-damping` (Hareket, sabit)
    ///
    /// Notch'un ekrana inişi (gizliden görünür), kullanıcı isteği 2026-11-29: biraz daha yavaş
    pub const REVEAL_DAMPING: f32 = 24.0;

    /// `spring/reveal-stiffness` (Hareket, sabit)
    ///
    /// Notch'un ekrana inişi (gizliden görünür), kullanıcı isteği 2026-11-29: biraz daha yavaş
    pub const REVEAL_STIFFNESS: f32 = 200.0;

    /// `spring/short-damping` (Hareket, sabit)
    ///
    /// Kısa genişleme yayı, Figma 09 (aşımsız, kullanıcı isteği 2026-11-29)
    pub const SHORT_DAMPING: f32 = 34.0;

    /// `spring/short-stiffness` (Hareket, sabit)
    ///
    /// Kısa genişleme yayı, Figma 09 (aşımsız, kullanıcı isteği 2026-11-29)
    pub const SHORT_STIFFNESS: f32 = 380.0;

    /// `spring/stiffness` (Hareket, sabit)
    ///
    /// (aşımsız, kullanıcı isteği 2026-11-29)
    pub const STIFFNESS: f32 = 260.0;
}

pub mod stroke {

    /// `stroke/hairline` (Ölçü, sabit)
    pub const HAIRLINE: f32 = 1.0;
}

pub mod win {
    use crate::{ByTone, Color};

    /// `win/bg` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const BG: ByTone<Color> = ByTone([
        Color::rgba(0.125, 0.125, 0.125, 1.0), // Koyu
        Color::rgba(0.953, 0.953, 0.953, 1.0), // Açık
    ]);

    /// `win/card` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const CARD: ByTone<Color> = ByTone([
        Color::rgba(0.17, 0.17, 0.17, 1.0), // Koyu
        Color::rgba(0.99, 0.99, 0.99, 1.0), // Açık
    ]);

    /// `win/card-stroke` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const CARD_STROKE: ByTone<Color> = ByTone([
        Color::rgba(0.0, 0.0, 0.0, 0.25), // Koyu
        Color::rgba(0.0, 0.0, 0.0, 0.06), // Açık
    ]);

    /// `win/control` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const CONTROL: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 0.06), // Koyu
        Color::rgba(1.0, 1.0, 1.0, 0.85), // Açık
    ]);

    /// `win/control-stroke` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const CONTROL_STROKE: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 0.09), // Koyu
        Color::rgba(0.0, 0.0, 0.0, 0.12), // Açık
    ]);

    /// `win/divider` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const DIVIDER: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 0.08), // Koyu
        Color::rgba(0.0, 0.0, 0.0, 0.08), // Açık
    ]);

    /// `win/nav-selected` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const NAV_SELECTED: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 0.06), // Koyu
        Color::rgba(0.0, 0.0, 0.0, 0.04), // Açık
    ]);

    /// `win/text` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const TEXT: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 1.0), // Koyu
        Color::rgba(0.1, 0.1, 0.1, 1.0), // Açık
    ]);

    /// `win/text-secondary` (Ton, Ton)
    ///
    /// Ayarlar penceresi (yerel Win32, Mica benzeri) nötr rolü; temadan bağımsız, yalnızca Koyu/Açık.
    pub const TEXT_SECONDARY: ByTone<Color> = ByTone([
        Color::rgba(1.0, 1.0, 1.0, 0.78), // Koyu
        Color::rgba(0.0, 0.0, 0.0, 0.62), // Açık
    ]);
}
