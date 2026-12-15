// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Raf ve pano sekmesinin yerleşimi, çizimi ve etkileşimi (`R-01..R-04`, Figma v2
//! `246:3023`, `246:2397`, `246:2835`, `246:2623`).

use std::time::SystemTime;

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{
    ClipItem, ClipKind, ModuleId, ShelfCommand, ShelfDetail, ShelfDropAction, ShelfFile,
};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, rounded, style};
use crate::panel::Hit;

pub(crate) const ID: ModuleId = "shelf";

const MARGIN_X: f32 = 20.0;
const CONTENT_W: f32 = 360.0;
const SUB_Y: f32 = 54.0;
const SUB_H: f32 = 28.0;
const BODY_Y: f32 = 94.0;
const EMPTY_H: f32 = 96.0;
const FOOT_GAP: f32 = 10.0;
const FOOT_H: f32 = 26.0;
const BOTTOM_PAD: f32 = 16.0;

const COLS: usize = 4;
const TILE_W: f32 = 80.0;
const TILE_H: f32 = 88.0;
const TILE_STEP_X: f32 = 93.3;
const TILE_STEP_Y: f32 = 96.0;
const MAX_FILE_ROWS: usize = 2;

const CLIP_ROW_H: f32 = 40.0;
const CLIP_ROW_STEP: f32 = 42.0;
const MAX_CLIP_ROWS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubTab {
    #[default]
    Files,
    Clipboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickBar {
    #[default]
    Hidden,
    Recent,
    Shared,
}

/// Açık Raf/Pano panelinin yerel gezinme ve seçim durumu (`Copy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Nav {
    pub sub: SubTab,
    /// Dosya sürüklenerek raf üzerine gelindi: bırakma alanı vurgulanır.
    pub drop_active: bool,
    /// Sürükleme sırasında imlecin üzerinde durduğu bırakma hedefi (`X-02`).
    pub drop_action: ShelfDropAction,
    /// Bırakma sonrasında gösterilen hızlı eylem çubuğu (`X-02`).
    pub quick_bar: QuickBar,
    pub selecting: bool,
    pub selected: u64,
    pub scroll: u16,
}

impl Nav {
    pub fn is_selected(self, idx: usize) -> bool {
        idx < 64 && (self.selected & (1u64 << idx)) != 0
    }

    pub fn toggle(&mut self, idx: usize) {
        if idx < 64 {
            self.selected ^= 1u64 << idx;
        }
    }

    pub fn selected_count(self, len: usize) -> usize {
        let mask = if len >= 64 {
            u64::MAX
        } else {
            (1u64 << len) - 1
        };
        (self.selected & mask).count_ones() as usize
    }

    pub fn clear_selection(&mut self) {
        self.selecting = false;
        self.selected = 0;
    }

    pub fn clamp_scroll(&mut self, d: &ShelfDetail) {
        let max = max_scroll(d, self.sub);
        if self.scroll > max {
            self.scroll = max;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    SubTab(SubTab),
    File(usize),
    SelectMode,
    CancelSelect,
    DeleteSelected,
    ClearMissing,
    QuickOpen,
    QuickMove,
    QuickShare,
    DismissQuick,
    Clip(usize),
    RemoveClip(usize),
    ClearClips,
}

#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub tab_files: String,
    pub tab_clipboard: String,
    pub empty_title: String,
    pub empty_body: String,
    pub clip_empty_title: String,
    pub clip_empty_body: String,
    pub count_fmt: String,
    pub missing_fmt: String,
    pub select: String,
    pub selected_fmt: String,
    pub cancel: String,
    pub delete: String,
    pub clear_missing: String,
    pub action_shelf: String,
    pub action_open: String,
    pub action_move: String,
    pub action_share: String,
    pub move_title: String,
    pub shared_copied: String,
    pub kind_text: String,
    pub kind_link: String,
    pub kind_image: String,
    pub time_now: String,
    pub time_min_fmt: String,
    pub time_hour_fmt: String,
    pub time_day_fmt: String,
    pub clear: String,
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        let fmt_n = |key: &str| {
            let mut a = FluentArgs::new();
            a.set("n", "{n}".to_owned());
            i.t_args(key, Some(&a))
        };
        Self {
            tab_files: i.t("shelf-tab-files"),
            tab_clipboard: i.t("shelf-tab-clipboard"),
            empty_title: i.t("shelf-empty-title"),
            empty_body: i.t("shelf-empty-body"),
            clip_empty_title: i.t("shelf-clip-empty-title"),
            clip_empty_body: i.t("shelf-clip-empty-body"),
            count_fmt: fmt_n("shelf-count"),
            missing_fmt: fmt_n("shelf-missing-count"),
            select: i.t("shelf-select"),
            selected_fmt: fmt_n("shelf-selected-count"),
            cancel: i.t("shelf-cancel"),
            delete: i.t("shelf-delete"),
            clear_missing: i.t("shelf-clear-missing"),
            action_shelf: i.t("shelf-action-shelf"),
            action_open: i.t("shelf-action-open"),
            action_move: i.t("shelf-action-move"),
            action_share: i.t("shelf-action-share"),
            move_title: i.t("shelf-move-title"),
            shared_copied: i.t("shelf-shared-copied"),
            kind_text: i.t("shelf-kind-text"),
            kind_link: i.t("shelf-kind-link"),
            kind_image: i.t("shelf-kind-image"),
            time_now: i.t("shelf-time-now"),
            time_min_fmt: fmt_n("shelf-time-min"),
            time_hour_fmt: fmt_n("shelf-time-hour"),
            time_day_fmt: fmt_n("shelf-time-day"),
            clear: i.t("shelf-clear"),
        }
    }

    fn count(&self, n: usize) -> String {
        self.count_fmt.replace("{n}", &n.to_string())
    }

    fn missing(&self, n: usize) -> String {
        self.missing_fmt.replace("{n}", &n.to_string())
    }

    fn selected(&self, n: usize) -> String {
        self.selected_fmt.replace("{n}", &n.to_string())
    }
}

pub(crate) fn open_height(d: &ShelfDetail, nav: Nav) -> f32 {
    match nav.sub {
        SubTab::Files => {
            if d.files.is_empty() {
                if nav.drop_active || nav.quick_bar == QuickBar::Shared {
                    BODY_Y + EMPTY_H + FOOT_GAP + FOOT_H + BOTTOM_PAD
                } else {
                    BODY_Y + EMPTY_H + BOTTOM_PAD
                }
            } else {
                let rows = d.files.len().div_ceil(COLS).min(MAX_FILE_ROWS);
                let grid_b = BODY_Y + (rows as f32 - 1.0) * TILE_STEP_Y + TILE_H;
                if nav.selecting && !nav.drop_active {
                    grid_b + BOTTOM_PAD
                } else {
                    grid_b + FOOT_GAP + FOOT_H + BOTTOM_PAD
                }
            }
        }
        SubTab::Clipboard => {
            if d.clips.is_empty() {
                BODY_Y + EMPTY_H + BOTTOM_PAD
            } else {
                let rows = d.clips.len().min(MAX_CLIP_ROWS);
                let list_b = BODY_Y + (rows as f32 - 1.0) * CLIP_ROW_STEP + CLIP_ROW_H;
                list_b + FOOT_GAP + FOOT_H + BOTTOM_PAD
            }
        }
    }
}

pub(crate) fn max_scroll(d: &ShelfDetail, sub: SubTab) -> u16 {
    match sub {
        SubTab::Files => d.files.len().div_ceil(COLS).saturating_sub(MAX_FILE_ROWS) as u16,
        SubTab::Clipboard => d.clips.len().saturating_sub(MAX_CLIP_ROWS) as u16,
    }
}

fn r(x: f32, y: f32, w: f32, h: f32) -> RectDip {
    RectDip::new(x, y, w, h)
}

fn subtab_rect(sub: SubTab) -> RectDip {
    match sub {
        SubTab::Files => r(MARGIN_X + 2.0, SUB_Y + 2.0, 178.0, SUB_H - 4.0),
        SubTab::Clipboard => r(MARGIN_X + 180.0, SUB_Y + 2.0, 178.0, SUB_H - 4.0),
    }
}

fn cancel_rect() -> RectDip {
    r(256.0, SUB_Y, 64.0, SUB_H)
}

fn delete_rect() -> RectDip {
    r(326.0, SUB_Y, 54.0, SUB_H)
}

fn tile_rect(slot: usize) -> RectDip {
    let col = slot % COLS;
    let row = slot / COLS;
    r(
        MARGIN_X + col as f32 * TILE_STEP_X,
        BODY_Y + row as f32 * TILE_STEP_Y,
        TILE_W,
        TILE_H,
    )
}

fn files_footer_y(d: &ShelfDetail) -> f32 {
    let rows = d.files.len().div_ceil(COLS).clamp(1, MAX_FILE_ROWS);
    BODY_Y + (rows as f32 - 1.0) * TILE_STEP_Y + TILE_H + FOOT_GAP
}

fn action_bar_y(d: &ShelfDetail) -> f32 {
    if d.files.is_empty() {
        BODY_Y + EMPTY_H + FOOT_GAP
    } else {
        files_footer_y(d)
    }
}

fn drop_action_rect(d: &ShelfDetail, action: ShelfDropAction) -> RectDip {
    const GAP: f32 = 6.0;
    let w = (CONTENT_W - GAP * 3.0) / 4.0;
    let idx = match action {
        ShelfDropAction::Shelf => 0,
        ShelfDropAction::Open => 1,
        ShelfDropAction::Move => 2,
        ShelfDropAction::Share => 3,
    };
    r(
        MARGIN_X + idx as f32 * (w + GAP),
        action_bar_y(d),
        w,
        FOOT_H,
    )
}

pub(crate) fn drop_action_at(d: &ShelfDetail, x: f32, y: f32) -> ShelfDropAction {
    let bar_y = action_bar_y(d);
    if (bar_y - 6.0..=bar_y + FOOT_H + BOTTOM_PAD).contains(&y)
        && (MARGIN_X - 8.0..=MARGIN_X + CONTENT_W + 8.0).contains(&x)
    {
        // Haplar arası 6 DIP boşlukta varsayılan Raf'a sıçramamak için orta noktalardan böl (X-02).
        let rel = x - MARGIN_X;
        if rel < 88.5 {
            ShelfDropAction::Shelf
        } else if rel < 180.0 {
            ShelfDropAction::Open
        } else if rel < 271.5 {
            ShelfDropAction::Move
        } else {
            ShelfDropAction::Share
        }
    } else {
        ShelfDropAction::Shelf
    }
}

fn quick_pill_rect(d: &ShelfDetail, slot: usize) -> RectDip {
    const GAP: f32 = 6.0;
    const CLOSE_W: f32 = 26.0;
    let pill_w = (CONTENT_W - CLOSE_W - GAP * 3.0) / 3.0;
    r(
        MARGIN_X + slot as f32 * (pill_w + GAP),
        action_bar_y(d),
        pill_w,
        FOOT_H,
    )
}

fn quick_dismiss_rect(d: &ShelfDetail) -> RectDip {
    r(
        MARGIN_X + CONTENT_W - FOOT_H,
        action_bar_y(d),
        FOOT_H,
        FOOT_H,
    )
}

fn select_rect(d: &ShelfDetail) -> RectDip {
    r(322.0, files_footer_y(d), 58.0, FOOT_H)
}

fn clear_missing_rect(d: &ShelfDetail) -> RectDip {
    r(206.0, files_footer_y(d), 108.0, FOOT_H)
}

fn clip_row_rect(slot: usize) -> RectDip {
    r(
        MARGIN_X,
        BODY_Y + slot as f32 * CLIP_ROW_STEP,
        CONTENT_W,
        CLIP_ROW_H,
    )
}

fn clip_remove_rect(slot: usize) -> RectDip {
    let row = clip_row_rect(slot);
    r(row.right() - 28.0, row.y + 8.0, 24.0, 24.0)
}

fn clear_clips_rect(d: &ShelfDetail) -> RectDip {
    let rows = d.clips.len().clamp(1, MAX_CLIP_ROWS);
    let y = BODY_Y + (rows as f32 - 1.0) * CLIP_ROW_STEP + CLIP_ROW_H + FOOT_GAP;
    r(312.0, y, 68.0, FOOT_H)
}

pub(crate) fn hit(d: &ShelfDetail, nav: Nav, x: f32, y: f32) -> Option<Button> {
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if nav.sub == SubTab::Files && nav.selecting {
        if inside(cancel_rect()) {
            return Some(Button::CancelSelect);
        }
        if nav.selected_count(d.files.len()) > 0 && inside(delete_rect()) {
            return Some(Button::DeleteSelected);
        }
    } else {
        if inside(subtab_rect(SubTab::Files)) {
            return Some(Button::SubTab(SubTab::Files));
        }
        if inside(subtab_rect(SubTab::Clipboard)) {
            return Some(Button::SubTab(SubTab::Clipboard));
        }
    }

    match nav.sub {
        SubTab::Files => {
            if !nav.selecting && !nav.drop_active {
                match nav.quick_bar {
                    QuickBar::Recent if !d.files.is_empty() => {
                        for (slot, btn) in [
                            (0, Button::QuickOpen),
                            (1, Button::QuickMove),
                            (2, Button::QuickShare),
                        ] {
                            if inside(quick_pill_rect(d, slot)) {
                                return Some(btn);
                            }
                        }
                        if inside(quick_dismiss_rect(d)) {
                            return Some(Button::DismissQuick);
                        }
                    }
                    QuickBar::Shared if inside(quick_dismiss_rect(d)) => {
                        return Some(Button::DismissQuick);
                    }
                    _ => {}
                }
            }
            if !d.files.is_empty() {
                let start =
                    usize::from(nav.scroll).min(max_scroll(d, SubTab::Files) as usize) * COLS;
                let visible = d
                    .files
                    .len()
                    .saturating_sub(start)
                    .min(COLS * MAX_FILE_ROWS);
                for slot in 0..visible {
                    if inside(tile_rect(slot)) {
                        return Some(Button::File(start + slot));
                    }
                }
                if !nav.selecting && !nav.drop_active && nav.quick_bar == QuickBar::Hidden {
                    let missing = d.files.iter().filter(|f| f.missing).count();
                    if missing > 0 && inside(clear_missing_rect(d)) {
                        return Some(Button::ClearMissing);
                    }
                    if inside(select_rect(d)) {
                        return Some(Button::SelectMode);
                    }
                }
            }
        }
        SubTab::Clipboard if !d.clips.is_empty() => {
            let start = usize::from(nav.scroll).min(max_scroll(d, SubTab::Clipboard) as usize);
            let visible = d.clips.len().saturating_sub(start).min(MAX_CLIP_ROWS);
            for slot in 0..visible {
                if inside(clip_remove_rect(slot)) {
                    return Some(Button::RemoveClip(start + slot));
                }
                if inside(clip_row_rect(slot)) {
                    return Some(Button::Clip(start + slot));
                }
            }
            if inside(clear_clips_rect(d)) {
                return Some(Button::ClearClips);
            }
        }
        _ => {}
    }
    None
}

pub(crate) fn focus_rect(b: Button, d: &ShelfDetail, nav: Nav) -> Option<(RectDip, f32)> {
    let start_files = usize::from(nav.scroll).min(max_scroll(d, SubTab::Files) as usize) * COLS;
    let start_clips = usize::from(nav.scroll).min(max_scroll(d, SubTab::Clipboard) as usize);
    Some(match b {
        Button::SubTab(s) => (subtab_rect(s), 8.0),
        Button::CancelSelect => (cancel_rect(), 8.0),
        Button::DeleteSelected => (delete_rect(), 8.0),
        Button::SelectMode => (select_rect(d), 8.0),
        Button::ClearMissing => (clear_missing_rect(d), 8.0),
        Button::QuickOpen => (quick_pill_rect(d, 0), 8.0),
        Button::QuickMove => (quick_pill_rect(d, 1), 8.0),
        Button::QuickShare => (quick_pill_rect(d, 2), 8.0),
        Button::DismissQuick => (quick_dismiss_rect(d), 8.0),
        Button::ClearClips => (clear_clips_rect(d), 8.0),
        Button::File(idx) => {
            let slot = idx.checked_sub(start_files)?;
            if slot >= COLS * MAX_FILE_ROWS {
                return None;
            }
            (tile_rect(slot), 10.0)
        }
        Button::Clip(idx) => {
            let slot = idx.checked_sub(start_clips)?;
            if slot >= MAX_CLIP_ROWS {
                return None;
            }
            (clip_row_rect(slot), 8.0)
        }
        Button::RemoveClip(idx) => {
            let slot = idx.checked_sub(start_clips)?;
            if slot >= MAX_CLIP_ROWS {
                return None;
            }
            (clip_remove_rect(slot), 6.0)
        }
    })
}

pub(crate) fn kbd_buttons(d: &ShelfDetail, nav: Nav) -> Vec<Hit> {
    let mut out = Vec::new();
    if nav.sub == SubTab::Files && nav.selecting {
        out.push(Hit::Shelf(Button::CancelSelect));
        if nav.selected_count(d.files.len()) > 0 {
            out.push(Hit::Shelf(Button::DeleteSelected));
        }
    } else {
        out.push(Hit::Shelf(Button::SubTab(SubTab::Files)));
        out.push(Hit::Shelf(Button::SubTab(SubTab::Clipboard)));
    }
    match nav.sub {
        SubTab::Files => {
            let start = usize::from(nav.scroll).min(max_scroll(d, SubTab::Files) as usize) * COLS;
            let end = (start + COLS * MAX_FILE_ROWS).min(d.files.len());
            for idx in start..end {
                out.push(Hit::Shelf(Button::File(idx)));
            }
            if !d.files.is_empty() && !nav.selecting && !nav.drop_active {
                match nav.quick_bar {
                    QuickBar::Recent => {
                        out.push(Hit::Shelf(Button::QuickOpen));
                        out.push(Hit::Shelf(Button::QuickMove));
                        out.push(Hit::Shelf(Button::QuickShare));
                        out.push(Hit::Shelf(Button::DismissQuick));
                    }
                    QuickBar::Shared => {
                        out.push(Hit::Shelf(Button::DismissQuick));
                    }
                    QuickBar::Hidden => {
                        if d.files.iter().any(|f| f.missing) {
                            out.push(Hit::Shelf(Button::ClearMissing));
                        }
                        out.push(Hit::Shelf(Button::SelectMode));
                    }
                }
            } else if nav.quick_bar == QuickBar::Shared && !nav.drop_active {
                out.push(Hit::Shelf(Button::DismissQuick));
            }
        }
        SubTab::Clipboard => {
            let start = usize::from(nav.scroll).min(max_scroll(d, SubTab::Clipboard) as usize);
            let end = (start + MAX_CLIP_ROWS).min(d.clips.len());
            for idx in start..end {
                out.push(Hit::Shelf(Button::Clip(idx)));
            }
            if !d.clips.is_empty() {
                out.push(Hit::Shelf(Button::ClearClips));
            }
        }
    }
    out
}

/// Düğme etkinleştiğinde durum günceller ve gerekiyorsa modüle komut üretir.
pub(crate) fn press(b: Button, d: &ShelfDetail, nav: &mut Nav) -> (bool, Vec<ShelfCommand>) {
    match b {
        Button::SubTab(s) => {
            if nav.sub != s {
                nav.sub = s;
                nav.clear_selection();
                nav.quick_bar = QuickBar::Hidden;
                nav.scroll = 0;
                return (true, Vec::new());
            }
            (false, Vec::new())
        }
        Button::SelectMode => {
            nav.selecting = true;
            nav.selected = 0;
            nav.quick_bar = QuickBar::Hidden;
            (true, Vec::new())
        }
        Button::CancelSelect => {
            nav.clear_selection();
            (true, Vec::new())
        }
        Button::DeleteSelected => {
            let mut cmds = Vec::new();
            for (idx, file) in d.files.iter().enumerate() {
                if nav.is_selected(idx) {
                    cmds.push(ShelfCommand::RemoveFile(file.id));
                }
            }
            nav.clear_selection();
            nav.scroll = 0;
            (true, cmds)
        }
        Button::File(idx) => {
            if nav.selecting {
                nav.toggle(idx);
                (true, Vec::new())
            } else if let Some(file) = d.files.get(idx) {
                (false, vec![ShelfCommand::OpenFile(file.id)])
            } else {
                (false, Vec::new())
            }
        }
        Button::ClearMissing => (false, vec![ShelfCommand::ClearMissing]),
        Button::QuickOpen => {
            nav.quick_bar = QuickBar::Hidden;
            (true, vec![ShelfCommand::OpenRecent])
        }
        Button::QuickMove => {
            nav.quick_bar = QuickBar::Hidden;
            (true, vec![ShelfCommand::MoveRecent])
        }
        Button::QuickShare => {
            nav.quick_bar = QuickBar::Shared;
            (true, vec![ShelfCommand::ShareRecent])
        }
        Button::DismissQuick => {
            nav.quick_bar = QuickBar::Hidden;
            (true, Vec::new())
        }
        Button::Clip(idx) => {
            if let Some(item) = d.clips.get(idx) {
                (false, vec![ShelfCommand::CopyClip(item.id)])
            } else {
                (false, Vec::new())
            }
        }
        Button::RemoveClip(idx) => {
            if let Some(item) = d.clips.get(idx) {
                (false, vec![ShelfCommand::RemoveClip(item.id)])
            } else {
                (false, Vec::new())
            }
        }
        Button::ClearClips => {
            nav.scroll = 0;
            (true, vec![ShelfCommand::ClearClips])
        }
    }
}

pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail) {
    let nav = c.ui.shelf;
    if nav.sub == SubTab::Files && nav.selecting {
        paint_batch_header(p, c, d, nav);
    } else {
        paint_subtabs(p, c, nav);
    }

    match nav.sub {
        SubTab::Files => {
            if d.files.is_empty() {
                paint_empty_files(p, c);
                if nav.drop_active {
                    paint_drop_bar(p, c, d, nav);
                } else if nav.quick_bar == QuickBar::Shared {
                    paint_quick_bar(p, c, d, nav);
                }
            } else {
                paint_files_grid(p, c, d, nav);
                if nav.drop_active {
                    paint_drop_bar(p, c, d, nav);
                    let rows = d.files.len().div_ceil(COLS).min(MAX_FILE_ROWS);
                    let grid_h = (rows as f32 - 1.0) * TILE_STEP_Y + TILE_H + 8.0;
                    p.stroke_shape(
                        rounded(
                            c.at(r(MARGIN_X - 4.0, BODY_Y - 4.0, CONTENT_W + 8.0, grid_h)),
                            tokens::radius::CARD.at(c.look),
                        ),
                        c.look.accent(),
                        1.5,
                    );
                }
            }
        }
        SubTab::Clipboard => {
            if d.clips.is_empty() {
                paint_empty_clips(p, c);
            } else {
                paint_clips_list(p, c, d, nav);
            }
        }
    }
}

fn paint_subtabs(p: &mut Painter<'_>, c: &Ctx<'_>, nav: Nav) {
    let t = &c.texts.shelf;
    let rad = tokens::radius::CONTROL.at(c.look);
    p.fill_shape(
        rounded(c.at(r(MARGIN_X, SUB_Y, CONTENT_W, SUB_H)), rad),
        c.c(tokens::color::SURFACE_RAISED),
    );
    for (sub, label) in [
        (SubTab::Files, t.tab_files.as_str()),
        (SubTab::Clipboard, t.tab_clipboard.as_str()),
    ] {
        let box_r = subtab_rect(sub);
        let active = nav.sub == sub;
        let hovered = c.ui.hover == Hit::Shelf(Button::SubTab(sub));
        if active {
            p.fill_shape(
                rounded(c.at(box_r), (rad - 2.0).max(4.0)),
                c.c(tokens::color::SURFACE_PRESSED),
            );
        } else if hovered {
            p.fill_shape(rounded(c.at(box_r), (rad - 2.0).max(4.0)), hover_fill(c));
        }
        let color = if active {
            c.c(tokens::color::TEXT_PRIMARY)
        } else {
            c.c(tokens::color::TEXT_SECONDARY)
        };
        p.text(
            label,
            c.at(r(box_r.x + 8.0, box_r.y + 4.0, box_r.w - 16.0, 16.0)),
            style(tokens::r#type::TYPE_12, 600, color, Align::Center),
        );
    }
}

fn paint_batch_header(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail, nav: Nav) {
    let t = &c.texts.shelf;
    let count = nav.selected_count(d.files.len());
    p.text(
        &t.selected(count),
        c.at(r(MARGIN_X, SUB_Y + 5.0, 224.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    paint_pill(
        p,
        c,
        cancel_rect(),
        &t.cancel,
        false,
        true,
        c.ui.hover == Hit::Shelf(Button::CancelSelect),
    );
    paint_pill(
        p,
        c,
        delete_rect(),
        &t.delete,
        true,
        count > 0,
        c.ui.hover == Hit::Shelf(Button::DeleteSelected),
    );
}

fn paint_empty_files(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let t = &c.texts.shelf;
    let card = r(MARGIN_X, BODY_Y, CONTENT_W, EMPTY_H);
    paint_dashed_box(p, c, card);
    p.icon(
        Icon::Surukle,
        c.at(r(188.0, BODY_Y + 14.0, 24.0, 24.0)),
        c.c(tokens::color::TEXT_SECONDARY),
    );
    p.text(
        &t.empty_title,
        c.at(r(MARGIN_X + 12.0, BODY_Y + 44.0, CONTENT_W - 24.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text(
        &t.empty_body,
        c.at(r(MARGIN_X + 12.0, BODY_Y + 64.0, CONTENT_W - 24.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}

fn paint_empty_clips(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let t = &c.texts.shelf;
    let card = r(MARGIN_X, BODY_Y, CONTENT_W, EMPTY_H);
    p.fill_shape(
        rounded(c.at(card), tokens::radius::CARD.at(c.look)),
        c.c(tokens::color::SURFACE_RAISED),
    );
    p.icon(
        Icon::Metin,
        c.at(r(188.0, BODY_Y + 14.0, 24.0, 24.0)),
        c.c(tokens::color::TEXT_SECONDARY),
    );
    p.text(
        &t.clip_empty_title,
        c.at(r(MARGIN_X + 12.0, BODY_Y + 44.0, CONTENT_W - 24.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text(
        &t.clip_empty_body,
        c.at(r(MARGIN_X + 12.0, BODY_Y + 64.0, CONTENT_W - 24.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}

fn paint_files_grid(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail, nav: Nav) {
    let start = usize::from(nav.scroll).min(max_scroll(d, SubTab::Files) as usize) * COLS;
    let visible = d
        .files
        .len()
        .saturating_sub(start)
        .min(COLS * MAX_FILE_ROWS);
    for slot in 0..visible {
        let idx = start + slot;
        let file = &d.files[idx];
        paint_file_tile(p, c, file, idx, tile_rect(slot), nav);
    }

    if !nav.selecting && !nav.drop_active {
        if nav.quick_bar != QuickBar::Hidden {
            paint_quick_bar(p, c, d, nav);
            return;
        }
        let t = &c.texts.shelf;
        let missing = d.files.iter().filter(|f| f.missing).count();
        let summary = if missing > 0 {
            format!("{} · {}", t.count(d.files.len()), t.missing(missing))
        } else {
            t.count(d.files.len())
        };
        let fy = files_footer_y(d);
        p.text(
            &summary,
            c.at(r(MARGIN_X, fy + 5.0, 182.0, 16.0)),
            style(
                tokens::r#type::TYPE_11,
                500,
                c.c(tokens::color::TEXT_SECONDARY),
                Align::Start,
            ),
        );
        if missing > 0 {
            paint_pill(
                p,
                c,
                clear_missing_rect(d),
                &t.clear_missing,
                false,
                true,
                c.ui.hover == Hit::Shelf(Button::ClearMissing),
            );
        }
        paint_pill(
            p,
            c,
            select_rect(d),
            &t.select,
            false,
            true,
            c.ui.hover == Hit::Shelf(Button::SelectMode),
        );
    }
}

fn paint_file_tile(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    file: &ShelfFile,
    idx: usize,
    tile: RectDip,
    nav: Nav,
) {
    let selected = nav.selecting && nav.is_selected(idx);
    let hovered = c.ui.hover == Hit::Shelf(Button::File(idx));
    let shape = rounded(c.at(tile), tokens::radius::CONTROL.at(c.look));
    if selected {
        p.fill_shape(shape, c.c(tokens::color::SURFACE_PRESSED));
        p.stroke_shape(shape, c.look.accent(), 1.5);
    } else if hovered {
        p.fill_shape(shape, hover_fill(c));
    }

    let badge = rounded(c.at(r(tile.x + 18.0, tile.y + 8.0, 44.0, 52.0)), 6.0);
    let mut raised = c.c(tokens::color::SURFACE_RAISED);
    let mut stroke = c.c(tokens::color::STROKE);
    let mut ext_color = c.c(tokens::color::TEXT_SECONDARY);
    let mut name_color = c.c(tokens::color::TEXT_PRIMARY);
    if file.missing {
        raised.a *= 0.45;
        stroke.a *= 0.45;
        ext_color = c.c(tokens::color::TEXT_DISABLED);
        name_color = c.c(tokens::color::TEXT_DISABLED);
    }
    p.fill_shape(badge, raised);
    p.stroke_shape(badge, stroke, 1.0);

    if file.ext.is_empty() {
        p.icon(
            Icon::Dosya,
            c.at(r(tile.x + 31.0, tile.y + 25.0, 18.0, 18.0)),
            ext_color,
        );
    } else {
        let mut ext = file.ext.as_str();
        if ext.len() > 5 {
            ext = &ext[..5];
        }
        p.text(
            ext,
            c.at(r(tile.x + 20.0, tile.y + 26.0, 40.0, 16.0)),
            style(tokens::r#type::TYPE_11, 500, ext_color, Align::Center),
        );
    }

    p.text(
        &file.name,
        c.at(r(tile.x + 4.0, tile.y + 64.0, TILE_W - 8.0, 16.0)),
        style(tokens::r#type::TYPE_11, 500, name_color, Align::Center),
    );

    if selected {
        let dot = c.at(r(tile.right() - 20.0, tile.y + 6.0, 14.0, 14.0));
        p.fill_shape(rounded(dot, 7.0), c.look.accent());
        p.icon(Icon::Onay, dot.inflate(-2.0), c.c(tokens::color::ON_ACCENT));
    } else if file.missing {
        p.icon(
            Icon::Uyari,
            c.at(r(tile.right() - 20.0, tile.y + 6.0, 14.0, 14.0)),
            c.c(tokens::color::WARNING),
        );
    }
}

fn paint_clips_list(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail, nav: Nav) {
    let start = usize::from(nav.scroll).min(max_scroll(d, SubTab::Clipboard) as usize);
    let visible = d.clips.len().saturating_sub(start).min(MAX_CLIP_ROWS);
    let now = SystemTime::now();
    for slot in 0..visible {
        let idx = start + slot;
        paint_clip_row(p, c, &d.clips[idx], idx, slot, now);
    }

    let t = &c.texts.shelf;
    let clear_r = clear_clips_rect(d);
    paint_pill(
        p,
        c,
        clear_r,
        &t.clear,
        false,
        true,
        c.ui.hover == Hit::Shelf(Button::ClearClips),
    );
}

fn paint_clip_row(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    item: &ClipItem,
    idx: usize,
    slot: usize,
    now: SystemTime,
) {
    let row = clip_row_rect(slot);
    let rem = clip_remove_rect(slot);
    let hovered = c.ui.hover == Hit::Shelf(Button::Clip(idx))
        || c.ui.hover == Hit::Shelf(Button::RemoveClip(idx));
    if hovered {
        p.fill_shape(rounded(c.at(row), 8.0), c.c(tokens::color::SURFACE_RAISED));
    }

    let icon_r = c.at(r(row.x + 10.0, row.y + 10.0, 20.0, 20.0));
    if let Some(img) = c.clip_thumb(item) {
        p.image(img, rounded(icon_r, 4.0));
    } else {
        let icon = match item.kind {
            ClipKind::Text => Icon::Metin,
            ClipKind::Link => Icon::Baglanti,
            ClipKind::Image => Icon::Gorsel,
        };
        p.icon(icon, icon_r, c.c(tokens::color::TEXT_SECONDARY));
    }

    let t = &c.texts.shelf;
    let subtitle = match item.kind {
        ClipKind::Text => t.kind_text.clone(),
        ClipKind::Link => t.kind_link.clone(),
        ClipKind::Image => format!("{} · {}", t.kind_image, format_bytes(item.size_bytes)),
    };
    p.text(
        &item.preview,
        c.at(r(row.x + 40.0, row.y + 4.0, 248.0, 16.0)),
        style(
            tokens::r#type::TYPE_13,
            400,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    p.text(
        &subtitle,
        c.at(r(row.x + 40.0, row.y + 21.0, 248.0, 14.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );

    if hovered {
        if c.ui.hover == Hit::Shelf(Button::RemoveClip(idx)) {
            p.fill_shape(rounded(c.at(rem), 6.0), hover_fill(c));
        }
        p.icon(
            Icon::Kapat,
            c.at(r(rem.x + 5.0, rem.y + 5.0, 14.0, 14.0)),
            c.c(tokens::color::TEXT_SECONDARY),
        );
    } else {
        let age = relative_time(t, item.at, now);
        p.text(
            &age,
            c.at(r(row.right() - 68.0, row.y + 12.0, 58.0, 16.0)),
            style(
                tokens::r#type::TYPE_11,
                500,
                c.c(tokens::color::TEXT_SECONDARY),
                Align::End,
            ),
        );
    }
}

fn paint_pill(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    rect: RectDip,
    label: &str,
    accent: bool,
    enabled: bool,
    hovered: bool,
) {
    let shape = rounded(c.at(rect), 8.0);
    let fill = if accent && enabled {
        c.look.accent()
    } else {
        c.c(tokens::color::SURFACE_RAISED)
    };
    p.fill_shape(shape, fill);
    if hovered && enabled {
        p.fill_shape(shape, hover_fill(c));
    }
    let ink = if !enabled {
        c.c(tokens::color::TEXT_DISABLED)
    } else if accent {
        c.c(tokens::color::ON_ACCENT)
    } else {
        c.c(tokens::color::TEXT_PRIMARY)
    };
    p.text(
        label,
        c.at(r(
            rect.x + 6.0,
            rect.y + (rect.h - 16.0) / 2.0,
            rect.w - 12.0,
            16.0,
        )),
        style(tokens::r#type::TYPE_12, 600, ink, Align::Center),
    );
}

fn paint_icon_pill(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    rect: RectDip,
    icon: Icon,
    label: &str,
    active: bool,
    hovered: bool,
) {
    let shape = rounded(c.at(rect), 8.0);
    let fill = if active {
        c.look.accent()
    } else {
        c.c(tokens::color::SURFACE_RAISED)
    };
    p.fill_shape(shape, fill);
    if hovered && !active {
        p.fill_shape(shape, hover_fill(c));
    }
    if !active {
        p.stroke_shape(shape, c.c(tokens::color::STROKE), 1.0);
    }
    let ink = if active {
        c.c(tokens::color::ON_ACCENT)
    } else {
        c.c(tokens::color::TEXT_PRIMARY)
    };
    let icon_r = c.at(r(rect.x + 8.0, rect.y + (rect.h - 14.0) / 2.0, 14.0, 14.0));
    p.icon(icon, icon_r, ink);
    p.text(
        label,
        c.at(r(
            rect.x + 24.0,
            rect.y + (rect.h - 16.0) / 2.0,
            rect.w - 30.0,
            16.0,
        )),
        style(tokens::r#type::TYPE_12, 600, ink, Align::Center),
    );
}

fn paint_drop_bar(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail, nav: Nav) {
    let t = &c.texts.shelf;
    for (action, icon, label) in [
        (ShelfDropAction::Shelf, Icon::Raf, t.action_shelf.as_str()),
        (ShelfDropAction::Open, Icon::Dosya, t.action_open.as_str()),
        (ShelfDropAction::Move, Icon::Sag, t.action_move.as_str()),
        (
            ShelfDropAction::Share,
            Icon::Baglanti,
            t.action_share.as_str(),
        ),
    ] {
        let rect = drop_action_rect(d, action);
        paint_icon_pill(p, c, rect, icon, label, nav.drop_action == action, false);
    }
}

fn paint_quick_bar(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ShelfDetail, nav: Nav) {
    let t = &c.texts.shelf;
    match nav.quick_bar {
        QuickBar::Recent => {
            for (slot, btn, icon, label) in [
                (0, Button::QuickOpen, Icon::Dosya, t.action_open.as_str()),
                (1, Button::QuickMove, Icon::Sag, t.action_move.as_str()),
                (
                    2,
                    Button::QuickShare,
                    Icon::Baglanti,
                    t.action_share.as_str(),
                ),
            ] {
                paint_icon_pill(
                    p,
                    c,
                    quick_pill_rect(d, slot),
                    icon,
                    label,
                    false,
                    c.ui.hover == Hit::Shelf(btn),
                );
            }
        }
        QuickBar::Shared => {
            let y = action_bar_y(d);
            p.icon(
                Icon::Onay,
                c.at(r(MARGIN_X, y + (FOOT_H - 14.0) / 2.0, 14.0, 14.0)),
                c.look.accent(),
            );
            p.text(
                &t.shared_copied,
                c.at(r(
                    MARGIN_X + 20.0,
                    y + (FOOT_H - 16.0) / 2.0,
                    CONTENT_W - FOOT_H - 26.0,
                    16.0,
                )),
                style(
                    tokens::r#type::TYPE_12,
                    500,
                    c.c(tokens::color::TEXT_PRIMARY),
                    Align::Start,
                ),
            );
        }
        QuickBar::Hidden => return,
    }
    let close = quick_dismiss_rect(d);
    let shape = rounded(c.at(close), 8.0);
    p.fill_shape(shape, c.c(tokens::color::SURFACE_RAISED));
    if c.ui.hover == Hit::Shelf(Button::DismissQuick) {
        p.fill_shape(shape, hover_fill(c));
    }
    p.icon(
        Icon::Kapat,
        c.at(r(close.x + 6.0, close.y + 6.0, 14.0, 14.0)),
        c.c(tokens::color::TEXT_SECONDARY),
    );
}

fn paint_dashed_box(p: &mut Painter<'_>, c: &Ctx<'_>, rect: RectDip) {
    let rad = tokens::radius::CARD.at(c.look);
    let mut bg = c.c(tokens::color::SURFACE_RAISED);
    bg.a *= 0.45;
    p.fill_shape(rounded(c.at(rect), rad), bg);

    let dash_c = if c.ui.shelf.drop_active {
        c.look.accent()
    } else {
        c.c(tokens::color::STROKE)
    };
    let (dash, step, t) = (6.0f32, 11.0f32, 1.25f32);
    let mut x = rect.x + rad;
    while x + dash <= rect.right() - rad {
        p.fill_shape(rounded(c.at(r(x, rect.y, dash, t)), 0.5), dash_c);
        p.fill_shape(rounded(c.at(r(x, rect.bottom() - t, dash, t)), 0.5), dash_c);
        x += step;
    }
    let mut y = rect.y + rad;
    while y + dash <= rect.bottom() - rad {
        p.fill_shape(rounded(c.at(r(rect.x, y, t, dash)), 0.5), dash_c);
        p.fill_shape(rounded(c.at(r(rect.right() - t, y, t, dash)), 0.5), dash_c);
        y += step;
    }
}

fn hover_fill(c: &Ctx<'_>) -> Color {
    let mut h = c.c(tokens::color::TEXT_PRIMARY);
    h.a *= 0.08;
    h
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

pub(crate) fn relative_time(t: &Texts, at: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(at).unwrap_or_default().as_secs();
    if secs < 60 {
        t.time_now.clone()
    } else if secs < 3600 {
        t.time_min_fmt.replace("{n}", &(secs / 60).to_string())
    } else if secs < 86_400 {
        t.time_hour_fmt.replace("{n}", &(secs / 3600).to_string())
    } else {
        t.time_day_fmt.replace("{n}", &(secs / 86_400).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::i18n::Language;
    use std::time::{Duration, UNIX_EPOCH};

    fn sample_detail(files: usize, clips: usize) -> ShelfDetail {
        ShelfDetail {
            files: (0..files)
                .map(|i| ShelfFile {
                    id: (i + 1) as u64,
                    path: format!(r"C:\Temp\f{i}.txt"),
                    name: format!("f{i}.txt"),
                    ext: "TXT".into(),
                    missing: i == 0,
                })
                .collect(),
            clips: (0..clips)
                .map(|i| ClipItem {
                    id: (100 + i) as u64,
                    kind: ClipKind::Text,
                    preview: format!("Öğe {i}"),
                    size_bytes: 0,
                    thumb: None,
                    at: UNIX_EPOCH + Duration::from_secs(1_000),
                })
                .collect(),
            clip_limit: 50,
        }
    }

    #[test]
    fn heights_stay_within_panel_max() {
        for (f, c, selecting) in [(0, 0, false), (8, 5, false), (8, 5, true)] {
            let d = sample_detail(f, c);
            for sub in [SubTab::Files, SubTab::Clipboard] {
                for (drop_active, quick_bar) in [
                    (false, QuickBar::Hidden),
                    (true, QuickBar::Hidden),
                    (false, QuickBar::Recent),
                    (false, QuickBar::Shared),
                ] {
                    let h = open_height(
                        &d,
                        Nav {
                            sub,
                            drop_active,
                            quick_bar,
                            selecting,
                            ..Nav::default()
                        },
                    );
                    assert!(h <= crate::panel::OPEN_MAX_H, "height {h} > OPEN_MAX_H");
                }
            }
        }
    }

    #[test]
    fn drop_action_at_selects_hovered_pill_and_defaults_to_shelf() {
        let d = sample_detail(0, 0);
        for action in [
            ShelfDropAction::Shelf,
            ShelfDropAction::Open,
            ShelfDropAction::Move,
            ShelfDropAction::Share,
        ] {
            let r = drop_action_rect(&d, action);
            assert_eq!(drop_action_at(&d, r.x + 10.0, r.y + 10.0), action);
        }
        // Haplar arası boşluklarda Raf'a düşmeden komşu hedefi korur.
        let by = action_bar_y(&d) + 10.0;
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 87.0, by),
            ShelfDropAction::Shelf
        );
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 90.0, by),
            ShelfDropAction::Open
        );
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 178.5, by),
            ShelfDropAction::Open
        );
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 181.5, by),
            ShelfDropAction::Move
        );
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 270.0, by),
            ShelfDropAction::Move
        );
        assert_eq!(
            drop_action_at(&d, MARGIN_X + 273.0, by),
            ShelfDropAction::Share
        );
        assert_eq!(drop_action_at(&d, 100.0, 120.0), ShelfDropAction::Shelf);
    }

    #[test]
    fn quick_bar_presses_emit_recent_commands() {
        let d = sample_detail(2, 0);
        let mut nav = Nav {
            quick_bar: QuickBar::Recent,
            ..Nav::default()
        };
        let open_r = quick_pill_rect(&d, 0);
        assert_eq!(
            hit(&d, nav, open_r.x + 8.0, open_r.y + 8.0),
            Some(Button::QuickOpen)
        );
        let (changed, cmds) = press(Button::QuickShare, &d, &mut nav);
        assert!(changed);
        assert_eq!(nav.quick_bar, QuickBar::Shared);
        assert_eq!(cmds, vec![ShelfCommand::ShareRecent]);

        let (changed, cmds) = press(Button::QuickMove, &d, &mut nav);
        assert!(changed);
        assert_eq!(nav.quick_bar, QuickBar::Hidden);
        assert_eq!(cmds, vec![ShelfCommand::MoveRecent]);

        let (changed, cmds) = press(Button::QuickOpen, &d, &mut nav);
        assert!(changed);
        assert_eq!(nav.quick_bar, QuickBar::Hidden);
        assert_eq!(cmds, vec![ShelfCommand::OpenRecent]);
    }

    #[test]
    fn batch_selection_emits_remove_commands() {
        let d = sample_detail(4, 0);
        let mut nav = Nav::default();
        assert_eq!(
            hit(&d, nav, 350.0, files_footer_y(&d) + 8.0),
            Some(Button::SelectMode)
        );
        let (redrawn, cmds) = press(Button::SelectMode, &d, &mut nav);
        assert!(redrawn && cmds.is_empty() && nav.selecting);

        let tile1 = tile_rect(1);
        assert_eq!(
            hit(&d, nav, tile1.x + 10.0, tile1.y + 10.0),
            Some(Button::File(1))
        );
        press(Button::File(1), &d, &mut nav);
        press(Button::File(3), &d, &mut nav);
        assert_eq!(nav.selected_count(d.files.len()), 2);

        let del = delete_rect();
        assert_eq!(
            hit(&d, nav, del.x + 5.0, del.y + 5.0),
            Some(Button::DeleteSelected)
        );
        let (_, cmds) = press(Button::DeleteSelected, &d, &mut nav);
        assert_eq!(
            cmds,
            vec![ShelfCommand::RemoveFile(2), ShelfCommand::RemoveFile(4)]
        );
        assert!(!nav.selecting);
    }

    #[test]
    fn relative_time_formats_tr_units() {
        let i18n = I18n::new(Language::Tr);
        let t = Texts::from_i18n(&i18n);
        let now = UNIX_EPOCH + Duration::from_secs(10_000);
        assert_eq!(
            relative_time(&t, now - Duration::from_secs(20), now),
            "şimdi"
        );
        assert_eq!(
            relative_time(&t, now - Duration::from_secs(180), now),
            "3 dk"
        );
        assert_eq!(
            relative_time(&t, now - Duration::from_secs(7200), now),
            "2 sa"
        );
    }
}
