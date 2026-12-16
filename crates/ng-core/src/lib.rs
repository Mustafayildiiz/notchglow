// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow çekirdeği.
//!
//! - [`event`]: tipli olay yolu, birleştirilmiş UI uyandırması (NF-04, NF-11)
//! - [`module`]: `Module` trait'i ve hata yalıtımlı `ModuleHost` (NF-06, NF-11)
//! - [`timer`]: yalnızca görünürken çalışan zamanlayıcı kaydı (NF-04)
//! - [`config`]: sürümlü, bozulmaya dayanıklı yapılandırma (NF-09)
//! - [`i18n`]: TR/EN Fluent metinleri (NF-10)
//! - [`setting`]: ayarlar penceresinden gelen tek alanlık değişiklikler (S-01, V-04)
//! - [`logging`]: boyut sınırlı, dönen, kişisel veri içermeyen log
//! - [`present`]: modüllerin notch'a verdiği içerik ve öncelik sınıfları (N-09, ADR 0008)
//!
//! Bu crate `unsafe` içermez; platform kodu `ng-platform` içindedir.
#![forbid(unsafe_code)]

pub mod config;
pub mod event;
pub mod hotkey;
pub mod i18n;
pub mod logging;
pub mod module;
pub mod present;
pub mod saved_theme;
pub mod setting;
pub mod state;
pub mod time;
pub mod timer;

pub use config::{CaptureKind, CaptureMode, TaskbarMonitors, TaskbarStyle};
pub use event::{Event, EventBus, EventSender, Waker};
pub use module::{Ctx, Module, ModuleError, ModuleHost, ModuleId, ModuleState};
pub use present::{
    AgentAsk, AgentCommand, AgentDetail, AgentLight, AgentOption, AgentQuestion, AgentReply,
    AgentRow, AgentStep, AgentVerb, AppNotice, CalendarCommand, CalendarDetail, CalendarEvent,
    CalendarSetup, CalendarSourceStatus, CalendarStatus, CaptureToast, CaptureToastStatus,
    ClipItem, ClipKind, Command, Detail, ImageHandle, LyricLine, LyricsCommand, LyricsState,
    MediaCommand, MediaDetail, NoticeTone, NotifyAccess, NotifyApp, NotifyCommand, NotifyDetail,
    NotifyItem, PlayStatus, PomodoroCommand, PomodoroDetail, PomodoroField, PomodoroPhase,
    PriorityClass, PriorityItem, PrivacyState, Progress, ReplyKey, ScreenshotDetail,
    ScreenshotItem, SessionItem, ShelfCommand, ShelfDetail, ShelfDropAction, ShelfFile,
    SystemControl, SystemGroup, SystemIcon, SystemNotice, SystemSignal, ToolsCommand, TrackKey,
    UpdateCommand, UpdateStatus, ViewState, Volume, agent_text_weight,
};
pub use setting::{SettingChange, SystemEventKind, Trigger};
