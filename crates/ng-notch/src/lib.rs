// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow notch'u (N-01..N-11).
//!
//! - `focus`: odak modunun delikleri, geçiş eğrisi ve Pomodoro bağlantısı (F-01..F-06)
//! - [`state`]: kapalı / hover / kısa genişleme / açık durum makinesi ve tetikleyiciler (N-02, N-04)
//! - [`layout`]: Figma Şekil token'larından şekiller ve pencere sınırları; geçiş yayları
//! - [`pomodoro`]: Pomodoro paneli, hapı ve kısa genişlemesi (P-01..P-04)
//! - [`priority`]: öncelik seçici, tek ana öğe + bir ikincil nokta (N-09, 8.1 #11/#12)
//! - [`visibility`]: Sabit / Göz atma / Akıllı ve tam ekranda gizleme (N-07, N-10)
//! - [`placement`]: monitör modu ve açılış ekranı (N-05, N-11)
//! - [`runtime`]: [`Notch`]; durum makinesini, görünürlüğü, seçiciyi ve platform olaylarını bağlar
//!
//! Bu crate `unsafe` içermez; platform ve çizim çağrıları `ng-platform` ve `ng-render`
//! üzerinden yapılır.
#![forbid(unsafe_code)]

pub mod agent;
pub mod calendar;
mod firefly;
pub mod float;
mod focus;
pub mod layout;
mod menu;
mod notify;
mod paint;
pub mod panel;
pub mod placement;
pub mod pomodoro;
pub mod priority;
pub mod runtime;
mod scroll;
pub mod shelf;
pub mod state;
mod system;
pub mod tools;
mod update;
mod view;
pub mod visibility;
mod volume;

pub use firefly::{Mood, Pose, paint_logo, tray_image};
pub use paint::Texts;
pub use runtime::{DevOptions, Notch};
