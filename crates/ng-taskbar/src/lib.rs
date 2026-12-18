// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow alt görev çubuğu (`T-01..T-04`, `T-06..T-10`, `T-13`, `T-14`, `V-06`, `V-09`; ADR 0046).
//!
//! Bu crate `unsafe` içermez; platform ve çizim çağrıları `ng-platform` ve `ng-render`
//! üzerinden yapılır.
#![forbid(unsafe_code)]

pub mod calendar_panel;
pub mod control;
pub mod dock;
pub mod layout;
pub mod overflow;
pub mod paint;
pub mod preview;
pub mod runtime;
pub mod snap;
pub mod visibility;

pub use calendar_panel::CalendarPanelTexts;
pub use control::ControlTexts;
pub use overflow::OverflowTexts;
pub use preview::PreviewTexts;
pub use runtime::{HOTKEY_SNAP, TIMER_BASE, Taskbar};

/// Alt taskbar önizleme ve panelleri için toplu yerelleştirme metinleri.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskbarTexts {
    pub preview: PreviewTexts,
    pub control: ControlTexts,
    pub calendar: CalendarPanelTexts,
    pub overflow: OverflowTexts,
}

impl TaskbarTexts {
    pub fn from_i18n(i18n: &ng_core::i18n::I18n) -> Self {
        Self {
            preview: PreviewTexts::from_i18n(i18n),
            control: ControlTexts::from_i18n(i18n),
            calendar: CalendarPanelTexts::from_i18n(i18n),
            overflow: OverflowTexts::from_i18n(i18n),
        }
    }
}
