// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kamera / mikrofon gizlilik noktası hover kartı (N-12; Figma `248:20540`).
//!
//! Kapalı ya da hover notch sağ ucundaki gizlilik noktasının üstüne gelince hangi
//! uygulamanın kamera / mikrofon kullandığını listeler. Tıklamayı geçiren
//! (`new_click_through`) bir popup penceresi kullandığı için odak çalmaz (N-08).

use ng_platform::geom::RectPx;
use ng_platform::window::PopupWindow;
use ng_render::backdrop::Backdrop;
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, Surface, TextStyle};
use ng_theme::tokens;

use super::Notch;
use crate::state::Phase;

const GAP: f32 = 8.0;
const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
const ICON: f32 = 14.0;
const ICON_GAP: f32 = 8.0;
const ROW_H: f32 = 16.0;
const ROW_GAP: f32 = 4.0;
const RADIUS: f32 = 10.0;
const MIN_W: f32 = 140.0;
const MAX_W: f32 = 340.0;

pub(super) struct PrivacyTip {
    // Bırakma sırası: yüzey ve cam, sonra pencere.
    _surface: Surface,
    _backdrop: Option<Backdrop>,
    _window: PopupWindow,
    pub view_idx: usize,
}

struct Row {
    icon: Icon,
    camera: bool,
    text: String,
}

impl Notch {
    /// Gizlilik noktası hover durumuna göre ipucu kartını açar veya kapatır.
    pub(super) fn sync_privacy_tip(&mut self, i: usize) {
        let v = &self.views[i];
        let want = matches!(v.machine.phase(), Phase::Closed | Phase::Hover)
            && !v.animating
            && !v.hiding
            && v.shown
            && v.ui.hover == crate::panel::Hit::PrivacyDot
            && self.privacy.is_active();
        if want {
            self.open_privacy_tip(i);
        } else if self.privacy_tip.as_ref().is_some_and(|t| t.view_idx == i) {
            self.close_privacy_tip();
        }
    }

    pub(super) fn close_privacy_tip(&mut self) {
        self.privacy_tip = None;
    }

    pub(super) fn refresh_privacy_tip(&mut self) {
        let Some(i) = self.privacy_tip.as_ref().map(|t| t.view_idx) else {
            return;
        };
        if i >= self.views.len() || !self.privacy.is_active() {
            self.close_privacy_tip();
        } else {
            self.open_privacy_tip(i);
        }
    }

    pub(super) fn open_privacy_tip(&mut self, i: usize) {
        if i >= self.views.len() || !self.privacy.is_active() {
            self.close_privacy_tip();
            return;
        }
        let rows = self.privacy_rows();
        if rows.is_empty() {
            self.close_privacy_tip();
            return;
        }
        let Some(gpu) = self.gpu.clone() else {
            return;
        };
        let max_text = rows
            .iter()
            .map(|r| gpu.text_width(&r.text, tokens::r#type::TYPE_12, 400))
            .fold(0.0f32, f32::max);
        let card_w = (PAD_X * 2.0 + ICON + ICON_GAP + max_text.ceil()).clamp(MIN_W, MAX_W);
        let card_h =
            PAD_Y * 2.0 + rows.len() as f32 * ROW_H + rows.len().saturating_sub(1) as f32 * ROW_GAP;

        let v = &self.views[i];
        let scale = v.layout.scale;
        let dpi = v.layout.dpi();
        let px = |d: f32| (d * scale).round() as i32;
        let pill = v.layout.shape(v.machine.phase()).rect.to_px(scale);
        let b = v.layout.bounds;
        let (bw, bh) = (px(card_w), px(card_h));
        let cx = b.left + (pill.left + pill.right) / 2;
        let mut left = cx - bw / 2;
        let work = v.monitor.work;
        if left < work.left + 8 {
            left = work.left + 8;
        } else if left + bw > work.right - 8 {
            left = (work.right - 8 - bw).max(work.left);
        }
        let top = b.top + pill.bottom + px(GAP);
        let bounds = RectPx::new(left, top, left + bw, top + bh);

        let Ok(window) = PopupWindow::new_click_through("NotchGlow.PrivacyTip", bounds) else {
            return;
        };
        let size = (bw.max(1) as u32, bh.max(1) as u32);
        let Ok(mut surface) = Surface::new(&gpu, window.hwnd(), size, dpi) else {
            return;
        };
        let shape = ShapeDip {
            rect: RectDip::new(0.0, 0.0, card_w, card_h),
            radii: Radii::new(RADIUS, RADIUS),
        };
        let backdrop = (self.look.blur() > 0.0)
            .then(|| Backdrop::new(&self.winrt, window.hwnd(), size, scale, true))
            .and_then(Result::ok);
        if let Some(bg) = &backdrop {
            let _ = bg.set_visible(self.glass_on);
            let _ = bg.set_edges(
                tokens::color::STROKE.at(self.look),
                tokens::stroke::HAIRLINE,
            );
            let _ = bg.set_shape(shape);
        }

        let look = self.look;
        let body = self.style().body(None);
        let r = surface
            .set_clip(shape)
            .and_then(|()| surface.draw(|p| paint_tip(p, look, body, shape, &rows)));
        if r.is_ok() {
            window.show();
            let _ = window.reassert_topmost();
            self.commit();
            self.privacy_tip = Some(PrivacyTip {
                _surface: surface,
                _backdrop: backdrop,
                _window: window,
                view_idx: i,
            });
        }
    }

    fn privacy_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for app in &self.privacy.camera {
            let label = if app.is_empty() {
                &self.texts.privacy_unknown_app
            } else {
                app.as_str()
            };
            rows.push(Row {
                icon: Icon::Kamera,
                camera: true,
                text: format!("{} · {label}", self.texts.privacy_camera),
            });
        }
        for app in &self.privacy.microphone {
            let label = if app.is_empty() {
                &self.texts.privacy_unknown_app
            } else {
                app.as_str()
            };
            rows.push(Row {
                icon: Icon::Mikrofon,
                camera: false,
                text: format!("{} · {label}", self.texts.privacy_mic),
            });
        }
        rows
    }
}

fn paint_tip(
    p: &mut Painter<'_>,
    look: ng_theme::Look,
    body: crate::view::Body,
    shape: ShapeDip,
    rows: &[Row],
) {
    body.paint(p, shape);
    p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
    p.stroke_shape(
        shape,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );
    let text_color = tokens::color::TEXT_PRIMARY.at(look);
    let cam_color = tokens::color::SUCCESS.at(look);
    let mic_color = tokens::color::WARNING.at(look);
    let text_w = (shape.rect.w - PAD_X * 2.0 - ICON - ICON_GAP).max(1.0);
    for (idx, row) in rows.iter().enumerate() {
        let y = PAD_Y + idx as f32 * (ROW_H + ROW_GAP);
        p.icon(
            row.icon,
            RectDip::new(PAD_X, y + (ROW_H - ICON) / 2.0, ICON, ICON),
            if row.camera { cam_color } else { mic_color },
        );
        p.text(
            &row.text,
            RectDip::new(PAD_X + ICON + ICON_GAP, y, text_w, ROW_H),
            TextStyle {
                size: tokens::r#type::TYPE_12,
                weight: 400,
                color: text_color,
                align: Align::Start,
            },
        );
    }
}
