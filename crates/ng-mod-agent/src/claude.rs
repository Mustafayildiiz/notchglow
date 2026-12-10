// SPDX-License-Identifier: MIT
//! Claude Code hook girdisini genel protokole çevirir (SRS 8.1 #14). Gizlilik: istem metni,
//! araç girdisi ve dosya içeriği alınmaz; başlık yalnızca çalışma klasörünün adıdır.

use serde::Deserialize;

use crate::protocol::{AgentState, MAX_DETAIL, MAX_ID, MAX_TITLE, Message, clean};

pub const SOURCE: &str = "claude-code";

#[derive(Debug, Deserialize)]
struct Hook {
    hook_event_name: String,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    notification_type: String,
    #[serde(default)]
    tool_name: String,
}

/// Gösterilecek bir durum değilse (ör. boşta hatırlatması) `None`.
pub fn from_hook(json: &str, ts: u64) -> Option<Message> {
    let h: Hook = serde_json::from_str(json).ok()?;
    let (state, detail) = match h.hook_event_name.as_str() {
        // `PostToolUse`: onaylanan araç bitti, bekleme durumu kalkar.
        // Claude soru soruyor: yanıt gelene kadar (`PostToolUse`) bekleniyor.
        "PreToolUse" if h.tool_name == crate::question::TOOL => {
            (AgentState::Waiting, String::new())
        }
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" => (AgentState::Running, String::new()),
        "Stop" => (AgentState::Done, String::new()),
        "Notification" => {
            let permission = h.notification_type == "permission_prompt"
                || (h.notification_type.is_empty() && h.message.contains("permission"));
            if !permission {
                return None;
            }
            (AgentState::Waiting, clean(&h.message, MAX_DETAIL))
        }
        _ => return None,
    };
    if h.session_id.is_empty() || h.session_id.chars().count() > MAX_ID {
        return None;
    }
    let folder = h
        .cwd
        .rsplit(['/', '\\'])
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    Some(Message {
        v: 1,
        source: SOURCE.to_owned(),
        session: h.session_id,
        state,
        title: clean(folder, MAX_TITLE),
        detail,
        ts,
    })
}
