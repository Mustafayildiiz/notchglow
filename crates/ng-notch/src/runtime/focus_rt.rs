// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Odak modunun çalışma zamanı (F-01..F-06, ADR 0021): karartma pencerelerini kurar,
//! aktif pencerenin altına yerleştirir ve kabuk olaylarıyla günceller. Polling yok;
//! kapalıyken ne pencere ne kanca tutar.

use std::rc::Rc;
use std::time::{Duration, Instant};

use ng_core::config::{self, FocusScope, Visibility};
use ng_core::hotkey::{self, HotkeySlot};
use ng_core::{PomodoroDetail, ViewState, logging};
use ng_platform::desktop::{self, App, Front};
use ng_platform::event_loop::APP_TIMER_BASE;
use ng_platform::geom::RectPx;
use ng_platform::hotkey::{HotkeyError, HotkeyHandle};
use ng_platform::monitor;
use ng_platform::shell::ProcessWatch;
use ng_platform::window::{Hwnd, PopupWindow};
use ng_render::{Gpu, RenderError, Scrim};
use ng_theme::{Color, tokens};

use super::{Notch, ViewTimer};
use crate::focus::{self, Auto, FADE, ID, Stage};
use crate::state::{Input, PULSE_HOLD, Phase, Timer};

pub(super) const FOCUS_HOTKEY_ID: i32 = 2;
/// Sönen karartmaların bırakılacağı an.
pub(super) const FOCUS_DROP_TIMER: u32 = APP_TIMER_BASE + 10;
const DROP_SLACK: Duration = Duration::from_millis(40);
const CLASS: &str = "NotchGlowFocusDim";

/// Bir monitörün karartması. Alan sırası bırakma sırasıdır: yüzey pencereden önce.
struct Layer {
    scrim: Scrim,
    window: PopupWindow,
    monitor: RectPx,
    born: Instant,
    /// Uygulanan delikler ve üstündeki pencere: değişmedikçe pencereye dokunulmaz
    /// (sürüklemede saniyede ~10 sinyal gelir).
    holes: Vec<RectPx>,
    above: Option<Hwnd>,
}

impl Layer {
    /// Belirme animasyonunun o anki opaklığı.
    fn opacity(&self) -> f32 {
        (self.born.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0)
    }
}

pub(super) struct FocusMode {
    cfg: config::Focus,
    on: bool,
    auto: Auto,
    /// Karartılan uygulamanın en son bilinen penceresi.
    app: Option<App>,
    /// `layers`in altına konduğu pencere.
    anchor: Option<Hwnd>,
    /// Altına yerleşilemeyen aktif pencere (yönetici izniyle çalışan uygulama; Windows
    /// izin vermez). Karartma onun üstüne, pencere boyunda delikle konur.
    covered: Option<Hwnd>,
    layers: Vec<Layer>,
    /// Sönmekte olan karartmalar.
    leaving: Vec<Layer>,
    /// Beyaz listedeki süreçlerin pencere olayları (F-03); yalnızca odak açıkken.
    watches: Vec<ProcessWatch>,
    /// Kayıtlı kısayol var mı (tepsi menüsünde yalnızca o zaman yazılır).
    hotkey: bool,
}

impl FocusMode {
    pub(super) fn new(cfg: &config::Focus, hotkeys: HotkeyHandle) -> Self {
        Self {
            cfg: cfg.clone(),
            on: false,
            auto: Auto::default(),
            app: None,
            anchor: None,
            covered: None,
            layers: Vec::new(),
            leaving: Vec::new(),
            watches: Vec::new(),
            hotkey: register(hotkeys, &cfg.hotkey),
        }
    }

    pub(super) fn on(&self) -> bool {
        self.on
    }

    /// Kayıtlı kısayolun yazımı; kayıt yoksa boş.
    pub(super) fn hotkey(&self) -> &str {
        if self.hotkey { &self.cfg.hotkey } else { "" }
    }
}

/// F-06 kısayolu; boş yazım kapalı demektir.
fn register(hotkeys: HotkeyHandle, spec: &str) -> bool {
    if spec.is_empty() {
        hotkey::set_blocked(HotkeySlot::Focus, false);
        return false;
    }
    match hotkeys.register(FOCUS_HOTKEY_ID, spec) {
        Ok(()) => {
            logging::info("focus", "hotkey_registered");
            hotkey::set_blocked(HotkeySlot::Focus, false);
            true
        }
        Err(e) => {
            logging::warn("focus", e.kind());
            hotkey::set_blocked(HotkeySlot::Focus, e == HotkeyError::InUse);
            false
        }
    }
}

fn window_error() -> RenderError {
    RenderError::new("focus_window", 0)
}

impl Notch {
    /// F-06: kullanıcının açıp kapatması (panel, tepsi, kısayol).
    pub(super) fn toggle_focus(&mut self) {
        self.focus.auto.manual();
        self.set_focus(!self.focus.on);
    }

    /// F-05: Pomodoro görünümü geldi ya da gitti.
    pub(super) fn focus_stage(&mut self, detail: Option<PomodoroDetail>) {
        let FocusMode { cfg, on, auto, .. } = &mut self.focus;
        if let Some(to) = auto.stage(Stage::of(detail), *on, cfg.auto) {
            self.set_focus(to);
        }
    }

    pub(super) fn set_focus(&mut self, on: bool) {
        if self.focus.on == on {
            return;
        }
        self.focus.on = on;
        logging::info("focus", if on { "focus_on" } else { "focus_off" });
        self.update_location_hook();
        if on {
            self.focus_sync(true);
        } else {
            self.focus.app = None;
            self.focus.watches.clear();
            self.focus_leave();
        }
        // Panel düğmesi ve tepsi satırı durumu gösterir.
        self.repaint_settled();
        self.redraw_menu();
    }

    /// Kapanışta kısayol ve zamanlayıcı bırakılır; pencereler alanla birlikte düşer.
    pub(super) fn focus_release(&mut self) {
        if self.focus.hotkey {
            self.hotkeys.unregister(FOCUS_HOTKEY_ID);
        }
        self.timers.stop(FOCUS_DROP_TIMER);
    }

    /// Kısayol yakalanırken ayarlar penceresi tuşları görebilsin diye global kısayollar
    /// bırakılır; yakalama bitince şimdiki ayarla yeniden kaydedilir (S-08).
    pub fn hold_hotkeys(&mut self, hold: bool) {
        self.hotkeys.unregister(super::HOTKEY_ID);
        if self.focus.hotkey {
            self.hotkeys.unregister(FOCUS_HOTKEY_ID);
            self.focus.hotkey = false;
        }
        if self.screenshot_hotkey_ok {
            self.hotkeys.unregister(super::SCREENSHOT_HOTKEY_ID);
            self.screenshot_hotkey_ok = false;
        }
        if !hold {
            super::register_hotkey(self.hotkeys, &self.cfg);
            self.focus.hotkey = register(self.hotkeys, &self.focus.cfg.hotkey);
            self.screenshot_hotkey_ok =
                super::register_screenshot_hotkey(self.hotkeys, &self.screenshot_hotkey);
        }
    }

    /// Ayar dosyasındaki `[screenshot]` kısayolu değişti (`X-10`).
    pub fn apply_screenshot(&mut self, cfg: &config::Screenshot) {
        if self.screenshot_hotkey != cfg.hotkey {
            if self.screenshot_hotkey_ok {
                self.hotkeys.unregister(super::SCREENSHOT_HOTKEY_ID);
            }
            self.screenshot_hotkey = cfg.hotkey.clone();
            self.screenshot_hotkey_ok =
                super::register_screenshot_hotkey(self.hotkeys, &self.screenshot_hotkey);
        }
    }

    /// Ayar dosyasındaki `[focus]` bölümü değişti.
    pub fn apply_focus(&mut self, cfg: &config::Focus) {
        if self.focus.cfg.hotkey != cfg.hotkey {
            if self.focus.hotkey {
                self.hotkeys.unregister(FOCUS_HOTKEY_ID);
            }
            self.focus.hotkey = register(self.hotkeys, &cfg.hotkey);
        }
        self.focus.cfg = cfg.clone();
        if self.focus.on {
            self.focus_sync(false);
        }
        self.redraw_menu();
    }

    /// Konum olayları Akıllı modda ve odak açıkken gerekir (ADR 0011).
    pub(super) fn update_location_hook(&mut self) {
        let on = self.cfg.visibility == Visibility::Smart || self.focus.on;
        self._hooks.set_location(on);
    }

    /// Karartmayı ön plandaki uygulamaya göre günceller. `starting`: odak yeni açıldı.
    pub(super) fn focus_sync(&mut self, starting: bool) {
        let r = self.focus_update(starting);
        self.report(r);
    }

    pub(super) fn focus_update(&mut self, starting: bool) -> ng_render::Result<()> {
        if !self.focus.on {
            return Ok(());
        }
        let app = match desktop::front() {
            Front::App(a) => Some(a),
            Front::Desktop => None,
            Front::Keep => match self.focus.app {
                Some(a) => Some(a).filter(|a| desktop::on_screen(a.anchor)),
                // Açılırken öne notch ya da menü geçmiş olabilir.
                None if starting => desktop::first_app(),
                None => None,
            },
        };
        self.focus.app = app;
        let Some(app) = app else {
            self.focus.watches.clear();
            self.focus_leave();
            return Ok(());
        };
        let monitors: Vec<RectPx> = match self.focus.cfg.scope {
            FocusScope::All => monitor::all().iter().map(|m| m.rect).collect(),
            FocusScope::Active => monitor::of_window(app.window)
                .map(|m| m.rect)
                .into_iter()
                .collect(),
        };
        let stack = if self.focus.cfg.allow.is_empty() {
            Vec::new()
        } else {
            desktop::below(app.anchor)
        };
        self.watch_allowed(&stack);
        let covered = self.focus.covered == Some(app.anchor);
        let own: Vec<RectPx> = if covered {
            [app.anchor, app.window]
                .into_iter()
                .filter_map(desktop::frame_of)
                .collect()
        } else {
            Vec::new()
        };
        let holes: Vec<Vec<RectPx>> = monitors
            .iter()
            .map(|m| {
                let mut h = focus::holes(&stack, &self.focus.cfg.allow, *m);
                h.extend(focus::window_holes(&own, *m));
                h
            })
            .collect();
        let top = (!app.topmost && !covered).then_some(app.anchor);
        let same = self.focus.layers.len() == monitors.len()
            && self
                .focus
                .layers
                .iter()
                .zip(&monitors)
                .all(|(l, m)| l.monitor == *m)
            && self.focus.anchor == Some(app.anchor);
        if same {
            let mut above = top;
            for (l, h) in self.focus.layers.iter_mut().zip(holes) {
                if l.holes != h {
                    if !l
                        .window
                        .set_holes((l.monitor.width(), l.monitor.height()), &h)
                    {
                        logging::warn("focus", "holes_failed");
                    }
                    l.holes = h;
                }
                // Z sırası başkasınca değişebilir: yerleştirme yalnızca gerekince.
                if l.above != above || !l.window.follows(above) {
                    if l.window.place_after(above).is_err() {
                        return self.focus_cover(app, above, window_error());
                    }
                    l.above = above;
                }
                above = Some(l.window.hwnd());
            }
            return Ok(());
        }
        let Some(gpu) = self.gpu.clone() else {
            return Ok(());
        };
        let color = tokens::color::FOCUS_SCRIM.at(self.look);
        let mut layers = Vec::with_capacity(monitors.len());
        let mut above = top;
        for (m, h) in monitors.iter().zip(&holes) {
            let l = match layer(&gpu, *m, h, color, above) {
                Ok(l) => l,
                Err(e) => return self.focus_cover(app, above, e),
            };
            above = Some(l.window.hwnd());
            layers.push(l);
        }
        for l in &layers {
            l.scrim.animate(&focus::fade_in())?;
        }
        // F-04: yenisi belirirken eskisi söner; aynı monitörde toplam karanlık sabit kalır.
        let old = std::mem::replace(&mut self.focus.layers, layers);
        for l in &old {
            let from = l.opacity();
            let curve = if monitors.contains(&l.monitor) {
                focus::cross_out(color.a, from)
            } else {
                focus::fade_out(from)
            };
            l.scrim.animate(&curve)?;
        }
        self.focus.anchor = Some(app.anchor);
        self.focus_retire(old)
    }

    /// Aktif pencerenin altına yerleşilemedi: bir kez, üstüne delikle konarak denenir.
    fn focus_cover(
        &mut self,
        app: App,
        above: Option<Hwnd>,
        error: RenderError,
    ) -> ng_render::Result<()> {
        if above != Some(app.anchor) {
            return Err(error);
        }
        logging::info("focus", "anchor_covered");
        self.focus.covered = Some(app.anchor);
        self.focus_update(false)
    }

    /// Bütün karartmaları söndürür.
    fn focus_leave(&mut self) {
        self.focus.anchor = None;
        if self.focus.layers.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.focus.layers);
        let r = old
            .iter()
            .try_for_each(|l| l.scrim.animate(&focus::fade_out(l.opacity())))
            .and_then(|()| self.focus_retire(old));
        self.report(r);
    }

    fn focus_retire(&mut self, old: Vec<Layer>) -> ng_render::Result<()> {
        // Hızlı geçişte daha eski sönenler hemen bırakılır.
        self.focus.leaving = old;
        if let Some(g) = &self.gpu {
            g.commit()?;
        }
        self.timers.start(FOCUS_DROP_TIMER, FADE + DROP_SLACK);
        Ok(())
    }

    pub(super) fn focus_drop_leaving(&mut self) {
        self.timers.stop(FOCUS_DROP_TIMER);
        self.focus.leaving.clear();
    }

    /// Karartmalar bir sonraki [`Self::focus_sync`] ile çapraz geçişle yenilenir (tema
    /// değişimi).
    pub(super) fn focus_invalidate(&mut self) {
        self.focus.anchor = None;
    }

    /// Karartmaları geçişsiz bırakır (cihaz kaybı); sonraki
    /// [`Self::focus_sync`] yeniden kurar.
    pub(super) fn focus_reset(&mut self) {
        self.focus_drop_leaving();
        self.focus.layers.clear();
        self.focus.anchor = None;
    }

    /// F-03: beyaz listedeki pencere taşınır ya da kapanırsa delik güncellenir.
    fn watch_allowed(&mut self, stack: &[desktop::Window]) {
        let mut pids: Vec<u32> = stack
            .iter()
            .filter(|w| focus::allowed(&w.exe, &self.focus.cfg.allow))
            .map(|w| w.pid)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        self.focus.watches.retain(|w| pids.contains(&w.pid()));
        for pid in pids {
            if !self.focus.watches.iter().any(|w| w.pid() == pid) {
                self.focus.watches.extend(ProcessWatch::new(pid));
            }
        }
    }

    /// Bildirimi kalıcı gösterir (görsel karşılaştırma; durum makinesi kullanılmaz).
    pub(super) fn focus_hold_toast(&mut self) {
        let view = self.focus_toast_view();
        for i in 0..self.views.len() {
            self.views[i].pulse = Some((ID, view.clone()));
            self.reveal(i);
        }
        self.force(Phase::Short);
    }

    fn focus_toast_view(&self) -> ViewState {
        let text = if self.focus.on {
            &self.texts.focus.toast_on
        } else {
            &self.texts.focus.toast_off
        };
        ViewState {
            icon: ID,
            primary: text.clone(),
            ..ViewState::default()
        }
    }

    /// F-06: kısayolla açıp kapatınca kısa genişleme. Üst üste binmez, yenisiyle değişir.
    pub(super) fn focus_toast(&mut self) {
        let view = self.focus_toast_view();
        for i in 0..self.views.len() {
            let is_same = {
                let v = &mut self.views[i];
                v.pulses.retain(|(m, _)| *m != ID);
                v.machine.phase() == Phase::Short && v.pulse.as_ref().is_some_and(|p| p.0 == ID)
            };
            if is_same {
                self.views[i].pulse = Some((ID, view.clone()));
                self.timers
                    .start(ViewTimer::Machine(Timer::Pulse).id(i), PULSE_HOLD);
                self.settle(i);
                continue;
            }
            if !self.triggers.auto_open || !self.reveal_for_pulse(i) {
                continue;
            }
            let v = &mut self.views[i];
            if v.machine.phase() == Phase::Closed && !v.pointer_in {
                v.pulse = Some((ID, view.clone()));
            } else {
                v.pulses.push_back((ID, view.clone()));
            }
            self.step(i, Input::Pulse);
        }
    }
}

fn layer(
    gpu: &Rc<Gpu>,
    monitor: RectPx,
    holes: &[RectPx],
    color: Color,
    above: Option<Hwnd>,
) -> ng_render::Result<Layer> {
    let window = PopupWindow::new_dim(CLASS, monitor).map_err(|_| window_error())?;
    let size = (monitor.width(), monitor.height());
    if !window.set_holes(size, holes) {
        logging::warn("focus", "holes_failed");
    }
    let scrim = Scrim::new(
        gpu,
        window.hwnd(),
        (size.0.max(1) as u32, size.1.max(1) as u32),
        color,
    )?;
    // Pencere görünür olduğunda henüz içeriği işlenmemiştir; yerleştirme sonra yapılır.
    window.show();
    window.place_after(above).map_err(|_| window_error())?;
    Ok(Layer {
        scrim,
        window,
        monitor,
        born: Instant::now(),
        holes: holes.to_vec(),
        above,
    })
}
