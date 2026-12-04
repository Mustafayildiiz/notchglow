// SPDX-License-Identifier: MIT
//! Piksel ateş böceği (Figma "Logo / Tepsi / Piksel" `149:27230`, `149:27289` ve
//! "Logo / Tema uyumlu" 28): tepsi simgesi ve menü başlığındaki logo aynı ızgaradan çizilir.

use ng_render::{Painter, Radii, RectDip, ShapeDip};
use ng_theme::{Color, Look, tokens};

const GRID: usize = 16;
/// B gövde, W kanat, T kuyruk, E göz, G kuyruğun ışığı. Tepside tek renk: kuyruk gövdeyle
/// aynı, göz ve ışık saydam.
const CELLS: [&[u8; GRID]; GRID] = [
    b"................",
    b"................",
    b"................",
    b".....B....B.....",
    b"......B..B......",
    b"......BBBB......",
    b"...WWBEBBEBWW...",
    b"..WWWBBBBBBWWW..",
    b"...WWWBBBBWWW...",
    b"....WWBBBBWW....",
    b"......TTTT......",
    b".....GTTTTG.....",
    b"......GTTG......",
    b".......GG.......",
    b"................",
    b"................",
];
/// Tepside kanatların opaklığı.
const WING_ALPHA: f32 = 0.5;
/// Notch gizliyken kuyruğun opaklığı: ışık sönük (Figma taslağı `288:215061`, A).
const TAIL_OFF_ALPHA: f32 = 0.25;
const GLOSS: Color = Color::rgba(1.0, 1.0, 1.0, 0.55);

/// Tepsi simgesi: `side × side` piksel, yukarıdan aşağı PBGRA. Görev çubuğu koyuysa beyaz,
/// açıksa `#1A1A1A`; `hidden` iken kuyruğun ışığı söner. Ölçek tam kat değilse (%125, %150) hücreler alan payıyla karışır;
/// en yakın komşu böceği yamuk gösterirdi.
pub fn tray_image(side: u32, light_taskbar: bool, hidden: bool) -> Vec<u8> {
    let alpha = |x: usize, y: usize| match CELLS[y][x] {
        b'B' => 1.0,
        b'T' if hidden => TAIL_OFF_ALPHA,
        b'T' => 1.0,
        b'W' => WING_ALPHA,
        _ => 0.0,
    };
    let ink = if light_taskbar { 26.0 } else { 255.0 };
    let step = GRID as f32 / side.max(1) as f32;
    // Çıkış pikselinin bir eksende kapladığı hücreler ve payları.
    let spans = |i: u32| {
        let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
        let last = (b.ceil() as usize).min(GRID);
        (a as usize..last).map(move |c| {
            let w = (b.min(c as f32 + 1.0) - a.max(c as f32)).max(0.0);
            (c, w / step)
        })
    };
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let a: f32 = spans(y)
                .flat_map(|(cy, wy)| spans(x).map(move |(cx, wx)| wx * wy * alpha(cx, cy)))
                .sum();
            let a = a.clamp(0.0, 1.0);
            let c = (ink * a).round() as u8;
            out.extend([c, c, c, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Menü başlığındaki 28'lik logo: temanın kutusu, kenarı ve renkleri.
pub(crate) fn paint_logo(p: &mut Painter<'_>, look: Look, at: RectDip) {
    let r = tokens::radius::CONTROL.at(look);
    let tile = ShapeDip {
        rect: at,
        radii: Radii::new(r, r).clamp_to(&at),
    };
    p.fill_shape(tile, tokens::brand::TILE.at(look));
    p.stroke_shape(tile, tokens::brand::RIM.at(look), tokens::stroke::HAIRLINE);
    if tokens::fx::GLASS.at(look) {
        // Figma "Cam parlaması": üst kenarın 1 altında, kutunun %60'ı genişlikte ince çizgi.
        p.fill_shape(
            ShapeDip {
                rect: RectDip::new(at.x + at.w * 0.2, at.y + 1.0, at.w * 0.6, 1.0),
                radii: Radii::default(),
            },
            GLOSS,
        );
    }
    let unit = at.w / 14.0;
    for (y, row) in CELLS.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            let color = match c {
                b'B' => tokens::brand::BODY.at(look),
                b'W' => tokens::brand::WING.at(look),
                b'E' => tokens::brand::EYE.at(look),
                b'T' => tokens::color::ACCENT.at(look),
                b'G' => tokens::brand::GLOW.at(look),
                _ => continue,
            };
            // Figma: ızgara kutuda 1 hücre sola, 1,5 hücre yukarı kayık (28'de 2 ve 3 px).
            let cell = RectDip::new(
                at.x + (x as f32 - 1.0) * unit,
                at.y + (y as f32 - 1.5) * unit,
                unit,
                unit,
            );
            p.fill_shape(
                ShapeDip {
                    rect: cell,
                    radii: Radii::default(),
                },
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(px: &[u8], alpha: u8) -> usize {
        px.chunks_exact(4).filter(|p| p[3] == alpha).count()
    }

    #[test]
    fn matches_figma_at_16() {
        let dark = tray_image(16, false, false);
        // Figma: 36 dolu, 20 yarı saydam kare.
        assert_eq!((count(&dark, 255), count(&dark, 128)), (36, 20));
        assert_eq!(dark[(3 * 16 + 5) * 4..][..4], [255, 255, 255, 255]);
        assert_eq!(dark[(7 * 16 + 2) * 4..][..4], [128, 128, 128, 128]);
        let light = tray_image(16, true, false);
        assert_eq!(light[(3 * 16 + 5) * 4..][..4], [26, 26, 26, 255]);
    }

    #[test]
    fn hidden_turns_only_the_tail_light_off() {
        let off = tray_image(16, false, true);
        // Figma: gövde 26, kanat 20, sönük kuyruk 10 kare.
        assert_eq!(
            (count(&off, 255), count(&off, 128), count(&off, 64)),
            (26, 20, 10)
        );
        assert_eq!(off[(10 * 16 + 6) * 4..][..4], [64, 64, 64, 64]);
    }

    #[test]
    fn every_scale_is_symmetric_and_keeps_coverage() {
        let sum = |p: &[u8]| p.chunks_exact(4).map(|c| f64::from(c[3])).sum::<f64>();
        let base = sum(&tray_image(16, false, false)) / 256.0;
        for side in [16u32, 20, 24, 28, 32, 40, 48] {
            let p = tray_image(side, false, false);
            assert_eq!(p.len(), (side * side * 4) as usize);
            let a = |x: u32, y: u32| p[((y * side + x) * 4 + 3) as usize];
            for y in 0..side {
                for x in 0..side / 2 {
                    let d = a(x, y).abs_diff(a(side - 1 - x, y));
                    assert!(d <= 1, "{side}: {x},{y}");
                }
            }
            let cover = sum(&p) / f64::from(side * side);
            assert!((cover - base).abs() < 1.0, "{side}: {cover} / {base}");
        }
    }
}
