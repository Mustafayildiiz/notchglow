// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Medya ses çubuğunun çalışma zamanı (M-02; Figma `268:32503`).
//!
//! Tutamaca tıklanınca ya da fare üstünde bekleyince çubuk tutamaçtan büyüyerek açılır;
//! yeniden tıklanınca ya da fare çekildikten bir süre sonra kapanır. Çubuk ayrı bir
//! penceredir: yalnızca açıkken vardır. Fare çubuğun üstündeyken panel açık kalır.
//!
//! Ses düzeyi panel, söz penceresi ya da çubuk açılınca ve fare tutamaca ya da çubuğa geri
//! geldikçe okunur, ayarlanınca güncellenir (polling yok).

use std::rc::Rc;
use std::time::{Duration, Instant};

use ng_core::{MediaCommand, logging};
use ng_platform::geom::RectPx;
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::backdrop::Backdrop;
use ng_render::{ShapeMotion, Surface};

use super::{MEDIA, Notch};
use crate::layout::spring;
use crate::state::{Input, Phase, SpringKind};
use crate::view::Src;
use crate::volume::{self, VHit, VolumeCtx, VolumeLayout};

/// Çubuğun gelen kutusundaki kimliği.
pub(super) const VOLUME_ID: u32 = u32::MAX - 1;
/// Fare tutamaçta bu kadar durunca açılır.
const DWELL: Duration = Duration::from_millis(400);
/// Fare çekildikten sonra kapanma.
const HOLD: Duration = Duration::from_millis(1500);
/// Kapanış: içerik sönerken çubuk tutamaca küçülür, sonra pencere bırakılır.
const CLOSE_FADE: f64 = 0.14;
const CLOSE: Duration = Duration::from_millis(180);
/// İsabet bölgesinin payı (DIP; yay aşımı da kırpılmasın).
const MARGIN: f32 = 6.0;

/// Çubuk neyin altında.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// Görünüm kimliği.
    View(u32),
    Float,
}

pub(super) struct VolumeBar {
    // Bırakma sırası: yüzey ve cam, sonra pencere.
    surface: Surface,
    backdrop: Option<Backdrop>,
    window: PopupWindow,
    pub owner: Owner,
    layout: VolumeLayout,
    scale: f32,
    motion: ShapeMotion,
    closing: bool,
    /// Fare çubuğun üstünde.
    pub inside: bool,
    hover: VHit,
    drag: bool,
}

impl Notch {
    pub(super) fn view_index(&self, id: u32) -> Option<usize> {
        self.views.iter().position(|v| v.id == id)
    }

    pub(super) fn volume_open_for(&self, owner: Owner) -> bool {
        self.bar
            .as_ref()
            .is_some_and(|b| b.owner == owner && !b.closing)
    }

    /// Fare tutamaca geldi ya da ayrıldı.
    pub(super) fn volume_handle(&mut self, owner: Owner, over: bool) {
        self.bar_hover = over.then_some(owner);
        if over {
            self.timers.stop(super::VOLUME_CLOSE_TIMER);
            if self.volume_open_for(owner) {
                self.command(MediaCommand::ReadVolume);
            } else {
                self.timers.start(super::VOLUME_DWELL_TIMER, DWELL);
            }
        } else {
            self.timers.stop(super::VOLUME_DWELL_TIMER);
            if self.bar.is_some() {
                self.timers.start(super::VOLUME_CLOSE_TIMER, HOLD);
            }
        }
    }

    /// Tutamaca tıklandı.
    pub(super) fn volume_toggle(&mut self, owner: Owner) {
        self.timers.stop(super::VOLUME_DWELL_TIMER);
        if self.volume_open_for(owner) {
            self.close_volume();
        } else {
            self.open_volume(owner);
        }
    }

    pub(super) fn volume_timer(&mut self, id: u32) {
        self.timers.stop(id);
        match id {
            super::VOLUME_DWELL_TIMER => {
                if let Some(o) = self.bar_hover {
                    self.open_volume(o);
                }
            }
            super::VOLUME_CLOSE_TIMER => {
                let busy = self.bar.as_ref().is_some_and(|b| b.inside || b.drag);
                if !busy && self.bar_hover.is_none() {
                    self.close_volume();
                }
            }
            _ => {
                if self.bar.as_ref().is_some_and(|b| b.closing) {
                    self.drop_volume();
                }
            }
        }
    }

    /// Çubuğun bağlandığı dikdörtgen (ekran pikseli), ölçek ve DPI.
    fn volume_anchor(&self, owner: Owner) -> Option<(RectPx, f32, u32)> {
        match owner {
            Owner::View(id) => {
                let v = &self.views[self.view_index(id)?];
                if v.machine.phase() != Phase::Open || !v.shown {
                    return None;
                }
                let r = v.layout.shape(Phase::Open).rect.to_px(v.layout.scale);
                let b = v.layout.bounds;
                let r = RectPx::new(
                    r.left + b.left,
                    r.top + b.top,
                    r.right + b.left,
                    r.bottom + b.top,
                );
                Some((r, v.layout.scale, v.layout.dpi()))
            }
            Owner::Float => self.float.as_ref().map(|f| f.frame()),
        }
    }

    pub(super) fn open_volume(&mut self, owner: Owner) {
        if self.volume_open_for(owner) {
            return;
        }
        self.drop_volume();
        let Some((anchor, scale, dpi)) = self.volume_anchor(owner) else {
            return;
        };
        let Some(gpu) = self.gpu.clone() else { return };
        // Dar söz penceresinde çubuk pencere kadar geniştir.
        let w = volume::WIDTH.min(anchor.width() as f32 / scale);
        let px = |d: f32| (d * scale).round() as i32;
        let (bw, bh) = (
            px(w + 2.0 * volume::PAD),
            px(volume::HEIGHT + 2.0 * volume::PAD),
        );
        let left = (anchor.left + anchor.right - bw) / 2;
        let below = anchor.bottom + px(volume::GAP - volume::PAD);
        let screen = ng_platform::monitor::all()
            .into_iter()
            .find(|m| m.rect.intersects(&anchor));
        // Ekranın altında yer yoksa çubuk üstte açılır.
        let top = if screen.is_some_and(|m| below + bh > m.rect.bottom) {
            anchor.top - px(volume::GAP - volume::PAD) - bh
        } else {
            below
        };
        let bounds = RectPx::new(left, top, left + bw, top + bh);
        let sink = Rc::clone(&self.inbox);
        let waker = self.waker;
        let window = PopupWindow::new("NotchGlow.Volume", bounds, move |m: WindowMsg| {
            sink.borrow_mut().push_back((VOLUME_ID, Src::Volume, m));
            ng_core::Waker::wake(&waker);
        });
        let Ok(window) = window else {
            logging::warn("notch", "volume_window_failed");
            return;
        };
        let size = (bw as u32, bh as u32);
        let surface = match Surface::new(&gpu, window.hwnd(), size, dpi) {
            Ok(s) => s,
            Err(e) => return self.report(Err(e)),
        };
        let now = Instant::now();
        let target = volume::shape(w, true);
        let mut motion = ShapeMotion::new(
            spring(self.look, SpringKind::Open),
            volume::shape(w, false),
            now,
        );
        motion.retarget(target, now);
        let backdrop = (self.look.blur() > 0.0)
            .then(|| Backdrop::new(&self.winrt, window.hwnd(), size, scale, true))
            .and_then(|r| r.map_err(|e| logging::warn("notch", e.kind)).ok());
        window.set_region(target.region(MARGIN, scale));
        self.bar = Some(VolumeBar {
            surface,
            backdrop,
            window,
            owner,
            layout: VolumeLayout { w },
            scale,
            motion,
            closing: false,
            inside: false,
            hover: VHit::None,
            drag: false,
        });
        self.command(MediaCommand::ReadVolume);
        self.redraw_volume();
        if let Some(b) = &self.bar {
            let r = b
                .surface
                .animate_clip(&b.motion)
                .and_then(|()| b.surface.fade_in(0.0, 0.12));
            let glass = b.backdrop.as_ref().map_or(Ok(()), |g| {
                g.set_visible(self.glass_on)?;
                g.animate(&b.motion)
            });
            b.window.show();
            let _ = b.window.reassert_topmost();
            self.report(r.and(glass));
        }
        self.commit();
        self.mark_volume(owner, true);
    }

    /// Tutamacın "açık" görünümü.
    fn mark_volume(&mut self, owner: Owner, on: bool) {
        match owner {
            Owner::View(id) => {
                if let Some(i) = self.view_index(id)
                    && self.views[i].ui.volume != on
                {
                    self.views[i].ui.volume = on;
                    self.redraw(i);
                }
            }
            Owner::Float => self.redraw_float(),
        }
    }

    /// Çubuk tutamaca küçülerek kapanır.
    pub(super) fn close_volume(&mut self) {
        self.timers.stop(super::VOLUME_CLOSE_TIMER);
        let Some(b) = self.bar.as_mut().filter(|b| !b.closing) else {
            return;
        };
        b.closing = true;
        if std::mem::take(&mut b.drag) {
            b.window.release();
        }
        let to = volume::shape(b.layout.w, false);
        b.motion
            .retarget_with(spring(self.look, SpringKind::Close), to, Instant::now());
        let r = b
            .surface
            .animate_clip(&b.motion)
            .and_then(|()| b.surface.fade_out(1.0, CLOSE_FADE))
            .and(b.backdrop.as_ref().map_or(Ok(()), |g| g.animate(&b.motion)));
        let owner = b.owner;
        self.report(r);
        self.commit();
        self.timers.start(super::VOLUME_DROP_TIMER, CLOSE);
        self.mark_volume(owner, false);
    }

    /// Çubuğu hemen bırakır (yeniden kurulum, cihaz kaybı, kapanış sonu).
    pub(super) fn drop_volume(&mut self) {
        self.timers.stop(super::VOLUME_CLOSE_TIMER);
        self.timers.stop(super::VOLUME_DROP_TIMER);
        self.bar = None;
    }

    pub(super) fn redraw_volume(&mut self) {
        if self.bar.is_none() {
            return;
        }
        let content = self.selector.get(MEDIA).map(|p| p.view.clone());
        let body = self.style().body(content.as_ref());
        let (look, volume) = (self.look, self.volume);
        let Some(b) = self.bar.as_mut() else { return };
        let ctx = VolumeCtx {
            look,
            layout: b.layout,
            body,
            volume,
            hover: b.hover,
            dragging: b.drag,
            texts: &self.texts,
        };
        let r = b.surface.draw(|p| volume::paint(p, &ctx));
        self.report(r);
        self.commit();
    }

    /// Düzey değişti: çubuk ve ekrandaki ses düğmeleri yeniden çizilir.
    fn volume_changed(&mut self) {
        self.redraw_volume();
        for i in 0..self.views.len() {
            if self.views[i].machine.phase() == Phase::Open {
                self.redraw(i);
            }
        }
        self.redraw_float();
    }

    /// Yeni düzey: hemen çizilir, sonra oynatıcıya gider.
    fn set_volume(&mut self, percent: u8) {
        let Some(v) = self.volume.as_mut() else {
            return;
        };
        if v.percent == percent && !v.muted {
            return;
        }
        v.percent = percent;
        v.muted = false;
        self.command(MediaCommand::SetVolume(percent));
        self.volume_changed();
    }

    /// Klavyeyle ±5 puan (V-08).
    pub(super) fn kbd_volume(&mut self, dir: i32) {
        if let Some(v) = self.volume {
            let to = (i32::from(v.percent) + 5 * dir.signum()).clamp(0, 100);
            self.set_volume(to as u8);
        }
    }

    /// Tekerlek çubuğun ya da tutamacın üstünde.
    pub(super) fn volume_wheel(&mut self, delta: i16) {
        if let Some(v) = self.volume {
            self.set_volume(volume::wheel(v.percent, delta));
        }
    }

    pub(super) fn on_volume(&mut self, v: Option<ng_core::Volume>) {
        // Sürüklerken gecikmeli yanıtlar düğmeyi geri çekmesin.
        if self.bar.as_ref().is_some_and(|b| b.drag) {
            return;
        }
        if self.volume != v {
            self.volume = v;
            self.volume_changed();
        }
    }

    /// Fare panele döndü: çubuktan ayrılma sayılır.
    pub(super) fn volume_pointer_left(&mut self) {
        if let Some(b) = self.bar.as_mut()
            && std::mem::take(&mut b.inside)
        {
            let redraw = std::mem::take(&mut b.hover) != VHit::None;
            self.timers.start(super::VOLUME_CLOSE_TIMER, HOLD);
            if redraw {
                self.redraw_volume();
            }
        }
    }

    pub(super) fn volume_msg(&mut self, m: WindowMsg) {
        let Some(b) = self.bar.as_mut().filter(|b| !b.closing) else {
            return;
        };
        let (layout, scale, owner) = (b.layout, b.scale, b.owner);
        let dip = |x: i32, y: i32| {
            (
                x as f32 / scale - volume::PAD,
                y as f32 / scale - volume::PAD,
            )
        };
        match m {
            WindowMsg::MouseMove { x, y } => {
                let (x, y) = dip(x, y);
                let entered = !std::mem::replace(&mut b.inside, true);
                let dragging = b.drag;
                let hit = layout.hit(x, y);
                let changed = !hit.same_target(b.hover);
                b.hover = hit;
                if entered {
                    // Bu arada karıştırıcıdan ya da oynatıcıdan değişmiş olabilir.
                    if !dragging {
                        self.command(MediaCommand::ReadVolume);
                    }
                    self.timers.stop(super::VOLUME_CLOSE_TIMER);
                    // Fare çubuktayken panel açık kalır.
                    if let Owner::View(id) = owner
                        && let Some(i) = self.view_index(id)
                    {
                        self.views[i].pointer_in = true;
                        self.step(i, Input::PointerEnter);
                    }
                }
                if dragging {
                    self.set_volume(layout.level_at(x));
                } else if changed {
                    self.redraw_volume();
                }
            }
            WindowMsg::MouseLeave if !b.drag => self.volume_left(owner),
            WindowMsg::LButtonDown { x, y } => {
                let (x, y) = dip(x, y);
                match layout.hit(x, y) {
                    VHit::Mute => {
                        if let Some(v) = self.volume.as_mut() {
                            v.muted = !v.muted;
                            let muted = v.muted;
                            self.command(MediaCommand::SetMuted(muted));
                            self.volume_changed();
                        }
                    }
                    VHit::Level(p) if self.volume.is_some() => {
                        b.drag = true;
                        b.window.capture();
                        self.set_volume(p);
                        self.redraw_volume();
                    }
                    _ => {}
                }
            }
            WindowMsg::LButtonUp { x, y } if b.drag => {
                let (x, y) = dip(x, y);
                b.drag = false;
                b.window.release();
                if layout.contains(x, y) {
                    self.redraw_volume();
                } else {
                    self.volume_left(owner);
                }
            }
            WindowMsg::CaptureChanged if b.drag => {
                b.drag = false;
                self.redraw_volume();
            }
            WindowMsg::Wheel { delta } => self.volume_wheel(delta),
            _ => {}
        }
    }

    /// Fare çubuktan ayrıldı.
    fn volume_left(&mut self, owner: Owner) {
        let was_inside = self.bar.as_ref().is_some_and(|b| b.inside);
        self.volume_pointer_left();
        if was_inside
            && let Owner::View(id) = owner
            && let Some(i) = self.view_index(id)
        {
            self.views[i].pointer_in = false;
            self.step(i, Input::PointerLeave);
        }
    }
}
