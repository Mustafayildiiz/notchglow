// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Taskbar önizleme kartı (`T-05`), Pencere Yerleşimi seçicisi ve Snap Assist (`T-18`).

use ng_core::i18n::I18n;
use ng_platform::geom::RectPx;
use ng_platform::window::Hwnd;
use ng_render::{Align, Icon, Image, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::snap::{self, SnapLayout};

const CARD_PAD: f32 = 10.0;
const HEADER_H: f32 = 28.0;
const THUMB_W: f32 = 256.0;
const THUMB_H: f32 = 136.0;
const MINI_TILE_W: f32 = 38.0;
const MINI_TILE_H: f32 = 24.0;
const MINI_GAP: f32 = 5.0;

pub const HOVER_CARD_W: f32 = CARD_PAD * 2.0 + THUMB_W;
pub const HOVER_CARD_H: f32 = 224.0;
pub const STANDALONE_CARD_W: f32 = 364.0;
pub const STANDALONE_CARD_H: f32 = 172.0;
pub const ASSIST_CARD_W: f32 = 316.0;
pub const ASSIST_CARD_H: f32 = 244.0;

/// Yerelleştirilmiş önizleme ve sürükleme etiketleri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTexts {
    pub pin: String,
    pub unpin: String,
    pub close: String,
    pub snap_title: String,
    pub snap_pick: String,
    pub snap_skip: String,
    pub drag_unpin: String,
}

impl Default for PreviewTexts {
    fn default() -> Self {
        Self {
            pin: "Sabitle".into(),
            unpin: "Sabitlemeyi kaldır".into(),
            close: "Pencereyi kapat".into(),
            snap_title: "Pencere yerleşimi".into(),
            snap_pick: "Kalan bölgeye pencere seç".into(),
            snap_skip: "Atla".into(),
            drag_unpin: "Bırakınca sabitleme kalkar".into(),
        }
    }
}

impl PreviewTexts {
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            pin: i18n.t("taskbar-pin"),
            unpin: i18n.t("taskbar-unpin"),
            close: i18n.t("taskbar-close"),
            snap_title: i18n.t("taskbar-snap-title"),
            snap_pick: i18n.t("taskbar-snap-pick"),
            snap_skip: i18n.t("taskbar-snap-skip"),
            drag_unpin: i18n.t("taskbar-drag-unpin"),
        }
    }
}

/// Snap Assist sırasında kalan bölgeye atanabilecek pencere adayı (`T-18`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistCandidate {
    pub hwnd: Hwnd,
    pub title: String,
    pub exe_name: String,
    pub exe_path: Option<String>,
}

/// Önizleme / yerleşim penceresinin üç çalışma kipi (`T-05`, `T-18`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewMode {
    HoverWindow {
        hwnd: Hwnd,
        title: String,
        exe_path: Option<String>,
        pinned: bool,
    },
    SnapStandalone {
        hwnd: Hwnd,
        title: String,
    },
    SnapAssist {
        layout: SnapLayout,
        filled: Vec<usize>,
        next_zone: usize,
        candidates: Vec<AssistCandidate>,
    },
}

impl PreviewMode {
    pub fn card_size(&self) -> (f32, f32) {
        match self {
            Self::HoverWindow { .. } => (HOVER_CARD_W, HOVER_CARD_H),
            Self::SnapStandalone { .. } => (STANDALONE_CARD_W, STANDALONE_CARD_H),
            Self::SnapAssist { candidates, .. } => {
                let extra = (4usize.saturating_sub(candidates.len().min(4)) as f32) * 34.0;
                (ASSIST_CARD_W, (ASSIST_CARD_H - extra).max(142.0))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewHit {
    Pin,
    Close,
    Thumbnail,
    SnapZone(SnapLayout, usize),
    AssistWindow(usize),
    AssistSkip,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewLayout {
    pub win_w: f32,
    pub win_h: f32,
    pub card: ShapeDip,
    pub title: RectDip,
    pub pin_btn: Option<RectDip>,
    pub close_btn: Option<RectDip>,
    pub thumb_rect: Option<RectDip>,
    pub snap_tiles: Vec<(SnapLayout, RectDip, Vec<RectDip>)>,
    pub assist_diagram: Option<(SnapLayout, RectDip, Vec<RectDip>)>,
    pub assist_skip: Option<RectDip>,
    pub assist_rows: Vec<RectDip>,
}

fn contains(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

fn tile_zone_rects(tile: RectDip, layout: SnapLayout) -> Vec<RectDip> {
    let inner = RectDip::new(tile.x + 2.0, tile.y + 2.0, tile.w - 4.0, tile.h - 4.0);
    let pad = 1.5;
    snap::zones(layout)
        .iter()
        .map(|z| {
            RectDip::new(
                inner.x + z.x * inner.w + pad * 0.5,
                inner.y + z.y * inner.h + pad * 0.5,
                (z.w * inner.w - pad).max(2.0),
                (z.h * inner.h - pad).max(2.0),
            )
        })
        .collect()
}

pub fn compute_layout(mode: &PreviewMode) -> PreviewLayout {
    let (w, h) = mode.card_size();
    let card = ShapeDip {
        rect: RectDip::new(0.0, 0.0, w, h),
        radii: Radii::new(14.0, 14.0),
    };

    match mode {
        PreviewMode::HoverWindow { .. } => {
            let close_btn = RectDip::new(w - CARD_PAD - 24.0, CARD_PAD + 2.0, 24.0, 24.0);
            let pin_w = 88.0;
            let pin_btn = RectDip::new(close_btn.x - 6.0 - pin_w, CARD_PAD + 2.0, pin_w, 24.0);
            let title = RectDip::new(
                CARD_PAD + 2.0,
                CARD_PAD + 2.0,
                (pin_btn.x - CARD_PAD - 8.0).max(40.0),
                24.0,
            );
            let thumb_rect = RectDip::new(CARD_PAD, CARD_PAD + HEADER_H + 6.0, THUMB_W, THUMB_H);

            let strip_y = thumb_rect.bottom() + 10.0;
            let total_w = 6.0 * MINI_TILE_W + 5.0 * MINI_GAP;
            let mut tx = (w - total_w) * 0.5;
            let mut snap_tiles = Vec::with_capacity(6);
            for layout in SnapLayout::ALL {
                let tile = RectDip::new(tx, strip_y, MINI_TILE_W, MINI_TILE_H);
                let zs = tile_zone_rects(tile, layout);
                snap_tiles.push((layout, tile, zs));
                tx += MINI_TILE_W + MINI_GAP;
            }
            PreviewLayout {
                win_w: w,
                win_h: h,
                card,
                title,
                pin_btn: Some(pin_btn),
                close_btn: Some(close_btn),
                thumb_rect: Some(thumb_rect),
                snap_tiles,
                assist_diagram: None,
                assist_skip: None,
                assist_rows: Vec::new(),
            }
        }
        PreviewMode::SnapStandalone { .. } => {
            let close_btn = RectDip::new(w - CARD_PAD - 24.0, CARD_PAD + 2.0, 24.0, 24.0);
            let title = RectDip::new(
                CARD_PAD + 2.0,
                CARD_PAD + 2.0,
                (close_btn.x - CARD_PAD - 8.0).max(60.0),
                24.0,
            );
            let tile_w = 104.0;
            let tile_h = 52.0;
            let gap_x = 12.0;
            let gap_y = 10.0;
            let start_x = (w - (3.0 * tile_w + 2.0 * gap_x)) * 0.5;
            let start_y = CARD_PAD + HEADER_H + 8.0;
            let mut snap_tiles = Vec::with_capacity(6);
            for (idx, layout) in SnapLayout::ALL.into_iter().enumerate() {
                let col = (idx % 3) as f32;
                let row = (idx / 3) as f32;
                let tile = RectDip::new(
                    start_x + col * (tile_w + gap_x),
                    start_y + row * (tile_h + gap_y),
                    tile_w,
                    tile_h,
                );
                let zs = tile_zone_rects(tile, layout);
                snap_tiles.push((layout, tile, zs));
            }
            PreviewLayout {
                win_w: w,
                win_h: h,
                card,
                title,
                pin_btn: None,
                close_btn: Some(close_btn),
                thumb_rect: None,
                snap_tiles,
                assist_diagram: None,
                assist_skip: None,
                assist_rows: Vec::new(),
            }
        }
        PreviewMode::SnapAssist {
            layout, candidates, ..
        } => {
            let skip_w = 56.0;
            let assist_skip = RectDip::new(w - CARD_PAD - skip_w, CARD_PAD + 2.0, skip_w, 24.0);
            let title = RectDip::new(
                CARD_PAD + 2.0,
                CARD_PAD + 2.0,
                (assist_skip.x - CARD_PAD - 8.0).max(60.0),
                24.0,
            );
            let diag = RectDip::new(
                CARD_PAD,
                CARD_PAD + HEADER_H + 6.0,
                w - CARD_PAD * 2.0,
                44.0,
            );
            let diag_zones = tile_zone_rects(diag, *layout);

            let mut assist_rows = Vec::new();
            let mut ry = diag.bottom() + 10.0;
            for _ in candidates.iter().take(4) {
                assist_rows.push(RectDip::new(CARD_PAD, ry, w - CARD_PAD * 2.0, 30.0));
                ry += 34.0;
            }
            PreviewLayout {
                win_w: w,
                win_h: h,
                card,
                title,
                pin_btn: None,
                close_btn: None,
                thumb_rect: None,
                snap_tiles: Vec::new(),
                assist_diagram: Some((*layout, diag, diag_zones)),
                assist_skip: Some(assist_skip),
                assist_rows,
            }
        }
    }
}

pub fn hit_test(l: &PreviewLayout, x: f32, y: f32) -> Option<PreviewHit> {
    if let Some(r) = l.close_btn
        && contains(r, x, y)
    {
        return Some(PreviewHit::Close);
    }
    if let Some(r) = l.pin_btn
        && contains(r, x, y)
    {
        return Some(PreviewHit::Pin);
    }
    if let Some(r) = l.assist_skip
        && contains(r, x, y)
    {
        return Some(PreviewHit::AssistSkip);
    }
    for (layout, tile, zs) in &l.snap_tiles {
        if contains(*tile, x, y) {
            for (zi, zr) in zs.iter().enumerate() {
                if contains(*zr, x, y) {
                    return Some(PreviewHit::SnapZone(*layout, zi));
                }
            }
        }
    }
    for (i, r) in l.assist_rows.iter().enumerate() {
        if contains(*r, x, y) {
            return Some(PreviewHit::AssistWindow(i));
        }
    }
    if let Some(r) = l.thumb_rect
        && contains(r, x, y)
    {
        return Some(PreviewHit::Thumbnail);
    }
    None
}

/// Önizleme penceresini taskbar yuvasının üzerinde (monitör sınırlarına kıstırılmış) konumlar.
pub fn card_bounds_above_slot(
    mon_rect: RectPx,
    scale: f32,
    anchor_x_dip: f32,
    bar_top_px: i32,
    card_w: f32,
    card_h: f32,
) -> RectPx {
    let w_px = (card_w * scale).round() as i32;
    let h_px = (card_h * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let center_px = mon_rect.left + (anchor_x_dip * scale).round() as i32;
    let left = (center_px - w_px / 2)
        .max(mon_rect.left + margin)
        .min(mon_rect.right - w_px - margin);
    let bottom = (bar_top_px - margin).max(mon_rect.top + h_px + margin);
    let top = bottom - h_px;
    RectPx::new(left, top, left + w_px, bottom)
}

/// Standalone Pencere Yerleşimi seçicisini monitör ortasında konumlar (`T-18`).
pub fn card_bounds_centered(mon_rect: RectPx, scale: f32, card_w: f32, card_h: f32) -> RectPx {
    let w_px = (card_w * scale).round() as i32;
    let h_px = (card_h * scale).round() as i32;
    let left = mon_rect.left + (mon_rect.width() - w_px) / 2;
    let top = mon_rect.top + (mon_rect.height() - h_px) / 2;
    RectPx::new(left, top, left + w_px, top + h_px)
}

pub struct PreviewPaintCtx<'a> {
    pub mode: &'a PreviewMode,
    pub layout: &'a PreviewLayout,
    pub look: Look,
    pub texts: &'a PreviewTexts,
    pub hovered: Option<PreviewHit>,
    pub pressed: Option<PreviewHit>,
    pub assist_icons: &'a [Option<Image>],
}

pub fn paint(p: &mut Painter<'_>, c: &PreviewPaintCtx<'_>) {
    let l = c.layout;
    let look = c.look;
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let accent = look.accent();

    p.fill_shape(l.card, look.surface());
    let grain_op = look.grain();
    if grain_op > 0.0 {
        p.grain(l.card, grain_op);
    }
    p.stroke_shape(
        l.card,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );

    let header_title = match c.mode {
        PreviewMode::HoverWindow { title, .. } => title.as_str(),
        PreviewMode::SnapStandalone { title, .. } => title.as_str(),
        PreviewMode::SnapAssist { .. } => c.texts.snap_pick.as_str(),
    };
    p.text(
        header_title,
        l.title,
        TextStyle {
            size: tokens::r#type::TYPE_12,
            weight: 600,
            color: primary,
            align: Align::Start,
        },
    );

    if let (Some(btn), PreviewMode::HoverWindow { pinned, .. }) = (l.pin_btn, c.mode) {
        let h = c.hovered == Some(PreviewHit::Pin);
        let pr = c.pressed == Some(PreviewHit::Pin);
        let bg = if pr {
            Color { a: 0.24, ..accent }
        } else if *pinned {
            Color { a: 0.18, ..accent }
        } else if h {
            Color { a: 0.14, ..primary }
        } else {
            tokens::color::SURFACE_RAISED.at(look)
        };
        let shape = ShapeDip {
            rect: btn,
            radii: Radii::new(6.0, 6.0),
        };
        p.fill_shape(shape, bg);
        p.stroke_shape(
            shape,
            tokens::color::STROKE.at(look),
            tokens::stroke::HAIRLINE,
        );
        let label = if *pinned {
            c.texts.unpin.as_str()
        } else {
            c.texts.pin.as_str()
        };
        p.text(
            label,
            RectDip::new(btn.x + 6.0, btn.y, btn.w - 12.0, btn.h),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 500,
                color: primary,
                align: Align::Center,
            },
        );
    }

    if let Some(btn) = l.close_btn {
        let h = c.hovered == Some(PreviewHit::Close);
        let pr = c.pressed == Some(PreviewHit::Close);
        if h || pr {
            p.fill_shape(
                ShapeDip {
                    rect: btn,
                    radii: Radii::new(6.0, 6.0),
                },
                Color {
                    r: 0.90,
                    g: 0.25,
                    b: 0.25,
                    a: if pr { 0.85 } else { 0.70 },
                },
            );
        }
        let icon_r = RectDip::new(btn.x + 5.0, btn.y + 5.0, 14.0, 14.0);
        p.icon(Icon::Kapat, icon_r, primary);
    }

    if let Some(tr) = l.thumb_rect {
        let h = c.hovered == Some(PreviewHit::Thumbnail);
        let shape = ShapeDip {
            rect: tr,
            radii: Radii::new(8.0, 8.0),
        };
        p.fill_shape(
            shape,
            Color {
                a: 0.22,
                r: 0.0,
                g: 0.0,
                b: 0.0,
            },
        );
        p.stroke_shape(
            shape,
            if h {
                accent
            } else {
                tokens::color::STROKE.at(look)
            },
            tokens::stroke::HAIRLINE,
        );
    }

    for (layout, tile, zs) in &l.snap_tiles {
        let tile_shape = ShapeDip {
            rect: *tile,
            radii: Radii::new(6.0, 6.0),
        };
        p.fill_shape(tile_shape, tokens::color::SURFACE_RAISED.at(look));
        for (zi, zr) in zs.iter().enumerate() {
            let hit = PreviewHit::SnapZone(*layout, zi);
            let is_h = c.hovered == Some(hit);
            let is_p = c.pressed == Some(hit);
            let col = if is_p {
                Color { a: 0.85, ..accent }
            } else if is_h {
                Color { a: 0.55, ..accent }
            } else {
                Color { a: 0.14, ..primary }
            };
            let zshape = ShapeDip {
                rect: *zr,
                radii: Radii::new(3.0, 3.0),
            };
            p.fill_shape(zshape, col);
            p.stroke_shape(
                zshape,
                tokens::color::STROKE.at(look),
                tokens::stroke::HAIRLINE,
            );
        }
    }

    if let (
        Some((_, diag, zs)),
        PreviewMode::SnapAssist {
            filled, next_zone, ..
        },
    ) = (&l.assist_diagram, c.mode)
    {
        let diag_shape = ShapeDip {
            rect: *diag,
            radii: Radii::new(8.0, 8.0),
        };
        p.fill_shape(diag_shape, tokens::color::SURFACE_RAISED.at(look));
        for (zi, zr) in zs.iter().enumerate() {
            let col = if zi == *next_zone {
                Color { a: 0.65, ..accent }
            } else if filled.contains(&zi) {
                Color { a: 0.26, ..primary }
            } else {
                Color {
                    a: 0.10,
                    ..secondary
                }
            };
            p.fill_shape(
                ShapeDip {
                    rect: *zr,
                    radii: Radii::new(4.0, 4.0),
                },
                col,
            );
        }
    }

    if let Some(skip_r) = l.assist_skip {
        let h = c.hovered == Some(PreviewHit::AssistSkip);
        let shape = ShapeDip {
            rect: skip_r,
            radii: Radii::new(6.0, 6.0),
        };
        p.fill_shape(
            shape,
            if h {
                Color { a: 0.16, ..primary }
            } else {
                tokens::color::SURFACE_RAISED.at(look)
            },
        );
        p.text(
            &c.texts.snap_skip,
            skip_r,
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 500,
                color: primary,
                align: Align::Center,
            },
        );
    }

    if let PreviewMode::SnapAssist { candidates, .. } = c.mode {
        for (i, row) in l.assist_rows.iter().enumerate() {
            let Some(cand) = candidates.get(i) else {
                continue;
            };
            let h = c.hovered == Some(PreviewHit::AssistWindow(i));
            let row_shape = ShapeDip {
                rect: *row,
                radii: Radii::new(8.0, 8.0),
            };
            p.fill_shape(
                row_shape,
                if h {
                    Color { a: 0.20, ..accent }
                } else {
                    tokens::color::SURFACE_RAISED.at(look)
                },
            );
            let icon_r = RectDip::new(row.x + 6.0, row.y + 5.0, 20.0, 20.0);
            if let Some(Some(img)) = c.assist_icons.get(i) {
                p.image(
                    img,
                    ShapeDip {
                        rect: icon_r,
                        radii: Radii::default(),
                    },
                );
            } else {
                let ch = cand
                    .exe_name
                    .chars()
                    .next()
                    .unwrap_or('A')
                    .to_uppercase()
                    .to_string();
                p.text(
                    &ch,
                    icon_r,
                    TextStyle {
                        size: tokens::r#type::TYPE_11,
                        weight: 600,
                        color: secondary,
                        align: Align::Center,
                    },
                );
            }
            let text_r = RectDip::new(icon_r.right() + 8.0, row.y, (row.w - 36.0).max(40.0), row.h);
            p.text(
                &cand.title,
                text_r,
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 500,
                    color: primary,
                    align: Align::Start,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_layout_exposes_pin_close_thumb_and_all_snap_zones() {
        let mode = PreviewMode::HoverWindow {
            hwnd: Hwnd::from_raw(10),
            title: "Not Defteri".into(),
            exe_path: Some(r"C:\Windows\notepad.exe".into()),
            pinned: false,
        };
        let l = compute_layout(&mode);
        let close = l.close_btn.expect("close");
        let pin = l.pin_btn.expect("pin");
        let thumb = l.thumb_rect.expect("thumb");
        assert_eq!(l.snap_tiles.len(), 6);
        assert_eq!(
            hit_test(&l, close.x + 4.0, close.y + 4.0),
            Some(PreviewHit::Close)
        );
        assert_eq!(
            hit_test(&l, pin.x + 4.0, pin.y + 4.0),
            Some(PreviewHit::Pin)
        );
        assert_eq!(
            hit_test(&l, thumb.x + 10.0, thumb.y + 10.0),
            Some(PreviewHit::Thumbnail)
        );
        let (first_layout, _, first_zones) = &l.snap_tiles[0];
        let z0 = first_zones[0];
        assert_eq!(
            hit_test(&l, z0.x + 2.0, z0.y + 2.0),
            Some(PreviewHit::SnapZone(*first_layout, 0))
        );
    }

    #[test]
    fn standalone_and_assist_hit_tests_match_all_controls() {
        let standalone = compute_layout(&PreviewMode::SnapStandalone {
            hwnd: Hwnd::from_raw(1),
            title: "Kod".into(),
        });
        assert_eq!(standalone.snap_tiles.len(), 6);
        let (l4, _, zs) = &standalone.snap_tiles[4];
        assert_eq!(
            hit_test(&standalone, zs[2].x + 2.0, zs[2].y + 2.0),
            Some(PreviewHit::SnapZone(*l4, 2))
        );

        let assist = compute_layout(&PreviewMode::SnapAssist {
            layout: SnapLayout::HalfHalf,
            filled: vec![0],
            next_zone: 1,
            candidates: vec![AssistCandidate {
                hwnd: Hwnd::from_raw(2),
                title: "Tarayıcı".into(),
                exe_name: "edge.exe".into(),
                exe_path: None,
            }],
        });
        let skip = assist.assist_skip.expect("skip");
        assert_eq!(
            hit_test(&assist, skip.x + 4.0, skip.y + 4.0),
            Some(PreviewHit::AssistSkip)
        );
        let row = assist.assist_rows[0];
        assert_eq!(
            hit_test(&assist, row.x + 4.0, row.y + 4.0),
            Some(PreviewHit::AssistWindow(0))
        );
    }

    #[test]
    fn card_bounds_clamps_within_monitor_edges() {
        let mon = RectPx::new(0, 0, 1920, 1080);
        let left_edge = card_bounds_above_slot(mon, 1.0, 10.0, 1018, 276.0, 224.0);
        assert!(left_edge.left >= 8);
        assert_eq!(left_edge.bottom, 1010);
        let center = card_bounds_centered(mon, 1.0, 364.0, 172.0);
        assert_eq!(center.width(), 364);
        assert_eq!(center.height(), 172);
    }
}
