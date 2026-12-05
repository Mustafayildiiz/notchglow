// SPDX-License-Identifier: MIT
//! Ayarlar penceresinden gelen tek alanlık değişiklikler (S-01, V-04).
//!
//! Pencere bütün ayarı göndermez: her değişiklik tek alanı adlandırır ve uygulama onu
//! dosyadan taze okunan ayarın üzerine uygular (ADR 0019). Böylece dışarıdan yapılan
//! düzenlemeler korunur.

use crate::config::{
    Config, FocusScope, LyricsPlace, MonitorMode, OpenScreen, ProgressStyle, ShapeChoice,
    ThemeChoice, ToneChoice, Visibility,
};
use crate::i18n::Language;
use crate::present::PriorityItem;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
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
    Progress(ProgressStyle),
    LyricsOpenIn(LyricsPlace),
    UpdateCheck(bool),
    Beta(bool),
    PomodoroSound(bool),
    FocusScope(FocusScope),
    FocusAuto(bool),
    /// Karartılmayacak uygulama ekler (exe adı; F-03).
    AllowAdd(String),
    AllowRemove(String),
    /// Bütün ayarları varsayılana döndürür.
    Reset,
}

impl SettingChange {
    pub fn apply(&self, c: &mut Config) {
        match self {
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
            Self::Progress(v) => c.media.progress_style = *v,
            Self::LyricsOpenIn(v) => c.lyrics.open_in = *v,
            Self::UpdateCheck(v) => c.update.check = *v,
            Self::Beta(v) => c.update.beta = *v,
            Self::PomodoroSound(v) => c.pomodoro.sound = *v,
            Self::FocusScope(v) => c.focus.scope = *v,
            Self::FocusAuto(v) => c.focus.auto = *v,
            Self::AllowAdd(exe) => {
                let exe = exe.trim().to_lowercase();
                if !exe.is_empty() && !c.focus.allow.contains(&exe) {
                    c.focus.allow.push(exe);
                }
            }
            Self::AllowRemove(exe) => c.focus.allow.retain(|e| e != exe),
            Self::Reset => *c = Config::default(),
        }
    }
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
}
