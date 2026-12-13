// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow animasyon çekirdeği (N-02, N-03, NF-03, NF-13).
//!
//! - [`Spring`]: kütle-yay-sönümleyici sisteminin kapalı biçim (analitik) çözümü.
//!   Sayısal integrasyon yoktur; büyük `dt` adımlarında bile kararlıdır ve sürüklenmez.
//! - [`Spring::cubic_segments`]: yayı `IDCompositionAnimation::AddCubic` için kübik
//!   Hermite parçalarına böler; animasyon compositor'da çalışır, uygulama kare üretmez.
//!
//! Varsayılan parametreler Figma "Hareket" koleksiyonundan gelir: 300 / 26 / 1.
#![forbid(unsafe_code)]

mod spring;

pub use spring::{CubicSegment, Spring, SpringParams};
