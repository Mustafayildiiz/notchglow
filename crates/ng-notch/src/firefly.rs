// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Piksel ateş böceği (Figma "Logo / Tepsi / Piksel" `149:27230`, `149:27289` ve
//! "Logo / Tema uyumlu" 28): tepsi simgesi ve menü başlığındaki logo aynı ızgaradan çizilir.

use ng_render::{Painter, Radii, RectDip, ShapeDip};
use ng_theme::{Color, Look, Theme, Tone, tokens};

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
pub fn paint_logo(p: &mut Painter<'_>, look: Look, at: RectDip) {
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
                b'T' => look.accent(),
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

/// Işıl'ın durumu (X-03): kuyruğun ışığı ve duruşu durumu söyler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    /// Boşta: kuyruk yanık, gözler önde.
    #[default]
    Idle,
    /// Odak modu açık: kuyruk kısa, bakış aşağıda.
    Focus,
    /// Agent çalışıyor: geniş kuyruk, bakış yanda, yanında kıvılcım.
    Working,
    /// Agent soru soruyor ya da onay bekliyor: aynı duruş, kuyruk mavi.
    Asking,
    /// Agent hata verdi: aynı duruş, kuyruk kırmızı.
    Failed,
}

/// Işıl'ın bir andaki duruşu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pose {
    pub mood: Mood,
    /// Gözler kapalı (göz kırpma).
    pub blink: bool,
    /// Kanatlar yukarıda (kanat çırpmanın ikinci karesi).
    pub flap: bool,
    /// Bütün karelerin kayması: hücre cinsinden dikey (zıplama) ve yatay (sallanma).
    pub bob: i8,
    pub sway: i8,
}

impl Pose {
    /// Dans karesi: on altı karelik döngü; önce sağa sonra sola iki hücre zıplar, kanatlar
    /// kare kare açılıp kapanır.
    pub const DANCE_FRAMES: u32 = 16;

    pub fn dancing(mood: Mood, frame: u32) -> Pose {
        // (kanat yukarıda, zıplama, sallanma)
        const STEPS: [(bool, i8, i8); Pose::DANCE_FRAMES as usize] = [
            (false, 0, 0),
            (true, -1, 1),
            (false, -1, 1),
            (true, -2, 2),
            (false, -2, 2),
            (true, -1, 1),
            (false, -1, 0),
            (true, 0, 0),
            (false, 0, 0),
            (true, -1, -1),
            (false, -1, -1),
            (true, -2, -2),
            (false, -2, -2),
            (true, -1, -1),
            (false, -1, 0),
            (true, 0, 0),
        ];
        let (flap, bob, sway) = STEPS[(frame % Self::DANCE_FRAMES) as usize];
        Pose {
            mood,
            blink: false,
            flap,
            bob,
            sway,
        }
    }
}

/// Kapalı notch'taki Işıl: 12×11 hücre, Figma `Bileşen/Maskot` (24×22, hücre 2). B gövde,
/// W kanat, E göz, T kuyruk (ışık), S kıvılcım.
const IDLE: [&[u8; 12]; 11] = [
    b"...B....B...",
    b"....B..B....",
    b"....BBBB....",
    b".WWBEBBEBWW.",
    b"WWWBBBBBBWWW",
    b".WWWBBBBWWW.",
    b"..WWBBBBWW..",
    b"....TTTT....",
    b"...TTTTTT...",
    b"....TTTT....",
    b".....TT.....",
];
const FOCUS: [&[u8; 12]; 11] = [
    b"...B....B...",
    b"....B..B....",
    b"....BBBB....",
    b".WWBBBBBBWW.",
    b"WWWBEBBEBWWW",
    b".WWWBBBBWWW.",
    b"..WWBBBBWW..",
    b"....TTTT....",
    b"....TTTT....",
    b".....TT.....",
    b"............",
];
const AGENT: [&[u8; 12]; 11] = [
    b"...B....B..S",
    b"....B..B..SS",
    b"....BBBB....",
    b".WWB.EB.EWW.",
    b"WWWBBBBBBWWW",
    b".WWWBBBBWWW.",
    b"..WWBBBBWW..",
    b"...TTTTTT...",
    b"...TTTTTT...",
    b"....TTTT....",
    b".....TT.....",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Body,
    Wing,
    Eye,
    Tail,
    Spark,
}

/// Duruşun kareleri: (sütun, satır, parça), kanatlar önce (gövde üstüne biner). Kanat
/// karesinde kanatlar bir satır yukarı kalkar; kırpmada gözler gövde olur.
fn parts(pose: Pose) -> Vec<(i32, i32, Part)> {
    let grid = match pose.mood {
        Mood::Idle => &IDLE,
        Mood::Focus => &FOCUS,
        _ => &AGENT,
    };
    let mut wings = Vec::new();
    let mut rest = Vec::new();
    for (y, row) in grid.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            let (x, y) = (
                x as i32 + i32::from(pose.sway),
                y as i32 + i32::from(pose.bob),
            );
            match c {
                b'W' => wings.push((x, y - i32::from(pose.flap), Part::Wing)),
                b'B' => rest.push((x, y, Part::Body)),
                b'E' if pose.blink => rest.push((x, y, Part::Body)),
                b'E' => rest.push((x, y, Part::Eye)),
                b'T' => rest.push((x, y, Part::Tail)),
                b'S' => rest.push((x, y, Part::Spark)),
                _ => {}
            }
        }
    }
    wings.extend(rest);
    wings
}

/// Kuyruğun ışık rengi (Figma: Liquid Glass `#FFC247`, Material You `#F2C46D`, açık tonda
/// `#996600`); agent soru sorarken mavi, hata verince kırmızı.
fn lamp(look: Look, mood: Mood) -> Color {
    let dark = look.tone == Tone::Koyu;
    match mood {
        Mood::Asking if dark => Color::rgba(0.3529, 0.7843, 0.9804, 1.0),
        Mood::Asking => Color::rgba(0.0, 0.4392, 0.7216, 1.0),
        Mood::Failed => tokens::color::DANGER.at(look),
        _ if !dark => Color::rgba(0.6, 0.4, 0.0, 1.0),
        _ if look.theme == Theme::MaterialYou => Color::rgba(0.9490, 0.7686, 0.4275, 1.0),
        _ => Color::rgba(1.0, 0.7608, 0.2784, 1.0),
    }
}

/// Kıvılcımın rengi (Figma: koyu `#E5E5EA`, Material You `#D0BCFF`, açık ton `#3A3A3C`).
fn spark(look: Look) -> Color {
    if look.tone == Tone::Acik {
        Color::rgba(0.2275, 0.2275, 0.2353, 1.0)
    } else if look.theme == Theme::MaterialYou {
        Color::rgba(0.8157, 0.7373, 1.0, 1.0)
    } else {
        Color::rgba(0.8980, 0.8980, 0.9176, 1.0)
    }
}

/// Kapalı notch'taki Işıl (Figma `Bileşen/Maskot`, 24×22): kutusuz, doğrudan notch'un
/// üstüne; 12×11 hücre `at`'a oturur (hücre = `at.w / 12`).
pub fn paint_mascot(p: &mut Painter<'_>, look: Look, at: RectDip, pose: Pose) {
    let unit = at.w / 12.0;
    for (x, y, part) in parts(pose) {
        let color = match part {
            Part::Body => tokens::brand::BODY.at(look),
            Part::Wing => tokens::brand::WING.at(look),
            Part::Eye => tokens::brand::EYE.at(look),
            Part::Tail => lamp(look, pose.mood),
            Part::Spark => spark(look),
        };
        let cell = RectDip::new(at.x + x as f32 * unit, at.y + y as f32 * unit, unit, unit);
        p.fill_shape(
            ShapeDip {
                rect: cell,
                radii: Radii::default(),
            },
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have(parts: &[(i32, i32, Part)], p: Part) -> usize {
        parts.iter().filter(|c| c.2 == p).count()
    }

    fn of(mood: Mood) -> Vec<(i32, i32, Part)> {
        parts(Pose {
            mood,
            ..Pose::default()
        })
    }

    #[test]
    fn cell_counts_match_figma() {
        // Figma `141:9288` (boşta), `141:9355` (odak), `141:9418` (agent): kuyruk 16/10/18.
        for (m, tail, spark) in [
            (Mood::Idle, 16, 0),
            (Mood::Focus, 10, 0),
            (Mood::Working, 18, 3),
        ] {
            let v = of(m);
            assert_eq!(have(&v, Part::Tail), tail, "{m:?}");
            assert_eq!(have(&v, Part::Spark), spark, "{m:?}");
            assert_eq!(have(&v, Part::Wing), 20, "{m:?}");
        }
        assert_eq!(have(&of(Mood::Idle), Part::Body), 26);
        assert_eq!(have(&of(Mood::Focus), Part::Body), 28 - 2);
        assert_eq!(of(Mood::Asking), of(Mood::Working));
        assert_eq!(of(Mood::Failed), of(Mood::Working));
    }

    #[test]
    fn blink_closes_the_eyes_and_flap_lifts_the_wings() {
        for m in [Mood::Idle, Mood::Focus, Mood::Working] {
            let rest = of(m);
            assert_eq!(have(&rest, Part::Eye), 2);
            let blink = parts(Pose {
                mood: m,
                blink: true,
                ..Pose::default()
            });
            assert_eq!(have(&blink, Part::Eye), 0);
            assert_eq!(have(&blink, Part::Body), have(&rest, Part::Body) + 2);
        }
        let rest = of(Mood::Idle);
        let flap = parts(Pose {
            flap: true,
            ..Pose::default()
        });
        let top =
            |v: &[(i32, i32, Part)]| v.iter().filter(|c| c.2 == Part::Wing).map(|c| c.1).min();
        assert_eq!(top(&flap), top(&rest).map(|y| y - 1));
        assert_eq!(have(&flap, Part::Wing), have(&rest, Part::Wing));
    }

    #[test]
    fn dance_frames_loop_and_stay_in_bounds() {
        let n = Pose::DANCE_FRAMES;
        let frames: Vec<_> = (0..n)
            .map(|f| parts(Pose::dancing(Mood::Idle, f)))
            .collect();
        let mut distinct = frames.clone();
        distinct.dedup();
        distinct.sort_by_key(|f| format!("{f:?}"));
        distinct.dedup();
        assert!(
            distinct.len() >= 10,
            "{} distinct dance frames",
            distinct.len()
        );
        assert_eq!(parts(Pose::dancing(Mood::Idle, n)), frames[0]);
        for f in &frames {
            for &(x, y, _) in f {
                // Two-cell hop: up to 4 dip outside the 24x22 box, still inside the notch.
                assert!((-2..=13).contains(&x) && (-3..=11).contains(&y), "{x},{y}");
            }
        }
    }

    #[test]
    fn agent_lights_tell_the_states_apart() {
        for tone in Tone::ALL {
            for theme in Theme::ALL {
                let look = Look {
                    theme,
                    tone,
                    ..Look::default()
                };
                let c: Vec<Color> = [Mood::Idle, Mood::Asking, Mood::Failed]
                    .map(|m| lamp(look, m))
                    .into();
                assert_ne!(c[0], c[1]);
                assert_ne!(c[0], c[2]);
                assert_ne!(c[1], c[2]);
                assert_eq!(lamp(look, Mood::Focus), lamp(look, Mood::Working));
            }
        }
    }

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
