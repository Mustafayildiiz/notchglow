// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Claude Code hook girdisini genel protokole çevirir (SRS 8.1 #14). Gizlilik: istem metni,
//! araç girdisi ve dosya içeriği alınmaz; başlık yalnızca çalışma klasörünün adıdır.

use serde::Deserialize;

use ng_core::AgentVerb;
use serde_json::Value;

use crate::protocol::{
    Activity, AgentState, MAX_DETAIL, MAX_ID, MAX_TARGET, MAX_TITLE, Message, clean,
};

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
    #[serde(default)]
    tool_input: Value,
}

/// Komutun ilk satırı; baştaki "cd … &&" asıl komutu gizlemesin.
pub(crate) fn command_line(command: &str) -> &str {
    let line = command.trim().lines().next().unwrap_or("");
    match line.split_once(" && ").or_else(|| line.split_once(" ; ")) {
        Some((first, rest)) if first.starts_with("cd ") => rest,
        _ => line,
    }
}

pub(crate) fn folder_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|p| !p.is_empty())
        .unwrap_or_default()
}

/// Araç çağrısının notch'ta gösterilen özeti: tür ve komut, dosya adı ya da aranan.
fn activity(tool: &str, input: &Value) -> Activity {
    let field = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let file = |k: &str| field(k).rsplit(['/', '\\']).next().unwrap_or("");
    let (verb, target) = match tool {
        "Bash" | "PowerShell" => (AgentVerb::Command, command_line(field("command"))),
        "Edit" | "Write" | "MultiEdit" => (AgentVerb::Edit, file("file_path")),
        "NotebookEdit" => (AgentVerb::Edit, file("notebook_path")),
        "Read" => (AgentVerb::Read, file("file_path")),
        "Grep" | "Glob" => (AgentVerb::Search, field("pattern")),
        "WebSearch" => (AgentVerb::Web, field("query")),
        // Adresin sorgu kısmı gizli anahtar taşıyabilir: yalnız sunucu adı.
        "WebFetch" => {
            let url = field("url");
            let host = url.split("://").nth(1).unwrap_or(url);
            (
                AgentVerb::Web,
                host.split(['/', '?', '#']).next().unwrap_or(""),
            )
        }
        "Task" | "Agent" => (AgentVerb::Task, field("description")),
        other => (AgentVerb::Other, other.rsplit("__").next().unwrap_or(other)),
    };
    Activity {
        verb,
        target: clean(target, MAX_TARGET),
    }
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
    let activity = (h.hook_event_name == "PreToolUse" && state == AgentState::Running)
        .then(|| activity(&h.tool_name, &h.tool_input));
    Some(Message {
        activity,
        pids: Vec::new(),
        v: 1,
        source: SOURCE.to_owned(),
        session: h.session_id,
        state,
        title: clean(folder, MAX_TITLE),
        detail,
        ts,
    })
}
