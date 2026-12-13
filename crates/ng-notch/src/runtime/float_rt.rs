// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Süzülen söz penceresinin çalışma zamanı (M-07, M-08; dilim 7).
//!
//! Akış (Figma 09 akış 7): notch'ta "Pencereye al" → pencere açılır, notch kapanır;
//! "Notch'a geri dön" → pencere kapanır, notch söz görünümünde açılır; "Kapat" →
//! pencere kapanır. Konum, boyut ve sözlerin son açıldığı yer `state.toml`'da saklanır.
//! Pencere açıkken sözler istenir (ADR 0013).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ng_core::config::LyricsAlign;
use ng_core::state::{self, LyricsSpot};
use ng_core::{ImageHandle, LyricsCommand, LyricsState, MediaCommand, TrackKey, logging};
use ng_platform::geom::{RectPx, RegionShape};
use ng_platform::monitor;
use ng_platform::window::{MenuKey, PopupWindow, WindowMsg};
use ng_render::backdrop::Backdrop;
use ng_render::{Align, Image, Radii, RectDip, ShapeDip, ShapeMotion, Surface};

use super::volume_rt::Owner;
use super::{MEDIA, Notch};
use crate::float::{self, Controls, FHit, FloatCtx, FloatLayout};
use crate::layout;
use crate::paint;
use crate::scroll::{self, BROWSE_BACK, LineLayer, Scroll};
use crate::state::{Input, Phase, SpringKind};
use crate::view::Src;

/// Pencerenin gelen kutusundaki kimliği (görünüm kimlikleriyle çakışmaz).
pub(super) const FLOAT_ID: u32 = u32::MAX;
/// Söz satırı ve süre etiketi için en uzun bekleme.
const FLOAT_TICK: Duration = Duration::from_secs(1);
/// İlk açılışta pencerenin notch'un altındaki uzaklığı (DIP).
const FIRST_TOP: f32 = 72.0;

pub(super) struct FloatView {
    // Bırakma sırası: önce yüzey (DComp hedefi), sonra pencere.
    surface: Option<Surface>,
    /// Bulanık cam (yalnızca cam temalarda; notch ile aynı katman, ADR 0006).
    backdrop: Option<Backdrop>,
    window: PopupWindow,
    cover: Option<(ImageHandle, Image)>,
    /// DIP → piksel; isabet işlevi de okur.
    scale: Rc<Cell<f32>>,
    dpi: u32,
    size_px: (u32, u32),
    hover: FHit,
    /// Klavyeyle odaklanan öğe (V-08).
    kbd: Option<FHit>,
    scroll: Scroll,
    lines: LineLayer,
    controls: Controls,
    /// Açılıp kapanma yayı (yalnızca sürerken).
    motion: Option<ShapeMotion>,
    /// Kontroller kapanıyor: yay bitince pencere küçülür.
    closing: bool,
    /// Açarken ekrana sığmak için pencerenin yukarı kaydığı piksel.
    shift: i32,
}

impl FloatView {
    /// Saklanacak dikdörtgen: açık kontrollerin eklediği yükseklik sayılmaz.
    fn base_rect(&self) -> RectPx {
        let mut r = self.window.rect();
        if self.controls == Controls::Open {
            r.bottom -= drawer_px(self.scale.get());
            r.top += self.shift;
            r.bottom += self.shift;
        }
        r
    }

    /// Ekran dikdörtgeni, ölçek ve DPI (ses çubuğu buna bağlanır).
    pub(super) fn frame(&self) -> (RectPx, f32, u32) {
        (self.window.rect(), self.scale.get().max(0.1), self.dpi)
    }

    pub(super) fn reset_scroll(&mut self) {
        self.scroll = Scroll::default();
    }

    fn layout(&self) -> FloatLayout {
        let s = self.scale.get();
        FloatLayout::new(self.size_px.0 as f32 / s, self.size_px.1 as f32 / s).with(self.controls)
    }
}

/// Kontrollerin yayı: açılış yayının aşımsız (kritik sönümlü) hâli; pencere kenarında
/// taşma olmaz.
fn drawer_spring(look: ng_theme::Look) -> ng_anim::SpringParams {
    let mut p = layout::spring(look, SpringKind::Open);
    p.damping = 2.0 * (p.stiffness * p.mass).sqrt();
    p
}

fn drawer_px(scale: f32) -> i32 {
    (float::DRAWER_H * scale).round() as i32
}

fn min_px(scale: f32, controls: Controls) -> (i32, i32) {
    let extra = if controls == Controls::Open {
        float::DRAWER_H
    } else {
        0.0
    };
    (
        (float::MIN_SIZE.0 * scale).round() as i32,
        ((float::MIN_SIZE.1 + extra) * scale).round() as i32,
    )
}

fn region(size_px: (u32, u32), scale: f32) -> RegionShape {
    let r = (float::RADIUS * scale).round() as i32;
    RegionShape {
        rect: RectPx::new(0, 0, size_px.0 as i32, size_px.1 as i32),
        radius_top: r,
        radius_bottom: r,
    }
}

fn clip(size_px: (u32, u32), scale: f32) -> ShapeDip {
    ShapeDip {
        rect: RectDip::new(0.0, 0.0, size_px.0 as f32 / scale, size_px.1 as f32 / scale),
        radii: Radii::new(float::RADIUS, float::RADIUS),
    }
}

/// Ekran dikdörtgeninin merkezindeki monitör (yoksa ana monitör).
fn monitor_at(r: RectPx) -> Option<monitor::MonitorInfo> {
    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    monitor::all()
        .into_iter()
        .find(|m| cx >= m.work.left && cx < m.work.right && cy >= m.work.top && cy < m.work.bottom)
        .or_else(monitor::primary)
}

/// Cam katmanı en büyük monitör boyunda kurulur; pencere boyutlanınca yalnızca şekli
/// değişir.
const GLASS_SIDE: u32 = 8192;

impl Notch {
    fn float_backdrop(
        &self,
        window: &PopupWindow,
        size_px: (u32, u32),
        scale: f32,
    ) -> Option<Backdrop> {
        if self.look.blur() <= 0.0 {
            return None;
        }
        let size = (GLASS_SIDE, GLASS_SIDE);
        let b = Backdrop::new(&self.winrt, window.hwnd(), size, scale, true).and_then(|b| {
            b.set_visible(self.glass_on)?;
            b.set_shape(clip(size_px, scale))?;
            Ok(b)
        });
        match b {
            Ok(b) => Some(b),
            Err(e) => {
                logging::warn("notch", e.kind);
                None
            }
        }
    }

    /// Saydamlık efektleri açıldı ya da kapandı.
    pub(super) fn float_glass(&mut self) {
        if let Some(b) = self.float.as_ref().and_then(|f| f.backdrop.as_ref()) {
            let r = b.set_visible(self.glass_on);
            self.report(r);
        }
        self.redraw_float();
    }

    pub(super) fn float_open(&self) -> bool {
        self.float.is_some()
    }

    /// Sözler pencereye mi açılmalı (`[lyrics] open_in`, M-08).
    pub(super) fn lyrics_go_window(&self) -> bool {
        use ng_core::config::LyricsPlace;
        match self.lyrics_cfg.open_in {
            LyricsPlace::Notch => false,
            LyricsPlace::Window => true,
            LyricsPlace::Last => self.app_state.lyrics_last == LyricsSpot::Window,
        }
    }

    fn save_state(&self) {
        if let Some(p) = &self.state_path
            && let Err(kind) = state::save(p, &self.app_state)
        {
            logging::warn("notch", kind);
        }
    }

    /// Pencereyi açar (açıksa öne getirir). Notch'u kapatmak çağıranın işidir.
    pub(super) fn open_float(&mut self) {
        if let Some(f) = &self.float {
            let _ = f.window.reassert_topmost();
            return;
        }
        let Some(gpu) = self.gpu.clone() else {
            return;
        };
        // Kayıtlı konum görünür bir monitöre düşüyorsa o, yoksa notch'un altında ortalı.
        let saved = self
            .app_state
            .lyrics_window
            .map(|[l, t, r, b]| RectPx::new(l, t, r, b))
            .filter(|r| r.width() > 0 && r.height() > 0)
            .filter(|r| {
                monitor::all().iter().any(|m| {
                    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                    cx >= m.work.left && cx < m.work.right && cy >= m.work.top && cy < m.work.bottom
                })
            });
        let base = self
            .views
            .first()
            .map(|v| v.monitor)
            .or_else(monitor::primary);
        let Some(base) = base else { return };
        let bounds = saved.unwrap_or_else(|| {
            let s = base.scale();
            let (w, h) = (
                (float::DEFAULT_SIZE.0 * s).round() as i32,
                (float::DEFAULT_SIZE.1 * s).round() as i32,
            );
            let x = base.rect.left + (base.rect.width() - w) / 2;
            let y = base.rect.top + (FIRST_TOP * s).round() as i32;
            RectPx::new(x, y, x + w, y + h)
        });
        let mon = monitor_at(bounds).unwrap_or(base);
        let scale = Rc::new(Cell::new(mon.scale()));
        let controls = if self.lyrics_cfg.float_compact {
            Controls::Closed
        } else {
            Controls::Full
        };
        let sc = Rc::clone(&scale);
        let nchit = Box::new(move |x: i32, y: i32, w: i32, h: i32| {
            let s = sc.get().max(0.1);
            FloatLayout::new(w as f32 / s, h as f32 / s).nchit(x as f32 / s, y as f32 / s)
        });
        let sink = Rc::clone(&self.inbox);
        let waker = self.waker;
        let handler = move |m: WindowMsg| {
            sink.borrow_mut().push_back((FLOAT_ID, Src::Float, m));
            ng_core::Waker::wake(&waker);
        };
        let window = match PopupWindow::new_float(
            "NotchGlow.Lyrics",
            bounds,
            min_px(scale.get(), controls),
            nchit,
            handler,
        ) {
            Ok(w) => w,
            Err(_) => {
                logging::warn("notch", "float_window_failed");
                return;
            }
        };
        window.enable_keys();
        let size_px = (bounds.width() as u32, bounds.height() as u32);
        let surface = match Surface::new(&gpu, window.hwnd(), size_px, mon.dpi) {
            Ok(s) => s,
            Err(e) => {
                logging::warn("notch", e.kind);
                return;
            }
        };
        let s = scale.get();
        let _ = surface.set_clip(clip(size_px, s));
        window.set_region(region(size_px, s));
        let backdrop = self.float_backdrop(&window, size_px, s);
        self.float = Some(FloatView {
            surface: Some(surface),
            backdrop,
            window,
            cover: None,
            scale,
            dpi: mon.dpi,
            size_px,
            hover: FHit::None,
            kbd: None,
            scroll: Scroll::default(),
            lines: LineLayer::default(),
            controls,
            motion: None,
            closing: false,
            shift: 0,
        });
        self.redraw_float();
        if let Some(f) = &self.float {
            f.window.show();
            let _ = f.window.reassert_topmost();
        }
        self.app_state.lyrics_last = LyricsSpot::Window;
        self.save_state();
        logging::info("notch", "float_opened");
        self.command(MediaCommand::ReadVolume);
        self.sync_want();
        self.schedule_float();
    }

    /// Pencereyi kapatır; konum ve boyut saklanır.
    pub(super) fn close_float(&mut self) {
        self.kbd_release(true);
        let Some(f) = self.float.take() else { return };
        if self.bar.as_ref().is_some_and(|b| b.owner == Owner::Float) {
            self.drop_volume();
        }
        if self.bar_hover == Some(Owner::Float) {
            self.bar_hover = None;
        }
        let r = f.base_rect();
        self.app_state.lyrics_window = Some([r.left, r.top, r.right, r.bottom]);
        self.save_state();
        drop(f);
        self.timers.stop(super::FLOAT_TIMER);
        self.timers.stop(super::FLOAT_BROWSE_TIMER);
        self.timers.stop(super::FLOAT_DRAWER_TIMER);
        self.commit();
        self.sync_want();
    }

    /// Notch'ta açık paneli kapatır (pencereye alınınca).
    pub(super) fn close_panels(&mut self) {
        for i in 0..self.views.len() {
            if self.views[i].machine.phase() == Phase::Open {
                self.step(i, Input::Close);
            }
        }
    }

    /// Pencereyi kapatıp notch'u söz görünümünde açar.
    fn back_to_notch(&mut self) {
        self.close_float();
        self.app_state.lyrics_last = LyricsSpot::Notch;
        self.save_state();
        self.lyrics_view = true;
        self.lyrics_scroll = Scroll::default();
        let i = self
            .views
            .iter()
            .position(|v| v.shown && !v.machine.is_hidden())
            .unwrap_or(0);
        if i < self.views.len() {
            self.step(i, Input::Open);
        }
        self.sync_want();
    }

    /// Küçültme ayarı açılıp kapanınca: animasyonsuz yeni duruma geçer.
    fn set_float_controls(&mut self, to: Controls) {
        self.finish_drawer();
        let Some(f) = self.float.as_ref() else { return };
        if f.controls == to {
            return;
        }
        self.close_volume();
        let Some(f) = self.float.as_mut() else { return };
        let mut rect = f.base_rect();
        f.controls = to;
        f.shift = 0;
        f.window.set_min_size(min_px(f.scale.get(), to));
        if to == Controls::Open {
            rect.bottom += drawer_px(f.scale.get());
        }
        self.resize_float(rect);
    }

    /// Alt çubuk: pencere alta doğru uzar (ekrandan taşacaksa yukarı kayar) ya da eski
    /// boyuna döner. Hareket compositor'da yaydır; yarıda tıklanırsa oradan geri döner.
    fn toggle_drawer(&mut self) {
        self.close_volume();
        let mut params = drawer_spring(self.look);
        let now = Instant::now();
        let Some(f) = self.float.as_ref() else { return };
        let open = f.controls == Controls::Closed || f.closing;
        let scale = f.scale.get();
        let base = f.base_rect();
        let size = (base.width() as u32, base.height() as u32);
        let closed = clip(size, scale);
        if f.controls == Controls::Closed {
            // Pencere hemen büyür; görünen kısım eski boyda kalıp yayla açılır.
            let mut rect = base;
            rect.bottom += drawer_px(scale);
            let over = monitor_at(base).map_or(0, |m| (rect.bottom - m.work.bottom).max(0));
            rect.top -= over;
            rect.bottom -= over;
            if let Some(f) = self.float.as_mut() {
                f.controls = Controls::Open;
                f.shift = over;
                f.motion = Some(ShapeMotion::new(params, closed, now));
                f.window.set_min_size(min_px(scale, Controls::Open));
            }
            self.resize_float(rect);
        }
        let Some(f) = self.float.as_mut() else { return };
        f.closing = !open;
        // Kapanış açılıştan hızlıdır (rijitlik 2 katı, yine aşımsız).
        if !open {
            params.stiffness *= 2.0;
            params.damping *= std::f64::consts::SQRT_2;
        }
        f.hover = FHit::None;
        let full = clip(f.size_px, scale);
        let target = if open { full } else { closed };
        let motion = f
            .motion
            .get_or_insert_with(|| ShapeMotion::new(params, full, now));
        let shown = motion.current(now).rect.h;
        motion.retarget_with(params, target, now);
        let settle = motion.settle_after();
        // Yukarı kaymış pencerede içerik eski yerinden yeni yerine aynı yayla kayar.
        let shift = f.shift as f32 / scale;
        let from = shift * (1.0 - ((shown - closed.rect.h) / float::DRAWER_H).clamp(0.0, 1.0));
        let to = if open { 0.0 } else { shift };
        let mut r = Ok(());
        if let Some(sf) = f.surface.as_ref() {
            r = sf.animate_clip(motion);
            if f.shift != 0 {
                r = r.and_then(|()| sf.slide(from, to, params).map(|_| ()));
            }
        }
        if let Some(b) = &f.backdrop {
            r = r.and_then(|()| b.animate(motion));
            if f.shift != 0 {
                r = r.and_then(|()| b.slide(from, to, params));
            }
        }
        self.report(r);
        // Çizim yayla aynı karede gider (commit içinde): kontroller hemen kaybolur ya da
        // yarıda açılınca geri gelir.
        self.redraw_float();
        self.timers.start(
            super::FLOAT_DRAWER_TIMER,
            settle + Duration::from_millis(16),
        );
    }

    /// Yay bitti (ya da yarıda kesildi): kapanıştaysa pencere küçülür.
    pub(super) fn finish_drawer(&mut self) {
        self.timers.stop(super::FLOAT_DRAWER_TIMER);
        let Some(f) = self.float.as_mut() else { return };
        if f.motion.take().is_none() {
            return;
        }
        let mut rect = f.window.rect();
        if f.closing {
            rect = f.base_rect();
            f.closing = false;
            f.controls = Controls::Closed;
            f.shift = 0;
            f.window
                .set_min_size(min_px(f.scale.get(), Controls::Closed));
        }
        self.resize_float(rect);
    }

    /// Yüzeyi, kırpmayı, camı ve pencereyi yeni dikdörtgene getirip aynı anda çizer.
    fn resize_float(&mut self, rect: RectPx) {
        let Some(f) = self.float.as_mut() else { return };
        let scale = f.scale.get();
        let size = (rect.width() as u32, rect.height() as u32);
        f.size_px = size;
        f.lines = LineLayer::default();
        // Açılışta yeni alan yay başlayana kadar kapalı kalır.
        let shown = f
            .motion
            .as_ref()
            .map_or_else(|| clip(size, scale), |m| m.current(Instant::now()));
        let mut r = Ok(());
        if let Some(sf) = f.surface.as_mut() {
            r = sf
                .resize(size, f.dpi)
                .and_then(|()| sf.set_offset_y(0.0))
                .and_then(|()| sf.set_clip(shown));
        }
        if let Some(b) = &f.backdrop {
            r = r
                .and_then(|()| b.set_offset_y(0.0))
                .and_then(|()| b.set_shape(shown));
        }
        f.window.set_region(region(size, scale));
        self.report(r);
        self.redraw_float();
        let moved = self.float.as_ref().map(|f| f.window.set_bounds(rect));
        if moved.is_some_and(|r| r.is_err()) {
            logging::warn("notch", "float_resize_failed");
        }
    }

    /// Söz ayarları değişti: küçültme açılır ya da kapanır, hiza yeniden çizilir.
    pub(super) fn float_config(&mut self) {
        let compact = self.lyrics_cfg.float_compact;
        let Some(f) = self.float.as_ref() else { return };
        if compact != (f.controls != Controls::Full) {
            self.set_float_controls(if compact {
                Controls::Closed
            } else {
                Controls::Full
            });
        }
        // Katman yalnızca satır değişince çizilir; hiza için yenilenir.
        if let Some(f) = self.float.as_mut() {
            f.lines = LineLayer::default();
        }
        self.redraw_float();
    }

    /// Çalan şarkının söz sonucu (başka şarkıya aitse yok sayılır).
    fn float_lyrics(&self) -> Option<LyricsState> {
        let view = &self.selector.get(MEDIA)?.view;
        let key = TrackKey::of_view(view)?;
        self.lyrics
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, s)| s.clone())
    }

    pub(super) fn redraw_float(&mut self) {
        let content = self.selector.get(MEDIA).map(|p| p.view.clone());
        let lyrics = self.float_lyrics();
        let look = self.look;
        let style = self.style();
        let volume_open = self.volume_open_for(Owner::Float);
        let align = match self.lyrics_cfg.align {
            LyricsAlign::Left => Align::Start,
            LyricsAlign::Center => Align::Center,
            LyricsAlign::Right => Align::End,
        };
        let Some(f) = self.float.as_mut() else { return };
        // Gezilen satır etkin olduysa görünüm yeniden etkin satırı izler.
        if let Some(st @ LyricsState::Synced(l)) = &lyrics {
            let progress = content.as_ref().and_then(|c| c.progress);
            f.scroll
                .settle(Some(st), paint::active_line(progress, Instant::now(), l));
        }
        let layout = f.layout();
        let hover = f.hover;
        let Some(surface) = f.surface.as_mut() else {
            return;
        };
        // Kapak GPU'ya yalnızca tampon değişince yüklenir (ADR 0008).
        match content.as_ref().and_then(|c| c.image.as_ref()) {
            Some(h) if f.cover.as_ref().is_none_or(|(k, _)| k != h) => {
                f.cover = surface
                    .upload_pixels(h.width, h.height, &h.pixels)
                    .ok()
                    .map(|img| (h.clone(), img));
            }
            Some(_) => {}
            None => f.cover = None,
        }
        let ctx = FloatCtx {
            look,
            layout,
            content: content.as_ref(),
            lyrics: lyrics.as_ref(),
            cover: f.cover.as_ref().map(|(_, i)| i),
            texts: &self.texts,
            hover,
            kbd: f.kbd,
            volume_open,
            volume: style.volume,
            scroll: f.scroll,
            closing: f.closing,
            align,
            body: style.body(content.as_ref()),
            now: Instant::now(),
        };
        let mut r = surface.draw(|p| float::paint(p, &ctx));
        // Satırlar ayrı katmanda: konum değişince yeni yerine kayar (notch ile aynı kural).
        let layer = float::line_layer(&ctx);
        let step = layer.map_or(1.0, |l| l.step);
        if let Some(slide) = f.lines.update(layer.map(|l| l.key), step, ctx.now) {
            let spec = layer.map(|l| ng_render::LayerSpec {
                rect: l.key.rect,
                slide_from: slide,
                duration: scroll::SLIDE,
            });
            r = r.and(surface.set_layer(spec, |p| float::lines(p, &ctx, slide)));
        }
        let r = r.and_then(|()| surface.set_decor_opacity(1.0));
        self.report(r);
        self.commit();
    }

    /// Satır ve süre etiketi için bir sonraki çizim: çalarken en geç 1 s, senkron sözlerde
    /// sonraki satırın zamanında (polling yok; yalnızca pencere açıkken).
    pub(super) fn schedule_float(&mut self) {
        let id = super::FLOAT_TIMER;
        let Some(view) = self.selector.get(MEDIA).map(|p| p.view.clone()) else {
            self.timers.stop(id);
            return;
        };
        let playing = view.progress.is_some_and(|p| p.rate > 0.0);
        if self.float.is_none() || !playing {
            self.timers.stop(id);
            return;
        }
        let mut wait = FLOAT_TICK;
        if let (Some(LyricsState::Synced(lines)), Some(pr)) = (self.float_lyrics(), view.progress) {
            let pos = pr.position_at(Instant::now());
            if let Some(next) = lines.iter().map(|l| l.at).find(|&at| at > pos) {
                wait = wait.min((next - pos).max(Duration::from_millis(20)));
            }
        }
        self.timers.start(id, wait);
    }

    pub(super) fn float_tick(&mut self) {
        self.redraw_float();
        self.schedule_float();
    }

    pub(super) fn float_msg(&mut self, m: WindowMsg) {
        let media = self
            .selector
            .get(MEDIA)
            .is_some_and(|p| p.view.media().is_some());
        let progress = self.selector.get(MEDIA).and_then(|p| p.view.progress);
        let lyrics = self.float_lyrics();
        let retry = matches!(lyrics, Some(LyricsState::Failed { .. }));
        let Some(f) = self.float.as_mut() else { return };
        let s = f.scale.get().max(0.1);
        let unsynced = float::unsynced(lyrics.as_ref(), f.scroll, progress, Instant::now());
        match m {
            WindowMsg::MouseMove { x, y } => {
                let hit = f
                    .layout()
                    .hit(x as f32 / s, y as f32 / s, media, retry, unsynced);
                let old = std::mem::replace(&mut f.hover, hit);
                if (old == FHit::Volume) != (hit == FHit::Volume) {
                    self.volume_handle(Owner::Float, hit == FHit::Volume);
                }
                self.volume_pointer_left();
                if hit != old {
                    self.redraw_float();
                }
            }
            WindowMsg::MouseLeave => {
                let old = std::mem::take(&mut f.hover);
                if old == FHit::Volume {
                    self.volume_handle(Owner::Float, false);
                }
                if old != FHit::None {
                    self.redraw_float();
                }
            }
            WindowMsg::LButtonDown { x, y } => {
                let hit = f
                    .layout()
                    .hit(x as f32 / s, y as f32 / s, media, retry, unsynced);
                self.float_kbd_clear();
                self.float_click(hit);
            }
            WindowMsg::Wheel { delta } if f.hover == FHit::Volume => self.volume_wheel(delta),
            WindowMsg::Wheel { delta } => {
                let Some(lyrics) = lyrics else { return };
                let active = match &lyrics {
                    LyricsState::Synced(l) => paint::active_line(progress, Instant::now(), l),
                    _ => -1,
                };
                let rows = f.layout().plain_rows();
                let moved = f.scroll.wheel(delta, Some(&lyrics), active, rows);
                self.timers.stop(super::FLOAT_BROWSE_TIMER);
                if moved {
                    self.redraw_float();
                }
            }
            WindowMsg::Resized { w, h } if w > 0 && h > 0 => {
                let size = (w as u32, h as u32);
                if size != f.size_px {
                    f.size_px = size;
                    let dpi = f.dpi;
                    if let Some(sf) = f.surface.as_mut() {
                        let r = sf.resize(size, dpi);
                        let _ = sf.set_clip(clip(size, s));
                        f.window.set_region(region(size, s));
                        let g = match &f.backdrop {
                            Some(b) => b.set_shape(clip(size, s)),
                            None => Ok(()),
                        };
                        self.report(r.and(g));
                    }
                    self.redraw_float();
                }
            }
            // Çubuk pencereyle birlikte sürüklenmez; taşıma başlayınca kapanır.
            WindowMsg::MoveSizeStart => {
                self.close_volume();
                self.finish_drawer();
                // Elle taşınan pencere artık eski yerine dönmez.
                if let Some(f) = self.float.as_mut() {
                    f.shift = 0;
                }
            }
            WindowMsg::MoveSizeEnd => {
                let r = f.base_rect();
                self.app_state.lyrics_window = Some([r.left, r.top, r.right, r.bottom]);
                self.save_state();
            }
            WindowMsg::DpiChanged { dpi, suggested } => {
                let ns = dpi as f32 / 96.0;
                f.scale.set(ns);
                f.dpi = dpi;
                f.window.set_min_size(min_px(ns, f.controls));
                // Cam katmanının ölçeği sabittir: önce eskisi bırakılır (pencere başına tek
                // hedef), sonra yenisi kurulur.
                f.backdrop = None;
                let _ = f.window.set_bounds(suggested);
                let b = self
                    .float
                    .as_ref()
                    .and_then(|f| self.float_backdrop(&f.window, f.size_px, ns));
                if let Some(f) = self.float.as_mut() {
                    f.backdrop = b;
                }
            }
            WindowMsg::Key(k) => self.float_key(k),
            WindowMsg::Deactivated => self.kbd_lost(),
            _ => {}
        }
    }

    fn float_click(&mut self, hit: FHit) {
        let content = self.selector.get(MEDIA).map(|p| p.view.clone());
        let m = content.as_ref().and_then(|c| c.media().cloned());
        match hit {
            FHit::None => {}
            FHit::Volume => self.volume_toggle(Owner::Float),
            FHit::Close => self.close_float(),
            FHit::Drawer => self.toggle_drawer(),
            FHit::Back => self.back_to_notch(),
            FHit::Retry => self.lyrics_command(LyricsCommand::Retry),
            FHit::Sync => {
                self.timers.stop(super::FLOAT_BROWSE_TIMER);
                if let Some(f) = self.float.as_mut() {
                    f.reset_scroll();
                }
                self.redraw_float();
            }
            FHit::Prev if m.as_ref().is_some_and(|m| m.can_prev) => {
                self.command(MediaCommand::Previous)
            }
            FHit::Toggle if m.as_ref().is_some_and(|m| m.can_toggle) => {
                self.command(MediaCommand::TogglePlay)
            }
            FHit::Next if m.as_ref().is_some_and(|m| m.can_next) => {
                self.command(MediaCommand::Next)
            }
            FHit::Progress(r) => {
                let pr = content.as_ref().and_then(|c| c.progress);
                if let (Some(p), true) = (pr, m.as_ref().is_some_and(|m| m.can_seek)) {
                    self.command(MediaCommand::Seek(p.duration.mul_f32(r)));
                }
            }
            FHit::Prev | FHit::Toggle | FHit::Next => {}
            FHit::Line(row) => {
                if m.as_ref().is_some_and(|m| m.can_seek) {
                    self.float_seek_line(row);
                }
            }
        }
    }

    /// Tıklanan söz satırına sarar (yalnızca senkron sözler).
    fn float_seek_line(&mut self, row: i8) {
        let progress = self.selector.get(MEDIA).and_then(|p| p.view.progress);
        let (Some(pr), Some(lyrics)) = (progress, self.float_lyrics()) else {
            return;
        };
        let active = match &lyrics {
            LyricsState::Synced(l) => paint::active_line(Some(pr), Instant::now(), l),
            _ => -1,
        };
        let Some(f) = self.float.as_mut() else { return };
        let Some(at) = f.scroll.pick(Some(&lyrics), active, row) else {
            return;
        };
        self.timers.start(super::FLOAT_BROWSE_TIMER, BROWSE_BACK);
        self.command(MediaCommand::Seek(at));
        self.redraw_float();
    }

    /// Cihaz kaybında GPU bırakılmadan önce yüzey bırakılır (DComp hedefi pencere başına
    /// tektir).
    pub(super) fn drop_float_gfx(&mut self) {
        if let Some(f) = self.float.as_mut() {
            f.surface = None;
            f.lines = LineLayer::default();
            f.cover = None;
        }
    }

    /// Cihaz kaybından sonra yüzeyi yeniden kurar.
    pub(super) fn rebuild_float_gfx(&mut self) {
        let Some(gpu) = self.gpu.clone() else { return };
        let Some(f) = self.float.as_mut() else { return };
        f.surface = None;
        f.lines = LineLayer::default();
        f.cover = None;
        match Surface::new(&gpu, f.window.hwnd(), f.size_px, f.dpi) {
            Ok(sf) => {
                let _ = sf.set_clip(clip(f.size_px, f.scale.get()));
                f.surface = Some(sf);
            }
            Err(e) => logging::warn("notch", e.kind),
        }
        self.redraw_float();
    }
}

// ---- Klavyeyle gezinme (V-08, ADR 0028) ----

/// Ok tuşlarıyla bu kadar yüzde ya da saniye ayarlanır.
const SEEK_STEP: Duration = Duration::from_secs(5);

impl Notch {
    /// Süzülen pencerenin gezinme sırası.
    fn float_order(&self) -> Vec<FHit> {
        let media = self
            .selector
            .get(MEDIA)
            .is_some_and(|p| p.view.media().is_some());
        let progress = self.selector.get(MEDIA).and_then(|p| p.view.progress);
        let lyrics = self.float_lyrics();
        let retry = matches!(lyrics, Some(LyricsState::Failed { .. }));
        let unsynced = self
            .float
            .as_ref()
            .is_some_and(|f| float::unsynced(lyrics.as_ref(), f.scroll, progress, Instant::now()));
        let mut o = vec![FHit::Back, FHit::Close];
        if lyrics.is_some() && !retry {
            o.push(FHit::Line(0));
        }
        if unsynced {
            o.push(FHit::Sync);
        }
        if retry {
            o.push(FHit::Retry);
        }
        let controls = self.float.as_ref().map_or(Controls::Full, |f| f.controls);
        if media && controls != Controls::Closed {
            o.extend([
                FHit::Progress(0.0),
                FHit::Prev,
                FHit::Toggle,
                FHit::Next,
                FHit::Volume,
            ]);
        }
        if media && controls != Controls::Full {
            o.push(FHit::Drawer);
        }
        o
    }

    /// Süzülen pencere kısayolla klavyeyi alır; önceki pencere saklanır.
    pub(super) fn float_kbd_acquire(&mut self, prev: Option<ng_platform::window::Hwnd>) {
        let Some(f) = &self.float else { return };
        if f.window.activate() {
            self.kbd_float = true;
            self.kbd_prev = prev;
        } else {
            logging::info("notch", "kbd_activate_refused");
        }
    }

    /// Halkayı siler (gezinme bitti ya da fareyle tıklandı).
    pub(super) fn float_kbd_clear(&mut self) {
        if let Some(f) = self.float.as_mut()
            && f.kbd.take().is_some()
        {
            self.redraw_float();
        }
    }

    fn float_key(&mut self, k: MenuKey) {
        if !self.kbd_float {
            return;
        }
        let order = self.float_order();
        let cur = self.float.as_ref().and_then(|f| f.kbd).and_then(|h| {
            order
                .iter()
                .position(|o| std::mem::discriminant(o) == std::mem::discriminant(&h))
        });
        let adjustable = matches!(
            cur.map(|c| order[c]),
            Some(FHit::Progress(_) | FHit::Volume | FHit::Line(_))
        );
        let to = match super::kbd_rt::act(k, adjustable) {
            super::kbd_rt::Act::Move(fwd) => super::kbd_rt::step(cur, order.len(), fwd),
            super::kbd_rt::Act::First => 0,
            super::kbd_rt::Act::Last => order.len() - 1,
            super::kbd_rt::Act::Close => {
                self.kbd_release(true);
                return;
            }
            super::kbd_rt::Act::Activate => {
                if let Some(c) = cur
                    && !matches!(order[c], FHit::Progress(_))
                {
                    self.float_click(order[c]);
                }
                return;
            }
            super::kbd_rt::Act::Adjust(d) => {
                if let Some(c) = cur {
                    self.float_adjust(order[c], d);
                }
                return;
            }
        };
        if let Some(f) = self.float.as_mut() {
            f.kbd = Some(order[to]);
        }
        self.redraw_float();
    }

    fn float_adjust(&mut self, hit: FHit, dir: i32) {
        match hit {
            FHit::Progress(_) => self.kbd_seek(dir),
            FHit::Volume => self.kbd_volume(dir),
            FHit::Line(_) => {
                let progress = self.selector.get(MEDIA).and_then(|p| p.view.progress);
                let Some(lyrics) = self.float_lyrics() else {
                    return;
                };
                let active = match &lyrics {
                    LyricsState::Synced(l) => paint::active_line(progress, Instant::now(), l),
                    _ => -1,
                };
                let Some(f) = self.float.as_mut() else { return };
                let rows = f.layout().plain_rows();
                let moved = f
                    .scroll
                    .wheel(120 * dir as i16, Some(&lyrics), active, rows);
                self.timers.stop(super::FLOAT_BROWSE_TIMER);
                if moved {
                    self.redraw_float();
                }
            }
            _ => {}
        }
    }

    /// `dir` yönünde 5 sn sarar (yalnızca sarılabilen medyada).
    pub(super) fn kbd_seek(&mut self, dir: i32) {
        let view = self.selector.get(MEDIA).map(|p| p.view.clone());
        let Some(view) = view else { return };
        let can = view.media().is_some_and(|m| m.can_seek);
        let (true, Some(p)) = (can, view.progress) else {
            return;
        };
        let now = p.position_at(Instant::now());
        let to = if dir > 0 {
            (now + SEEK_STEP).min(p.duration)
        } else {
            now.saturating_sub(SEEK_STEP)
        };
        self.command(MediaCommand::Seek(to));
    }
}
