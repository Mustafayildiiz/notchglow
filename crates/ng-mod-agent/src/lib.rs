// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Agent durumu (A-01..A-05; ADR 0030). Protokol, oturum takibi ve eşleme saf koddur;
//! kanal ve günlük yalnızca [`module`] içindedir.

pub mod antigravity;
pub mod claude;
pub mod client;
pub mod codex;
pub mod module;
pub mod permission;
pub mod protocol;
pub mod question;
pub mod reply;
pub mod sessions;

pub use client::{
    HookSource, run_codex_notify, run_hook, run_hook_with, run_question, run_reply, run_reply_with,
};
pub use module::{AgentModule, ask_name, pipe_name};
pub use protocol::{AgentState, Message, Reject, parse_line};
pub use sessions::{Session, Tracker};

#[cfg(test)]
mod tests;
