// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow ayarlar penceresi (S-01..S-05; Figma v2 `319:35476`).
//!
//! - [`scene`]: pencerenin içeriği tek bir öğe listesi; çizim, isabet, klavye ve UI
//!   Automation aynı listeden gelir
//! - `pages`: sayfaların yerleşimi (durumdan sahne)
//! - `input`: fare, tekerlek ve klavye (saf; test edilir)
//! - `paint`: sahnenin çizimi (seçili temanın token'larıyla)
//! - `window`: pencere ve yüzey; yalnızca açıkken vardır (S-04)
//!
//! Ayar yazmaz: değişiklikleri [`Request::Change`] olarak uygulamaya verir; yazma tek yoldan
//! geçer (ADR 0019). Bu crate `unsafe` içermez.
#![forbid(unsafe_code)]

pub mod input;
pub mod pages;
mod paint;
pub mod scene;
mod window;
mod wizard;

pub use pages::{App, Screen, State};
pub use scene::Tab;
pub use window::{Request, SettingsWindow};
