// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Notch çalışma zamanı: durum makinesini, görünürlük kararını, öncelik seçicisini ve
//! platform olaylarını birbirine bağlar (N-01..N-11).
//!
//! `Notch` bir `Module` değildir (ADR 0008): pencereleri ve GPU'yu sahiplenir. Uygulama
//! döngüsü sinyalleri ve olay yolundaki olayları ona iletir; panik uygulamada
//! `catch_unwind` ile yakalanır.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_core::config::{self, MonitorMode, Visibility};
use ng_core::hotkey::{self, HotkeySlot};
use ng_core::{
    AgentLight, Command, Event, EventSender, LyricLine, LyricsCommand, LyricsState, MediaCommand,
    ModuleId, PomodoroCommand, PomodoroDetail, TrackKey, ViewState, Waker, logging,
};
use ng_platform::event_loop::{APP_TIMER_BASE, EventLoop, HwndWaker, TimerHandle};
use ng_platform::geom::RectPx;
use ng_platform::hotkey::{HotkeyError, HotkeyHandle};
use ng_platform::monitor::{self, MonitorInfo};
use ng_platform::shell::{self, AppBar, FullscreenHint, ShellEvents, ShellHooks};
use ng_platform::window::{Hwnd, WindowMsg};
use ng_render::backdrop::{EffectsWatch, WinrtCompositor, effects_available};
use ng_render::{Gpu, RenderError};
use ng_theme::Look;

use crate::layout::look_of;
use crate::paint::{self, LyricsPane, Texts, Ui};
use crate::panel::{self, Hit, LyricsLayout};
use crate::placement;
use crate::priority::Selector;
use crate::scroll::{BROWSE_BACK, Scroll};
use crate::state::{Effect, Input, Phase, SpringKind, Timer, Triggers};
use crate::system;
use crate::update::NOTICE_HOLD;
use crate::view::{Inbox, Src, Style, View};

mod float_rt;
mod focus_rt;
mod kbd_rt;
mod menu_rt;
mod privacy_rt;
mod reply_rt;
mod update_rt;
mod volume_rt;
use crate::visibility::{self, Env, Show};
use float_rt::{FLOAT_ID, FloatView};
use focus_rt::{FOCUS_DROP_TIMER, FOCUS_HOTKEY_ID, FocusMode};
use menu_rt::MenuView;
use volume_rt::{Owner, VOLUME_ID, VolumeBar};

/// Working set kırpma gecikmesi (ADR 0004).
pub const TRIM_DELAY: Duration = Duration::from_secs(2);
/// Şeride gelen fare notch'u bu süre görünür tutar; fare notch'a girerse ilgi sürer.
pub const PEEK_GRACE: Duration = Duration::from_millis(1500);
/// Açık panelde süre etiketi bu aralıkla yenilenir (yalnızca açıkken ve çalarken; NF-04).
pub const CLOCK_TICK: Duration = Duration::from_secs(1);
/// Göz kırpmada gözün kapalı kaldığı süre.
const BLINK_HOLD: Duration = Duration::from_millis(140);
/// Işıl'ın dans karesi süresi (yaklaşık 14 kare/sn).
const DANCE_STEP: Duration = Duration::from_millis(70);
/// Dakika zamanlayıcısı dakika başından biraz sonra çalsın (erken çalıp eski dakikayı
/// çizmesin).
const MINUTE_SLACK: Duration = Duration::from_millis(40);
/// Ses dalgası kapalı ve hover'da bu kadar oynar, sonra durgun kalır. Sürekli animasyon
/// DWM'e tek çekirdeğin ~%17'si kadar yük getiriyordu (ölçüm ve kullanıcı kararı
/// 2026-11-29; `docs/olcumler.md` "DWM yükü"). Açık panelde sürekli oynar.
pub const WAVE_BURST: Duration = Duration::from_secs(5);
/// Satır zamanlayıcısı satır değişiminden bu kadar sonra çalar (zaman damgasına tam
/// denk gelip eski satırı yeniden çizmesin).
const LYRIC_SLACK: Duration = Duration::from_millis(15);
/// Şarkıyı sunan ve sözleri veren modüller (ADR 0008 eki 2).
const MEDIA: ModuleId = "media";
const LYRICS: ModuleId = "lyrics";
use crate::agent::{self, ID as AGENT};
use crate::calendar::{self, ID as CALENDAR};
use crate::notify::{self, ID as NOTIFY};
use crate::pomodoro::{self, ID as POMODORO};
use crate::shelf::{self, ID as SHELF};
use crate::tools::{self, ID as TOOLS};

const TRIM_TIMER: u32 = APP_TIMER_BASE + 1;
const DEBUG_TIMER: u32 = APP_TIMER_BASE + 2;
const REBUILD_TIMER: u32 = APP_TIMER_BASE + 3;
/// Süzülen söz penceresinin satır ve süre etiketi zamanlayıcısı (M-07).
const FLOAT_TIMER: u32 = APP_TIMER_BASE + 4;
/// Tekerlekle gezdikten sonra etkin satıra dönüş (notch ve süzülen pencere).
const BROWSE_TIMER: u32 = APP_TIMER_BASE + 5;
const FLOAT_BROWSE_TIMER: u32 = APP_TIMER_BASE + 6;
/// Süzülen pencerede kontrollerin açılıp kapanma yayının sonu.
const FLOAT_DRAWER_TIMER: u32 = APP_TIMER_BASE + 20;
/// Ses çubuğu: tutamaçta bekleme, fare çekilince kapanma, kapanışın sonu.
const VOLUME_DWELL_TIMER: u32 = APP_TIMER_BASE + 7;
const VOLUME_CLOSE_TIMER: u32 = APP_TIMER_BASE + 8;
const VOLUME_DROP_TIMER: u32 = APP_TIMER_BASE + 9;
/// Görünüm zamanlayıcıları: taban + görünüm sırası × 16 + tür.
const VIEW_TIMER_BASE: u32 = APP_TIMER_BASE + 0x100;
const HOTKEY_ID: i32 = 1;
pub(super) const SCREENSHOT_HOTKEY_ID: i32 = 3;
/// Yakalama sonrası bildirim kartının ekranda kalma süresi (`X-10`, Figma `123:5382`).
const CAPTURE_TOAST_HOLD: Duration = Duration::from_secs(4);
/// Uygulama bildirimi kısa genişlemesinin ekranda kalma süresi (`U-01`, 4 sn).
const APP_NOTICE_HOLD: Duration = Duration::from_secs(4);

fn register_screenshot_hotkey(hotkeys: HotkeyHandle, spec: &str) -> bool {
    let spec = spec.trim();
    if spec.is_empty() {
        hotkey::set_blocked(HotkeySlot::Screenshot, false);
        return false;
    }
    match hotkeys.register(SCREENSHOT_HOTKEY_ID, spec) {
        Ok(()) => {
            hotkey::set_blocked(HotkeySlot::Screenshot, false);
            logging::info("screenshot", "hotkey_registered");
            true
        }
        Err(e) => {
            hotkey::set_blocked(HotkeySlot::Screenshot, e == HotkeyError::InUse);
            logging::warn("screenshot", e.kind());
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewTimer {
    Machine(Timer),
    Settle,
    Peek,
    Hide,
    /// Açık paneldeki süre etiketi (M-04).
    Clock,
    /// Ses dalgasının kısa oynama süresi bitti.
    Wave,
    /// Söz görünümünde sonraki satırın zamanı geldi (M-06).
    Lyric,
    /// Kapalı hapın saati: dakika başı (tasarım v2).
    Minute,
    /// Işıl göz kırpar (X-11): kırpma anı ve gözün açılması.
    Blink,
    /// Işıl'ın dans karesi değişir (müzik çalarken, kapalı notch).
    Dance,
}

impl ViewTimer {
    const ALL: [ViewTimer; 12] = [
        ViewTimer::Machine(Timer::Dwell),
        ViewTimer::Machine(Timer::Close),
        ViewTimer::Machine(Timer::Pulse),
        ViewTimer::Settle,
        ViewTimer::Peek,
        ViewTimer::Hide,
        ViewTimer::Clock,
        ViewTimer::Wave,
        ViewTimer::Lyric,
        ViewTimer::Minute,
        ViewTimer::Blink,
        ViewTimer::Dance,
    ];

    const fn code(self) -> u32 {
        match self {
            ViewTimer::Machine(Timer::Dwell) => 0,
            ViewTimer::Machine(Timer::Close) => 1,
            ViewTimer::Machine(Timer::Pulse) => 2,
            ViewTimer::Settle => 3,
            ViewTimer::Peek => 4,
            ViewTimer::Hide => 5,
            ViewTimer::Clock => 6,
            ViewTimer::Wave => 7,
            ViewTimer::Lyric => 8,
            ViewTimer::Minute => 9,
            ViewTimer::Blink => 10,
            ViewTimer::Dance => 11,
        }
    }

    fn id(self, slot: usize) -> u32 {
        VIEW_TIMER_BASE + slot as u32 * 16 + self.code()
    }

    fn parse(id: u32) -> Option<(usize, ViewTimer)> {
        let rel = id.checked_sub(VIEW_TIMER_BASE)?;
        let (slot, code) = ((rel / 16) as usize, rel % 16);
        ViewTimer::ALL
            .into_iter()
            .find(|t| t.code() == code)
            .map(|t| (slot, t))
    }
}

/// Geliştirici seçenekleri (`app/notchglow` `dev` özelliği; üründe hepsi kapalı).
#[derive(Debug, Clone, Copy, Default)]
pub struct DevOptions {
    /// İlk geçişte GPU cihaz kaybını taklit et.
    pub simulate_lost: bool,
    /// Cam temasını ton + gren yedeğiyle başlat.
    pub no_glass: bool,
    /// Açılışta bu duruma geç (görsel karşılaştırma). Durum makinesi kullanılmaz.
    pub state: Option<Phase>,
    /// 1,2 s arayla bu kadar aç/kapa (ölçüm).
    pub toggles: u32,
    /// 400 ms arayla aktif monitörü değiştirip görünümleri bu kadar kez yeniden kur
    /// (Aktif monitör modundaki yeniden kurulum yolunun sızıntı denetimi).
    pub rebuilds: u32,
    /// Açık panel söz görünümüyle başlasın (görsel karşılaştırma).
    pub lyrics: bool,
    /// Süzülen söz penceresi açık başlasın; `state.toml` okunmaz ve yazılmaz.
    pub float: bool,
    /// Ses çubuğu açık başlasın (açık panelin ya da süzülen pencerenin altında).
    pub volume: bool,
    /// Tepsi menüsü bu ekran noktasında açık başlasın; odak kaybında kapanmaz.
    pub tray_menu: Option<(i32, i32)>,
    /// `tray_menu` tema sayfasında açılsın.
    pub tray_theme_page: bool,
    /// Odak modu açık başlasın (görsel karşılaştırma, ölçüm).
    pub focus: bool,
    /// Odak modunun kısayol bildirimi ekranda kalsın (görsel karşılaştırma).
    pub focus_toast: bool,
    /// Işıl bu durumda dursun (agent durumları için kaynak gelene kadar görsel karşılaştırma).
    pub mood: Option<crate::firefly::Mood>,
}

/// Saydamlık ya da güç tasarrufu değişince notch'u uyandırır (ADR 0006).
fn watch_effects(changed: &Arc<AtomicBool>, waker: HwndWaker) -> Option<EffectsWatch> {
    let flag = Arc::clone(changed);
    EffectsWatch::new(move || {
        flag.store(true, Ordering::Release);
        waker.wake();
    })
    .ok()
}

/// Notch kısayolunu (N-04) açıksa kaydeder.
pub(super) fn register_hotkey(hotkeys: HotkeyHandle, cfg: &config::Notch) {
    let mut blocked = false;
    if cfg.triggers.hotkey {
        match hotkeys.register(HOTKEY_ID, &cfg.hotkey) {
            Ok(()) => logging::info("notch", "hotkey_registered"),
            Err(e) => {
                blocked = e == HotkeyError::InUse;
                logging::warn("notch", e.kind());
            }
        }
    }
    // Ayarlar penceresi çakışmayı gösterir (S-08).
    hotkey::set_blocked(HotkeySlot::Notch, blocked);
}

pub struct Notch {
    cfg: config::Notch,
    /// X-01 parıltısı (`[media] glow`).
    glow_on: bool,
    /// Dalgalı ilerleme (`[media] progress_style`).
    wave_progress: bool,
    texts: Texts,
    /// Son medya sunumu çalıyor muydu ve hangi parçaydı (ses dalgasının kısa oynaması).
    last_live: bool,
    last_track: Option<(String, String)>,
    /// Son söz sonucu ve ait olduğu şarkı (M-06, ADR 0008 eki 2).
    lyrics: Option<(TrackKey, LyricsState)>,
    /// Açık panel söz görünümünde (oturum boyunca hatırlanır; medya gidince sıfırlanır).
    lyrics_view: bool,
    /// Açık bir panel agent sayfasını gösteriyor.
    agent_open: bool,
    /// Açık bir panel raf/pano sayfasını gösteriyor.
    shelf_open: bool,
    /// Yanıt yazımı (ADR 0037).
    typing: Option<reply_rt::Typing>,
    /// Sözlerde tekerlekle gezilen yer.
    lyrics_scroll: Scroll,
    /// Işıl'ın gözü kapalı (göz kırpma anı).
    blink: bool,
    /// Göz kırpma zamanlayıcısı kurulu görünümler (bit = görünüm sırası).
    blink_armed: u32,
    /// Dans zamanlayıcısı kurulu görünümler (bit = görünüm sırası).
    dance_armed: u32,
    /// Dans sürüyor (müzik çalıyor, hap görünüyor): kare saatten çıkar. `dance_armed`'dan ayrıdır,
    /// çünkü zamanlayıcı tetiklenince o bit çizimden önce temizlenir.
    dancing: u32,
    started: Instant,
    /// `[media] dancer`: müzikte Işıl dalganın yerinde.
    dancer_cfg: bool,
    /// Işıl'ı zorla bu durumda göster (`DevOptions::mood`).
    dev_mood: Option<crate::firefly::Mood>,
    /// Sayfalar arası tekerlek gezinmesi: biriken tekerlek adımı ve son geçiş anı.
    page_acc: i32,
    page_at: Option<Instant>,
    /// Söz modülüne son bildirilen "sözler ekranda" (ADR 0013: istek yalnızca o zaman).
    lyrics_want: bool,
    /// Notch'tan modüllere komutlar (ADR 0008).
    events: EventSender,
    look: Look,
    triggers: Triggers,
    timers: TimerHandle,
    waker: HwndWaker,
    hotkeys: HotkeyHandle,
    /// Kancalar notch yaşadıkça kurulu kalır (bırakılınca kaldırılır).
    _hooks: ShellHooks,
    inbox: Inbox,
    effects_changed: Arc<AtomicBool>,
    glass_on: bool,
    selector: Selector,
    last_opened: Option<ModuleId>,
    /// Klavye gezinmesi (V-08) hangi görünümde sürüyor ve önceki ön plan penceresi.
    kbd_view: Option<usize>,
    kbd_float: bool,
    kbd_prev: Option<Hwnd>,
    /// Açık panelde sekmeden seçilen modül; panel kapanınca unutulur.
    tab: Option<ModuleId>,
    fullscreen_hint: FullscreenHint,
    /// Aktif monitör modunda notch'un bulunduğu monitör.
    active: Option<RectPx>,
    /// Kullanıcı notch'u tepsi simgesinden gizledi (T-24). Saklanmaz: yeniden başlatınca
    /// görünür.
    dismissed: bool,
    next_view_id: u32,
    dev: DevOptions,
    /// Oynatıcının son bilinen ses düzeyi (M-02).
    volume: Option<ng_core::Volume>,
    /// Fare hangi tutamacın üstünde.
    bar_hover: Option<Owner>,
    /// Panel yüksekliği değişirken kapanan çubuk yerleşince yeniden açılsın.
    bar_again: bool,
    /// `[lyrics]` ayarları (M-08) ve uygulamanın hatırladıkları (`state.toml`).
    lyrics_cfg: config::Lyrics,
    app_state: ng_core::state::AppState,
    state_path: Option<std::path::PathBuf>,
    // Bırakma sırası: süzülen pencere ve görünümler (pencereler, yüzeyler, cam) → GPU →
    // kompozitör.
    menu: Option<MenuView>,
    /// Güncelleme modülünün son durumu; hiç gelmediyse menüde satır yoktur (S-09).
    update: Option<ng_core::UpdateStatus>,
    bar: Option<VolumeBar>,
    float: Option<FloatView>,
    /// Odak modu ve karartma pencereleri (F-01..F-06).
    focus: FocusMode,
    /// Alt görev çubuğu açık mı (`T-24` menü etiketi için).
    taskbar_on: bool,
    /// Ekran görüntüsü kısayolu (`X-10`).
    screenshot_hotkey: String,
    screenshot_hotkey_ok: bool,
    views: Vec<View>,
    gpu: Option<Rc<Gpu>>,
    /// Özelleştirme (V-06); `look` bununla birlikte kurulur.
    custom: config::Custom,
    /// Sistem pil durumu (B-01).
    battery: ng_platform::power::Battery,
    /// Sistem olayı kısa genişlemesinin gösterim süresi (E-01).
    system_hold: Duration,
    /// Kamera / mikrofon kullanım durumu ve nokta hover kartı (N-12).
    privacy: ng_core::PrivacyState,
    privacy_tip: Option<privacy_rt::PrivacyTip>,
    _appbar: Option<AppBar>,
    /// Yalnızca bulanıklığı olan temada tutulur.
    effects_watch: Option<EffectsWatch>,
    winrt: WinrtCompositor,
}

impl Notch {
    pub fn new(
        config: &config::Config,
        texts: Texts,
        events: EventSender,
        lp: &EventLoop,
        dev: DevOptions,
    ) -> Result<Self, &'static str> {
        let (cfg, media, lyrics) = (&config.notch, &config.media, &config.lyrics);
        // ADR 0006: dağıtıcı kuyruğu (STA) UI iş parçacığında her şeyden önce kurulur.
        let winrt = WinrtCompositor::new().map_err(|e| e.kind)?;
        let look = look_of(cfg, &config.custom);
        let waker = lp.waker();
        let effects_changed = Arc::new(AtomicBool::new(false));
        let has_glass = look.blur() > 0.0;
        let watch = has_glass
            .then(|| watch_effects(&effects_changed, waker))
            .flatten();
        let mut hooks = ShellHooks::install(lp);
        hooks.set_location(cfg.visibility == Visibility::Smart);
        let hotkeys = lp.hotkeys();
        register_hotkey(hotkeys, cfg);
        let screenshot_hotkey_ok = register_screenshot_hotkey(hotkeys, &config.screenshot.hotkey);
        let gpu = Gpu::new().map_err(|e| e.kind)?;
        gpu.set_text_scale(look.font_scale());
        let mut n = Self {
            cfg: cfg.clone(),
            custom: config.custom,
            glow_on: media.glow,
            wave_progress: media.progress_style == config::ProgressStyle::Wave,
            texts,
            last_live: false,
            last_track: None,
            lyrics: None,
            lyrics_view: dev.lyrics,
            lyrics_scroll: Scroll::default(),
            blink: false,
            blink_armed: 0,
            dance_armed: 0,
            dancing: 0,
            started: Instant::now(),
            dancer_cfg: media.dancer,
            dev_mood: dev.mood,
            page_acc: 0,
            page_at: None,
            lyrics_want: false,
            events,
            look,
            triggers: Triggers::from(&cfg.triggers),
            timers: lp.timers(),
            waker,
            hotkeys,
            _hooks: hooks,
            inbox: Rc::new(RefCell::new(VecDeque::new())),
            effects_changed,
            glass_on: has_glass && effects_available() && !dev.no_glass,
            selector: Selector::new(),
            last_opened: None,
            kbd_view: None,
            kbd_float: false,
            kbd_prev: None,
            tab: None,
            agent_open: false,
            shelf_open: false,
            typing: None,
            fullscreen_hint: shell::fullscreen_hint(),
            active: None,
            dismissed: false,
            next_view_id: 0,
            dev,
            volume: None,
            bar_hover: None,
            bar_again: dev.volume && !dev.float,
            lyrics_cfg: lyrics.clone(),
            app_state: ng_core::state::path()
                .filter(|_| !dev.float)
                .map(|p| ng_core::state::load(&p))
                .unwrap_or_default(),
            state_path: ng_core::state::path().filter(|_| !dev.float),
            menu: None,
            update: None,
            bar: None,
            float: None,
            focus: FocusMode::new(&config.focus, hotkeys),
            taskbar_on: config.taskbar.enabled,
            screenshot_hotkey: config.screenshot.hotkey.clone(),
            screenshot_hotkey_ok,
            views: Vec::new(),
            gpu: Some(gpu),
            battery: ng_platform::power::battery(),
            system_hold: Duration::from_millis(u64::from(config.system_events.duration_ms)),
            privacy: ng_core::PrivacyState::default(),
            privacy_tip: None,
            _appbar: AppBar::register(lp),
            effects_watch: watch,
            winrt,
        };
        n.active = shell::foreground()
            .filter(|f| !f.ignorable)
            .and_then(|f| monitor::of_window(f.hwnd))
            .map(|m| m.rect);
        n.build_views()?;
        n.refresh_cover();
        n.reevaluate_all();
        if let Some(phase) = dev.state {
            // Görünürlük kararı atlanır (görsel karşılaştırma): hepsi gösterilir.
            for i in 0..n.views.len() {
                n.reveal(i);
            }
            n.force(phase);
        }
        if dev.rebuilds > 0 {
            n.timers.start(REBUILD_TIMER, Duration::from_millis(400));
        }
        if dev.float {
            n.open_float();
            if dev.volume {
                n.open_volume(Owner::Float);
            }
        }
        if let Some((x, y)) = dev.tray_menu {
            n.open_menu(x, y);
            if dev.tray_theme_page {
                n.open_theme_page();
            }
        }
        if dev.focus {
            n.set_focus(true);
        }
        if dev.focus_toast {
            n.focus_hold_toast();
        }
        if dev.toggles > 0 {
            n.timers.start(DEBUG_TIMER, Duration::from_millis(1200));
        }
        Ok(n)
    }

    fn style(&self) -> Style {
        Style {
            look: self.look,
            glass_on: self.glass_on,
            glow: self.glow_on,
            wave_progress: self.wave_progress,
            volume: self.volume,
            others: self.selector.select(&self.cfg.priority).secondary.is_some(),
            focus_on: self.focus.on(),
            mascot: self.mascot(),
            dancer: self.dancer(),
            idle_content: self.cfg.idle_content,
            battery: self.battery,
            privacy: (
                !self.privacy.camera.is_empty(),
                !self.privacy.microphone.is_empty(),
            ),
        }
    }

    /// Müzik çalarken dalganın yerindeki Işıl; ayarlardan kapalıysa `None` (dalga çizilir).
    fn dancer(&self) -> Option<crate::firefly::Pose> {
        use crate::firefly::{Mood, Pose};
        if !self.dancer_cfg {
            return None;
        }
        let mood = if self.focus.on() {
            Mood::Focus
        } else {
            Mood::Idle
        };
        Some(if self.dancing != 0 {
            let step = self.started.elapsed().as_millis() / DANCE_STEP.as_millis();
            Pose::dancing(mood, (step % u128::from(Pose::DANCE_FRAMES)) as u32)
        } else {
            Pose {
                mood,
                ..Pose::default()
            }
        })
    }

    /// Kapalı notch'taki Işıl'ın duruşu; ayarlardan kapalıysa `None` (X-03).
    fn mascot(&self) -> Option<crate::firefly::Pose> {
        use crate::firefly::{Mood, Pose};
        if !self.cfg.mascot {
            return None;
        }
        // Agent ışığı yanarken Işıl onun duruşunu alır (Figma "Maskot — agent çalışırken").
        let working = self
            .selector
            .get(AGENT)
            .and_then(|p| p.view.agent())
            .filter(|d| d.lit)
            .and_then(|d| d.light())
            .and_then(|l| match l {
                ng_core::AgentLight::Running => Some(Mood::Working),
                ng_core::AgentLight::Waiting => Some(Mood::Asking),
                ng_core::AgentLight::Error => Some(Mood::Failed),
                ng_core::AgentLight::Done => None,
            });
        let mood = self.dev_mood.or(working).unwrap_or(if self.focus.on() {
            Mood::Focus
        } else {
            Mood::Idle
        });
        Some(Pose {
            mood,
            blink: self.blink,
            ..Pose::default()
        })
    }

    /// Monitör moduna göre görünümleri (yeniden) kurar (N-05).
    fn build_views(&mut self) -> Result<(), &'static str> {
        for slot in 0..self.views.len() {
            for t in ViewTimer::ALL {
                self.timers.stop(t.id(slot));
            }
        }
        self.close_menu();
        self.close_privacy_tip();
        self.drop_volume();
        self.bar_hover = None;
        self.views.clear();
        self.inbox.borrow_mut().clear();
        let mons = monitor::all();
        let active = self
            .active
            .and_then(|r| mons.iter().position(|m| m.rect == r));
        let picks =
            placement::monitors_for(self.cfg.monitor, &mons, active, &self.cfg.monitor_device);
        let picks: Vec<MonitorInfo> = if picks.is_empty() {
            monitor::primary().into_iter().collect()
        } else {
            picks.into_iter().map(|i| mons[i]).collect()
        };
        for m in picks {
            self.next_view_id += 1;
            let v = View::new(
                self.next_view_id,
                m,
                self.look,
                self.triggers,
                self.gpu.as_ref(),
                &self.winrt,
                &self.inbox,
                self.waker,
            )?;
            v.apply_glass(self.glass_on).map_err(|e| e.kind)?;
            self.views.push(v);
        }
        let style = self.style();
        for i in 0..self.views.len() {
            let content = self.content_for(i);
            let pane = lyrics_pane(
                &self.lyrics,
                self.lyrics_view,
                self.lyrics_scroll,
                content.as_ref(),
            );
            let r = self.views[i].settle(style, content.as_ref(), pane, &self.texts);
            self.report(r);
        }
        self.commit();
        self.timers.start(TRIM_TIMER, TRIM_DELAY);
        Ok(())
    }

    fn rebuild(&mut self) {
        logging::info("notch", "views_rebuilt");
        self.kbd_view = None;
        self.kbd_float = false;
        self.kbd_prev = None;
        if let Err(kind) = self.build_views() {
            logging::error("notch", kind);
        }
        self.refresh_cover();
        self.reevaluate_all();
        self.focus_sync(false);
    }

    /// Temayı, tonu ya da şekli çalışırken değiştirir: pencereler yeni görünümle yeniden kurulur.
    /// Açık menüyü çağıran yeniden açar.
    fn set_look(
        &mut self,
        theme: config::ThemeChoice,
        tone: config::ToneChoice,
        shape: config::ShapeChoice,
    ) {
        self.cfg.theme = theme;
        self.cfg.tone = tone;
        self.cfg.shape = shape;
        self.refresh_look();
        let _ = self.events.send(Event::LookChanged { theme, tone, shape });
    }

    /// Tepsi menüsü etiketi için taskbar durumunu günceller (`T-24`).
    pub fn set_taskbar_on(&mut self, on: bool) {
        self.taskbar_on = on;
    }

    /// Değişen ayar dosyasını yeniden başlatmadan uygular (V-04): tema ve şekil, görünürlük,
    /// monitör, tetikleyiciler, kısayol, öncelik, medya ve söz ayarları, arayüz metinleri.
    /// Açık menü kapanır; süzülen söz penceresi açık kalır.
    pub fn apply_config(
        &mut self,
        cfg: &config::Notch,
        media: &config::Media,
        lyrics: &config::Lyrics,
        custom: &config::Custom,
        texts: Texts,
    ) {
        self.custom = *custom;
        let _ = self.taskbar_on;
        if self.cfg.hotkey != cfg.hotkey || self.cfg.triggers.hotkey != cfg.triggers.hotkey {
            self.hotkeys.unregister(HOTKEY_ID);
            register_hotkey(self.hotkeys, cfg);
        }
        self.cfg = cfg.clone();
        self.update_location_hook();
        self.triggers = Triggers::from(&cfg.triggers);
        self.glow_on = media.glow;
        self.dancer_cfg = media.dancer;
        self.wave_progress = media.progress_style == config::ProgressStyle::Wave;
        self.lyrics_cfg = lyrics.clone();
        self.float_config();
        self.texts = texts;
        self.refresh_look();
    }

    /// `cfg` ve metinlerle bütün pencereleri yeniden kurar.
    fn refresh_look(&mut self) {
        self.look = look_of(&self.cfg, &self.custom);
        if let Some(g) = &self.gpu {
            g.set_text_scale(self.look.font_scale());
        }
        let has_glass = self.look.blur() > 0.0;
        if !has_glass {
            self.effects_watch = None;
        } else if self.effects_watch.is_none() {
            self.effects_watch = watch_effects(&self.effects_changed, self.waker);
        }
        self.glass_on = has_glass && effects_available() && !self.dev.no_glass;
        let float = self.float_open();
        if float {
            self.close_float();
        }
        // Karartma rengi temaya bağlıdır: yeniden kurulur.
        self.focus_invalidate();
        self.rebuild();
        if float {
            self.open_float();
        }
    }

    fn commit(&mut self) {
        let r = match &self.gpu {
            Some(g) => g.commit(),
            None => Err(RenderError::new("gpu_unavailable", 0)),
        };
        self.report(r);
    }

    /// Görünümün o anki içeriği: kısa genişlemede gösterilen öğe, açıkken açılış ekranı
    /// (N-11), diğer durumlarda öncelik seçicinin ana öğesi (N-09).
    fn content_for(&self, i: usize) -> Option<ng_core::ViewState> {
        let v = &self.views[i];
        match v.machine.phase() {
            Phase::Short => v.pulse.as_ref().map(|(_, s)| s.clone()),
            Phase::Open => {
                let module = self.open_module();
                module
                    .and_then(|m| self.selector.get(m))
                    .map(|p| p.view.clone())
                    // Agent sekmesi oturum yokken de açılır: "Agent bağlı değil".
                    .or_else(|| (module == Some(AGENT)).then(agent::empty_view))
            }
            Phase::Closed | Phase::Hover => self
                .selector
                .select(&self.cfg.priority)
                .primary
                .and_then(|m| self.selector.get(m))
                .map(|p| p.view.clone()),
        }
    }

    /// Notch'tan yanıt bekleyen agent sorusunun kimliği.
    fn pending_ask(&self) -> Option<u64> {
        let d = self.selector.get(AGENT)?.view.agent()?;
        d.ask.as_ref().map(|a| a.id)
    }

    /// Notch'tan bir şey bekleniyor: soru, izin isteği ya da yanıt teklifi.
    fn awaiting(&self) -> bool {
        self.pending_ask().is_some() || !self.pending_offers().is_empty()
    }

    /// Soru gelince ya da yanıtlanınca görünürlük yeniden değerlendirilir. Notch yine de
    /// gösterilemiyorsa (tam ekran, kullanıcı gizledi) soru hemen terminale bırakılır.
    fn agent_visibility(&mut self) {
        self.reevaluate_all();
        let hidden = self.views.iter().all(|v| v.machine.is_hidden());
        let waiting = self.pending_ask().into_iter().chain(self.pending_offers());
        for id in waiting.filter(|_| hidden).collect::<Vec<_>>() {
            let _ = self.events.send(Event::Command {
                module: AGENT,
                command: Command::Agent(ng_core::AgentCommand::Terminal(id)),
            });
        }
    }

    /// Açık panelde gösterilen modül (N-11 açılış ekranı).
    fn open_module(&self) -> Option<ModuleId> {
        if let Some(m) = self.tab {
            return Some(m);
        }
        // Yanıt bekleyen izin isteği açılış ekranı kuralının önüne geçer (ADR 0034).
        if self.awaiting() {
            return Some(AGENT);
        }
        let sel = self.selector.select(&self.cfg.priority).primary;
        let avail: Vec<ModuleId> = self.selector.modules().collect();
        placement::open_screen(
            self.cfg.open_screen,
            &self.cfg.open_screen_module,
            sel,
            self.last_opened,
            &avail,
        )
    }

    /// Açık panelin yüksekliğini içeriğe göre ayarlar (medya 224, seçici 368, boş 168);
    /// değiştiyse `true`.
    fn fit_open(&mut self, i: usize) -> bool {
        if self.views[i].machine.phase() != Phase::Open {
            return false;
        }
        let c = self.content_for(i);
        let media = c.as_ref().and_then(|v| v.media()).is_some();
        let rows = paint::selector_rows(c.as_ref(), self.views[i].ui);
        let h = match (
            self.layout_of(c.as_ref()),
            c.as_ref().and_then(|v| v.pomodoro()),
            c.as_ref().and_then(|v| v.calendar()),
            c.as_ref().and_then(|v| v.shelf()),
            c.as_ref().and_then(|v| v.agent()),
        ) {
            (Some(l), _, _, _, _) => l.height(),
            (None, Some(d), _, _, _) => pomodoro::open_height(d),
            (None, None, Some(d), _, _) => calendar::open_height(d),
            (None, None, None, Some(d), _) => shelf::open_height(d, self.views[i].ui.shelf),
            (None, None, None, None, Some(d)) => agent::open_height(d, self.views[i].ui.agent),
            (None, None, None, None, None) if c.as_ref().and_then(|v| v.tools()).is_some() => {
                tools::OPEN_H
            }
            (None, None, None, None, None) if c.as_ref().and_then(|v| v.notify()).is_some() => c
                .as_ref()
                .and_then(|v| v.notify())
                .map_or(notify::DENIED_H, notify::open_height),
            (None, None, None, None, None) => panel::open_height(media, rows),
        };
        let before = self.views[i].layout.shape(Phase::Open).rect.h;
        self.views[i].layout.set_open_height(h);
        (self.views[i].layout.shape(Phase::Open).rect.h - before).abs() > 0.5
    }

    /// Kısa genişlemenin içerik genişliği: güncelleme bildirimi ya da sistem olayı yazısına göre
    /// (DirectWrite ölçümü), diğerleri en küçük genişlikte (`0.0`).
    fn short_width(&self, i: usize) -> f32 {
        if let Some(n) = self.notice_of(i) {
            return n.width;
        }
        if self.shows_capture_toast(i) {
            return tools::TOAST_W;
        }
        if self.shows_app_notice(i) {
            return notify::TOAST_W;
        }
        let v = &self.views[i];
        let Some((_, s)) = v.pulse.as_ref() else {
            return 0.0;
        };
        let (Some(n), Some(gpu)) = (s.system(), self.gpu.as_ref()) else {
            return 0.0;
        };
        let next = v.pulses.front().map(|(_, s)| s.primary.as_str());
        system::width(n, v.pulses.len(), next, |t, size, weight| {
            gpu.text_width(t, size, weight)
        })
    }

    /// Ekran yakalamadan önce açık panelleri kapatır (`X-10`).
    pub fn close_for_capture(&mut self) {
        for i in 0..self.views.len() {
            let was_open = self.views[i].machine.phase() == Phase::Open;
            if self.views[i].pointer_in {
                self.views[i].pointer_in = false;
                self.step(i, Input::PointerLeave);
            }
            if was_open || self.views[i].machine.phase() == Phase::Open {
                self.step(i, Input::Close);
            }
            if self.views[i].animating {
                self.timers.stop(ViewTimer::Settle.id(i));
                self.views[i].reset_motion();
                self.settle(i);
            }
        }
    }

    /// Şu an kullanıcıya ekran görüntüsü alındı bildirimi gösteriliyor mu (`X-10`).
    fn shows_capture_toast(&self, i: usize) -> bool {
        let v = &self.views[i];
        v.machine.phase() == Phase::Short
            && v.pulse
                .as_ref()
                .is_some_and(|(_, s)| s.capture_toast().is_some())
    }

    /// Şu an kullanıcıya uygulama bildirimi kısa genişlemesi gösteriliyor mu (`U-01`).
    fn shows_app_notice(&self, i: usize) -> bool {
        let v = &self.views[i];
        v.machine.phase() == Phase::Short
            && v.pulse
                .as_ref()
                .is_some_and(|(_, s)| s.app_notice().is_some())
    }

    /// Şu an kullanıcıya bir sistem olayı gösteriliyor mu (E-01, E-12).
    fn shows_system(&self, i: usize) -> bool {
        let v = &self.views[i];
        v.machine.phase() == Phase::Short
            && v.pulse.as_ref().is_some_and(|(_, s)| s.icon == system::ID)
    }

    /// Şu an kullanıcıya Ses / Parlaklık kaydırıcı HUD'u gösteriliyor mu (E-03, E-09, X-04).
    fn shows_slider(&self, i: usize) -> Option<ng_core::SystemGroup> {
        let v = &self.views[i];
        if v.machine.phase() != Phase::Short {
            return None;
        }
        let n = v.pulse.as_ref()?.1.system()?;
        matches!(
            n.group,
            ng_core::SystemGroup::Volume | ng_core::SystemGroup::Brightness
        )
        .then_some(n.group)
    }

    /// Sistem olayı gösterim süresini günceller (E-01; yeniden kurulum gerekmez).
    pub fn set_system_duration(&mut self, ms: u16) {
        self.system_hold = Duration::from_millis(u64::from(ms));
    }

    fn step(&mut self, i: usize, input: Input) {
        let fx = self.views[i].machine.step(input);
        self.apply(i, fx);
    }

    fn apply(&mut self, i: usize, fx: Vec<Effect>) {
        let mut animate = None;
        let mut visible = None;
        for e in fx {
            match e {
                Effect::Animate { to, spring } => animate = Some((to, spring)),
                Effect::Start(t, d) => {
                    // Düğmeli bildirim, ses/parlaklık HUD, ekran görüntüsü bildirimi ve gizlilik
                    // noktası üstüne gelince panele açılmaz.
                    let notice = self.shows_notice(i);
                    let toast = self.shows_capture_toast(i);
                    let app_notice = self.shows_app_notice(i);
                    let privacy_dot = self.views[i].ui.hover == Hit::PrivacyDot;
                    let hold_short =
                        notice || toast || self.shows_slider(i).is_some() || privacy_dot;
                    if !(hold_short && t == Timer::Dwell) {
                        let d = if notice && t == Timer::Pulse {
                            NOTICE_HOLD
                        } else if toast && t == Timer::Pulse {
                            CAPTURE_TOAST_HOLD
                        } else if app_notice && t == Timer::Pulse {
                            APP_NOTICE_HOLD
                        } else if t == Timer::Pulse && self.shows_system(i) {
                            // E-01: ayarlı gösterim süresi; E-12: sıradakiler en az 1,5 sn.
                            if d == crate::state::QUEUE_STEP {
                                self.system_hold.max(crate::state::QUEUE_STEP)
                            } else {
                                self.system_hold
                            }
                        } else {
                            d
                        };
                        self.timers.start(ViewTimer::Machine(t).id(i), d);
                    }
                }
                Effect::Stop(t) => self.timers.stop(ViewTimer::Machine(t).id(i)),
                Effect::NextPulse => {
                    let v = &mut self.views[i];
                    v.pulse = v.pulses.pop_front();
                }
                Effect::Visible(on) => visible = Some(on),
            }
        }
        if let Some((to, spring)) = animate {
            // Panel kapanınca klavye önceki pencereye döner (V-08).
            if to != Phase::Open && self.kbd_view == Some(i) {
                self.kbd_release(true);
            }
            if visible == Some(false) {
                // Gizlenirken animasyon yok: kapalı şekle hemen yerleşir, sonra söner.
                self.views[i].reset_motion();
                self.settle(i);
            } else {
                if to == Phase::Open {
                    self.last_opened = self
                        .selector
                        .select(&self.cfg.priority)
                        .primary
                        .or(self.last_opened);
                    self.fit_open(i);
                    // Ses düğmesi düzeyi gösterir: açılışta bir kez okunur (polling yok).
                    self.command(MediaCommand::ReadVolume);
                } else {
                    self.reset_ui(i);
                }
                self.animate(i, to, spring);
            }
        }
        match visible {
            Some(true) => self.reveal(i),
            Some(false) => self.conceal(i),
            None => {}
        }
    }

    /// Notch'u gösterir: yüzeyler ekranın üstüne park edilir, pencereler açılır, notch
    /// yayla iner (kullanıcı isteği 2026-11-28: birden belirmesin).
    fn reveal(&mut self, i: usize) {
        self.timers.stop(ViewTimer::Hide.id(i));
        if self.views[i].shown && !self.views[i].hiding {
            return;
        }
        if !self.views[i].shown {
            let r = self.views[i].park();
            self.report(r);
            self.settle(i);
            self.views[i].show(true);
        }
        self.views[i].hiding = false;
        let r = self.views[i].slide_in().map(|_| ());
        self.report(r);
        self.commit();
    }

    /// Notch'u gizler: yukarı çekilir, bitince pencereler kapanır.
    fn conceal(&mut self, i: usize) {
        self.close_privacy_tip();
        if !self.views[i].shown || self.views[i].hiding {
            return;
        }
        match self.views[i].slide_out() {
            Ok(d) => {
                self.views[i].hiding = true;
                self.commit();
                self.timers
                    .start(ViewTimer::Hide.id(i), d + Duration::from_millis(16));
            }
            Err(e) => {
                self.report(Err(e));
                self.views[i].show(false);
            }
        }
    }

    fn animate(&mut self, i: usize, to: Phase, spring: SpringKind) {
        self.close_privacy_tip();
        self.timers.stop(TRIM_TIMER);
        self.timers.stop(ViewTimer::Clock.id(i));
        self.timers.stop(ViewTimer::Minute.id(i));
        self.timers.stop(ViewTimer::Lyric.id(i));
        // Ses çubuğu panele bağlıdır: panel kapanınca kapanır, boyu değişince yerleşince
        // yeni yerinde açılır.
        let owner = Owner::View(self.views[i].id);
        if self.volume_open_for(owner) {
            self.bar_again = to == Phase::Open;
            self.close_volume();
        } else if to != Phase::Open {
            self.bar_again = false;
        }
        // Son açık panel kapanırken gezme bırakılır: yeniden açılış etkin satırdadır.
        let other_open =
            (0..self.views.len()).any(|j| j != i && self.views[j].machine.phase() == Phase::Open);
        if to != Phase::Open
            && !other_open
            && matches!(self.lyrics, Some((_, LyricsState::Synced(_))))
        {
            self.timers.stop(BROWSE_TIMER);
            self.lyrics_scroll = Scroll::default();
        }
        if to != Phase::Open && !other_open {
            // Etkileşim panelle biter: kapalı notch yeniden öncelik sırasına döner
            // (süren Pomodoro'nun kalan süresi görünür kalır, P-02).
            self.tab = None;
            self.selector.set_interaction(None);
        }
        if to == Phase::Short {
            // Bildirim yazısına veya ekran görüntüsü kartına göre kısa boyut ayarlanır.
            let w = self.short_width(i);
            let h = if self.shows_capture_toast(i) {
                tools::TOAST_H
            } else if self.shows_app_notice(i) {
                notify::TOAST_H
            } else {
                self.views[i].layout.short_base_h()
            };
            self.views[i].layout.set_short_content(w);
            self.views[i].layout.set_short_height(h);
        }
        let style = self.style();
        let content = self.content_for(i);
        let pane = lyrics_pane(
            &self.lyrics,
            self.lyrics_view,
            self.lyrics_scroll,
            content.as_ref(),
        );
        let r = self.views[i].animate(to, spring, style, content.as_ref(), pane, &self.texts);
        match r {
            Ok(settle) => {
                self.commit();
                let r = self.views[i].animate_backdrop();
                self.report(r);
                self.timers
                    .start(ViewTimer::Settle.id(i), settle + Duration::from_millis(16));
            }
            Err(e) => self.report(Err(e)),
        }
        // Panel açılırken sözler hemen istenir, kapanırken bırakılır.
        self.sync_want();
    }

    fn settle(&mut self, i: usize) {
        // İçerik yay sürerken değişmiş olabilir (ör. medya geldi): açık panel yeni
        // yüksekliğe yayla geçer. Görünmüyorsa yükseklik doğrudan uygulanır.
        if self.fit_open(i) && self.views[i].shown && !self.views[i].hiding {
            self.animate(i, Phase::Open, SpringKind::Open);
            return;
        }
        let style = self.style();
        let content = self.content_for(i);
        let pane = lyrics_pane(
            &self.lyrics,
            self.lyrics_view,
            self.lyrics_scroll,
            content.as_ref(),
        );
        let r = self.views[i].settle(style, content.as_ref(), pane, &self.texts);
        self.report(r);
        self.commit();
        self.timers.start(TRIM_TIMER, TRIM_DELAY);
        self.update_clock(i);
        self.update_lyric_timer(i);
        self.sync_want();
        let v = &self.views[i];
        if self.bar_again
            && v.shown
            && v.machine.phase() == Phase::Open
            && self.content_for(i).is_some_and(|c| c.media().is_some())
        {
            self.bar_again = false;
            if v.pointer_in || self.dev.state.is_some() {
                self.open_volume(Owner::View(v.id));
            }
        }
    }

    /// Yalnızca içeriği yeniden çizer (hover, sürükleme, süre etiketi).
    fn redraw(&mut self, i: usize) {
        if self.views[i].animating {
            // Yay sürerken yerleşmiş içerik çizilmez; yerleşme zaten yeniden çizer.
            return;
        }
        let style = self.style();
        let content = self.content_for(i);
        self.settle_scroll(content.as_ref());
        let pane = lyrics_pane(
            &self.lyrics,
            self.lyrics_view,
            self.lyrics_scroll,
            content.as_ref(),
        );
        let r = self.views[i].redraw(style, content.as_ref(), pane, &self.texts);
        self.report(r);
        self.commit();
    }

    /// Söz bölmesi (bkz. [`lyrics_pane`]).
    fn pane(&self, content: Option<&ViewState>) -> Option<LyricsPane<'_>> {
        lyrics_pane(&self.lyrics, self.lyrics_view, self.lyrics_scroll, content)
    }

    fn layout_of(&self, content: Option<&ViewState>) -> Option<LyricsLayout> {
        self.pane(content).map(|p| p.layout)
    }

    /// Süre etiketi zamanlayıcısı yalnızca panel açık, yerleşmiş, süre görünür ve medya
    /// çalarken kurulur.
    /// Agent sayfası yeni açıldıysa modülden pencerelerin güncel durumunu ister.
    fn watch_agent_page(&mut self) {
        let open = (0..self.views.len()).any(|i| {
            self.views[i].machine.phase() == Phase::Open
                && self.content_for(i).is_some_and(|c| c.agent().is_some())
        });
        if std::mem::replace(&mut self.agent_open, open) != open && open {
            let _ = self.events.send(Event::Command {
                module: AGENT,
                command: Command::Agent(ng_core::AgentCommand::Refresh),
            });
        }
    }

    /// Raf sayfası yeni açıldıysa eksik dosyaların varlığı yeniden yoklanır (R-04).
    fn watch_shelf_page(&mut self) {
        let open = (0..self.views.len()).any(|i| {
            self.views[i].machine.phase() == Phase::Open
                && self.content_for(i).is_some_and(|c| c.shelf().is_some())
        });
        if std::mem::replace(&mut self.shelf_open, open) != open && open {
            let _ = self.events.send(Event::Command {
                module: SHELF,
                command: Command::Shelf(ng_core::ShelfCommand::RefreshMissing),
            });
        }
    }

    fn update_clock(&mut self, i: usize) {
        self.watch_agent_page();
        self.watch_shelf_page();
        self.sync_typing();
        let v = &self.views[i];
        let c = self.content_for(i);
        let phase = v.machine.phase();
        let pomodoro = c.as_ref().is_some_and(|c| c.pomodoro().is_some());
        let calendar = c.as_ref().and_then(|c| c.calendar());
        let agent = c.as_ref().and_then(|c| c.agent());
        let pill = matches!(phase, Phase::Closed | Phase::Hover);
        let settled = v.shown && !v.animating;
        let progress = c.as_ref().and_then(|c| c.progress);
        let wait = if !settled {
            None
        } else if let Some(d) = calendar {
            // Geri sayım: gösterilen değer değişeceği ana tek atımlık (NF-04).
            (phase == Phase::Open || pill && !v.hiding)
                .then(|| {
                    d.next
                        .as_ref()
                        .and_then(|e| calendar::tick_wait(e, std::time::SystemTime::now()))
                })
                .flatten()
        } else if let Some(d) = agent {
            // Işığın nabzı yalnızca durum sürerken ve görünürken, kaba adımlarla (NF-13);
            // açık panelde sönük satırların yaşı dakikada bir.
            let shown = phase == Phase::Open || pill && !v.hiding;
            let lights: Vec<ng_core::AgentLight> = if phase == Phase::Open {
                d.rows.iter().map(|r| r.light).collect()
            } else if d.lit {
                d.light().into_iter().collect()
            } else {
                Vec::new()
            };
            let pulse = (!self.look.custom.reduce_motion)
                .then(|| {
                    lights
                        .into_iter()
                        .filter_map(|l| agent::step_wait(l, agent::pulse_time()))
                        .min()
                })
                .flatten();
            let age = (phase == Phase::Open)
                .then(|| agent::age_wait(d, std::time::SystemTime::now()))
                .flatten();
            // İzin ekranında ve kapalı haptaki yanıt teklifinde (Figma `363:43052`) kalan
            // saniye; yalnızca görünürken ve teklif sürerken (NF-04).
            let offering = d
                .rows
                .iter()
                .any(|r| r.reply.as_ref().is_some_and(|o| o.draft.is_none()));
            let pill_offer = pill && !v.hiding && d.light() == Some(AgentLight::Done) && offering;
            let count = (phase == Phase::Open && (d.ask.is_some() || offering) || pill_offer)
                .then_some(CLOCK_TICK);
            // Hover büyümesi sürerken kare kare çizilir.
            let grow = (phase == Phase::Open && v.ui.agent.growing(Instant::now()))
                .then_some(Duration::from_millis(15));
            shown
                .then(|| [pulse, age, count, grow].into_iter().flatten().min())
                .flatten()
        } else if pomodoro {
            // Kalan süre: gösterilen saniye değişeceği ana tek atımlık (NF-04).
            (phase == Phase::Open || pill && !v.hiding)
                .then(|| pomodoro::tick_wait(progress, Instant::now()))
                .flatten()
        } else {
            let shows_time = self
                .layout_of(c.as_ref())
                .is_none_or(|l| l == LyricsLayout::Lines);
            let playing = progress.is_some_and(|p| p.rate > 0.0);
            (phase == Phase::Open && v.ui.drag.is_none() && shows_time && playing)
                .then_some(CLOCK_TICK)
        };
        match wait {
            Some(d) => self.timers.start(ViewTimer::Clock.id(i), d),
            None => self.timers.stop(ViewTimer::Clock.id(i)),
        }
        // Kapalı/hover hapta saat ya da tarih zamanlayıcısı (B-02, NF-04): yalnızca görünürken ve
        // gösterilen içerik zamanla değişecekse kurulur.
        let now = ng_platform::clock::now();
        let minute_wait = (settled && pill && !v.hiding)
            .then(|| {
                idle_timer_wait(
                    c.is_some(),
                    pomodoro,
                    calendar.is_some(),
                    self.cfg.idle_content,
                    now,
                )
            })
            .flatten();
        match minute_wait {
            Some(d) => self.timers.start(ViewTimer::Minute.id(i), d),
            None => self.timers.stop(ViewTimer::Minute.id(i)),
        }
        let visible = settled && pill && !v.hiding;
        // Çalıyor: dalganın "canlı" ölçütüyle aynı (ilerleme bilgisi vermeyen oynatıcılar da).
        let playing = c.as_ref().is_some_and(|c| c.media().is_some() && c.live);
        self.update_blink(i, visible && c.is_none());
        self.update_dance(i, visible && playing);
    }

    /// Işıl dalganın yerinde dans eder: yalnızca müzik çalarken, kapalı/hover hapta görünürken,
    /// 14 kare/sn; hareketi azalt açıkken dans yok, Işıl durur (X-03).
    fn update_dance(&mut self, i: usize, visible: bool) {
        let id = ViewTimer::Dance.id(i);
        let bit = 1u32 << i.min(31);
        let on = visible && self.dancer_cfg && !self.look.custom.reduce_motion;
        if on {
            self.dancing |= bit;
            if self.dance_armed & bit == 0 {
                self.dance_armed |= bit;
                self.timers.start(id, DANCE_STEP);
            }
        } else if self.dancing & bit != 0 {
            self.timers.stop(id);
            self.dance_armed &= !bit;
            self.dancing &= !bit;
            self.redraw(i);
        }
    }

    /// Işıl göz kırpar: yalnızca boşta kapalı notch'ta görünürken, 4–8 sn'de bir; hareketi
    /// azalt açıkken kırpma yok (X-11). Tek atımlık zamanlayıcı, polling yok (NF-04).
    fn update_blink(&mut self, i: usize, visible: bool) {
        let id = ViewTimer::Blink.id(i);
        let on = visible && self.cfg.mascot && !self.look.custom.reduce_motion;
        let bit = 1u32 << i.min(31);
        if !on {
            self.timers.stop(id);
            self.blink_armed &= !bit;
            self.blink = false;
        } else if !self.blink && self.blink_armed & bit == 0 {
            self.blink_armed |= bit;
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| u64::from(d.subsec_millis()));
            self.timers.start(id, Duration::from_millis(4000 + ms * 4));
        }
    }

    /// Söz satırı zamanlayıcısı: yalnızca söz görünümü ekranda, yerleşmiş, senkron sözler
    /// varken ve çalarken; tek atımlık, sonraki satırın zamanına kurulur (NF-04).
    fn update_lyric_timer(&mut self, i: usize) {
        let id = ViewTimer::Lyric.id(i);
        let v = &self.views[i];
        let ready = v.shown
            && !v.hiding
            && !v.animating
            && v.machine.phase() == Phase::Open
            && v.ui.drag.is_none();
        let c = if ready { self.content_for(i) } else { None };
        let next = match (self.pane(c.as_ref()), c.as_ref().and_then(|c| c.progress)) {
            (
                Some(LyricsPane {
                    state: Some(LyricsState::Synced(lines)),
                    ..
                }),
                Some(pr),
            ) if pr.rate > 0.0 => {
                let pos = pr.position_at(Instant::now());
                LyricLine::next_change(lines, pos)
                    .map(|at| (at - pos).div_f32(pr.rate) + LYRIC_SLACK)
            }
            _ => None,
        };
        match next {
            Some(d) => self.timers.start(id, d),
            None => self.timers.stop(id),
        }
    }

    /// Sözler ekranda mı değiştiyse söz modülüne bildirir (ADR 0013: istek yalnızca
    /// sözler ekrandayken gider).
    fn sync_want(&mut self) {
        // Süzülen pencere açıkken ve medya varken sözler istenir (ADR 0013).
        let float = self.float_open() && self.selector.get(MEDIA).is_some();
        let want = float
            || self.lyrics_view
                && (0..self.views.len()).any(|i| {
                    let v = &self.views[i];
                    v.shown
                        && !v.hiding
                        && v.machine.phase() == Phase::Open
                        && self.pane(self.content_for(i).as_ref()).is_some()
                });
        if want != self.lyrics_want {
            self.lyrics_want = want;
            self.lyrics_command(LyricsCommand::Want(want));
        }
    }

    fn lyrics_command(&self, c: LyricsCommand) {
        let _ = self.events.send(Event::Command {
            module: LYRICS,
            command: Command::Lyrics(c),
        });
    }

    /// Söz görünümünü açar/kapar (sözler düğmesi, medya sekmesi).
    fn set_lyrics_view(&mut self, i: usize, on: bool) {
        self.lyrics_view = on;
        self.lyrics_scroll = Scroll::default();
        self.views[i].ui.selector = false;
        self.views[i].ui.tools_menu = false;
        self.views[i].ui.hover = Hit::None;
        self.relayout_open(i);
        self.update_clock(i);
        self.update_lyric_timer(i);
        self.sync_want();
    }

    /// Gezilen satır etkin olduysa görünüm yeniden etkin satırı izler.
    fn settle_scroll(&mut self, content: Option<&ViewState>) {
        let Some(p) = lyrics_pane(&self.lyrics, self.lyrics_view, self.lyrics_scroll, content)
        else {
            return;
        };
        if let Some(LyricsState::Synced(l)) = p.state {
            let active = paint::active_line(content.and_then(|c| c.progress), Instant::now(), l);
            let mut scroll = p.scroll;
            scroll.settle(p.state, active);
            self.lyrics_scroll = scroll;
        }
    }

    /// "Senkronize et": görünüm etkin satıra döner.
    fn resync_lyrics(&mut self, i: usize) {
        self.timers.stop(BROWSE_TIMER);
        self.lyrics_scroll = Scroll::default();
        self.redraw(i);
    }

    /// Sözlerde tekerlekle gezme; görünüm gezilen yerde kalır.
    fn lyrics_wheel(&mut self, i: usize, delta: i16) {
        if self.views[i].machine.phase() != Phase::Open || self.views[i].animating {
            return;
        }
        if self.views[i].ui.hover == Hit::Volume {
            return self.volume_wheel(delta);
        }
        let c = self.content_for(i);
        if let Some(d) = c.as_ref().and_then(|c| c.shelf()) {
            let max = shelf::max_scroll(d, self.views[i].ui.shelf.sub);
            if max > 0 {
                let before = self.views[i].ui.shelf.scroll;
                if delta < 0 && before < max {
                    self.views[i].ui.shelf.scroll = before + 1;
                    self.redraw(i);
                    return;
                } else if delta > 0 && before > 0 {
                    self.views[i].ui.shelf.scroll = before - 1;
                    self.redraw(i);
                    return;
                }
            }
        }
        if let Some(d) = c.as_ref().and_then(|c| c.notify()) {
            let max = notify::max_scroll(d);
            if max > 0 {
                let before = self.views[i].ui.notify_scroll;
                if delta < 0 && before < max {
                    self.views[i].ui.notify_scroll = before + 1;
                    self.redraw(i);
                    return;
                } else if delta > 0 && before > 0 {
                    self.views[i].ui.notify_scroll = before - 1;
                    self.redraw(i);
                    return;
                }
            }
        }
        let Some(p) = self.pane(c.as_ref()) else {
            return self.page_wheel(i, delta);
        };
        let active = match p.state {
            Some(LyricsState::Synced(l)) => {
                paint::active_line(c.as_ref().and_then(|c| c.progress), Instant::now(), l)
            }
            _ => -1,
        };
        let mut scroll = p.scroll;
        let moved = scroll.wheel(delta, p.state, active, panel::LINE_ROWS);
        self.lyrics_scroll = scroll;
        self.timers.stop(BROWSE_TIMER);
        if moved {
            self.redraw(i);
        }
    }

    /// Açık notch'ta tekerlekle sayfalar (Medya, Pomodoro) arasında gezme: aşağı sonraki,
    /// yukarı önceki sayfa. Dokunmatik yüzeyin küçük adımları birikir; geçiş sonrası kısa
    /// bir bekleme tek kaydırmanın birden çok sayfa atlamasını önler.
    fn page_wheel(&mut self, i: usize, delta: i16) {
        const STEP: i32 = 120;
        const COOLDOWN: Duration = Duration::from_millis(350);
        if self.page_at.is_some_and(|t| t.elapsed() < COOLDOWN) {
            return;
        }
        // Yön değişince birikim sıfırlanır.
        if self.page_acc.signum() * i32::from(delta).signum() < 0 {
            self.page_acc = 0;
        }
        self.page_acc += i32::from(delta);
        if self.page_acc.abs() < STEP {
            return;
        }
        let forward = self.page_acc < 0;
        self.page_acc = 0;
        let pages = self.tab_pages();
        let content = self.content_for(i);
        let shown = panel::tab_of(content.as_ref());
        let Some(at) = pages.iter().position(|&t| t == shown) else {
            return;
        };
        let to = if forward {
            at + 1
        } else {
            match at.checked_sub(1) {
                Some(k) => k,
                None => return,
            }
        };
        let Some(&tab) = pages.get(to) else {
            return;
        };
        self.page_at = Some(Instant::now());
        self.select_tab(i, tab);
    }

    /// Tıklanan söz satırına sarar (yalnızca senkron sözler).
    fn seek_line(&mut self, i: usize, row: i8) {
        let c = self.content_for(i);
        let Some(pr) = c.as_ref().and_then(|c| c.progress) else {
            return;
        };
        let Some(p) = self.pane(c.as_ref()) else {
            return;
        };
        let active = match p.state {
            Some(LyricsState::Synced(l)) => paint::active_line(Some(pr), Instant::now(), l),
            _ => -1,
        };
        let mut scroll = p.scroll;
        let Some(at) = scroll.pick(p.state, active, row) else {
            return;
        };
        self.lyrics_scroll = scroll;
        self.timers.start(BROWSE_TIMER, BROWSE_BACK);
        self.command(MediaCommand::Seek(at));
        self.redraw(i);
    }

    /// Ses dalgasını kısa süre oynatır (fare geldi). Yay sürüyorsa yerleşme uygular.
    fn wave_burst(&mut self, i: usize) {
        self.timers.start(ViewTimer::Wave.id(i), WAVE_BURST);
        if !self.views[i].wave_burst {
            self.views[i].wave_burst = true;
            self.redraw(i);
        }
    }

    /// Dosya sürüklenerek notch'a ya da göz atma şeridine girildi (R-01): notch gizliyse
    /// açılır ve doğrudan Raf › Dosyalar sayfasını gösterir; bırakma alanı vurgulanır.
    fn drag_enter(&mut self, i: usize, from_strip: bool) {
        {
            let v = &mut self.views[i];
            v.dragging_files = true;
            v.pointer_in = true;
            v.peeking = from_strip;
            v.ui.shelf.sub = shelf::SubTab::Files;
            v.ui.shelf.clear_selection();
            v.ui.shelf.scroll = 0;
            v.ui.shelf.drop_active = true;
            v.ui.shelf.drop_action = ng_core::ShelfDropAction::Shelf;
            v.ui.shelf.quick_bar = shelf::QuickBar::Hidden;
        }
        if self.selector.get(SHELF).is_some() {
            self.tab = Some(SHELF);
            self.last_opened = Some(SHELF);
            self.selector.set_interaction(Some(SHELF));
        }
        self.reevaluate(i);
        self.step(i, Input::PointerEnter);
        if self.views[i].machine.phase() != Phase::Open {
            self.step(i, Input::Open);
        } else {
            self.fit_open(i);
            self.animate(i, Phase::Open, SpringKind::Open);
        }
    }

    /// Panel kapanınca etkileşim durumu sıfırlanır; sürükleme sürüyorsa yakalama bırakılır.
    fn reset_ui(&mut self, i: usize) {
        if self.views[i].ui.drag.is_some() || self.views[i].ui.hud_drag.is_some() {
            self.views[i].window.release();
        }
        self.views[i].dragging_files = false;
        self.views[i].ui = Ui::default();
        let owner = Owner::View(self.views[i].id);
        if self.bar_hover == Some(owner) {
            self.volume_handle(owner, false);
        }
    }

    // ---- Açık panel etkileşimi (M-02, M-04, M-05) ----

    /// Pencere pikselinden açık panel öğesi; panel açık ve yerleşmiş değilse `None`.
    fn panel_hit(&self, i: usize, x: i32, y: i32) -> Option<Hit> {
        let v = &self.views[i];
        if let Some(n) = self.notice_of(i).filter(|_| !v.animating) {
            let s = v.layout.scale;
            let r = v.layout.shape(Phase::Short).rect;
            let (dx, dy) = (x as f32 / s - r.x, y as f32 / s - r.y);
            let b = n.button;
            let on = dx >= b.x && dx < b.right() && dy >= b.y && dy < b.bottom();
            return Some(if on { Hit::Notice } else { Hit::None });
        }
        if self.shows_slider(i).is_some() {
            if v.animating {
                return Some(Hit::None);
            }
            let (dx, dy) = self.short_point(i, x, y);
            let r = v.layout.shape(Phase::Short).rect;
            let h = v
                .pulse
                .as_ref()
                .and_then(|(_, s)| s.system())
                .zip(self.gpu.as_ref())
                .and_then(|(n, gpu)| {
                    system::hit(r.w, r.h, n, v.pulses.len(), dx, dy, |t, size, weight| {
                        gpu.text_width(t, size, weight)
                    })
                });
            return Some(h.map_or(Hit::None, Hit::System));
        }
        if self.shows_capture_toast(i) {
            if v.animating {
                return Some(Hit::None);
            }
            let (dx, dy) = self.short_point(i, x, y);
            return Some(tools::toast_hit(dx, dy).map_or(Hit::None, Hit::CaptureToast));
        }
        if matches!(v.machine.phase(), Phase::Closed | Phase::Hover)
            && !v.animating
            && self.privacy.is_active()
        {
            let phase = v.machine.phase();
            let s = v.layout.scale;
            let r = v.layout.shape(phase).rect;
            let (dx, dy) = (x as f32 / s - r.x, y as f32 / s - r.y);
            let dots = (
                !self.privacy.camera.is_empty(),
                !self.privacy.microphone.is_empty(),
            );
            let has_content = self.content_for(i).is_some();
            if let Some(area) = panel::privacy_dots_rect(r.w, r.h, has_content, dots) {
                let target = area.inflate(8.0);
                if dx >= target.x && dx < target.right() && dy >= target.y && dy < target.bottom() {
                    return Some(Hit::PrivacyDot);
                }
            }
            return Some(Hit::None);
        }
        if v.machine.phase() != Phase::Open || v.animating {
            return None;
        }
        let (dx, dy) = self.panel_point(i, x, y);
        let c = self.content_for(i);
        if let Some(d) = c.as_ref().and_then(|c| c.pomodoro()) {
            return Some(self.pomodoro_hit(d, dx, dy));
        }
        if let Some(d) = c.as_ref().and_then(|c| c.shelf()) {
            let h = panel::hit_test(dx, dy, false, None);
            if matches!(h, Hit::Tab(_)) {
                return Some(h);
            }
            return Some(shelf::hit(d, v.ui.shelf, dx, dy).map_or(Hit::None, Hit::Shelf));
        }
        if let Some(d) = c.as_ref().and_then(|c| c.tools()) {
            let h = panel::hit_test(dx, dy, false, None);
            if matches!(h, Hit::Tab(_)) {
                return Some(h);
            }
            return Some(tools::hit(d, v.ui.tools_menu, dx, dy).map_or(Hit::None, Hit::Tools));
        }
        if let Some(d) = c.as_ref().and_then(|c| c.notify()) {
            let h = panel::hit_test(dx, dy, false, None);
            if matches!(h, Hit::Tab(_)) {
                return Some(h);
            }
            return Some(notify::hit(d, v.ui.notify_scroll, dx, dy).map_or(Hit::None, Hit::Notify));
        }
        if c.as_ref()
            .is_some_and(|c| c.calendar().is_some() || c.agent().is_some())
        {
            // Takvim ve agent panelinde yalnızca sekmeler tıklanır.
            let h = panel::hit_test(dx, dy, false, None);
            if matches!(h, Hit::Tab(_)) {
                return Some(h);
            }
            return Some(
                c.as_ref()
                    .and_then(|c| c.agent())
                    .and_then(|d| agent::hit(dx, dy, d, v.ui.agent))
                    .map_or(Hit::None, Hit::Agent),
            );
        }
        if let Some(pane) = self.pane(c.as_ref()) {
            let unsynced = pane.unsynced(c.as_ref().and_then(|c| c.progress), Instant::now());
            return Some(panel::hit_test_lyrics(dx, dy, pane.layout, unsynced));
        }
        let media = c.as_ref().and_then(|c| c.media()).is_some();
        let rows = paint::selector_rows(c.as_ref(), v.ui);
        Some(panel::hit_test(dx, dy, media, rows))
    }

    /// Pencere pikselinden açık şeklin sol üstüne göre DIP.
    fn panel_point(&self, i: usize, x: i32, y: i32) -> (f32, f32) {
        let v = &self.views[i];
        let s = v.layout.scale;
        let r = v.layout.shape(Phase::Open).rect;
        (x as f32 / s - r.x, y as f32 / s - r.y)
    }

    /// Pencere pikselinden kısa genişleme şeklinin sol üstüne göre DIP.
    fn short_point(&self, i: usize, x: i32, y: i32) -> (f32, f32) {
        let v = &self.views[i];
        let s = v.layout.scale;
        let r = v.layout.shape(Phase::Short).rect;
        (x as f32 / s - r.x, y as f32 / s - r.y)
    }

    /// Kısa genişleme Ses / Parlaklık HUD kaydırıcısına yeni yüzde uygular (E-03, E-09, X-04).
    fn apply_hud_level(&mut self, i: usize, group: ng_core::SystemGroup, pct: u8) {
        let pct = pct.min(100);
        let before_w = self.short_width(i);
        let mut changed = false;
        if let Some((_, view)) = self.views[i].pulse.as_mut()
            && let Some(ng_core::Detail::System(n)) = view.detail.as_deref_mut()
            && n.group == group
        {
            if n.slider == Some(pct) {
                return;
            }
            n.slider = Some(pct);
            n.badge = pct.to_string();
            if group == ng_core::SystemGroup::Volume {
                if pct == 0 {
                    n.icon = ng_core::SystemIcon::VolumeMute;
                    n.title = self.texts.system_volume_muted.clone();
                } else {
                    n.icon = ng_core::SystemIcon::Volume;
                    n.title = self.texts.system_volume.clone();
                }
            }
            changed = true;
        }
        if !changed {
            return;
        }
        let ctrl = match group {
            ng_core::SystemGroup::Volume => ng_core::SystemControl::SetVolume(pct),
            ng_core::SystemGroup::Brightness => ng_core::SystemControl::SetBrightness(pct),
            _ => return,
        };
        let _ = self.events.send(Event::SystemControl(ctrl));
        if (self.short_width(i) - before_w).abs() > 0.5 {
            self.animate(i, Phase::Short, SpringKind::Short);
        } else {
            self.redraw(i);
        }
    }

    /// Fare tekerleği Ses / Parlaklık HUD üstündeyse yüzdeyi ±5 ayarlar.
    fn hud_wheel(&mut self, i: usize, delta: i16) -> bool {
        let Some(group) = self.shows_slider(i) else {
            return false;
        };
        if self.views[i].animating {
            return true;
        }
        let cur = self.views[i]
            .pulse
            .as_ref()
            .and_then(|(_, s)| s.system())
            .and_then(|n| n.slider);
        let next = match cur {
            Some(p) => crate::volume::wheel(p, delta),
            None if group == ng_core::SystemGroup::Volume && delta > 0 => {
                crate::volume::wheel(0, delta)
            }
            None => return true,
        };
        self.apply_hud_level(i, group, next);
        true
    }

    fn command(&mut self, c: MediaCommand) {
        if let MediaCommand::Seek(to) = c {
            self.selector.seek(MEDIA, to, Instant::now());
        }
        if self.selector.get(MEDIA).is_some() {
            let _ = self.events.send(Event::Command {
                module: MEDIA,
                command: Command::Media(c),
            });
        }
    }

    fn pomodoro_command(&self, c: PomodoroCommand) {
        let _ = self.events.send(Event::Command {
            module: POMODORO,
            command: Command::Pomodoro(c),
        });
    }

    /// Açık panelde gösterilebilen sekmeler (Medya her zaman; Pomodoro ve Takvim modülü
    /// sunum yaptıysa).
    pub(super) fn tab_pages(&self) -> Vec<usize> {
        let mut pages = vec![panel::TAB_MEDIA];
        if self.selector.get(POMODORO).is_some() {
            pages.push(panel::TAB_POMODORO);
        }
        if self.selector.get(CALENDAR).is_some() {
            pages.push(panel::TAB_CALENDAR);
        }
        if self.selector.get(SHELF).is_some() {
            pages.push(panel::TAB_SHELF);
        }
        if self.selector.get(TOOLS).is_some() {
            pages.push(panel::TAB_TOOLS);
        }
        // Agent sekmesi oturum yokken de "bağlı değil" sayfasını gösterir.
        pages.push(panel::TAB_AGENT);
        if self.selector.get(NOTIFY).is_some() {
            pages.push(panel::TAB_NOTIFY);
        }
        pages
    }

    /// Açık panelde sekmeye tıklama: gösterilecek modülü değiştirir. Modülü olmayan sekme
    /// bir şey yapmaz.
    fn select_tab(&mut self, i: usize, tab: usize) {
        let target = match tab {
            panel::TAB_MEDIA => MEDIA,
            panel::TAB_POMODORO if self.selector.get(POMODORO).is_some() => POMODORO,
            panel::TAB_CALENDAR if self.selector.get(CALENDAR).is_some() => CALENDAR,
            panel::TAB_SHELF if self.selector.get(SHELF).is_some() => SHELF,
            panel::TAB_TOOLS if self.selector.get(TOOLS).is_some() => TOOLS,
            panel::TAB_AGENT => AGENT,
            panel::TAB_NOTIFY if self.selector.get(NOTIFY).is_some() => NOTIFY,
            _ => return,
        };
        let content = self.content_for(i);
        let shown = match panel::tab_of(content.as_ref()) {
            panel::TAB_POMODORO => POMODORO,
            panel::TAB_CALENDAR => CALENDAR,
            panel::TAB_SHELF => SHELF,
            panel::TAB_TOOLS => TOOLS,
            panel::TAB_AGENT => AGENT,
            panel::TAB_NOTIFY => NOTIFY,
            _ => MEDIA,
        };
        if target == shown {
            // Söz görünümünde medya sekmesi medya görünümüne döner.
            if target == MEDIA && self.layout_of(content.as_ref()).is_some() {
                self.set_lyrics_view(i, false);
            }
            return;
        }
        self.tab = Some(target);
        self.last_opened = Some(target);
        self.selector.set_interaction(Some(target));
        self.views[i].ui.selector = false;
        self.views[i].ui.tools_menu = false;
        self.views[i].ui.hover = Hit::None;
        self.fit_open(i);
        self.animate(i, Phase::Open, SpringKind::Open);
        // Panel değişirken kapanan ses çubuğu yeniden açılmaz.
        self.bar_again = false;
        if target == MEDIA {
            self.command(MediaCommand::ReadVolume);
        }
    }

    /// Paneldeki Pomodoro düğmeleri; ölçü çizimle aynı yazı genişliğinden alınır.
    fn pomodoro_hit(&self, d: PomodoroDetail, x: f32, y: f32) -> Hit {
        let tab = panel::hit_test(x, y, false, None);
        if tab != Hit::None {
            return tab;
        }
        let Some(gpu) = &self.gpu else {
            return Hit::None;
        };
        let placed = pomodoro::buttons(d, &self.texts.pomodoro, self.focus.on(), &|s| {
            gpu.text_width(s, pomodoro::LABEL_SIZE, pomodoro::LABEL_WEIGHT)
        });
        pomodoro::hit(x, y, &placed).map_or(Hit::None, Hit::Pomodoro)
    }

    fn panel_move(&mut self, i: usize, x: i32, y: i32) {
        if let Some(group) = self.views[i].ui.hud_drag {
            let (dx, _) = self.short_point(i, x, y);
            let v = &self.views[i];
            let r = v.layout.shape(Phase::Short).rect;
            if let Some(pct) = v
                .pulse
                .as_ref()
                .and_then(|(_, s)| s.system())
                .zip(self.gpu.as_ref())
                .and_then(|(n, gpu)| {
                    system::slider_level_at(r.w, r.h, n, v.pulses.len(), dx, |t, size, weight| {
                        gpu.text_width(t, size, weight)
                    })
                })
            {
                self.apply_hud_level(i, group, pct);
            }
            return;
        }
        if self.views[i].ui.drag.is_some() {
            let (dx, _) = self.panel_point(i, x, y);
            let t = panel::track();
            self.views[i].ui.drag = Some(((dx - t.x) / t.w).clamp(0.0, 1.0));
            self.redraw(i);
            return;
        }
        let mut menu_changed = false;
        if self.views[i].machine.phase() == Phase::Open && !self.views[i].animating {
            let (dx, dy) = self.panel_point(i, x, y);
            let want_menu = self
                .content_for(i)
                .and_then(|c| c.tools().cloned())
                .is_some_and(|d| tools::wants_menu(&d, self.views[i].ui.tools_menu, dx, dy));
            if self.views[i].ui.tools_menu != want_menu {
                self.views[i].ui.tools_menu = want_menu;
                menu_changed = true;
            }
        }
        let Some(h) = self.panel_hit(i, x, y) else {
            if menu_changed {
                self.redraw(i);
            }
            return;
        };
        let old = self.views[i].ui.hover;
        // Kartın düğmesindeyken kart küçülmez.
        let card = match h {
            Hit::Agent(b) => b.row(),
            _ => None,
        };
        let grows = self.views[i].ui.agent.hover(card, Instant::now());
        if !h.same_target(old) {
            self.views[i].ui.hover = h;
            if (h == Hit::Volume) != (old == Hit::Volume) {
                self.volume_handle(Owner::View(self.views[i].id), h == Hit::Volume);
            }
            if (h == Hit::PrivacyDot) != (old == Hit::PrivacyDot) {
                if h == Hit::PrivacyDot {
                    self.timers.stop(ViewTimer::Machine(Timer::Dwell).id(i));
                } else if self.triggers.hover && self.views[i].pointer_in {
                    self.timers
                        .start(ViewTimer::Machine(Timer::Dwell).id(i), crate::state::DWELL);
                }
                self.sync_privacy_tip(i);
            }
            self.redraw(i);
        } else if menu_changed {
            self.redraw(i);
        }
        if grows {
            self.update_clock(i);
        }
    }

    /// Açık paneldeki tıklama; bir öğeye denk geldiyse `true` (makineye tıklama gitmez).
    fn panel_click(&mut self, i: usize, x: i32, y: i32) -> bool {
        if let Some(group) = self.shows_slider(i) {
            if let Some(hit) = self.panel_hit(i, x, y) {
                match hit {
                    Hit::System(system::SystemHit::Icon)
                        if group == ng_core::SystemGroup::Volume =>
                    {
                        let _ = self
                            .events
                            .send(Event::SystemControl(ng_core::SystemControl::ToggleMute));
                    }
                    Hit::System(system::SystemHit::Slider(pct)) => {
                        self.views[i].ui.hud_drag = Some(group);
                        self.views[i].window.capture();
                        self.apply_hud_level(i, group, pct);
                    }
                    _ => {}
                }
            }
            return true;
        }
        let Some(hit) = self.panel_hit(i, x, y) else {
            return false;
        };
        self.activate_hit(i, hit)
    }

    /// Panel öğesini etkinleştirir (fare tıklaması ya da Enter/Boşluk); öğeye denk geldiyse `true`.
    fn activate_hit(&mut self, i: usize, hit: Hit) -> bool {
        if hit == Hit::Notice {
            self.restart_for_update();
            return true;
        }
        if let Hit::CaptureToast(b) = hit {
            let cmd = match b {
                tools::ToastButton::AddToShelf => ng_core::ToolsCommand::ToastAddToShelf,
                tools::ToastButton::Copy => ng_core::ToolsCommand::ToastCopy,
                tools::ToastButton::Share => ng_core::ToolsCommand::ToastShare,
            };
            let _ = self.events.send(Event::Command {
                module: TOOLS,
                command: Command::Tools(cmd),
            });
            return true;
        }
        if let Hit::Tab(k) = hit {
            self.select_tab(i, k);
            return true;
        }
        let content = self.content_for(i);
        if let Hit::Pomodoro(b) = hit {
            if let Some(d) = content.as_ref().and_then(|c| c.pomodoro()) {
                // "Sıfırla" ya da "İptal et" sonrası panel süre ayarında kalır; açılış ekranı
                // kuralı o sırada çalan medyaya geçirmesin.
                self.tab = Some(POMODORO);
                self.last_opened = Some(POMODORO);
                match b.command(d) {
                    Some(c) => self.pomodoro_command(c),
                    None => self.toggle_focus(),
                }
            }
            return true;
        }
        if let Hit::Agent(b) = hit {
            let Some(d) = content.as_ref().and_then(|c| c.agent()) else {
                return true;
            };
            let before = self.views[i].ui.agent;
            let mut nav = before;
            let command = agent::press(b, d, &mut nav, std::time::SystemTime::now());
            self.tab = Some(AGENT);
            self.last_opened = Some(AGENT);
            if nav != before {
                self.views[i].ui.agent = nav;
                self.views[i].ui.hover = Hit::None;
                if let Some(cur) = self.views[i].ui.kbd {
                    let order = self.kbd_order(i);
                    let kept = order.iter().find(|o| o.same_target(cur)).copied();
                    self.views[i].ui.kbd = kept.or_else(|| {
                        order
                            .iter()
                            .find(|o| matches!(o, Hit::Agent(_)))
                            .copied()
                            .or_else(|| order.first().copied())
                    });
                }
                self.fit_open(i);
                self.animate(i, Phase::Open, SpringKind::Open);
            }
            // "Agent'ta yanıtla" tıklaması pencereyi de öne getirir. Notch gösterilemediği
            // için kendiliğinden bırakılan soru getirmez: odak çalınmaz.
            let go = match (&command, &d.ask) {
                (Some(ng_core::AgentCommand::Terminal(_)), Some(a)) => {
                    Some(ng_core::AgentCommand::Go(a.key))
                }
                _ => None,
            };
            // "Yanıtla" ve kutuya tıklama klavyeyi notch'a alır (tıklama anında izinli).
            if let Some(ng_core::AgentCommand::Reply(id, ng_core::ReplyKey::Write)) = command {
                self.start_typing(i, id);
            }
            for c in [go, command].into_iter().flatten() {
                let _ = self.events.send(Event::Command {
                    module: AGENT,
                    command: Command::Agent(c),
                });
            }
            return true;
        }
        if let Hit::Shelf(b) = hit {
            let Some(d) = content.as_ref().and_then(|c| c.shelf()) else {
                return true;
            };
            let before_h = shelf::open_height(d, self.views[i].ui.shelf);
            let (changed, cmds) = shelf::press(b, d, &mut self.views[i].ui.shelf);
            self.tab = Some(SHELF);
            self.last_opened = Some(SHELF);
            if changed {
                let after_h = shelf::open_height(d, self.views[i].ui.shelf);
                if (after_h - before_h).abs() > 0.5 {
                    self.relayout_open(i);
                } else {
                    self.redraw(i);
                }
            }
            for cmd in cmds {
                let _ = self.events.send(Event::Command {
                    module: SHELF,
                    command: Command::Shelf(cmd),
                });
            }
            return true;
        }
        if let Hit::Tools(b) = hit {
            let Some(d) = content.as_ref().and_then(|c| c.tools()) else {
                return true;
            };
            self.tab = Some(TOOLS);
            self.last_opened = Some(TOOLS);
            if matches!(b, tools::Button::Capture | tools::Button::AreaOption(_)) {
                self.views[i].ui.tools_menu = false;
            }
            for cmd in tools::press(b, d) {
                if matches!(
                    cmd,
                    ng_core::ToolsCommand::Capture | ng_core::ToolsCommand::CaptureWith(_)
                ) && d.delay_secs == 0
                    && d.recording_secs.is_none()
                {
                    self.close_for_capture();
                }
                let _ = self.events.send(Event::Command {
                    module: TOOLS,
                    command: Command::Tools(cmd),
                });
            }
            return true;
        }
        if let Hit::Notify(b) = hit {
            let Some(d) = content.as_ref().and_then(|c| c.notify()) else {
                return true;
            };
            self.tab = Some(NOTIFY);
            self.last_opened = Some(NOTIFY);
            for cmd in notify::press(b, d) {
                let _ = self.events.send(Event::Command {
                    module: NOTIFY,
                    command: Command::Notify(cmd),
                });
            }
            return true;
        }
        let media = content.as_ref().and_then(|c| c.media());
        let Some(m) = media else {
            return false;
        };
        let lyrics_on = self.layout_of(content.as_ref()).is_some();
        match hit {
            // Bildirim düğmesi, HUD kaydırıcısı, sekmeler, Pomodoro, raf ve agent düğmeleri yukarıda işlendi.
            Hit::None
            | Hit::Notice
            | Hit::PrivacyDot
            | Hit::System(_)
            | Hit::Tab(_)
            | Hit::Pomodoro(_)
            | Hit::Shelf(_)
            | Hit::Tools(_)
            | Hit::Notify(_)
            | Hit::CaptureToast(_)
            | Hit::Agent(_) => {
                return false;
            }
            // M-08: varsayılan yer pencereyse sözler süzülen pencerede açılır.
            Hit::Lyrics if !lyrics_on && self.lyrics_go_window() => {
                self.open_float();
                self.close_panels();
            }
            Hit::Lyrics => self.set_lyrics_view(i, !lyrics_on),
            // M-07: "Pencereye al": pencere açılır, notch kapanır.
            Hit::PopOut => {
                self.lyrics_view = false;
                self.open_float();
                self.close_panels();
            }
            Hit::Volume => self.volume_toggle(Owner::View(self.views[i].id)),
            Hit::Line(row) => {
                if m.can_seek {
                    self.seek_line(i, row);
                }
            }
            Hit::Sync => self.resync_lyrics(i),
            Hit::Retry => self.lyrics_command(LyricsCommand::Retry),
            Hit::Progress(r) => {
                if m.can_seek && content.as_ref().is_some_and(|c| c.progress.is_some()) {
                    self.views[i].ui.drag = Some(r);
                    self.views[i].window.capture();
                    self.timers.stop(ViewTimer::Clock.id(i));
                    self.timers.stop(ViewTimer::Lyric.id(i));
                    self.redraw(i);
                }
            }
            Hit::Prev if m.can_prev => self.command(MediaCommand::Previous),
            Hit::Toggle if m.can_toggle => self.command(MediaCommand::TogglePlay),
            Hit::Next if m.can_next => self.command(MediaCommand::Next),
            Hit::Prev | Hit::Toggle | Hit::Next => {}
            // Seçici medya görünümünde açılır (Figma'da söz ekranında seçici yok).
            Hit::Chip if lyrics_on => {
                self.set_lyrics_view(i, false);
                self.views[i].ui.selector = true;
                self.relayout_open(i);
            }
            Hit::Chip => {
                self.views[i].ui.selector = !self.views[i].ui.selector;
                self.relayout_open(i);
            }
            Hit::Row(k) => {
                if let Some(s) = m.sessions.get(k) {
                    let key = s.key;
                    self.command(MediaCommand::Select(key));
                }
                self.views[i].ui.selector = false;
                self.relayout_open(i);
            }
        }
        true
    }

    /// Açık panelin yüksekliği değiştiyse yayla canlanır, değişmediyse yeniden çizilir.
    fn relayout_open(&mut self, i: usize) {
        if self.fit_open(i) {
            self.animate(i, Phase::Open, SpringKind::Open);
        } else {
            self.redraw(i);
        }
    }

    /// Sürükleme bitti: sarma gönderilir (M-04) ya da HUD kaydırıcısı bırakılır. İmleç
    /// dışında bırakıldıysa ayrılma sayılır (yakalama sürerken ayrılma yok sayılmıştı).
    fn panel_release(&mut self, i: usize, x: i32, y: i32) {
        if self.views[i].ui.hud_drag.take().is_some() {
            self.views[i].window.release();
            self.redraw(i);
            let (dx, dy) = self.short_point(i, x, y);
            let r = self.views[i].layout.shape(Phase::Short).rect;
            let inside = dx >= 0.0 && dy >= 0.0 && dx < r.w && dy < r.h;
            if !inside && self.views[i].pointer_in {
                self.views[i].pointer_in = false;
                self.views[i].ui.hover = Hit::None;
                self.step(i, Input::PointerLeave);
            }
            return;
        }
        let Some(r) = self.views[i].ui.drag.take() else {
            return;
        };
        self.views[i].window.release();
        if let Some(p) = self.content_for(i).and_then(|c| c.progress) {
            self.command(MediaCommand::Seek(p.duration.mul_f32(r)));
        }
        self.redraw(i);
        self.update_clock(i);
        self.update_lyric_timer(i);
        let (dx, dy) = self.panel_point(i, x, y);
        let r = self.views[i].layout.shape(Phase::Open).rect;
        let inside = dx >= 0.0 && dy >= 0.0 && dx < r.w && dy < r.h;
        if !inside && self.views[i].pointer_in {
            self.views[i].pointer_in = false;
            self.views[i].ui.hover = Hit::None;
            self.step(i, Input::PointerLeave);
        }
    }

    /// Geliştirici: görünümü doğrudan bir duruma getirir (görsel karşılaştırma).
    fn force(&mut self, phase: Phase) {
        if phase == Phase::Closed {
            return;
        }
        // Yerleşme çizimi ve açık panel yüksekliği zorlanan durumu kullansın diye önce
        // makine aynı duruma getirilir (zamanlayıcılar durdurulur), sonra canlandırılır.
        let inputs: &[Input] = match phase {
            Phase::Hover => &[Input::PointerEnter],
            Phase::Short => &[Input::Pulse],
            Phase::Open => &[Input::Hotkey],
            Phase::Closed => &[],
        };
        for inp in inputs {
            let _ = self.views[0].machine.step(*inp);
        }
        for t in [Timer::Dwell, Timer::Close, Timer::Pulse] {
            self.timers.stop(ViewTimer::Machine(t).id(0));
        }
        self.fit_open(0);
        self.animate(0, phase, SpringKind::Open);
    }

    // ---- Görünürlük (N-07, N-10) ----

    /// N-07: D3D tam ekran veya sunum modu her monitörde gizler. Bunun dışında ön plan
    /// penceresi bu görünümün monitörünü tam ekran kaplıyorsa gizler ([`Self::refresh_cover`]).
    /// `QUNS_BUSY` ve `ABN_FULLSCREENAPP` hangi monitörde olduğunu söylemediği için
    /// yalnızca yeniden değerlendirme tetikler.
    fn fullscreen(&self, i: usize) -> bool {
        self.fullscreen_hint == FullscreenHint::Exclusive || self.views[i].fills_monitor
    }

    fn reevaluate_all(&mut self) {
        for i in 0..self.views.len() {
            self.reevaluate(i);
        }
    }

    fn env_for(&self, i: usize) -> Env {
        let v = &self.views[i];
        Env {
            fullscreen: self.fullscreen(i),
            covered: v.covered,
            peeking: v.peeking,
            // Animasyon bitmeden gizlenmez (kullanıcı denemesi: kapanırken birden kayboluyordu).
            engaged: v.machine.engaged() || v.animating || v.dragging_files,
            dismissed: self.dismissed,
            asked: self.awaiting(),
            privacy: self.privacy.is_active(),
        }
    }

    pub(super) fn reveal_for_pulse(&mut self, i: usize) -> bool {
        if !self.views[i].machine.is_hidden() {
            return true;
        }
        if !visibility::pulse_reveals(self.cfg.visibility, self.env_for(i)) {
            return false;
        }
        logging::info("notch", "shown_pulse");
        self.step(i, Input::Show);
        self.views[i].show_strip(false);
        true
    }

    fn reveal_for_capture_toast(&mut self, i: usize) -> bool {
        if !self.views[i].machine.is_hidden() {
            return true;
        }
        if !visibility::capture_toast_reveals(self.env_for(i)) {
            return false;
        }
        logging::info("notch", "shown_pulse");
        self.step(i, Input::Show);
        self.views[i].show_strip(false);
        true
    }

    fn reevaluate(&mut self, i: usize) {
        if self.dev.state.is_some() {
            return;
        }
        let env = self.env_for(i);
        match visibility::decide(self.cfg.visibility, env) {
            Show::Shown => {
                if self.views[i].machine.is_hidden() {
                    logging::info("notch", "shown");
                    self.step(i, Input::Show);
                } else if !self.views[i].shown || self.views[i].hiding {
                    self.reveal(i);
                }
                self.views[i].show_strip(false);
            }
            Show::Hidden { strip } => {
                if !self.views[i].machine.is_hidden() {
                    // Yalnızca geçişte, sabit türle (kişisel veri yok).
                    logging::info(
                        "notch",
                        if env.fullscreen {
                            "hidden_fullscreen"
                        } else if env.dismissed {
                            "hidden_by_user"
                        } else {
                            "hidden_covered"
                        },
                    );
                    let v = &mut self.views[i];
                    v.pointer_in = false;
                    // Makine gizlenince kuyruğunu siler; içerik kuyruğu da eşit kalmalı.
                    v.pulses.clear();
                    v.pulse = None;
                    self.step(i, Input::Hide);
                }
                self.views[i].show_strip(strip);
            }
        }
    }

    /// Ön plan penceresi notch alanını örtüyor mu, monitörü tamamen kaplıyor mu (ADR 0011).
    fn refresh_cover(&mut self) {
        let fg = shell::foreground();
        // Alt+Tab, Başlat gibi geçici kabuk pencereleri örtme kararını değiştirmez.
        if fg.as_ref().is_some_and(|f| f.transient) {
            return;
        }
        let fg = fg.filter(|f| !f.ignorable);
        for v in &mut self.views {
            v.covered = fg.is_some_and(|f| f.rect.intersects(&v.closed_screen_rect()));
            // Tam ekran: pencere monitörün tamamını kaplar. Görev çubuğu olan monitörde
            // ekranı kaplayan (maximized) pencere çalışma alanında kalır, kaplamaz; görev
            // çubuğu olmayan monitörde ise başlık çubuğu ayırır (ADR 0011).
            let taskbar = v.monitor.work != v.monitor.rect;
            v.fills_monitor =
                fg.is_some_and(|f| f.rect.contains(&v.monitor.rect) && (taskbar || !f.caption));
        }
    }

    // ---- Girdiler ----

    /// Pencere kuyruğunu ve cam değişimini işler (olay döngüsünden, pencere yordamının
    /// dışında).
    pub fn pump(&mut self) {
        if self.effects_changed.swap(false, Ordering::AcqRel) && self.look.blur() > 0.0 {
            // Saydamlık veya güç tasarrufu değişti: cam ↔ ton yedeği (ADR 0006).
            let on = effects_available();
            if on != self.glass_on {
                self.glass_on = on;
                logging::info(
                    "notch",
                    if on {
                        "glass_enabled"
                    } else {
                        "glass_fallback"
                    },
                );
                for i in 0..self.views.len() {
                    let r = self.views[i].apply_glass(on);
                    self.report(r);
                    if !self.views[i].animating {
                        self.settle(i);
                    }
                }
                self.float_glass();
            }
        }
        let msgs: Vec<_> = self.inbox.borrow_mut().drain(..).collect();
        let mut rebuild = false;
        for (id, src, m) in msgs {
            if src == Src::Menu {
                self.menu_msg(id, m);
                continue;
            }
            if id == VOLUME_ID && src == Src::Volume {
                self.volume_msg(m);
                continue;
            }
            if id == FLOAT_ID && src == Src::Float {
                self.float_msg(m);
                continue;
            }
            let Some(i) = self.views.iter().position(|v| v.id == id) else {
                continue;
            };
            match (src, m) {
                (Src::Notch, WindowMsg::MouseMove { x, y }) => {
                    self.volume_pointer_left();
                    if !self.views[i].pointer_in {
                        self.views[i].pointer_in = true;
                        self.views[i].peeking = false;
                        self.step(i, Input::PointerEnter);
                        self.wave_burst(i);
                    }
                    self.panel_move(i, x, y);
                }
                // Sürüklerken (yakalama ya da dosya sürükleme) ayrılma yok sayılır.
                (Src::Notch, WindowMsg::MouseLeave)
                    if self.views[i].ui.drag.is_none()
                        && self.views[i].ui.hud_drag.is_none()
                        && !self.views[i].dragging_files =>
                {
                    let owner = Owner::View(self.views[i].id);
                    if self.views[i].ui.agent.hover(None, Instant::now()) {
                        self.redraw(i);
                        self.update_clock(i);
                    }
                    let menu_was = std::mem::take(&mut self.views[i].ui.tools_menu);
                    match std::mem::take(&mut self.views[i].ui.hover) {
                        Hit::Volume => {
                            self.volume_handle(owner, false);
                            self.redraw(i);
                        }
                        Hit::PrivacyDot => self.sync_privacy_tip(i),
                        Hit::Notice | Hit::System(_) => self.redraw(i),
                        _ if menu_was => self.redraw(i),
                        _ => {}
                    }
                    // Fare ses çubuğuna geçtiyse panel açık kalır.
                    if self
                        .bar
                        .as_ref()
                        .is_some_and(|b| b.owner == owner && b.inside)
                    {
                        continue;
                    }
                    self.views[i].pointer_in = false;
                    // Yanıt yazılırken panel fare çıkınca kapanmaz.
                    if self.writing(i).is_some() {
                        continue;
                    }
                    self.step(i, Input::PointerLeave);
                }
                (Src::Notch, WindowMsg::Key(k)) => self.kbd_key(i, k),
                (Src::Notch, WindowMsg::Text(k)) => self.reply_key(i, k),
                (Src::Notch, WindowMsg::Deactivated) => {
                    self.typing_lost(i);
                    self.kbd_lost();
                }
                (Src::Notch, WindowMsg::LButtonDown { x, y }) => {
                    self.kbd_hide_ring(i);
                    // Kullanıcının etkileşimde olduğu öğe (8.1 #11; ADR 0008).
                    let sel = if self.views[i].machine.phase() == Phase::Open {
                        self.open_module()
                    } else {
                        self.selector.select(&self.cfg.priority).primary
                    };
                    self.selector.set_interaction(sel);
                    if !self.panel_click(i, x, y) {
                        self.step(i, Input::Click);
                    }
                }
                (Src::Notch, WindowMsg::LButtonUp { x, y }) => self.panel_release(i, x, y),
                // Yakalama yarıda kesildi (Alt+Tab, odak çalındı): sarma gönderilmez.
                (Src::Notch, WindowMsg::CaptureChanged) if self.views[i].ui.drag.is_some() => {
                    self.views[i].ui.drag = None;
                    self.redraw(i);
                    self.update_clock(i);
                    self.update_lyric_timer(i);
                }
                (Src::Notch, WindowMsg::CaptureChanged) if self.views[i].ui.hud_drag.is_some() => {
                    self.views[i].ui.hud_drag = None;
                    self.redraw(i);
                }
                (Src::Notch, WindowMsg::Wheel { delta }) => {
                    if !self.hud_wheel(i, delta) {
                        self.lyrics_wheel(i, delta);
                    }
                }
                (Src::Notch, WindowMsg::DragEnter) => self.drag_enter(i, false),
                (Src::Strip, WindowMsg::DragEnter) => self.drag_enter(i, true),
                (Src::Notch, WindowMsg::DragOver { x, y }) => {
                    if self.views[i].dragging_files {
                        let (dx, dy) = self.panel_point(i, x, y);
                        let action = self
                            .content_for(i)
                            .and_then(|c| c.shelf().cloned())
                            .map_or(ng_core::ShelfDropAction::Shelf, |d| {
                                shelf::drop_action_at(&d, dx, dy)
                            });
                        if self.views[i].ui.shelf.drop_action != action {
                            self.views[i].ui.shelf.drop_action = action;
                            self.redraw(i);
                        }
                    }
                }
                (Src::Strip, WindowMsg::DragOver { .. }) => {}
                (Src::Notch, WindowMsg::DragLeave) => {
                    let phase = self.views[i].machine.phase();
                    {
                        let v = &mut self.views[i];
                        v.dragging_files = false;
                        v.ui.shelf.drop_active = false;
                        v.ui.shelf.drop_action = ng_core::ShelfDropAction::Shelf;
                        v.pointer_in = false;
                    }
                    if phase == Phase::Open {
                        self.relayout_open(i);
                    } else {
                        self.redraw(i);
                    }
                    self.step(i, Input::PointerLeave);
                }
                (Src::Strip, WindowMsg::DragLeave) => {
                    self.step(i, Input::PointerLeave);
                }
                (src @ (Src::Notch | Src::Strip), WindowMsg::DropFiles) => {
                    let files = if src == Src::Strip {
                        self.views[i].strip.take_dropped_files()
                    } else {
                        self.views[i].window.take_dropped_files()
                    };
                    let action = if src == Src::Strip {
                        ng_core::ShelfDropAction::Shelf
                    } else {
                        self.views[i].ui.shelf.drop_action
                    };
                    {
                        let v = &mut self.views[i];
                        v.dragging_files = false;
                        v.peeking = false;
                        v.pointer_in = true;
                        v.ui.shelf.drop_active = false;
                        v.ui.shelf.drop_action = ng_core::ShelfDropAction::Shelf;
                    }
                    if !files.is_empty() {
                        {
                            let s = &mut self.views[i].ui.shelf;
                            s.sub = shelf::SubTab::Files;
                            s.clear_selection();
                            s.scroll = 0;
                            s.quick_bar = match action {
                                ng_core::ShelfDropAction::Shelf => shelf::QuickBar::Recent,
                                ng_core::ShelfDropAction::Share => shelf::QuickBar::Shared,
                                ng_core::ShelfDropAction::Open | ng_core::ShelfDropAction::Move => {
                                    shelf::QuickBar::Hidden
                                }
                            };
                        }
                        if self.selector.get(SHELF).is_some() {
                            self.tab = Some(SHELF);
                            self.last_opened = Some(SHELF);
                            self.selector.set_interaction(Some(SHELF));
                        }
                        let _ = self.events.send(Event::ShelfQuickAction {
                            action,
                            paths: files,
                            move_title: self.texts.shelf.move_title.clone(),
                        });
                        self.reevaluate(i);
                        self.step(i, Input::PointerEnter);
                        if self.views[i].machine.phase() != Phase::Open {
                            self.step(i, Input::Open);
                        } else {
                            self.relayout_open(i);
                        }
                    } else {
                        self.redraw(i);
                    }
                }
                (Src::Strip, WindowMsg::MouseMove { .. }) if !self.views[i].peeking => {
                    self.views[i].peeking = true;
                    self.timers.start(ViewTimer::Peek.id(i), PEEK_GRACE);
                }
                (_, WindowMsg::DpiChanged { .. } | WindowMsg::DisplayChanged) => rebuild = true,
                (_, WindowMsg::SettingChanged) => {
                    self.effects_changed.store(true, Ordering::Release);
                    self.waker.wake();
                }
                _ => {}
            }
        }
        if rebuild {
            self.rebuild();
        } else {
            self.reevaluate_all();
        }
    }

    /// Notch'un zamanlayıcısıysa işler ve `true` döner.
    pub fn on_timer(&mut self, id: u32) -> bool {
        match id {
            FLOAT_TIMER => {
                self.float_tick();
                return true;
            }
            VOLUME_DWELL_TIMER | VOLUME_CLOSE_TIMER | VOLUME_DROP_TIMER => {
                self.volume_timer(id);
                return true;
            }
            BROWSE_TIMER => {
                self.timers.stop(BROWSE_TIMER);
                self.lyrics_scroll = Scroll::default();
                for i in 0..self.views.len() {
                    if self.views[i].machine.phase() == Phase::Open {
                        self.redraw(i);
                    }
                }
                return true;
            }
            FLOAT_DRAWER_TIMER => self.finish_drawer(),
            FLOAT_BROWSE_TIMER => {
                self.timers.stop(FLOAT_BROWSE_TIMER);
                if let Some(f) = self.float.as_mut() {
                    f.reset_scroll();
                }
                self.redraw_float();
                return true;
            }
            TRIM_TIMER => {
                self.timers.stop(TRIM_TIMER);
                if ng_platform::process::trim_working_set() {
                    logging::info("notch", "working_set_trimmed");
                }
                return true;
            }
            REBUILD_TIMER => {
                self.dev.rebuilds = self.dev.rebuilds.saturating_sub(1);
                if self.dev.rebuilds == 0 {
                    self.timers.stop(REBUILD_TIMER);
                }
                let mons = monitor::all();
                let cur = self.views.first().map(|v| v.monitor.rect);
                let next = mons
                    .iter()
                    .map(|m| m.rect)
                    .find(|r| Some(*r) != cur)
                    .or(cur);
                self.active = next;
                self.rebuild();
                return true;
            }
            DEBUG_TIMER => {
                self.dev.toggles = self.dev.toggles.saturating_sub(1);
                if self.dev.toggles == 0 {
                    self.timers.stop(DEBUG_TIMER);
                }
                if std::mem::take(&mut self.dev.simulate_lost)
                    && let Some(g) = &self.gpu
                {
                    g.simulate_device_lost();
                }
                if !self.views.is_empty() {
                    self.step(0, Input::Hotkey);
                }
                return true;
            }
            FOCUS_DROP_TIMER => {
                self.focus_drop_leaving();
                // Geçiş bildirimi z sırası oturmadan gelebilir: delikler ve sıra geçişin
                // sonunda bir kez daha okunur (tek atım).
                self.focus_sync(false);
                return true;
            }
            _ => {}
        }
        let Some((i, t)) = ViewTimer::parse(id) else {
            return false;
        };
        self.timers.stop(id);
        if i >= self.views.len() {
            return true;
        }
        match t {
            ViewTimer::Machine(m) => self.step(i, Input::Elapsed(m)),
            ViewTimer::Settle => self.settle(i),
            ViewTimer::Peek => self.views[i].peeking = false,
            ViewTimer::Clock => {
                self.redraw(i);
                self.update_clock(i);
            }
            ViewTimer::Wave => {
                self.views[i].wave_burst = false;
                self.redraw(i);
            }
            ViewTimer::Lyric => {
                self.redraw(i);
                self.update_lyric_timer(i);
            }
            ViewTimer::Minute => {
                self.redraw(i);
                self.update_clock(i);
            }
            ViewTimer::Dance => {
                self.dance_armed &= !(1u32 << i.min(31));
                self.redraw(i);
                self.update_clock(i);
            }
            ViewTimer::Blink => {
                self.blink_armed &= !(1u32 << i.min(31));
                self.blink = !self.blink;
                self.redraw(i);
                if self.blink {
                    self.timers.start(id, BLINK_HOLD);
                } else {
                    self.update_clock(i);
                }
            }
            ViewTimer::Hide => {
                if self.views[i].hiding {
                    self.views[i].hiding = false;
                    self.views[i].show(false);
                }
            }
        }
        self.reevaluate(i);
        true
    }

    /// Global kısayol (N-04): ön plandaki pencerenin monitöründeki notch aç/kapanır.
    pub fn on_hotkey(&mut self, id: i32) {
        if id == FOCUS_HOTKEY_ID {
            // F-06: odak modu kısayolu.
            logging::info("focus", "hotkey_pressed");
            self.toggle_focus();
            self.focus_toast();
            return;
        }
        if id == SCREENSHOT_HOTKEY_ID {
            logging::info("screenshot", "hotkey_pressed");
            self.close_for_capture();
            let _ = self.events.send(Event::ScreenshotTrigger);
            return;
        }
        if id != HOTKEY_ID || self.views.is_empty() {
            return;
        }
        logging::info("notch", "hotkey_pressed");
        self.dismissed = false;
        let prev = Self::kbd_foreground();
        // Süzülen söz penceresi açıkken kısayol klavyeyi ona verir; ikinci basış geri alır.
        if self.float.is_some() {
            if self.kbd_float {
                self.kbd_release(true);
            } else {
                self.float_kbd_acquire(prev);
            }
            return;
        }
        let fg = shell::foreground().map(|f| f.rect);
        let i = fg
            .and_then(|r| {
                self.views
                    .iter()
                    .position(|v| v.monitor.rect.intersects(&r))
            })
            .unwrap_or(0);
        if self.views[i].machine.is_hidden() && !self.fullscreen(i) {
            // Gizliyken kısayol notch'u gösterip açar (göz atma gibi).
            self.views[i].peeking = true;
            self.timers.start(ViewTimer::Peek.id(i), PEEK_GRACE);
            self.reevaluate(i);
        }
        self.step(i, Input::Hotkey);
        // V-08: kısayolla açılan panel klavyeyi alır (halka ilk tuşta belirir).
        if self.views[i].machine.phase() == Phase::Open {
            self.kbd_acquire(i, prev);
        }
    }

    /// Uykudan dönüş (NF-05): monitörler ve GPU değişmiş olabilir; görünümler yeniden kurulur.
    pub fn on_resume(&mut self) {
        logging::info("notch", "resumed");
        self.battery = ng_platform::power::battery();
        self.rebuild();
    }

    /// Güç / pil durumu değişti (`PBT_APMPOWERSTATUSCHANGE`, B-01).
    pub fn on_power_change(&mut self) {
        let fresh = ng_platform::power::battery();
        if fresh == self.battery {
            return;
        }
        self.battery = fresh;
        if self.cfg.idle_content != config::IdleContent::Battery {
            return;
        }
        for i in 0..self.views.len() {
            let v = &self.views[i];
            let pill = matches!(v.machine.phase(), Phase::Closed | Phase::Hover);
            if v.shown && !v.hiding && pill && self.content_for(i).is_none() {
                self.redraw(i);
            }
        }
    }

    /// Kabuk olayları (ADR 0011).
    pub fn on_shell(&mut self, ev: ShellEvents) {
        // F-04: karartma aktif pencereyi izler.
        self.focus_sync(false);
        if ev.contains(ShellEvents::FULLSCREEN_ON) || ev.contains(ShellEvents::FULLSCREEN_OFF) {
            self.fullscreen_hint = shell::fullscreen_hint();
        }
        let window_change = ev.contains(ShellEvents::FULLSCREEN_ON)
            || ev.contains(ShellEvents::FULLSCREEN_OFF)
            || ev.contains(ShellEvents::FOREGROUND)
            || ev.contains(ShellEvents::MOVE_SIZE)
            || ev.contains(ShellEvents::MINIMIZE)
            || ev.contains(ShellEvents::LOCATION);
        if ev.contains(ShellEvents::FOREGROUND) {
            self.fullscreen_hint = shell::fullscreen_hint();
            // Başka bir topmost pencere notch'un üstüne çıkmış olabilir (spike 03).
            for v in &self.views {
                v.restack();
            }
        }
        if window_change && self.cfg.monitor == MonitorMode::Active {
            let fg = shell::foreground().filter(|f| !f.ignorable);
            if let Some(m) = fg.and_then(|f| monitor::of_window(f.hwnd))
                && Some(m.rect) != self.active
                && !self.views.iter().any(|v| v.machine.engaged())
            {
                self.active = Some(m.rect);
                if self.views.first().map(|v| v.monitor.rect) != Some(m.rect) {
                    self.rebuild();
                    return;
                }
            }
        }
        if window_change {
            self.refresh_cover();
        }
        self.reevaluate_all();
    }

    /// Olay yolundan gelen olaylar (ADR 0008).
    pub fn on_event(&mut self, ev: &Event) {
        match ev {
            Event::Present {
                module,
                class,
                view,
            } => {
                // Çalma başladı ya da şarkı değişti: ses dalgası kısa süre oynar.
                let track = view
                    .media()
                    .map(|_| (view.primary.clone(), view.secondary.clone()));
                let burst =
                    view.live && track.is_some() && (!self.last_live || track != self.last_track);
                let changed = track.is_some() && track != self.last_track;
                if track.is_some() {
                    if changed {
                        self.lyrics_scroll = Scroll::default();
                        if let Some(f) = self.float.as_mut() {
                            f.reset_scroll();
                        }
                    }
                    self.last_live = view.live;
                    self.last_track = track;
                }
                self.selector.present(module, *class, (**view).clone());
                if *module == AGENT {
                    self.agent_visibility();
                }
                if *module == POMODORO {
                    self.focus_stage(view.pomodoro());
                }
                if *module == SHELF
                    && let Some(d) = view.shelf()
                {
                    for v in &mut self.views {
                        v.ui.shelf.clamp_scroll(d);
                    }
                }
                if *module == NOTIFY
                    && let Some(d) = view.notify()
                {
                    let max = notify::max_scroll(d);
                    for v in &mut self.views {
                        v.ui.notify_scroll = v.ui.notify_scroll.min(max);
                    }
                }
                // Oynatıcı değişmiş olabilir: ses düğmesi ekrandaysa yeniden okunur.
                let shows_volume = self.float_open()
                    || self.views.iter().any(|v| v.machine.phase() == Phase::Open);
                if changed && shows_volume {
                    self.command(MediaCommand::ReadVolume);
                }
                if *module == MEDIA && self.float_open() {
                    self.redraw_float();
                    self.schedule_float();
                    self.sync_want();
                }
                if burst {
                    for i in 0..self.views.len() {
                        self.views[i].wave_burst = true;
                        self.timers.start(ViewTimer::Wave.id(i), WAVE_BURST);
                    }
                }
                self.repaint_settled();
                if *module == MEDIA {
                    self.redraw_volume();
                }
            }
            Event::Withdraw { module } => {
                if *module == MEDIA {
                    // Medya gitti: söz görünümü ve son sonuç sıfırlanır.
                    self.lyrics_view = false;
                    self.lyrics = None;
                    self.volume = None;
                    self.bar_again = false;
                    self.close_volume();
                }
                self.selector.withdraw(module);
                if *module == POMODORO {
                    self.focus_stage(None);
                }
                self.repaint_settled();
                self.sync_want();
                if *module == MEDIA && self.float_open() {
                    self.redraw_float();
                    self.schedule_float();
                }
            }
            Event::Volume { module, volume } if *module == MEDIA => self.on_volume(*volume),
            Event::Lyrics { track, state } => {
                let current = self
                    .selector
                    .get(MEDIA)
                    .and_then(|p| TrackKey::of_view(&p.view));
                // Önceki şarkının geç gelen sonucu düşer (ADR 0008 eki 2).
                if current == Some(*track) {
                    self.lyrics = Some((*track, (**state).clone()));
                    if self.lyrics_view {
                        self.repaint_settled();
                    }
                    if self.float_open() {
                        self.redraw_float();
                        self.schedule_float();
                    }
                }
            }
            Event::Pulse { module, view } => self.pulse(module, view),
            Event::Update(status) => self.on_update(status),
            Event::Privacy(state) if &self.privacy != state => {
                self.privacy = state.clone();
                self.reevaluate_all();
                self.repaint_settled();
                self.refresh_privacy_tip();
            }
            _ => {}
        }
    }

    /// Kısa genişleme (N-04 "olay gelince açılma"). Aynı sistem olayı grubu (E-12: ör. art
    /// arda Caps Lock aç/kapa veya ses/parlaklık adımları) kuyruğa girmeden yerinde güncellenir.
    fn pulse(&mut self, module: ModuleId, view: &ng_core::ViewState) {
        let is_toast = module == TOOLS && view.capture_toast().is_some();
        if !self.triggers.auto_open && !is_toast {
            return;
        }
        for i in 0..self.views.len() {
            let revealed = if is_toast {
                self.reveal_for_capture_toast(i)
            } else {
                self.reveal_for_pulse(i)
            };
            if !revealed {
                continue;
            }
            if is_toast && self.shows_capture_toast(i) {
                self.views[i].pulse = Some((module, view.clone()));
                if !self.views[i].pointer_in {
                    self.timers
                        .start(ViewTimer::Machine(Timer::Pulse).id(i), CAPTURE_TOAST_HOLD);
                }
                self.redraw(i);
                continue;
            }
            if is_toast
                && self.views[i].machine.phase() == Phase::Closed
                && self.views[i].pointer_in
            {
                self.views[i].pointer_in = false;
                self.step(i, Input::PointerLeave);
            }
            let showing_now = {
                let v = &self.views[i];
                v.machine.phase() == Phase::Closed && !v.pointer_in
            };
            let before_w = if !showing_now && self.shows_system(i) {
                self.short_width(i)
            } else {
                0.0
            };
            let c = {
                let v = &mut self.views[i];
                system::coalesce(
                    v.machine.phase(),
                    &mut v.pulse,
                    &mut v.pulses,
                    showing_now,
                    module,
                    view,
                )
            };
            match c {
                system::Coalesce::ReplaceActive => {
                    if self.views[i].ui.hud_drag == view.system().map(|s| s.group) {
                        continue;
                    }
                    if !self.views[i].pointer_in {
                        self.timers
                            .start(ViewTimer::Machine(Timer::Pulse).id(i), self.system_hold);
                    }
                    if (self.short_width(i) - before_w).abs() > 0.5 {
                        self.animate(i, Phase::Short, SpringKind::Short);
                    } else {
                        self.redraw(i);
                    }
                }
                system::Coalesce::ReplacedQueued => {
                    if self.shows_system(i) {
                        self.redraw(i);
                    }
                }
                system::Coalesce::Enqueue => {
                    let v = &mut self.views[i];
                    if showing_now {
                        v.pulse = Some((module, view.clone()));
                    } else {
                        v.pulses.push_back((module, view.clone()));
                    }
                    self.step(i, Input::Pulse);
                    // Kısa genişleme sürerken kuyruk büyüdüyse noktalar ve "Sırada" ipucu güncellenir (E-12).
                    if self.shows_system(i) {
                        self.redraw(i);
                    }
                }
            }
        }
    }

    fn repaint_settled(&mut self) {
        for i in 0..self.views.len() {
            if self.views[i].animating || self.views[i].machine.is_hidden() {
                continue;
            }
            // Medya geldi ya da gitti: açık panelin yüksekliği değişebilir (168 ↔ 224).
            if self.fit_open(i) {
                self.animate(i, Phase::Open, SpringKind::Open);
            } else {
                self.settle(i);
            }
        }
    }

    // ---- Hata ve cihaz kaybı ----

    fn report(&mut self, r: ng_render::Result<()>) {
        let Err(e) = r else { return };
        logging::error("notch", e.kind);
        if e.is_device_lost()
            && let Err(e2) = self.recover()
        {
            logging::error("notch", e2.kind);
        }
    }

    /// Cihaz kaybı (sürücü güncellemesi, TDR): GPU ve bütün yüzeyler yeniden kurulur. Cam
    /// katmanı D3D'ye bağlı değildir, olduğu gibi kalır.
    fn recover(&mut self) -> ng_render::Result<()> {
        // Önce eski hedefler bırakılır (pencere başına tek DComp hedefi).
        for v in &mut self.views {
            v.gfx = None;
        }
        self.drop_float_gfx();
        self.focus_reset();
        self.close_menu();
        self.close_privacy_tip();
        self.drop_volume();
        self.gpu = None;
        let gpu = Gpu::new()?;
        gpu.set_text_scale(self.look.font_scale());
        for (i, v) in self.views.iter_mut().enumerate() {
            v.build_gfx(&gpu)?;
            v.reset_motion();
            self.timers.stop(ViewTimer::Settle.id(i));
        }
        self.gpu = Some(gpu);
        let style = self.style();
        for i in 0..self.views.len() {
            let content = self.content_for(i);
            let pane = lyrics_pane(
                &self.lyrics,
                self.lyrics_view,
                self.lyrics_scroll,
                content.as_ref(),
            );
            self.views[i].settle(style, content.as_ref(), pane, &self.texts)?;
        }
        if let Some(g) = &self.gpu {
            g.commit()?;
        }
        // Süre etiketi ve söz satırı zamanlayıcıları yeniden kurulur.
        for i in 0..self.views.len() {
            self.update_clock(i);
            self.update_lyric_timer(i);
        }
        self.rebuild_float_gfx();
        self.focus_update(false)?;
        self.schedule_float();
        self.sync_want();
        logging::info("notch", "gpu_rebuilt");
        Ok(())
    }
}

/// Söz bölmesi: söz görünümü seçiliyse ve medya varsa. Sonuç çalan şarkıya ait değilse
/// (`TrackKey` farklı) henüz sonuç yokmuş gibi (yükleniyor) çizilir. Alanlar ayrı
/// alındığı için görünüm değişken ödünç alınmışken de çağrılabilir.
fn lyrics_pane<'a>(
    lyrics: &'a Option<(TrackKey, LyricsState)>,
    on: bool,
    scroll: Scroll,
    content: Option<&ViewState>,
) -> Option<LyricsPane<'a>> {
    if !on {
        return None;
    }
    let key = TrackKey::of_view(content?)?;
    let state = lyrics.as_ref().filter(|(k, _)| *k == key).map(|(_, s)| s);
    Some(LyricsPane {
        layout: LyricsPane::layout_of(state),
        state,
        scroll,
    })
}

impl Drop for Notch {
    fn drop(&mut self) {
        self.hotkeys.unregister(HOTKEY_ID);
        self.focus_release();
        for slot in 0..self.views.len() {
            for t in ViewTimer::ALL {
                self.timers.stop(t.id(slot));
            }
        }
        self.close_privacy_tip();
        self.timers.stop(TRIM_TIMER);
        self.timers.stop(DEBUG_TIMER);
        self.timers.stop(REBUILD_TIMER);
        self.timers.stop(FLOAT_TIMER);
        self.timers.stop(BROWSE_TIMER);
        self.timers.stop(FLOAT_BROWSE_TIMER);
        self.timers.stop(VOLUME_DWELL_TIMER);
        self.drop_volume();
        // Pencere kapanırken konum saklanır.
        self.close_float();
    }
}

/// Kapalı/hover hapta saat veya tarih için zamanlayıcı beklemesi (B-02, NF-04).
fn idle_timer_wait(
    has_content: bool,
    pomodoro: bool,
    calendar: bool,
    idle: config::IdleContent,
    now: ng_platform::clock::LocalTime,
) -> Option<Duration> {
    if pomodoro || calendar {
        return None;
    }
    if has_content {
        return Some(now.until_next_minute() + MINUTE_SLACK);
    }
    match idle {
        config::IdleContent::Clock => Some(now.until_next_minute() + MINUTE_SLACK),
        config::IdleContent::Date => Some(now.until_next_day() + MINUTE_SLACK),
        config::IdleContent::Battery | config::IdleContent::Empty => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_timer_runs_only_when_needed() {
        let now = ng_platform::clock::LocalTime {
            day: 14,
            month: 12,
            weekday: 1,
            hour: 16,
            minute: 10,
            second: 30,
            millis: 0,
        };
        assert_eq!(
            idle_timer_wait(false, false, false, config::IdleContent::Clock, now),
            Some(now.until_next_minute() + MINUTE_SLACK)
        );
        assert_eq!(
            idle_timer_wait(false, false, false, config::IdleContent::Date, now),
            Some(now.until_next_day() + MINUTE_SLACK)
        );
        assert_eq!(
            idle_timer_wait(false, false, false, config::IdleContent::Battery, now),
            None
        );
        assert_eq!(
            idle_timer_wait(false, false, false, config::IdleContent::Empty, now),
            None
        );
        // Medya veya agent açıkken boşta ayarı Battery/Empty olsa da saat güncellenir.
        assert_eq!(
            idle_timer_wait(true, false, false, config::IdleContent::Empty, now),
            Some(now.until_next_minute() + MINUTE_SLACK)
        );
    }

    #[test]
    fn view_timer_ids_roundtrip() {
        for slot in [0usize, 1, 7] {
            for t in ViewTimer::ALL {
                assert_eq!(ViewTimer::parse(t.id(slot)), Some((slot, t)));
            }
        }
        assert_eq!(ViewTimer::parse(TRIM_TIMER), None);
        // Her görünüm 16'lık bir aralık kullanır, kodlar çakışmaz.
        assert!(ViewTimer::ALL.len() <= 16);
        assert_eq!(
            ViewTimer::parse(VIEW_TIMER_BASE + 16),
            Some((1, ViewTimer::ALL[0]))
        );
        // Kayıt zamanlayıcıları (TimerRegistry, 1'den yukarı) uygulama aralığına girmez.
        const { assert!(TRIM_TIMER >= APP_TIMER_BASE && VIEW_TIMER_BASE > TRIM_TIMER) };
    }
}
