// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Araçlar › Ekran görüntüsü paneli ve yakalama sonrası kısa genişleme kartı
//! (`X-10`, Figma v2 `246:5954` & `248:21412`).

use ng_core::i18n::{FluentArgs, I18n};
use ng_core::{
    CaptureKind, CaptureMode, CaptureToast, CaptureToastStatus, ModuleId, ScreenshotDetail,
    ToolsCommand,
};
use ng_render::{Align, Icon, Painter, RectDip};
use ng_theme::{Color, tokens};

use crate::paint::{Ctx, rounded, style};
use crate::panel::Hit;

pub(crate) const ID: ModuleId = "tools";

/// Açık ekran görüntüsü paneli yüksekliği (Figma `246:5954`: 400 × 242).
pub(crate) const OPEN_H: f32 = 242.0;
/// Kısa genişleme bildirimi ölçüsü (Figma `248:21412`: 400 × 60).
pub(crate) const TOAST_W: f32 = 400.0;
pub(crate) const TOAST_H: f32 = 60.0;

const MARGIN_X: f32 = 20.0;
const CONTENT_W: f32 = 360.0;
const MODE_Y: f32 = 56.0;
const MODE_H: f32 = 34.0;
const OPT_Y: f32 = 102.0;
const OPT_H: f32 = 20.0;
const RECENT_Y: f32 = 134.0;
const RECENT_H: f32 = 52.0;
const RECENT_W: f32 = 84.0;
const RECENT_GAP: f32 = 8.0;
const FOOT_Y: f32 = 198.0;
const FOOT_H: f32 = 28.0;
const CAPTURE_W: f32 = 164.0;
const MENU_H: f32 = 92.0;
const MENU_ITEM_H: f32 = 28.0;
const MENU_PAD: f32 = 4.0;
const MENU_BRIDGE_H: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Kind(CaptureKind),
    AreaOption(CaptureMode),
    Delay(u8),
    Cursor,
    Recent(usize),
    OpenFolder,
    Capture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastButton {
    AddToShelf,
    Copy,
    Share,
}

#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub kind_screenshot: String,
    pub kind_record: String,
    pub mode_region: String,
    pub mode_window: String,
    pub mode_screen: String,
    pub delay: String,
    pub delay_none: String,
    pub delay_3s: String,
    pub delay_10s: String,
    pub cursor: String,
    pub save_prefix_fmt: String,
    pub capture: String,
    pub record: String,
    pub stop_fmt: String,
    pub recording_pill_fmt: String,
    pub cancel_fmt: String,
    pub toast_title: String,
    pub toast_video_title: String,
    pub toast_copied: String,
    pub toast_video_saved: String,
    pub toast_shelved: String,
    pub toast_shared: String,
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        let fmt = |key: &str, var: &str| {
            let mut a = FluentArgs::new();
            a.set(var, format!("{{{var}}}"));
            i.t_args(key, Some(&a))
        };
        Self {
            kind_screenshot: i.t("tools-kind-screenshot"),
            kind_record: i.t("tools-kind-record"),
            mode_region: i.t("tools-mode-region"),
            mode_window: i.t("tools-mode-window"),
            mode_screen: i.t("tools-mode-screen"),
            delay: i.t("tools-delay"),
            delay_none: i.t("tools-delay-none"),
            delay_3s: i.t("tools-delay-3s"),
            delay_10s: i.t("tools-delay-10s"),
            cursor: i.t("tools-cursor"),
            save_prefix_fmt: fmt("tools-save-prefix", "path"),
            capture: i.t("tools-capture"),
            record: i.t("tools-record"),
            stop_fmt: fmt("tools-stop", "t"),
            recording_pill_fmt: fmt("tools-recording-pill", "t"),
            cancel_fmt: fmt("tools-cancel", "s"),
            toast_title: i.t("tools-toast-title"),
            toast_video_title: i.t("tools-toast-video-title"),
            toast_copied: i.t("tools-toast-copied"),
            toast_video_saved: i.t("tools-toast-video-saved"),
            toast_shelved: i.t("tools-toast-shelved"),
            toast_shared: i.t("tools-toast-shared"),
        }
    }

    fn save_label(&self, path: &str) -> String {
        self.save_prefix_fmt.replace("{path}", path)
    }

    fn cancel_label(&self, secs: u8) -> String {
        self.cancel_fmt.replace("{s}", &secs.to_string())
    }

    fn stop_label(&self, secs: u32) -> String {
        self.stop_fmt.replace("{t}", &format_mmss(secs))
    }

    fn recording_pill_label(&self, secs: u32) -> String {
        self.recording_pill_fmt.replace("{t}", &format_mmss(secs))
    }

    fn area_label(&self, mode: CaptureMode) -> &str {
        match mode {
            CaptureMode::Region => &self.mode_region,
            CaptureMode::Window => &self.mode_window,
            CaptureMode::FullScreen => &self.mode_screen,
        }
    }
}

fn format_mmss(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn r(x: f32, y: f32, w: f32, h: f32) -> RectDip {
    RectDip::new(x, y, w, h)
}

fn kind_rect(k: CaptureKind) -> RectDip {
    const PAD: f32 = 3.0;
    const GAP: f32 = 4.0;
    let w = (CONTENT_W - PAD * 2.0 - GAP) / 2.0;
    let idx = match k {
        CaptureKind::Screenshot => 0,
        CaptureKind::Record => 1,
    };
    r(
        MARGIN_X + PAD + idx as f32 * (w + GAP),
        MODE_Y + PAD,
        w,
        MODE_H - PAD * 2.0,
    )
}

fn delay_rect(secs: u8) -> RectDip {
    match secs {
        0 => r(94.0, OPT_Y, 42.0, OPT_H),
        3 => r(140.0, OPT_Y, 44.0, OPT_H),
        _ => r(188.0, OPT_Y, 50.0, OPT_H),
    }
}

fn cursor_switch_rect() -> RectDip {
    r(MARGIN_X + CONTENT_W - 40.0, OPT_Y, 40.0, OPT_H)
}

fn recent_rect(slot: usize) -> RectDip {
    r(
        MARGIN_X + slot as f32 * (RECENT_W + RECENT_GAP),
        RECENT_Y,
        RECENT_W,
        RECENT_H,
    )
}

fn folder_rect() -> RectDip {
    r(MARGIN_X, FOOT_Y, CONTENT_W - CAPTURE_W - 8.0, FOOT_H)
}

fn capture_rect() -> RectDip {
    r(MARGIN_X + CONTENT_W - CAPTURE_W, FOOT_Y, CAPTURE_W, FOOT_H)
}

fn menu_rect() -> RectDip {
    r(
        MARGIN_X + CONTENT_W - CAPTURE_W,
        FOOT_Y - MENU_BRIDGE_H - MENU_H,
        CAPTURE_W,
        MENU_H,
    )
}

fn menu_bridge_rect() -> RectDip {
    r(
        MARGIN_X + CONTENT_W - CAPTURE_W,
        FOOT_Y - MENU_BRIDGE_H,
        CAPTURE_W,
        MENU_BRIDGE_H,
    )
}

fn menu_item_rect(m: CaptureMode) -> RectDip {
    let mr = menu_rect();
    let idx = match m {
        CaptureMode::Region => 0,
        CaptureMode::Window => 1,
        CaptureMode::FullScreen => 2,
    };
    r(
        mr.x + MENU_PAD,
        mr.y + MENU_PAD + idx as f32 * MENU_ITEM_H,
        mr.w - MENU_PAD * 2.0,
        MENU_ITEM_H,
    )
}

pub(crate) fn wants_menu(d: &ScreenshotDetail, open: bool, x: f32, y: f32) -> bool {
    if d.recording_secs.is_some() || d.countdown.is_some() {
        return false;
    }
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if inside(capture_rect()) {
        return true;
    }
    open && (inside(menu_rect()) || inside(menu_bridge_rect()))
}

fn toast_button_rect(b: ToastButton) -> RectDip {
    let idx = match b {
        ToastButton::AddToShelf => 0,
        ToastButton::Copy => 1,
        ToastButton::Share => 2,
    };
    r(280.0 + idx as f32 * 36.0, 14.0, 32.0, 32.0)
}

pub(crate) fn hit(d: &ScreenshotDetail, menu_open: bool, x: f32, y: f32) -> Option<Button> {
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if menu_open && d.recording_secs.is_none() && d.countdown.is_none() {
        for m in [
            CaptureMode::Region,
            CaptureMode::Window,
            CaptureMode::FullScreen,
        ] {
            if inside(menu_item_rect(m)) {
                return Some(Button::AreaOption(m));
            }
        }
        if inside(menu_rect()) || inside(menu_bridge_rect()) {
            return None;
        }
    }
    for k in [CaptureKind::Screenshot, CaptureKind::Record] {
        if inside(kind_rect(k)) {
            return Some(Button::Kind(k));
        }
    }
    for s in [0u8, 3, 10] {
        if inside(delay_rect(s)) {
            return Some(Button::Delay(s));
        }
    }
    if inside(cursor_switch_rect()) {
        return Some(Button::Cursor);
    }
    for slot in 0..d.recent.len().min(4) {
        if inside(recent_rect(slot)) {
            return Some(Button::Recent(slot));
        }
    }
    if inside(capture_rect()) {
        return Some(Button::Capture);
    }
    if !d.save_label.is_empty() && inside(folder_rect()) {
        return Some(Button::OpenFolder);
    }
    None
}

pub(crate) fn toast_hit(x: f32, y: f32) -> Option<ToastButton> {
    for b in [
        ToastButton::AddToShelf,
        ToastButton::Copy,
        ToastButton::Share,
    ] {
        let r = toast_button_rect(b);
        if x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h {
            return Some(b);
        }
    }
    None
}

pub(crate) fn focus_rect(
    b: Button,
    d: &ScreenshotDetail,
    menu_open: bool,
) -> Option<(RectDip, f32)> {
    Some(match b {
        Button::Kind(k) => (kind_rect(k), 8.0),
        Button::AreaOption(m) => {
            if !menu_open || d.recording_secs.is_some() || d.countdown.is_some() {
                return None;
            }
            (menu_item_rect(m), 7.0)
        }
        Button::Delay(s) => (delay_rect(s), 10.0),
        Button::Cursor => (cursor_switch_rect(), 10.0),
        Button::Recent(idx) => {
            if idx >= d.recent.len().min(4) {
                return None;
            }
            (recent_rect(idx), 6.0)
        }
        Button::OpenFolder => (folder_rect(), 6.0),
        Button::Capture => (capture_rect(), 10.0),
    })
}

pub(crate) fn kbd_buttons(d: &ScreenshotDetail, menu_open: bool) -> Vec<Hit> {
    let mut out = vec![
        Hit::Tools(Button::Kind(CaptureKind::Screenshot)),
        Hit::Tools(Button::Kind(CaptureKind::Record)),
        Hit::Tools(Button::Delay(0)),
        Hit::Tools(Button::Delay(3)),
        Hit::Tools(Button::Delay(10)),
        Hit::Tools(Button::Cursor),
    ];
    for idx in 0..d.recent.len().min(4) {
        out.push(Hit::Tools(Button::Recent(idx)));
    }
    out.push(Hit::Tools(Button::Capture));
    if menu_open && d.recording_secs.is_none() && d.countdown.is_none() {
        out.push(Hit::Tools(Button::AreaOption(CaptureMode::Region)));
        out.push(Hit::Tools(Button::AreaOption(CaptureMode::Window)));
        out.push(Hit::Tools(Button::AreaOption(CaptureMode::FullScreen)));
    }
    out
}

pub(crate) fn press(b: Button, d: &ScreenshotDetail) -> Vec<ToolsCommand> {
    match b {
        Button::Kind(k) => vec![ToolsCommand::SetKind(k)],
        Button::AreaOption(m) => vec![ToolsCommand::CaptureWith(m)],
        Button::Delay(s) => vec![ToolsCommand::SetDelay(s)],
        Button::Cursor => vec![ToolsCommand::ToggleCursor],
        Button::Recent(idx) => vec![ToolsCommand::OpenRecent(idx)],
        Button::OpenFolder => vec![ToolsCommand::OpenFolder],
        Button::Capture => {
            if d.recording_secs.is_some() {
                vec![ToolsCommand::StopRecording]
            } else if d.countdown.is_some() {
                vec![ToolsCommand::CancelCountdown]
            } else {
                vec![ToolsCommand::Capture]
            }
        }
    }
}

pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    paint_kinds(p, c, d);
    paint_options(p, c, d);
    paint_recent(p, c, d);
    paint_footer(p, c, d);
    if c.ui.tools_menu && d.recording_secs.is_none() && d.countdown.is_none() {
        paint_menu(p, c, d);
    }
}

fn paint_kinds(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    let t = &c.texts.tools;
    let rad = tokens::radius::CONTROL.at(c.look);
    p.fill_shape(
        rounded(c.at(r(MARGIN_X, MODE_Y, CONTENT_W, MODE_H)), rad),
        c.c(tokens::color::SURFACE_RAISED),
    );
    for (k, icon, label) in [
        (
            CaptureKind::Screenshot,
            Icon::Gorsel,
            t.kind_screenshot.as_str(),
        ),
        (CaptureKind::Record, Icon::Kamera, t.kind_record.as_str()),
    ] {
        let box_r = kind_rect(k);
        let active = d.kind == k;
        let hovered = c.ui.hover == Hit::Tools(Button::Kind(k));
        if active {
            p.fill_shape(
                rounded(c.at(box_r), (rad - 2.0).max(4.0)),
                c.c(tokens::color::SURFACE_PRESSED),
            );
        } else if hovered {
            p.fill_shape(rounded(c.at(box_r), (rad - 2.0).max(4.0)), hover_fill(c));
        }
        let ink = if active {
            c.c(tokens::color::TEXT_PRIMARY)
        } else {
            c.c(tokens::color::TEXT_SECONDARY)
        };
        let iw = 15.0;
        let tw = p.text_width(label, tokens::r#type::TYPE_12, 400).ceil();
        let total = (iw + 4.0 + tw).min(box_r.w - 8.0);
        let sx = box_r.x + (box_r.w - total) / 2.0;
        p.icon(
            icon,
            c.at(r(sx, box_r.y + (box_r.h - iw) / 2.0, iw, iw)),
            ink,
        );
        p.text(
            label,
            c.at(r(
                sx + iw + 4.0,
                box_r.y + (box_r.h - 16.0) / 2.0,
                tw + 2.0,
                16.0,
            )),
            style(tokens::r#type::TYPE_12, 400, ink, Align::Start),
        );
    }
}

fn paint_options(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    let t = &c.texts.tools;
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    p.icon(
        Icon::Zamanlayici,
        c.at(r(MARGIN_X, OPT_Y + 2.0, 16.0, 16.0)),
        secondary,
    );
    p.text(
        &t.delay,
        c.at(r(MARGIN_X + 22.0, OPT_Y + 2.0, 50.0, 16.0)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
    );
    for (secs, label) in [
        (0u8, t.delay_none.as_str()),
        (3, t.delay_3s.as_str()),
        (10, t.delay_10s.as_str()),
    ] {
        let br = delay_rect(secs);
        let active = d.delay_secs == secs;
        let hovered = c.ui.hover == Hit::Tools(Button::Delay(secs));
        let shape = rounded(c.at(br), 10.0);
        p.fill_shape(
            shape,
            if active {
                c.look.accent()
            } else {
                c.c(tokens::color::SURFACE_PRESSED)
            },
        );
        if hovered && !active {
            p.fill_shape(shape, hover_fill(c));
        }
        let ink = if active {
            c.c(tokens::color::ON_ACCENT)
        } else {
            secondary
        };
        p.text(
            label,
            c.at(r(br.x + 2.0, br.y + 3.0, br.w - 4.0, 14.0)),
            style(tokens::r#type::TYPE_11, 500, ink, Align::Center),
        );
    }

    let sw = cursor_switch_rect();
    p.text(
        &t.cursor,
        c.at(r(sw.x - 56.0, OPT_Y + 2.0, 50.0, 16.0)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::End),
    );
    let sw_shape = rounded(c.at(sw), 10.0);
    if d.include_cursor {
        p.fill_shape(sw_shape, c.look.accent());
        p.fill_shape(
            rounded(c.at(r(sw.right() - 18.0, sw.y + 2.0, 16.0, 16.0)), 8.0),
            c.c(tokens::color::ON_ACCENT),
        );
    } else {
        p.fill_shape(sw_shape, c.c(tokens::color::SURFACE_RAISED));
        p.stroke_shape(sw_shape, c.c(tokens::color::STROKE), 1.0);
        p.fill_shape(
            rounded(c.at(r(sw.x + 2.0, sw.y + 2.0, 16.0, 16.0)), 8.0),
            c.c(tokens::color::TEXT_SECONDARY),
        );
    }
}

fn paint_recent(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    for slot in 0..4 {
        let box_r = recent_rect(slot);
        let shape = rounded(c.at(box_r), 6.0);
        if let Some(item) = d.recent.get(slot) {
            if let Some(img) = c.image_of(item.thumb.as_ref()) {
                p.image(img, shape);
            } else {
                p.fill_shape(shape, c.c(tokens::color::SURFACE_RAISED));
                p.icon(
                    Icon::Gorsel,
                    c.at(r(
                        box_r.x + (box_r.w - 18.0) / 2.0,
                        box_r.y + 17.0,
                        18.0,
                        18.0,
                    )),
                    c.c(tokens::color::TEXT_SECONDARY),
                );
            }
            if item.is_video {
                let badge = r(box_r.x + 4.0, box_r.y + 4.0, 18.0, 14.0);
                p.fill_shape(rounded(c.at(badge), 4.0), Color::rgba(0.0, 0.0, 0.0, 0.68));
                p.icon(
                    Icon::Kamera,
                    c.at(r(badge.x + 3.0, badge.y + 1.0, 12.0, 12.0)),
                    Color::rgba(1.0, 1.0, 1.0, 1.0),
                );
            }
            if c.ui.hover == Hit::Tools(Button::Recent(slot)) {
                p.fill_shape(shape, hover_fill(c));
                p.stroke_shape(shape, c.look.accent(), 1.25);
            } else {
                p.stroke_shape(shape, c.c(tokens::color::STROKE), 1.0);
            }
        } else {
            let mut bg = c.c(tokens::color::SURFACE_RAISED);
            bg.a *= 0.45;
            p.fill_shape(shape, bg);
            p.stroke_shape(shape, c.c(tokens::color::STROKE), 1.0);
        }
    }
}

fn paint_footer(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    let t = &c.texts.tools;
    if !d.save_label.is_empty() {
        let fr = folder_rect();
        let color = if c.ui.hover == Hit::Tools(Button::OpenFolder) {
            c.c(tokens::color::TEXT_PRIMARY)
        } else {
            c.c(tokens::color::TEXT_SECONDARY)
        };
        p.text(
            &t.save_label(&d.save_label),
            c.at(r(fr.x, fr.y + 7.0, fr.w, 14.0)),
            style(tokens::r#type::TYPE_11, 500, color, Align::Start),
        );
    }

    let btn = capture_rect();
    let rad = tokens::radius::CONTROL.at(c.look);
    let shape = rounded(c.at(btn), rad);
    let hovered = c.ui.hover == Hit::Tools(Button::Capture);
    let fill = if d.recording_secs.is_some() {
        c.c(tokens::color::DANGER)
    } else {
        c.look.accent()
    };
    p.fill_shape(shape, fill);
    if hovered {
        p.fill_shape(shape, hover_fill(c));
    }
    let ink = if d.recording_secs.is_some() {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    } else {
        c.c(tokens::color::ON_ACCENT)
    };
    let (icon, label) = if let Some(secs) = d.recording_secs {
        (Icon::Kapat, t.stop_label(secs))
    } else if let Some(secs) = d.countdown {
        (Icon::Kapat, t.cancel_label(secs))
    } else {
        let icon = match d.kind {
            CaptureKind::Screenshot => Icon::Gorsel,
            CaptureKind::Record => Icon::Kamera,
        };
        let action = match d.kind {
            CaptureKind::Screenshot => &t.capture,
            CaptureKind::Record => &t.record,
        };
        (icon, format!("{action} · {}", t.area_label(d.mode)))
    };
    let tw = p.text_width(&label, tokens::r#type::TYPE_12, 600).ceil();
    let total = (14.0 + 5.0 + tw).min(btn.w - 14.0);
    let sx = btn.x + (btn.w - total) / 2.0;
    p.icon(icon, c.at(r(sx, btn.y + 7.0, 14.0, 14.0)), ink);
    p.text(
        &label,
        c.at(r(
            sx + 19.0,
            btn.y + 6.0,
            (btn.w - 28.0).min(tw + 2.0),
            16.0,
        )),
        style(tokens::r#type::TYPE_12, 600, ink, Align::Start),
    );
}

fn paint_menu(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    let t = &c.texts.tools;
    let mr = menu_rect();
    let box_shape = rounded(c.at(mr), 10.0);
    let mut bg = c.look.surface();
    bg.a = bg.a.max(0.97);
    p.fill_shape(box_shape, bg);
    p.fill_shape(box_shape, c.c(tokens::color::SURFACE_RAISED));
    p.stroke_shape(box_shape, c.c(tokens::color::STROKE), 1.0);

    for (m, icon, label) in [
        (CaptureMode::Region, Icon::Gorsel, t.mode_region.as_str()),
        (CaptureMode::Window, Icon::Pencere, t.mode_window.as_str()),
        (CaptureMode::FullScreen, Icon::Ekran, t.mode_screen.as_str()),
    ] {
        let ir = menu_item_rect(m);
        let active = d.mode == m;
        let hovered = c.ui.hover == Hit::Tools(Button::AreaOption(m));
        if hovered {
            p.fill_shape(rounded(c.at(ir), 7.0), c.c(tokens::color::SURFACE_PRESSED));
        } else if active {
            p.fill_shape(rounded(c.at(ir), 7.0), hover_fill(c));
        }
        let ink = if active || hovered {
            c.c(tokens::color::TEXT_PRIMARY)
        } else {
            c.c(tokens::color::TEXT_SECONDARY)
        };
        p.icon(icon, c.at(r(ir.x + 8.0, ir.y + 7.0, 14.0, 14.0)), ink);
        p.text(
            label,
            c.at(r(ir.x + 28.0, ir.y + 6.0, 102.0, 16.0)),
            style(
                tokens::r#type::TYPE_12,
                if active { 600 } else { 400 },
                ink,
                Align::Start,
            ),
        );
        if active {
            p.icon(
                Icon::Onay,
                c.at(r(ir.right() - 20.0, ir.y + 7.0, 14.0, 14.0)),
                c.look.accent(),
            );
        }
    }
}

/// Yakalama sonrası 4 sn kısa genişleme kartı (`X-10`, Figma `248:21412`, 400 × 60).
pub(crate) fn paint_toast(p: &mut Painter<'_>, c: &Ctx<'_>, toast: &CaptureToast) {
    let t = &c.texts.tools;
    let thumb_r = rounded(c.at(r(16.0, 10.0, 64.0, 40.0)), 6.0);
    if let Some(img) = c.image_of(toast.thumb.as_ref()) {
        p.image(img, thumb_r);
    } else {
        p.fill_shape(thumb_r, c.c(tokens::color::SURFACE_RAISED));
        p.icon(
            Icon::Gorsel,
            c.at(r(38.0, 20.0, 20.0, 20.0)),
            c.c(tokens::color::TEXT_SECONDARY),
        );
    }
    p.stroke_shape(thumb_r, c.c(tokens::color::STROKE), 1.0);

    let title = if toast.is_video {
        &t.toast_video_title
    } else {
        &t.toast_title
    };
    let subtitle = match toast.status {
        CaptureToastStatus::Copied => &t.toast_copied,
        CaptureToastStatus::Saved => &t.toast_video_saved,
        CaptureToastStatus::AddedToShelf => &t.toast_shelved,
        CaptureToastStatus::Shared => &t.toast_shared,
    };
    p.text(
        title,
        c.at(r(90.0, 13.0, 184.0, 18.0)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Start,
        ),
    );
    p.text(
        subtitle,
        c.at(r(90.0, 32.0, 184.0, 16.0)),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Start,
        ),
    );

    for (btn, icon, done) in [
        (
            ToastButton::AddToShelf,
            Icon::Raf,
            toast.status == CaptureToastStatus::AddedToShelf,
        ),
        (ToastButton::Copy, Icon::Kopyala, false),
        (
            ToastButton::Share,
            Icon::Paylas,
            toast.status == CaptureToastStatus::Shared,
        ),
    ] {
        let br = toast_button_rect(btn);
        let shape = rounded(c.at(br), 16.0);
        p.fill_shape(shape, c.c(tokens::color::SURFACE_RAISED));
        if c.ui.hover == Hit::CaptureToast(btn) {
            p.fill_shape(shape, hover_fill(c));
        }
        let ink = if done {
            c.look.accent()
        } else {
            c.c(tokens::color::TEXT_PRIMARY)
        };
        p.icon(icon, c.at(r(br.x + 6.0, br.y + 6.0, 20.0, 20.0)), ink);
    }
}

/// Ekran kaydı sürerken kapalı/hover hapta kırmızı kayıt noktası ve `MM:SS` sayacı (`X-10`).
pub(crate) fn paint_pill(p: &mut Painter<'_>, c: &Ctx<'_>, d: &ScreenshotDetail) {
    let Some(secs) = d.recording_secs else {
        return;
    };
    let h = c.shape.rect.h;
    let w = c.shape.rect.w;
    let dot = rounded(c.at(r(16.0, (h - 8.0) / 2.0, 8.0, 8.0)), 4.0);
    p.fill_shape(dot, c.c(tokens::color::DANGER));
    let label = c.texts.tools.recording_pill_label(secs);
    p.text(
        &label,
        c.at(r(32.0, 0.0, (w - 48.0).max(0.0), h)),
        style(
            tokens::r#type::TYPE_13,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
}

fn hover_fill(c: &Ctx<'_>) -> Color {
    let mut h = c.c(tokens::color::TEXT_PRIMARY);
    h.a *= 0.08;
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::ScreenshotItem;

    fn sample_detail(recent: usize) -> ScreenshotDetail {
        ScreenshotDetail {
            kind: CaptureKind::Screenshot,
            mode: CaptureMode::Region,
            delay_secs: 0,
            include_cursor: false,
            countdown: None,
            recording_secs: None,
            save_label: r"Pictures\Screenshots".into(),
            recent: (0..recent)
                .map(|i| ScreenshotItem {
                    path: format!(r"C:\Temp\s{i}.png"),
                    thumb: None,
                    width: 100,
                    height: 100,
                    is_video: false,
                })
                .collect(),
        }
    }

    #[test]
    fn open_height_within_panel_max() {
        const { assert!(OPEN_H <= crate::panel::OPEN_MAX_H) };
        assert_eq!(OPEN_H, 242.0);
    }

    #[test]
    fn panel_and_toast_hit_targets() {
        let mut d = sample_detail(2);
        let kr = kind_rect(CaptureKind::Record);
        assert_eq!(
            hit(&d, false, kr.x + 8.0, kr.y + 8.0),
            Some(Button::Kind(CaptureKind::Record))
        );
        assert_eq!(
            press(Button::Kind(CaptureKind::Record), &d),
            vec![ToolsCommand::SetKind(CaptureKind::Record)]
        );
        let dr = delay_rect(3);
        assert_eq!(
            hit(&d, false, dr.x + 8.0, dr.y + 8.0),
            Some(Button::Delay(3))
        );
        let cr = capture_rect();
        assert_eq!(
            hit(&d, false, cr.x + 10.0, cr.y + 10.0),
            Some(Button::Capture)
        );
        assert_eq!(press(Button::Capture, &d), vec![ToolsCommand::Capture]);
        assert!(wants_menu(&d, false, cr.x + 10.0, cr.y + 10.0));

        let br = menu_bridge_rect();
        assert!(wants_menu(&d, true, br.x + 10.0, br.y + 1.0));
        let mr = menu_item_rect(CaptureMode::Window);
        assert_eq!(
            hit(&d, true, mr.x + 8.0, mr.y + 8.0),
            Some(Button::AreaOption(CaptureMode::Window))
        );
        assert_eq!(
            press(Button::AreaOption(CaptureMode::Window), &d),
            vec![ToolsCommand::CaptureWith(CaptureMode::Window)]
        );

        d.recording_secs = Some(7);
        assert!(!wants_menu(&d, true, cr.x + 10.0, cr.y + 10.0));
        assert_eq!(
            press(Button::Capture, &d),
            vec![ToolsCommand::StopRecording]
        );

        let tb = toast_button_rect(ToastButton::AddToShelf);
        assert_eq!(
            toast_hit(tb.x + 10.0, tb.y + 10.0),
            Some(ToastButton::AddToShelf)
        );
        let ts = toast_button_rect(ToastButton::Share);
        assert_eq!(
            toast_hit(ts.x + 10.0, ts.y + 10.0),
            Some(ToastButton::Share)
        );
    }
}
