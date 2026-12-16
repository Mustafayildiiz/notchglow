// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow alt görev çubuğu (`T-01..T-04`, `T-06..T-10`, `T-13`, `T-14`, `V-06`, `V-09`; ADR 0046).
//!
//! Bu crate `unsafe` içermez; platform ve çizim çağrıları `ng-platform` ve `ng-render`
//! üzerinden yapılır.
#![forbid(unsafe_code)]

pub mod dock;
pub mod layout;
pub mod paint;
pub mod preview;
pub mod runtime;
pub mod snap;
pub mod visibility;

pub use preview::PreviewTexts;
pub use runtime::{HOTKEY_SNAP, TIMER_BASE, Taskbar};
