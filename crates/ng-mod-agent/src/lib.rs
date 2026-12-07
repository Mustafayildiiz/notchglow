// SPDX-License-Identifier: MIT
//! Agent durumu (A-01..A-05; ADR 0030). Saf kütüphane: pipe, arayüz ve günlük yok.

pub mod claude;
pub mod protocol;
pub mod sessions;

pub use protocol::{AgentState, Message, Reject, parse_line};
pub use sessions::{Session, Tracker};

#[cfg(test)]
mod tests;
