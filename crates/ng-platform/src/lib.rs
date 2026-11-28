// SPDX-License-Identifier: MIT
//! NotchGlow platform katmanı. Ürün koddaki `unsafe` yalnızca burada ve `ng-render`
//! içinde bulunur; her blokta `// SAFETY:` açıklaması zorunludur
//! (`clippy::undocumented_unsafe_blocks`).
//!
//! - [`dpi`]: Per-Monitor V2 DPI farkındalığı (N-06, NF-07)
//! - [`event_loop`]: `GetMessageW` döngüsü ve birleştirilmiş uyandırma (NF-04)
//! - [`guard`]: WndProc için panik yalıtımı (NF-06)
//! - [`single_instance`]: tek örnek kilidi
//! - [`process`]: süreç CPU / bellek ölçümü (NF-01, NF-02)

pub mod dpi;
pub mod event_loop;
pub mod guard;
pub mod process;
pub mod single_instance;

mod wide;
