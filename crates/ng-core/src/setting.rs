// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Ayarlar penceresinden gelen tek alanlık değişiklikler (S-01, V-04).
//!
//! Pencere bütün ayarı göndermez: her değişiklik tek alanı adlandırır ve uygulama onu
//! dosyadan taze okunan ayarın üzerine uygular (ADR 0019). Böylece dışarıdan yapılan
//! düzenlemeler korunur.

use crate::config::{
    Calendar, CalendarSource, CaptureKind, CaptureMode, Config, Custom, DEFAULT_FOCUS_HOTKEY,
    DEFAULT_HOTKEY, DEFAULT_SCREENSHOT_HOTKEY, DEFAULT_SNAP_HOTKEY, FocusScope, IdleContent,
    LyricsAlign, LyricsPlace, MonitorMode, OpenScreen, PinnedApp, ProgressStyle, QuickTile,
    Screenshot, ShapeChoice, Shelf, SystemEvents, Taskbar, TaskbarMonitors, TaskbarStyle,
    ThemeChoice, ToneChoice, Visibility, ranges,
};
use crate::hotkey;
use crate::i18n::Language;
use crate::present::PriorityItem;
use crate::saved_theme::{MAX_THEMES, SavedTheme, clean_name, unique_name};

/// Bugün modülü olan öncelik öğeleri (N-09). Diğerleri yapılandırmada yerini korur ama
/// ayarlar penceresinde gösterilmez.
pub const SHOWN_PRIORITY: [PriorityItem; 3] = [
    PriorityItem::Interaction,
    PriorityItem::Pomodoro,
    PriorityItem::Media,
];

/// Tetikleyiciler (N-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Hover,
    Click,
    Hotkey,
    AutoOpen,
}

/// Sistem olayı türleri (E-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEventKind {
    Power,
    Display,
    Locks,
    PowerMode,
    Audio,
    Bluetooth,
    Wifi,
    Radios,
    Camera,
    Welcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
    /// Kısa genişleme gösterim süresi, ms (E-01).
    SystemDuration(u16),
    /// Sistem olayı türünü aç/kapat (E-10).
    SystemToggle(SystemEventKind, bool),
    Language(Language),
    HideFromCapture(bool),
    Theme(ThemeChoice),
    Tone(ToneChoice),
    Shape(ShapeChoice),
    Visibility(Visibility),
    Monitor(MonitorMode),
    MonitorDevice(String),
    Trigger(Trigger, bool),
    OpenScreen(OpenScreen),
    OpenScreenModule(String),
    /// Öğeyi gösterilen öğeler arasında bir sıra yukarı ya da aşağı taşır.
    MovePriority {
        item: PriorityItem,
        up: bool,
    },
    Glow(bool),
    /// Kapalı notch'ta maskot Işıl (X-03).
    Mascot(bool),
    /// Boşta kapalı notch içeriği (B-01).
    IdleContent(IdleContent),
    /// Müzik çalarken Işıl dalganın yerinde dans eder.
    Dancer(bool),
    Progress(ProgressStyle),
    LyricsOpenIn(LyricsPlace),
    LyricsAlign(LyricsAlign),
    FloatCompact(bool),
    UpdateCheck(bool),
    Beta(bool),
    PomodoroSound(bool),
    /// "Bitince yanıtla" (ADR 0037).
    ReplyOnDone(bool),
    /// Takvim bağlantısı ekler (adres; ad adresten türetilir, C-01).
    CalendarAdd(String),
    CalendarRemove(usize),
    /// Yenileme aralığı, dakika (C-03).
    CalendarRefresh(u16),
    CalendarAutoOpen(bool),
    FocusScope(FocusScope),
    FocusAuto(bool),
    /// Karartılmayacak uygulama ekler (exe adı; F-03).
    AllowAdd(String),
    AllowRemove(String),
    /// Pano geçmişi üst sınırı (10..=200; R-02).
    ShelfLimit(u16),
    /// Parola yöneticisi içeriklerini atlama (R-03).
    ShelfSkipPasswords(bool),
    /// Pano görsellerini saklama (8.1 #15).
    ShelfSaveImages(bool),
    /// Pano geçmişini temizle düğmesi (dosyada alan değiştirmez).
    ShelfClearClipboard,
    /// Bütün ayarları varsayılana döndürür.
    Reset,
    /// Özelleştirme (V-06): `None` temanın vurgusu.
    Accent(Option<[u8; 3]>),
    FollowWindows(bool),
    Surface(u8),
    Blur(bool),
    Shadow(bool),
    Rim(bool),
    Grain(u8),
    Tint(u8),
    Size(u8),
    Corner(u8),
    FontScale(u8),
    Speed(u8),
    ReduceMotion(bool),
    /// Yalnızca `[custom]` bölümünü varsayılana döndürür.
    ResetCustom,
    /// Şimdiki görünümü verilen adla Temalarım'a kaydeder (V-07).
    SaveTheme(String),
    /// Kayıtlı temayı uygular: tema, ton, şekil ve özelleştirme.
    ApplyTheme(usize),
    DeleteTheme(usize),
    /// Dosyadan içe aktarılan, doğrulanmış tema.
    ImportTheme(Box<SavedTheme>),
    /// Notch kısayolu (S-08): `None` kısayolu kapatır, `Some` yazar ve açar.
    NotchHotkey(Option<String>),
    /// Odak kısayolu; boş yazım kapalı demektir.
    FocusHotkey(String),
    /// Ekran görüntüsü kısayolu (`X-10`); boş yazım kapalı demektir.
    ScreenshotHotkey(String),
    /// Tüm kısayolları varsayılana döndürür.
    ResetHotkeys,
    /// Ekran görüntüsü / ekran kaydı işlem türü (`X-10`).
    ScreenshotKind(CaptureKind),
    /// Etkin işlem türü için yakalama/kayıt alanı (`X-10`).
    ScreenshotMode(CaptureMode),
    /// Ekran görüntüsü gecikmesi (saniye: 0, 3, 10; `X-10`).
    ScreenshotDelay(u8),
    /// Ekran görüntüsünde imleç yakalansın mı (`X-10`).
    ScreenshotCursor(bool),
    /// Uygulama bildirimlerini uygulama bazında aç/kapat (`U-03`).
    NotifyApp {
        app_id: String,
        enabled: bool,
    },
    /// Alt görev çubuğunu aç/kapat (`T-14`).
    TaskbarEnabled(bool),
    /// Alt görev çubuğu biçimi (`T-08`).
    TaskbarStyle(TaskbarStyle),
    /// Alt görev çubuğu görünürlük modu (`T-10`).
    TaskbarVisibility(Visibility),
    /// Çoklu monitör pencere gösterim modu (`T-09`).
    TaskbarMonitors(TaskbarMonitors),
    /// Alt görev çubuğu yüksekliği px (`V-06`).
    TaskbarHeight(u16),
    /// Alt görev çubuğu ikon boyutu px (`V-06`).
    TaskbarIconSize(u16),
    /// Ada biçiminde alt boşluk px (`V-06`).
    TaskbarBottomGap(u16),
    /// Sabitlenmiş taskbar uygulamaları (`T-04`, `T-23`).
    TaskbarPinned(Vec<PinnedApp>),
    /// Denetim merkezi hızlı düğmeleri sırası ve görünürlüğü (`T-11`, `T-22`).
    TaskbarQuickTiles(Vec<QuickTile>),
    /// Pencere yerleşimi global kısayolu (`T-18`).
    SnapHotkey(String),
    /// İlk açılış karşılaması bitti ya da atlandı (S-07).
    FirstRunDone,
}

impl SettingChange {
    pub fn apply(&self, c: &mut Config) {
        match self {
            Self::SystemDuration(v) => {
                c.system_events.duration_ms = SystemEvents::clamp_duration(*v)
            }
            Self::SystemToggle(k, v) => {
                let s = &mut c.system_events;
                *match k {
                    SystemEventKind::Power => &mut s.power,
                    SystemEventKind::Display => &mut s.display,
                    SystemEventKind::Locks => &mut s.locks,
                    SystemEventKind::PowerMode => &mut s.power_mode,
                    SystemEventKind::Audio => &mut s.audio,
                    SystemEventKind::Bluetooth => &mut s.bluetooth,
                    SystemEventKind::Wifi => &mut s.wifi,
                    SystemEventKind::Radios => &mut s.radios,
                    SystemEventKind::Camera => &mut s.camera,
                    SystemEventKind::Welcome => &mut s.welcome,
                } = *v;
            }
            Self::Language(v) => c.general.language = *v,
            Self::HideFromCapture(v) => c.general.hide_from_capture = *v,
            Self::Theme(v) => c.notch.theme = *v,
            Self::Tone(v) => c.notch.tone = *v,
            Self::Shape(v) => c.notch.shape = *v,
            Self::Visibility(v) => c.notch.visibility = *v,
            Self::Monitor(v) => c.notch.monitor = *v,
            Self::MonitorDevice(v) => c.notch.monitor_device.clone_from(v),
            Self::Trigger(t, v) => {
                let tr = &mut c.notch.triggers;
                *match t {
                    Trigger::Hover => &mut tr.hover,
                    Trigger::Click => &mut tr.click,
                    Trigger::Hotkey => &mut tr.hotkey,
                    Trigger::AutoOpen => &mut tr.auto_open,
                } = *v;
            }
            Self::OpenScreen(v) => c.notch.open_screen = *v,
            Self::OpenScreenModule(v) => c.notch.open_screen_module.clone_from(v),
            Self::MovePriority { item, up } => move_priority(&mut c.notch.priority, *item, *up),
            Self::Glow(v) => c.media.glow = *v,
            Self::Mascot(v) => c.notch.mascot = *v,
            Self::IdleContent(v) => c.notch.idle_content = *v,
            Self::Dancer(v) => c.media.dancer = *v,
            Self::Progress(v) => c.media.progress_style = *v,
            Self::LyricsOpenIn(v) => c.lyrics.open_in = *v,
            Self::LyricsAlign(v) => c.lyrics.align = *v,
            Self::FloatCompact(v) => c.lyrics.float_compact = *v,
            Self::UpdateCheck(v) => c.update.check = *v,
            Self::Beta(v) => c.update.beta = *v,
            Self::PomodoroSound(v) => c.pomodoro.sound = *v,
            Self::ReplyOnDone(v) => c.agent.reply_on_done = *v,
            Self::CalendarAdd(url) => {
                let s = CalendarSource::named("", url);
                let cal = &mut c.calendar;
                if !s.url.is_empty()
                    && cal.sources.len() < Calendar::MAX_SOURCES
                    && cal.sources.iter().all(|e| e.url != s.url)
                {
                    cal.sources.push(s);
                }
            }
            Self::CalendarRemove(i) => {
                if *i < c.calendar.sources.len() {
                    c.calendar.sources.remove(*i);
                }
            }
            Self::CalendarRefresh(m) => {
                if Calendar::REFRESH_CHOICES.contains(m) {
                    c.calendar.refresh_minutes = *m;
                }
            }
            Self::CalendarAutoOpen(v) => c.calendar.auto_open = *v,
            Self::FocusScope(v) => c.focus.scope = *v,
            Self::FocusAuto(v) => c.focus.auto = *v,
            Self::AllowAdd(exe) => {
                let exe = exe.trim().to_lowercase();
                if !exe.is_empty() && !c.focus.allow.contains(&exe) {
                    c.focus.allow.push(exe);
                }
            }
            Self::AllowRemove(exe) => c.focus.allow.retain(|e| e != exe),
            Self::ShelfLimit(v) => c.shelf.limit = Shelf::clamp_limit(*v),
            Self::ShelfSkipPasswords(v) => c.shelf.skip_passwords = *v,
            Self::ShelfSaveImages(v) => c.shelf.save_images = *v,
            Self::ShelfClearClipboard => {}
            Self::Reset => {
                // Karşılama bir daha açılmaz.
                let done = c.general.first_run_done;
                *c = Config::default();
                c.general.first_run_done = done;
            }
            Self::FirstRunDone => c.general.first_run_done = true,
            Self::Accent(v) => {
                c.custom.accent = *v;
                if v.is_some() {
                    c.custom.follow_windows = false;
                }
            }
            Self::FollowWindows(v) => c.custom.follow_windows = *v,
            Self::Surface(v) => c.custom.surface = Some((*v).min(100)),
            Self::Blur(v) => c.custom.blur = Some(*v),
            Self::Shadow(v) => c.custom.shadow = Some(*v),
            Self::Rim(v) => c.custom.rim = Some(*v),
            Self::Grain(v) => c.custom.grain = Some((*v).min(100)),
            Self::Tint(v) => c.custom.tint = Some((*v).min(100)),
            Self::Size(v) => c.custom.size = Some(clamp(*v, ranges::SIZE)),
            Self::Corner(v) => c.custom.corner = Some(clamp(*v, ranges::CORNER)),
            Self::FontScale(v) => c.custom.font = Some(clamp(*v, ranges::FONT)),
            Self::Speed(v) => c.custom.speed = Some(clamp(*v, ranges::SPEED)),
            Self::ReduceMotion(v) => c.custom.reduce_motion = *v,
            Self::ResetCustom => c.custom = Custom::default(),
            Self::SaveTheme(name) => {
                let name = unique_name(name, &c.themes);
                if !name.is_empty() && c.themes.len() < MAX_THEMES {
                    c.themes.push(SavedTheme {
                        name,
                        theme: c.notch.theme,
                        tone: c.notch.tone,
                        shape: c.notch.shape,
                        custom: c.custom,
                    });
                }
            }
            Self::ApplyTheme(i) => {
                if let Some(t) = c.themes.get(*i).cloned() {
                    c.notch.theme = t.theme;
                    c.notch.tone = t.tone;
                    c.notch.shape = t.shape;
                    c.custom = t.custom;
                }
            }
            Self::DeleteTheme(i) => {
                if *i < c.themes.len() {
                    c.themes.remove(*i);
                }
            }
            Self::ImportTheme(t) => {
                let name = unique_name(&clean_name(&t.name), &c.themes);
                if !name.is_empty() && c.themes.len() < MAX_THEMES {
                    c.themes.push(SavedTheme {
                        name,
                        ..(**t).clone()
                    });
                }
            }
            Self::NotchHotkey(None) => c.notch.triggers.hotkey = false,
            Self::NotchHotkey(Some(spec)) => {
                let spec = spec.trim();
                let taken = hotkey::same(spec, &c.focus.hotkey)
                    || hotkey::same(spec, &c.screenshot.hotkey)
                    || hotkey::same(spec, &c.taskbar.snap_hotkey);
                if !spec.is_empty() && !taken {
                    c.notch.hotkey = spec.to_owned();
                    c.notch.triggers.hotkey = true;
                }
            }
            Self::FocusHotkey(spec) => {
                let spec = spec.trim();
                let taken = (c.notch.triggers.hotkey && hotkey::same(spec, &c.notch.hotkey))
                    || hotkey::same(spec, &c.screenshot.hotkey)
                    || hotkey::same(spec, &c.taskbar.snap_hotkey);
                if !taken {
                    c.focus.hotkey = spec.to_owned();
                }
            }
            Self::ScreenshotHotkey(spec) => {
                let spec = spec.trim();
                let taken = (c.notch.triggers.hotkey && hotkey::same(spec, &c.notch.hotkey))
                    || hotkey::same(spec, &c.focus.hotkey)
                    || hotkey::same(spec, &c.taskbar.snap_hotkey);
                if !taken {
                    c.screenshot.hotkey = spec.to_owned();
                }
            }
            Self::SnapHotkey(spec) => {
                let spec = spec.trim();
                let taken = (c.notch.triggers.hotkey && hotkey::same(spec, &c.notch.hotkey))
                    || hotkey::same(spec, &c.focus.hotkey)
                    || hotkey::same(spec, &c.screenshot.hotkey);
                if !taken {
                    c.taskbar.snap_hotkey = spec.to_owned();
                }
            }
            Self::ResetHotkeys => {
                c.notch.hotkey = DEFAULT_HOTKEY.to_owned();
                c.notch.triggers.hotkey = true;
                c.focus.hotkey = DEFAULT_FOCUS_HOTKEY.to_owned();
                c.screenshot.hotkey = DEFAULT_SCREENSHOT_HOTKEY.to_owned();
                c.taskbar.snap_hotkey = DEFAULT_SNAP_HOTKEY.to_owned();
            }
            Self::ScreenshotKind(v) => c.screenshot.kind = *v,
            Self::ScreenshotMode(v) => c.screenshot.set_active_mode(*v),
            Self::ScreenshotDelay(v) => c.screenshot.delay_secs = Screenshot::clamp_delay(*v),
            Self::ScreenshotCursor(v) => c.screenshot.include_cursor = *v,
            Self::NotifyApp { app_id, enabled } => c.notifications.set_enabled(app_id, *enabled),
            Self::TaskbarEnabled(v) => c.taskbar.enabled = *v,
            Self::TaskbarStyle(v) => c.taskbar.style = *v,
            Self::TaskbarVisibility(v) => c.taskbar.visibility = *v,
            Self::TaskbarMonitors(v) => c.taskbar.monitors = *v,
            Self::TaskbarHeight(v) => c.taskbar.height = Taskbar::clamp_height(*v),
            Self::TaskbarIconSize(v) => c.taskbar.icon_size = Taskbar::clamp_icon_size(*v),
            Self::TaskbarBottomGap(v) => c.taskbar.bottom_gap = Taskbar::clamp_bottom_gap(*v),
            Self::TaskbarPinned(list) => {
                c.taskbar.pinned = Taskbar::sanitize_pinned(list.iter().cloned());
            }
            Self::TaskbarQuickTiles(list) => {
                c.taskbar.quick_tiles = Taskbar::sanitize_quick_tiles(list.iter().copied());
            }
        }
    }
}

fn clamp(v: u8, (lo, hi): (u8, u8)) -> u8 {
    v.clamp(lo, hi)
}

/// Gösterilen öğeler kendi aralarında yer değiştirir; gösterilmeyenler yerinde kalır.
fn move_priority(order: &mut [PriorityItem], item: PriorityItem, up: bool) {
    let slots: Vec<usize> = (0..order.len())
        .filter(|&i| SHOWN_PRIORITY.contains(&order[i]))
        .collect();
    let Some(at) = slots.iter().position(|&i| order[i] == item) else {
        return;
    };
    let to = if up { at.checked_sub(1) } else { Some(at + 1) };
    if let Some(&other) = to.and_then(|t| slots.get(t)) {
        order.swap(slots[at], other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PriorityItem::*;

    #[test]
    fn calendar_changes() {
        let mut c = Config::default();
        SettingChange::CalendarAdd(" webcal://www.okul.edu.tr/a.ics ".into()).apply(&mut c);
        SettingChange::CalendarAdd("webcal://www.okul.edu.tr/a.ics".into()).apply(&mut c);
        SettingChange::CalendarAdd("   ".into()).apply(&mut c);
        assert_eq!(c.calendar.sources.len(), 1, "yinelenen ve boş eklenmez");
        assert_eq!(c.calendar.sources[0].name, "okul.edu.tr");
        for i in 0..9 {
            SettingChange::CalendarAdd(format!("https://h/{i}")).apply(&mut c);
        }
        assert_eq!(c.calendar.sources.len(), Calendar::MAX_SOURCES);
        SettingChange::CalendarRemove(0).apply(&mut c);
        SettingChange::CalendarRemove(99).apply(&mut c);
        assert_eq!(c.calendar.sources.len(), Calendar::MAX_SOURCES - 1);
        SettingChange::CalendarRefresh(60).apply(&mut c);
        SettingChange::CalendarRefresh(7).apply(&mut c);
        assert_eq!(
            c.calendar.refresh_minutes, 60,
            "geçersiz aralık yok sayılır"
        );
        SettingChange::CalendarAutoOpen(false).apply(&mut c);
        assert!(!c.calendar.auto_open);
    }

    fn applied(change: SettingChange) -> Config {
        let mut c = Config::default();
        change.apply(&mut c);
        c
    }

    #[test]
    fn each_change_sets_one_field() {
        use SettingChange as S;
        assert_eq!(
            applied(S::Language(Language::En)).general.language,
            Language::En
        );
        assert!(applied(S::HideFromCapture(true)).general.hide_from_capture);
        assert_eq!(
            applied(S::Theme(ThemeChoice::Duz)).notch.theme,
            ThemeChoice::Duz
        );
        assert_eq!(
            applied(S::Tone(ToneChoice::Acik)).notch.tone,
            ToneChoice::Acik
        );
        assert_eq!(
            applied(S::Shape(ShapeChoice::Notch)).notch.shape,
            ShapeChoice::Notch
        );
        assert_eq!(
            applied(S::Visibility(Visibility::Peek)).notch.visibility,
            Visibility::Peek
        );
        assert_eq!(
            applied(S::Monitor(MonitorMode::Each)).notch.monitor,
            MonitorMode::Each
        );
        assert_eq!(
            applied(S::MonitorDevice("d".into())).notch.monitor_device,
            "d"
        );
        assert!(
            !applied(S::Trigger(Trigger::Hover, false))
                .notch
                .triggers
                .hover
        );
        assert!(
            !applied(S::Trigger(Trigger::Click, false))
                .notch
                .triggers
                .click
        );
        assert!(
            !applied(S::Trigger(Trigger::Hotkey, false))
                .notch
                .triggers
                .hotkey
        );
        assert!(
            !applied(S::Trigger(Trigger::AutoOpen, false))
                .notch
                .triggers
                .auto_open
        );
        assert_eq!(
            applied(S::OpenScreen(OpenScreen::Last)).notch.open_screen,
            OpenScreen::Last
        );
        assert_eq!(
            applied(S::OpenScreenModule("pomodoro".into()))
                .notch
                .open_screen_module,
            "pomodoro"
        );
        assert!(!applied(S::Glow(false)).media.glow);
        assert!(!applied(S::Mascot(false)).notch.mascot);
        assert!(applied(S::Mascot(true)).notch.mascot);
        assert!(applied(S::Dancer(true)).media.dancer);
        assert!(!applied(S::Dancer(false)).media.dancer);
        assert_eq!(
            applied(S::Progress(ProgressStyle::Wave))
                .media
                .progress_style,
            ProgressStyle::Wave
        );
        assert_eq!(
            applied(S::LyricsOpenIn(LyricsPlace::Last)).lyrics.open_in,
            LyricsPlace::Last
        );
        assert!(!applied(S::UpdateCheck(false)).update.check);
        assert!(applied(S::Beta(true)).update.beta);
        assert!(!applied(S::PomodoroSound(false)).pomodoro.sound);
        assert_eq!(
            applied(S::FocusScope(FocusScope::All)).focus.scope,
            FocusScope::All
        );
        assert!(!applied(S::FocusAuto(false)).focus.auto);
    }

    #[test]
    fn allow_list_stays_lowercase_and_unique() {
        let mut c = Config::default();
        SettingChange::AllowAdd(" Code.EXE ".into()).apply(&mut c);
        SettingChange::AllowAdd("code.exe".into()).apply(&mut c);
        SettingChange::AllowAdd("  ".into()).apply(&mut c);
        assert_eq!(c.focus.allow, ["code.exe"]);
        SettingChange::AllowRemove("code.exe".into()).apply(&mut c);
        assert!(c.focus.allow.is_empty());
    }

    #[test]
    fn priority_moves_only_between_shown_items() {
        let mut c = Config::default();
        let up = |c: &mut Config, item, up| SettingChange::MovePriority { item, up }.apply(c);
        // Varsayılan: Interaction, CriticalTime, AgentApproval, Pomodoro, Media, Info.
        up(&mut c, Pomodoro, true);
        assert_eq!(
            c.notch.priority,
            [
                Pomodoro,
                CriticalTime,
                AgentApproval,
                Interaction,
                Media,
                Info
            ]
        );
        up(&mut c, Pomodoro, true);
        assert_eq!(c.notch.priority[0], Pomodoro, "en üstte kalır");
        up(&mut c, Media, false);
        assert_eq!(c.notch.priority[4], Media, "en altta kalır");
        up(&mut c, Info, true);
        assert_eq!(c.notch.priority[5], Info, "gösterilmeyen öğe taşınmaz");
    }

    #[test]
    fn reset_returns_defaults() {
        let mut c = applied(SettingChange::Glow(false));
        c.focus.allow.push("code.exe".into());
        SettingChange::Reset.apply(&mut c);
        assert_eq!(c, Config::default());
    }

    #[test]
    fn custom_changes_stay_in_range_and_reset_only_custom() {
        use SettingChange as S;
        let c = applied(S::Size(250));
        assert_eq!(c.custom.size, Some(130));
        assert_eq!(applied(S::FontScale(1)).custom.font, Some(90));
        assert_eq!(applied(S::Surface(200)).custom.surface, Some(100));
        let mut c = Config::default();
        S::Accent(Some([1, 2, 3])).apply(&mut c);
        S::FollowWindows(true).apply(&mut c);
        assert!(c.custom.follow_windows, "ikisi ayrı ayarlanabilir");
        S::Accent(Some([4, 5, 6])).apply(&mut c);
        assert!(
            !c.custom.follow_windows,
            "renk seçmek Windows izlemeyi kapatır"
        );
        S::Theme(ThemeChoice::Duz).apply(&mut c);
        S::ResetCustom.apply(&mut c);
        assert_eq!(c.custom, Custom::default());
        assert_eq!(c.notch.theme, ThemeChoice::Duz);
    }

    #[test]
    fn saved_themes_save_apply_delete_and_import() {
        use SettingChange as S;
        let mut c = Config::default();
        S::Theme(ThemeChoice::Duz).apply(&mut c);
        S::Accent(Some([9, 9, 9])).apply(&mut c);
        S::SaveTheme("Benim".into()).apply(&mut c);
        S::SaveTheme("Benim".into()).apply(&mut c);
        assert_eq!(c.themes.len(), 2);
        assert_eq!(c.themes[1].name, "Benim 2", "ad tekil olur");
        S::Theme(ThemeChoice::BuzluCam).apply(&mut c);
        S::ResetCustom.apply(&mut c);
        S::ApplyTheme(0).apply(&mut c);
        assert_eq!(c.notch.theme, ThemeChoice::Duz);
        assert_eq!(c.custom.accent, Some([9, 9, 9]));
        S::ApplyTheme(99).apply(&mut c);
        S::DeleteTheme(0).apply(&mut c);
        S::DeleteTheme(99).apply(&mut c);
        assert_eq!(c.themes.len(), 1);
        let t = c.themes[0].clone();
        S::ImportTheme(Box::new(t)).apply(&mut c);
        assert_eq!(c.themes[1].name, "Benim 2 2");
        for _ in 0..30 {
            S::SaveTheme("x".into()).apply(&mut c);
        }
        assert_eq!(c.themes.len(), MAX_THEMES, "üst sınır");
        let text = toml::to_string(&c).expect("yazılır");
        let back: Config = toml::from_str(&text).expect("okunur");
        assert_eq!(back, c, "yapılandırmada tur atar");
    }

    #[test]
    fn hotkeys_edit_disable_and_never_duplicate() {
        use SettingChange as S;
        let base = Config::default();
        let mut c = base.clone();
        S::NotchHotkey(Some(" Ctrl+Alt+K ".into())).apply(&mut c);
        assert_eq!(c.notch.hotkey, "Ctrl+Alt+K");
        S::NotchHotkey(None).apply(&mut c);
        assert!(!c.notch.triggers.hotkey);
        // Aynı birleşim başka işleve verilmez (büyük/küçük harf ve sıra sayılmaz).
        let mut c = base.clone();
        S::NotchHotkey(Some("alt+win+o".into())).apply(&mut c);
        assert_eq!(c.notch, base.notch, "odak kısayolunu almaz");
        S::FocusHotkey("Win+Alt+N".into()).apply(&mut c);
        assert_eq!(c.focus.hotkey, "Win+Alt+O", "notch kısayolunu almaz");
        S::FocusHotkey(String::new()).apply(&mut c);
        assert!(c.focus.hotkey.is_empty(), "boş: kapalı");
        // Kapalı notch kısayolu çakışma sayılmaz.
        S::NotchHotkey(None).apply(&mut c);
        S::FocusHotkey("Win+Alt+N".into()).apply(&mut c);
        assert_eq!(c.focus.hotkey, "Win+Alt+N");
        S::ScreenshotHotkey("Ctrl+Alt+S".into()).apply(&mut c);
        assert_eq!(c.screenshot.hotkey, "Ctrl+Alt+S");
        S::ScreenshotHotkey("Win+Alt+N".into()).apply(&mut c);
        assert_eq!(c.screenshot.hotkey, "Ctrl+Alt+S", "odak kısayolunu almaz");
        S::ResetHotkeys.apply(&mut c);
        assert_eq!(
            (
                c.notch.hotkey.as_str(),
                c.notch.triggers.hotkey,
                c.focus.hotkey.as_str(),
                c.screenshot.hotkey.as_str(),
            ),
            ("Win+Alt+N", true, "Win+Alt+O", "Win+Alt+S")
        );
        S::ScreenshotHotkey("Win+Alt+O".into()).apply(&mut c);
        assert_eq!(c.screenshot.hotkey, "Win+Alt+S", "odak kısayolunu almaz");
    }

    #[test]
    fn first_run_finishes_and_survives_reset() {
        use SettingChange as S;
        let mut c = Config::default();
        assert!(!c.general.first_run_done, "yeni kurulum karşılamayı görür");
        S::FirstRunDone.apply(&mut c);
        assert!(c.general.first_run_done);
        S::Reset.apply(&mut c);
        assert!(
            c.general.first_run_done,
            "sıfırlama karşılamayı geri getirmez"
        );
        // Eski dosyada anahtar yoksa tamamlanmış sayılır.
        let old: Config = toml::from_str(
            "[general]
language = \"en\"
",
        )
        .expect("okunur");
        assert!(old.general.first_run_done);
    }

    #[test]
    fn shelf_settings_apply_and_clamp() {
        use SettingChange as S;
        let mut c = Config::default();
        S::ShelfLimit(5).apply(&mut c);
        assert_eq!(c.shelf.limit, Shelf::MIN_LIMIT);
        S::ShelfLimit(500).apply(&mut c);
        assert_eq!(c.shelf.limit, Shelf::MAX_LIMIT);
        S::ShelfSkipPasswords(false).apply(&mut c);
        assert!(!c.shelf.skip_passwords);
        S::ShelfSaveImages(false).apply(&mut c);
        assert!(!c.shelf.save_images);
        S::ShelfClearClipboard.apply(&mut c);
        assert_eq!(c.shelf.limit, Shelf::MAX_LIMIT);
    }

    #[test]
    fn taskbar_settings_clamp_and_apply() {
        use SettingChange as S;
        let mut c = Config::default();
        S::TaskbarEnabled(true).apply(&mut c);
        S::TaskbarStyle(TaskbarStyle::FullWidth).apply(&mut c);
        S::TaskbarVisibility(Visibility::Peek).apply(&mut c);
        S::TaskbarMonitors(TaskbarMonitors::AllOnEvery).apply(&mut c);
        S::TaskbarHeight(10).apply(&mut c);
        S::TaskbarIconSize(99).apply(&mut c);
        S::TaskbarBottomGap(99).apply(&mut c);
        assert!(c.taskbar.enabled);
        assert_eq!(c.taskbar.style, TaskbarStyle::FullWidth);
        assert_eq!(c.taskbar.visibility, Visibility::Peek);
        assert_eq!(c.taskbar.monitors, TaskbarMonitors::AllOnEvery);
        assert_eq!(c.taskbar.height, Taskbar::MIN_HEIGHT);
        assert_eq!(c.taskbar.icon_size, Taskbar::MAX_ICON_SIZE);
        assert_eq!(c.taskbar.bottom_gap, Taskbar::MAX_BOTTOM_GAP);

        S::SnapHotkey("Ctrl+Shift+Z".into()).apply(&mut c);
        assert_eq!(c.taskbar.snap_hotkey, "Ctrl+Shift+Z");
        S::SnapHotkey("Win+Alt+N".into()).apply(&mut c);
        assert_eq!(c.taskbar.snap_hotkey, "Ctrl+Shift+Z", "çakışma reddedilir");
        S::ResetHotkeys.apply(&mut c);
        assert_eq!(c.taskbar.snap_hotkey, DEFAULT_SNAP_HOTKEY);

        let mut list = vec![
            PinnedApp {
                path: "  ".into(),
                label: "Boş".into(),
            },
            PinnedApp {
                path: r" C:\A.exe ".into(),
                label: " A ".into(),
            },
            PinnedApp {
                path: r"c:\a.exe".into(),
                label: "Tekrar".into(),
            },
        ];
        for i in 0..50 {
            list.push(PinnedApp {
                path: format!(r"C:\App{i}.exe"),
                label: format!("App {i}"),
            });
        }
        S::TaskbarPinned(list).apply(&mut c);
        assert_eq!(c.taskbar.pinned.len(), Taskbar::MAX_PINNED);
        assert_eq!(c.taskbar.pinned[0].path, r"C:\A.exe");
        assert_eq!(c.taskbar.pinned[0].label, "A");

        S::TaskbarQuickTiles(vec![
            QuickTile::AudioDevices,
            QuickTile::Hotspot,
            QuickTile::AudioDevices,
            QuickTile::DoNotDisturb,
        ])
        .apply(&mut c);
        assert_eq!(
            c.taskbar.quick_tiles,
            vec![
                QuickTile::AudioDevices,
                QuickTile::Hotspot,
                QuickTile::DoNotDisturb
            ]
        );
    }
}
