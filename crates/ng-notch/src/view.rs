// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Bir monitördeki notch: pencereler, yüzeyler, cam katmanı ve çizim.
//!
//! Her görünümün üç penceresi vardır:
//! - notch penceresi: içerik ve fare (bölge, N-08)
//! - efekt penceresi: gölge, tıklamayı geçirir, notch'un hemen altında (ADR 0010)
//! - göz atma şeridi: notch gizliyken üst kenarda 1 DIP (N-10, ADR 0011)
//!
//! Kare politikası: içerik yalnızca animasyon başında (dolgu) ve yerleşince (dolgu, kenar,
//! içerik) çizilir; arada compositor clip'i ve gölge opaklığını oynatır, uygulama kare
//! üretmez (N-03).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

use ng_anim::{Spring, SpringParams};
use ng_core::{ImageHandle, ModuleId, ViewState, Waker};
use ng_platform::event_loop::HwndWaker;
use ng_platform::geom::RectPx;
use ng_platform::monitor::MonitorInfo;
use ng_platform::window::{PopupWindow, WindowMsg};
use ng_render::backdrop::{Backdrop, WinrtCompositor};
use ng_render::{Gpu, Image, Radii, RectDip, ShapeDip, ShapeMotion, Surface};
use ng_theme::{Color, Look, tokens};

use crate::layout::{Layout, spring};
use crate::paint::{self, LyricsPane, Texts, Ui};
use crate::scroll::{self, LineLayer, Scroll};
use crate::state::{Machine, Phase, SpringKind, Triggers};

/// Kenar çizgisi kalınlığı (DIP; Figma `stroke/hairline`).
const HAIRLINE: f32 = tokens::stroke::HAIRLINE;
/// X-01 parıltısı: Figma 02 "parıltı açık" 22 px bulanık.
const GLOW_RADIUS: f32 = 22.0;
/// Figma kapalı notch DROP_SHADOW: yarıçap 24, y +8 (efekt değeri).
pub(crate) const SHADOW_RADIUS: f32 = 24.0;
pub(crate) const SHADOW_OFFSET_Y: f32 = 8.0;
/// Efekt penceresinin notch penceresine göre payı (DIP; ADR 0010).
pub(crate) const EFFECT_PAD: f32 = 40.0;
/// Notch kulaklarının yarıçapı (DIP; Figma v2 `231:2`).
const EAR_RADIUS: f32 = 8.0;
/// Gölge yerleşince bu sürede belirir.
const SHADOW_IN: f64 = 0.14;
/// Şekil hareketlenince eski gölge bu sürede söner.
const SHADOW_OUT: f64 = 0.04;

/// Efekt penceresinde çizili olan: şekil, parıltı, kulak dolgusu ve kulak çizgisi.
type FxKey = (ShapeDip, Option<Color>, Option<Color>, Option<Color>);

/// Son çizilen görünüm: bir sonraki geçişin "eski sahnesi" (ortak öğe geçişi).
#[derive(Debug, Clone)]
struct Drawn {
    phase: Phase,
    content: Option<ViewState>,
    lyrics: Option<(
        crate::panel::LyricsLayout,
        Option<ng_core::LyricsState>,
        Scroll,
    )>,
    ui: Ui,
}

/// Süren geçişin hedefi ve öğelerinin yola çıktığı yerler.
struct Flight {
    drawn: Drawn,
    start: Vec<(paint::Elem, RectDip)>,
    params: SpringParams,
    at: Instant,
}

/// Pencere mesajının kaynağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Src {
    Notch,
    Strip,
    /// Süzülen söz penceresi (M-07).
    Float,
    /// Ses çubuğu.
    Volume,
    /// Tepsi menüsü (T-24).
    Menu,
}

pub(crate) type Inbox = Rc<RefCell<VecDeque<(u32, Src, WindowMsg)>>>;

/// GPU'ya bağlı kısım; cihaz kaybında atılır ve yeniden kurulur (pencere başına tek DComp
/// hedefi olabildiği için önce eskisi bırakılır).
pub(crate) struct ViewGfx {
    pub surface: Surface,
    pub effects: Surface,
}

/// Çizimde kullanılan görünüm durumu.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub look: Look,
    pub glass_on: bool,
    /// X-01 parıltısı açık (`[media] glow`).
    pub glow: bool,
    /// İlerleme çubuğu dalgalı (`[media] progress_style = "wave"`).
    pub wave_progress: bool,
    /// Oynatıcının bilinen ses düzeyi (ses düğmesi).
    pub volume: Option<ng_core::Volume>,
    /// Seçicide ikincil bir öğe de var (N-09).
    pub others: bool,
    /// Odak modu açık.
    pub focus_on: bool,
    /// Kapalı notch'taki Işıl'ın duruşu; ayarlardan kapalıysa `None`.
    pub mascot: Option<crate::firefly::Pose>,
    /// Müzik çalarken kapalı notch'ta dalganın yerindeki Işıl; `None` ise dalga çizilir.
    pub dancer: Option<crate::firefly::Pose>,
    /// Boşta kapalı notch içeriği (B-01).
    pub idle_content: ng_core::config::IdleContent,
    /// Sistem pil durumu (B-01).
    pub battery: ng_platform::power::Battery,
    /// Kapalı/hover notch sağ ucundaki gizlilik noktaları: `(kamera, mikrofon)` (N-12).
    pub privacy: (bool, bool),
}

impl Style {
    /// Gövde rengi (notch, kulaklar ve süzülen pencere ortak). Tasarım v2: medya çalarken
    /// albüm renginin tonu (X-01), yoksa temanın yüzey rengi. Cam temada efektler kapalıysa
    /// tam opaktır, Windows'un saydamlık kapalı görünümü gibi (ADR 0006).
    pub fn body(&self, content: Option<&ViewState>) -> Body {
        let mut c =
            paint::album_tint(self.look, content, self.glow).unwrap_or_else(|| self.look.surface());
        if let Some(p) = self.look.custom.surface {
            c.a = f32::from(p.min(100)) / 100.0;
        }
        let glass = self.look.blur() > 0.0;
        Body {
            fill: Color {
                a: if glass && !self.glass_on { 1.0 } else { c.a },
                ..c
            },
            grain: self.grain(glass),
            scrim: tokens::color::TEXT_SCRIM.at(self.look),
        }
    }

    /// Gren: temanın `fx/grain`'i; cam teması ton yedeğindeyse de gren (ADR 0006).
    fn grain(&self, has_backdrop: bool) -> f32 {
        if self.look.grain() > 0.0 {
            self.look.grain() / 100.0
        } else if has_backdrop && !self.glass_on {
            0.5
        } else {
            0.0
        }
    }
}

/// Gövde dolgusu: renk, gren opaklığı, metin perdesi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Body {
    pub fill: Color,
    pub grain: f32,
    pub scrim: Color,
}

impl Body {
    pub fn paint(self, p: &mut ng_render::Painter<'_>, shape: ShapeDip) {
        p.fill_shape(shape, self.fill);
        p.grain(shape, self.grain);
        p.fill_shape(shape, self.scrim);
    }
}

pub(crate) struct View {
    pub id: u32,
    pub monitor: MonitorInfo,
    pub layout: Layout,
    pub machine: Machine,
    pub motion: ShapeMotion,
    pub animating: bool,
    /// Fare notch penceresinin içinde (mesajlardan).
    pub pointer_in: bool,
    /// Fare şeride geldi; notch kısa süre görünür (N-10).
    pub peeking: bool,
    /// Fare dosya sürüklüyor ve notch ya da şeridin üzerinde (R-01).
    pub dragging_files: bool,
    pub covered: bool,
    /// Ön plan penceresi bu monitörün tamamını kaplıyor (tam ekran adayı, N-07).
    pub fills_monitor: bool,
    /// Kısa genişleme kuyruğu ve gösterilen öğe (N-04).
    pub pulses: VecDeque<(ModuleId, ViewState)>,
    pub pulse: Option<(ModuleId, ViewState)>,
    /// Açık paneldeki etkileşim (hover öğesi, seçici, sürükleme).
    pub ui: Ui,
    /// Ses dalgasının kısa oynama süresi sürüyor (çalma başladı, şarkı değişti, fare geldi).
    pub wave_burst: bool,
    /// GPU'ya yüklenmiş kapak; aynı tampon gelirse yeniden yüklenmez (ADR 0008).
    cover: Option<(ImageHandle, Image)>,
    /// GPU'ya yüklenmiş seçici ikonları (uygulama ikonu ya da tarayıcı kapağı).
    icons: Vec<(ImageHandle, Image)>,
    /// Son uygulanan süsler (`None`: henüz uygulanmadı). Aynıysa yeniden kurulmaz: dalga
    /// her yeniden çizimde (süre etiketi, hover) baştan başlamasın, ilerleme akmaya devam etsin.
    wave_applied: Option<Option<ng_render::WaveSpec>>,
    progress_applied: Option<Option<paint::ProgressKey>>,
    /// Uygulanan söz katmanı (aynı mantık; konum değişince kayarak gelir).
    lines: LineLayer,
    /// Son kurulan gövde dolgusu; aynıysa yeniden çizilmez.
    fill_applied: Option<Body>,
    /// Efekt penceresinde çizili olan (şekil, parıltı, kulak); aynıysa dokunulmaz.
    fx_applied: Option<FxKey>,
    /// Gölgenin belirmeye başladığı an; `None`: gizli (animasyon sürüyor).
    fx_shown: Option<Instant>,
    /// Son çizilen görünüm (bkz. [`Drawn`]).
    drawn: Option<Drawn>,
    /// Süren geçiş: yarıda kesilirse yenisi öğelerin durduğu yerden başlar.
    flight: Option<Flight>,
    /// Bölgenin şu an uyduğu şekil (spike 03: büyürken hemen, küçülürken yerleşince).
    /// Durum değil şekil izlenir: açık panelin yüksekliği içerikle değişir (seçici).
    region: ShapeDip,
    /// Pencereler görünür.
    pub shown: bool,
    /// Yukarı çekilme sürüyor (bitince pencereler gizlenir).
    pub hiding: bool,
    // Bırakma sırası: önce GPU yüzeyleri ve cam, sonra pencereler.
    pub gfx: Option<ViewGfx>,
    pub backdrop: Option<Backdrop>,
    pub strip: PopupWindow,
    pub effect_window: PopupWindow,
    pub window: PopupWindow,
}

impl View {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u32,
        monitor: MonitorInfo,
        look: Look,
        triggers: Triggers,
        gpu: Option<&Rc<Gpu>>,
        winrt: &WinrtCompositor,
        inbox: &Inbox,
        waker: HwndWaker,
    ) -> Result<Self, &'static str> {
        let layout = Layout::new(look, &monitor);
        let bounds = layout.bounds;
        let scale = layout.scale;

        // İşleyiciler yalnızca kuyruğa yazar ve döngüyü uyandırır (yeniden giriş kuralı).
        let handler = |src: Src| {
            let sink = Rc::clone(inbox);
            move |m: WindowMsg| {
                sink.borrow_mut().push_back((id, src, m));
                waker.wake();
            }
        };
        let window = PopupWindow::new("NotchGlow.Notch", bounds, handler(Src::Notch))
            .map_err(|_| "notch_window_failed")?;
        window.enable_keys();
        window.set_accept_files(true);
        let pad = (EFFECT_PAD * scale).round() as i32;
        let fx_bounds = RectPx::new(
            bounds.left - pad,
            bounds.top,
            bounds.right + pad,
            bounds.bottom + pad,
        );
        let effect_window = PopupWindow::new_click_through("NotchGlow.NotchEffects", fx_bounds)
            .map_err(|_| "effect_window_failed")?;
        let closed = layout.shape(Phase::Closed);
        let strip_w = (closed.rect.w * scale).round() as i32;
        let strip_x = monitor.rect.left + (monitor.rect.width() - strip_w) / 2;
        let strip_bounds = RectPx::new(
            strip_x,
            monitor.rect.top,
            strip_x + strip_w,
            monitor.rect.top + scale.round().max(1.0) as i32,
        );
        let strip = PopupWindow::new("NotchGlow.PeekStrip", strip_bounds, handler(Src::Strip))
            .map_err(|_| "strip_window_failed")?;
        strip.set_accept_files(true);

        let size = (bounds.width() as u32, bounds.height() as u32);
        // WinRT katmanı her temada kurulur (kenar çizgisi ve kenar ışığı şekli izlesin);
        // bulanık cam yalnızca `effect/blur > 0` temalarda (ADR 0006).
        let glass_theme = look.blur() > 0.0;
        let b =
            Backdrop::new(winrt, window.hwnd(), size, scale, glass_theme).map_err(|e| e.kind)?;
        let backdrop = Some(b);
        let mut v = Self {
            id,
            monitor,
            layout,
            machine: Machine::new(triggers),
            motion: ShapeMotion::new(spring(look, SpringKind::Open), closed, Instant::now()),
            animating: false,
            pointer_in: false,
            peeking: false,
            dragging_files: false,
            covered: false,
            fills_monitor: false,
            pulses: VecDeque::new(),
            pulse: None,
            ui: Ui::default(),
            wave_burst: false,
            cover: None,
            icons: Vec::new(),
            wave_applied: None,
            progress_applied: None,
            lines: LineLayer::default(),
            fill_applied: None,
            fx_applied: None,
            fx_shown: None,
            drawn: None,
            flight: None,
            region: closed,
            shown: false,
            hiding: false,
            gfx: None,
            backdrop,
            strip,
            effect_window,
            window,
        };
        if let Some(gpu) = gpu {
            v.build_gfx(gpu).map_err(|e| e.kind)?;
        }
        Ok(v)
    }

    pub fn build_gfx(&mut self, gpu: &Rc<Gpu>) -> ng_render::Result<()> {
        self.gfx = None;
        self.cover = None;
        self.icons.clear();
        self.wave_applied = None;
        self.progress_applied = None;
        self.lines = LineLayer::default();
        self.fill_applied = None;
        self.fx_applied = None;
        self.fx_shown = None;
        let b = self.layout.bounds;
        let dpi = self.layout.dpi();
        let surface = Surface::new(
            gpu,
            self.window.hwnd(),
            (b.width() as u32, b.height() as u32),
            dpi,
        )?;
        let pad = (EFFECT_PAD * self.layout.scale).round() as u32;
        let fx_size = (b.width() as u32 + 2 * pad, b.height() as u32 + pad);
        let effects = Surface::new(gpu, self.effect_window.hwnd(), fx_size, dpi)?;
        effects.set_clip(ShapeDip {
            rect: RectDip::new(
                0.0,
                0.0,
                self.layout.win_w + 2.0 * EFFECT_PAD,
                self.layout.win_h + EFFECT_PAD,
            ),
            radii: Radii::default(),
        })?;
        self.gfx = Some(ViewGfx { surface, effects });
        Ok(())
    }

    pub fn show(&mut self, visible: bool) {
        self.shown = visible;
        if visible {
            self.strip.hide();
            self.effect_window.show();
            self.window.show();
            self.restack();
        } else {
            self.window.hide();
            self.effect_window.hide();
        }
    }

    /// Notch'un ekranın üstünde, görünmez olduğu konum (DIP): kapalı şekil ve gölgesi
    /// pencerenin üst kenarının üstünde kalır.
    fn hidden_y(&self) -> f32 {
        -(self.layout.shape(Phase::Closed).rect.bottom() + EFFECT_PAD)
    }

    /// Yüzeyleri ekranın üstüne park eder (pencereler gösterilmeden önce; ilk karede
    /// notch tam konumunda belirmesin).
    pub fn park(&self) -> ng_render::Result<()> {
        let y = self.hidden_y();
        if let Some(g) = &self.gfx {
            g.surface.set_offset_y(y)?;
            g.effects.set_offset_y(y)?;
        }
        if let Some(b) = &self.backdrop {
            b.set_offset_y(y)?;
        }
        Ok(())
    }

    /// Notch yukarıdan yayla iner (kullanıcı isteği 2026-11-28; açılış yayı). Hareketin
    /// süresini döner.
    pub fn slide_in(&self) -> ng_render::Result<std::time::Duration> {
        self.slide(self.hidden_y(), 0.0, SpringKind::Reveal)
    }

    /// Notch yukarı çekilir (kapanış yayı); bitince pencereler gizlenir.
    pub fn slide_out(&self) -> ng_render::Result<std::time::Duration> {
        self.slide(0.0, self.hidden_y(), SpringKind::Close)
    }

    fn slide(
        &self,
        from: f32,
        to: f32,
        kind: SpringKind,
    ) -> ng_render::Result<std::time::Duration> {
        let params = spring(self.layout.look, kind);
        let Some(g) = &self.gfx else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        let d = g.surface.slide(from, to, params)?;
        g.effects.slide(from, to, params)?;
        if let Some(b) = &self.backdrop {
            b.slide(from, to, params)?;
        }
        Ok(d)
    }

    pub fn show_strip(&self, on: bool) {
        if on {
            self.strip.show();
            let _ = self.strip.reassert_topmost();
        } else {
            self.strip.hide();
        }
    }

    /// Topmost sırasını yeniden uygular (spike 03) ve efekt penceresini notch'un altına koyar.
    pub fn restack(&self) {
        let _ = self.window.reassert_topmost();
        let _ = self.effect_window.place_below(self.window.hwnd());
    }

    /// Kapalı şeklin ekran dikdörtgeni (örtülme kararı, ADR 0011).
    pub fn closed_screen_rect(&self) -> RectPx {
        let r = self
            .layout
            .shape(Phase::Closed)
            .rect
            .to_px(self.layout.scale);
        let b = self.layout.bounds;
        RectPx::new(
            r.left + b.left,
            r.top + b.top,
            r.right + b.left,
            r.bottom + b.top,
        )
    }

    /// Geçişi başlatır: bölge büyüyorsa hemen genişler; öğeler eski yerlerinden yenilerine
    /// clip'le aynı yayla kayar (ortak öğe geçişi, ADR 0010 eki 3); gölge hedef şekle göre
    /// çizilip yayın sonunda belirir; clip ve cam compositor'da oynar. Dolgu ayrı katmanda
    /// kalır. Döndürdüğü süre sonra [`View::settle`] çağrılmalıdır.
    #[allow(clippy::too_many_arguments)]
    pub fn animate(
        &mut self,
        to: Phase,
        kind: SpringKind,
        style: Style,
        content: Option<&ViewState>,
        lyrics: Option<LyricsPane<'_>>,
        texts: &Texts,
    ) -> ng_render::Result<std::time::Duration> {
        let target = self.layout.shape(to);
        let scale = self.layout.scale;
        if grows(target, self.region) {
            self.window
                .set_region(target.region(Layout::margin(to), scale));
            self.region = target;
        }
        self.motion
            .retarget_with(spring(self.layout.look, kind), target, Instant::now());
        let settle = self.motion.settle_after();
        let look = style.look;
        self.ensure_fill(style, content)?;
        self.upload_images(content)?;
        let now = Instant::now();
        // Yeni sahne: hedef durumun yerleşimi.
        let new = paint::Ctx {
            look,
            phase: to,
            shape: target,
            content,
            cover: self.cover.as_ref().map(|(_, i)| i),
            icons: &self.icons,
            ui: self.ui,
            texts,
            now,
            wave_live: false,
            wave_progress: style.wave_progress,
            volume: style.volume,
            others: style.others,
            focus_on: style.focus_on,
            mascot: style.mascot,
            dancer: style.dancer,
            idle_content: style.idle_content,
            battery: style.battery,
            privacy: style.privacy,
            in_flight: true,
            pulse_queued: self.pulses.len(),
            pulse_next: self.pulses.front().map(|(_, s)| s.primary.as_str()),
            lyrics: lyrics.filter(|_| to == Phase::Open),
        };
        // Eski sahne: son çizilen görünüm; geçiş sürüyorsa onun hedefi (öğeler oraya
        // gidiyordu ve yeni halleri belirmişti).
        let flight = self.flight.take().filter(|_| self.animating);
        let drawn = flight
            .as_ref()
            .map(|f| f.drawn.clone())
            .or_else(|| self.drawn.clone());
        let old_pane = drawn.as_ref().and_then(|d| {
            d.lyrics.as_ref().map(|(layout, state, scroll)| LyricsPane {
                layout: *layout,
                state: state.as_ref(),
                scroll: *scroll,
            })
        });
        let old = drawn.as_ref().map(|d| paint::Ctx {
            look,
            phase: d.phase,
            shape: self.layout.shape(d.phase),
            content: d.content.as_ref(),
            cover: self.cover.as_ref().map(|(_, i)| i),
            icons: &self.icons,
            ui: d.ui,
            texts,
            now,
            wave_live: false,
            wave_progress: style.wave_progress,
            volume: style.volume,
            others: style.others,
            focus_on: style.focus_on,
            mascot: style.mascot,
            dancer: style.dancer,
            idle_content: style.idle_content,
            battery: style.battery,
            privacy: style.privacy,
            in_flight: true,
            pulse_queued: self.pulses.len(),
            pulse_next: self.pulses.front().map(|(_, s)| s.primary.as_str()),
            lyrics: old_pane.filter(|_| d.phase == Phase::Open),
        });
        let old_scene = old.as_ref().map(paint::scene).unwrap_or_default();
        let on_screen = match &flight {
            Some(f) => {
                let dt = now.saturating_duration_since(f.at).as_secs_f64();
                let k = Spring::new(f.params, 0.0, 1.0).sample(dt).0 as f32;
                paint::in_flight(&f.start, &old_scene, k)
            }
            None => old_scene.clone(),
        };
        let new_scene = paint::scene(&new);
        let elements = paint::transition(&old_scene, &on_screen, &new_scene);
        let next = Flight {
            drawn: Drawn {
                phase: to,
                content: content.cloned(),
                lyrics: new.lyrics.map(|l| (l.layout, l.state.cloned(), l.scroll)),
                ui: new.ui,
            },
            start: paint::in_flight(&on_screen, &new_scene, 0.0),
            params: spring(self.layout.look, kind),
            at: now,
        };
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        g.surface.begin_transition(
            spring(self.layout.look, kind),
            &elements,
            |p| {
                if let Some(o) = &old {
                    paint::content(p, o);
                    paint::decor_static(p, o);
                }
            },
            |p| {
                paint::content(p, &new);
                paint::decor_static(p, &new);
            },
        )?;
        // Süsler (dalga, ilerleme, söz satırları) yay boyunca gizli; yerleşince belirir.
        g.surface.set_decor_opacity(0.0)?;
        // Kenar çizgisi ve kenar ışığı WinRT katmanında şekli izler (animate_backdrop).
        // Gölge yay boyunca gizli; yerleşince yeni şekle göre çizilip belirir. Hedef
        // şeklin gölgesi baştan çizildiğinde ilk karede panelin son boyunda soluk bir
        // zemin görünüyordu (kare kaydı 2026-11-30).
        if let Some(at) = self.fx_shown.take() {
            let from = (at.elapsed().as_secs_f64() / SHADOW_IN) as f32;
            g.effects.fade_out(from, SHADOW_OUT)?;
        }
        g.surface.animate_clip(&self.motion)?;
        self.animating = true;
        self.flight = Some(next);
        Ok(settle)
    }

    /// Kapak ve seçici ikonlarını GPU'ya yükler (tampon değiştiyse; ADR 0008).
    fn upload_images(&mut self, content: Option<&ViewState>) -> ng_render::Result<()> {
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        match content.and_then(|c| c.image.as_ref()) {
            Some(h) if self.cover.as_ref().is_none_or(|(k, _)| k != h) => {
                self.cover = None;
                let img = g.surface.upload_pixels(h.width, h.height, &h.pixels)?;
                self.cover = Some((h.clone(), img));
            }
            Some(_) => {}
            None => self.cover = None,
        }
        let mut wanted: Vec<&ImageHandle> = content
            .and_then(|c| c.media())
            .map(|m| m.sessions.iter().filter_map(|s| s.icon.as_ref()).collect())
            .unwrap_or_default();
        if let Some(s) = content.and_then(|c| c.shelf()) {
            wanted.extend(s.clips.iter().filter_map(|c| c.thumb.as_ref()));
        }
        if let Some(t) = content.and_then(|c| c.tools()) {
            wanted.extend(t.recent.iter().filter_map(|r| r.thumb.as_ref()));
        }
        if let Some(t) = content.and_then(|c| c.capture_toast())
            && let Some(h) = t.thumb.as_ref()
        {
            wanted.push(h);
        }
        if let Some(d) = content.and_then(|c| c.notify()) {
            wanted.extend(d.items.iter().filter_map(|it| it.icon.as_ref()));
        }
        if let Some(n) = content.and_then(|c| c.app_notice())
            && let Some(h) = n.icon.as_ref()
        {
            wanted.push(h);
        }
        self.icons.retain(|(h, _)| wanted.contains(&h));
        for h in wanted {
            if !self.icons.iter().any(|(k, _)| k == h) {
                let img = g.surface.upload_pixels(h.width, h.height, &h.pixels)?;
                self.icons.push((h.clone(), img));
            }
        }
        Ok(())
    }

    /// Gövde dolgusu (yüzey rengi + gren + metin perdesi) ayrı katmanda; yalnızca tema, ton
    /// ya da cam durumu değişince yeniden çizilir. Pencerenin tamamını kaplar, görünen
    /// kısmı clip seçer.
    fn ensure_fill(&mut self, style: Style, content: Option<&ViewState>) -> ng_render::Result<()> {
        let key = style.body(content);
        if self.fill_applied == Some(key) {
            return Ok(());
        }
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        let all = ShapeDip {
            rect: RectDip::new(0.0, 0.0, self.layout.win_w, self.layout.win_h),
            radii: Radii::default(),
        };
        g.surface.set_fill(|p| key.paint(p, all))?;
        self.fill_applied = Some(key);
        Ok(())
    }

    /// Cam ve kenar katmanının animasyonu (commit sonrası; ADR 0006). Cam gizliyken de
    /// geometri canlanır, çünkü kenar her aşamada şekli izler.
    pub fn animate_backdrop(&self) -> ng_render::Result<()> {
        match &self.backdrop {
            Some(b) => b.animate(&self.motion),
            None => Ok(()),
        }
    }

    /// Yerleşmiş durumu çizer: Figma "Kabuk" katman sırası (yüzey dolgusu + gren + kenar →
    /// metin perdesi → kenar ışığı), içerik ve süsler, sabit clip, gölge ve parıltı, dar
    /// bölge.
    pub fn settle(
        &mut self,
        style: Style,
        content: Option<&ViewState>,
        lyrics: Option<LyricsPane<'_>>,
        texts: &Texts,
    ) -> ng_render::Result<()> {
        self.animating = false;
        let phase = self.machine.phase();
        let shape = self.layout.shape(phase);
        let look = style.look;
        self.redraw(style, content, lyrics, texts)?;
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        // Geçiş katmanı bırakılır; gövde içeriği aynı commit'te görünür.
        g.surface.end_transition()?;
        // Süsler (dalga, ilerleme, söz satırları) geçiş boyunca durgun kopyalarıyla
        // görünüyordu; yerleşince canlıları aynı yerde hemen gösterilir. Sönüp yeniden
        // belirmez (kullanıcı şartı 2026-11-30, kesintisiz açılış).
        g.surface.set_decor_opacity(1.0)?;
        g.surface.set_clip(shape)?;
        g.surface.set_opacity(1.0)?;
        let glow = paint::glow(look, content);
        // Tasarım v2: üst kenara yapışık notch'un iki yanında iç bükey kulaklar; gövde
        // rengiyle (medya çalarken albüm tonu). Gölgeyle birlikte yerleşince belirir.
        let ears = attached(shape).then(|| style.body(content).fill);
        let ear_line = ear_outline(look);
        // Yeni veri gelince (şarkı, süre) gölge yerinde kalır; sönüp yeniden belirmez.
        let fx = (shape, glow, ears, ear_line);
        if self.fx_applied != Some(fx) {
            paint_effects(&mut g.effects, look, shape, glow, ears, ear_line)?;
            self.fx_applied = Some(fx);
        }
        if self.fx_shown.is_none() {
            g.effects.fade_in(0.0, SHADOW_IN)?;
            self.fx_shown = Some(Instant::now());
        }
        if let Some(b) = &self.backdrop {
            b.set_shape(shape)?;
        }
        self.window
            .set_region(shape.region(Layout::margin(phase), self.layout.scale));
        self.region = shape;
        Ok(())
    }

    /// Yalnızca içeriği ve süsleri yeniden çizer (clip, gölge, bölge değişmez): hover
    /// vurgusu, sürükleme, süre etiketi, yeni veri.
    pub fn redraw(
        &mut self,
        style: Style,
        content: Option<&ViewState>,
        lyrics: Option<LyricsPane<'_>>,
        texts: &Texts,
    ) -> ng_render::Result<()> {
        let phase = self.machine.phase();
        let shape = self.layout.shape(phase);
        let look = style.look;
        self.ensure_fill(style, content)?;
        self.upload_images(content)?;
        self.drawn = Some(Drawn {
            phase,
            content: content.cloned(),
            lyrics: lyrics.map(|l| (l.layout, l.state.cloned(), l.scroll)),
            ui: self.ui,
        });
        let Some(g) = self.gfx.as_mut() else {
            return Err(ng_render::RenderError::new("gpu_unavailable", 0));
        };
        let ctx = paint::Ctx {
            look,
            phase,
            shape,
            content,
            cover: self.cover.as_ref().map(|(_, i)| i),
            icons: &self.icons,
            ui: self.ui,
            texts,
            now: Instant::now(),
            wave_live: self.wave_burst || phase == Phase::Open,
            wave_progress: style.wave_progress,
            volume: style.volume,
            others: style.others,
            focus_on: style.focus_on,
            mascot: style.mascot,
            dancer: style.dancer,
            idle_content: style.idle_content,
            battery: style.battery,
            privacy: style.privacy,
            in_flight: false,
            pulse_queued: self.pulses.len(),
            pulse_next: self.pulses.front().map(|(_, s)| s.primary.as_str()),
            lyrics: lyrics.filter(|_| phase == Phase::Open),
        };
        // Kulaklar çizgiliyse gövdenin üstteki yan çizgisi kulakla gövdenin birleşiminde
        // kalmasın: içerik katmanı çizginin üstünü gövde rengiyle kapatır.
        let seam = ear_outline(look)
            .filter(|_| attached(shape))
            .map(|line| (style.body(content).fill, line));
        // Gövde yüzeyi yalnızca içerik (dolgu ayrı katmanda, `ensure_fill`).
        g.surface.draw(|p| {
            paint::content(p, &ctx);
            if let Some((fill, line)) = seam {
                for x in [shape.rect.x, shape.rect.right() - HAIRLINE] {
                    let rect = RectDip::new(x, shape.rect.y, HAIRLINE, EAR_RADIUS);
                    let radii = Radii::default();
                    p.fill_shape(ShapeDip { rect, radii }, fill);
                }
                // Kulak yayının gövde içinde kalan ucu (gövde clip'i fazlasını keser).
                p.notch_ear_lines(shape.rect, EAR_RADIUS, line, HAIRLINE);
            }
        })?;
        let (wave, progress) = paint::decor(&ctx);
        if self.wave_applied != Some(wave) {
            g.surface.set_wave(wave)?;
            self.wave_applied = Some(wave);
        }
        let key = progress.map(|(_, k)| k);
        if self.progress_applied != Some(key) {
            g.surface.set_progress(progress.map(|(s, _)| s))?;
            self.progress_applied = Some(key);
        }
        // Söz satırları (M-06): satır ya da konum değişince katman yeniden kurulur ve yeni
        // yerine kayar. Compositor oynatır, uygulama kare üretmez.
        let layer = paint::layer(&ctx);
        if let Some(slide) =
            self.lines
                .update(layer.map(|(_, k)| k), crate::panel::LINE_STEP, ctx.now)
        {
            let spec = layer.map(|(rect, _)| ng_render::LayerSpec {
                rect,
                slide_from: slide,
                duration: scroll::SLIDE,
            });
            g.surface
                .set_layer(spec, |p| paint::lyric_lines(p, &ctx, slide))?;
        }
        g.surface.set_decor_opacity(1.0)?;
        Ok(())
    }

    /// Cam görünürlüğü (saydamlık efektleri / güç tasarrufu değişince) ve kenar görünümü.
    pub fn apply_glass(&self, glass_on: bool) -> ng_render::Result<()> {
        let look = self.layout.look;
        if let Some(b) = &self.backdrop {
            b.set_visible(glass_on)?;
            b.set_edges(tokens::color::STROKE.at(look), HAIRLINE)?;
            b.set_shape(self.layout.shape(self.machine.phase()))?;
        }
        Ok(())
    }

    /// Cihaz kaybından sonra şekil yerleşmiş haliyle yeniden başlar.
    pub fn reset_motion(&mut self) {
        let shape = self.layout.shape(self.machine.phase());
        self.motion = ShapeMotion::new(
            spring(self.layout.look, SpringKind::Open),
            shape,
            Instant::now(),
        );
        self.animating = false;
    }
}

/// Gövde ekranın üst kenarına yapışık mı (kulaklar yalnızca o zaman).
fn attached(shape: ShapeDip) -> bool {
    shape.rect.y <= 0.5 && shape.radii.top <= 0.5
}

/// Kulakların kenar çizgisi: yalnızca gövde çizgisi belirgin olan Yüksek Kontrast'ta.
fn ear_outline(look: Look) -> Option<Color> {
    (look.theme == ng_theme::Theme::YuksekKontrast).then(|| tokens::color::STROKE.at(look))
}

/// Efekt penceresine gölgeyi çizer. Gölge saydam dolgunun arkasında görünmez (Figma
/// varsayılanı), bu yüzden şeklin içi kesilir.
fn paint_effects(
    effects: &mut Surface,
    look: Look,
    shape: ShapeDip,
    glow: Option<Color>,
    ears: Option<Color>,
    ear_line: Option<Color>,
) -> ng_render::Result<()> {
    let on = look.shadow();
    let color = tokens::color::SHADOW.at(look);
    effects.draw(|p| {
        if let Some(c) = ears {
            let mut b = shape.rect;
            b.x += EFFECT_PAD;
            p.notch_ears(b, EAR_RADIUS, c);
            if let Some(line) = ear_line {
                p.notch_ear_lines(b, EAR_RADIUS, line, HAIRLINE);
            }
        }
        if !on && glow.is_none() {
            return;
        }
        // Notch penceresi koordinatlarından efekt penceresine: x + pay.
        let mut fx = shape;
        fx.rect.x += EFFECT_PAD;
        if on {
            p.drop_shadow(fx, color, SHADOW_RADIUS, SHADOW_OFFSET_Y);
        }
        // X-01: albüm renginde yumuşak parıltı (Figma 02/04 "parıltı açık").
        if let Some(c) = glow {
            p.glow(fx, c, GLOW_RADIUS);
        }
        p.cut_out(fx);
    })
}

/// Hedef şekil uygulanan bölgenin dışına taşıyor mu (bölge hemen genişlemeli).
fn grows(target: ShapeDip, region: ShapeDip) -> bool {
    let (t, r) = (target.rect, region.rect);
    t.x < r.x || t.y < r.y || t.right() > r.right() || t.bottom() > r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(w: f32, h: f32) -> ShapeDip {
        ShapeDip {
            rect: RectDip::new((436.0 - w) / 2.0, 14.0, w, h),
            radii: Radii::new(10.0, 10.0),
        }
    }

    #[test]
    fn region_grows_with_open_height_not_phase() {
        // Seçici açılınca durum Open kalır ama şekil 224 → 368 büyür: bölge hemen genişler.
        assert!(grows(s(420.0, 368.0), s(420.0, 224.0)));
        // Küçülürken bölge yerleşince daralır (animasyon başında değil).
        assert!(!grows(s(420.0, 224.0), s(420.0, 368.0)));
        assert!(grows(s(420.0, 168.0), s(190.0, 38.0)));
        assert!(!grows(s(190.0, 38.0), s(190.0, 38.0)));
    }
}
