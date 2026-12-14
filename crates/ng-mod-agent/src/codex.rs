// SPDX-License-Identifier: LicenseRef-NotchGlow
//! OpenAI Codex CLI hook ve `notify` girdisini genel protokole çevirir (A-01, A-04).
//!
//! İki sözleşmeyi destekler:
//! - Yapılandırılmış `hooks.json` standart girdi JSON'u (`SessionStart`, `UserPromptSubmit`,
//!   `PreToolUse`, `PostToolUse`, `PermissionRequest`, `Stop`, `Interrupt`, `SessionEnd`)
//! - Eski `config.toml` `notify` JSON yükü (`type: "agent-turn-complete"`, `thread-id`)
//!
//! Gizlilik (NF-09): `prompt`, `last_assistant_message`, `tool_response`, `transcript_path`
//! ve `input-messages` alanları asla okunmaz, kanala veya günlüğe yazılmaz.

use ng_core::AgentVerb;
use serde::Deserialize;
use serde_json::Value;

use crate::claude::{command_line, folder_name};
use crate::permission::Ask;
use crate::protocol::{
    Activity, AgentState, MAX_DETAIL, MAX_ID, MAX_TARGET, MAX_TITLE, Message, clean,
};

pub const SOURCE: &str = "codex";

#[derive(Debug, Deserialize)]
struct Hook {
    hook_event_name: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    turn_id: String,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    message: String,
    #[serde(default)]
    stop_hook_active: bool,
}

#[derive(Debug, Deserialize)]
struct Notify {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(rename = "thread-id", default)]
    thread_id: String,
    #[serde(rename = "turn-id", default)]
    turn_id: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: String,
}

fn valid_session(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= MAX_ID && !id.chars().any(char::is_control)
}

fn first_nonempty<'a>(items: &[&'a str]) -> &'a str {
    items.iter().copied().find(|s| !s.is_empty()).unwrap_or("")
}

/// Girdi belirgin biçimde Codex hook veya legacy `notify` yükü mü (`HookSource::Auto` için).
pub fn is_hook(json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return false;
    };
    if v.get("thread-id").is_some_and(Value::is_string)
        || v.get("turn_id").is_some_and(Value::is_string)
        || v.get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| matches!(t, "agent-turn-complete" | "approval-requested"))
    {
        return true;
    }
    v.get("hook_event_name")
        .and_then(Value::as_str)
        .is_some_and(|ev| matches!(ev, "SessionStart" | "Interrupt" | "SessionEnd"))
}

/// Araç çağrısının notch'ta gösterilen gizlilik-güvenli özeti.
fn activity(tool: &str, input: &Value) -> Activity {
    let field = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let file_any = |keys: &[&str]| {
        keys.iter()
            .map(|k| field(k))
            .find(|s| !s.is_empty())
            .and_then(|s| s.rsplit(['/', '\\']).next())
            .unwrap_or("")
    };
    let (verb, target) = match tool {
        "shell" | "shell_command" | "exec_command" | "Bash" | "PowerShell" => (
            AgentVerb::Command,
            command_line(first_nonempty(&[
                field("command"),
                field("cmd"),
                field("CommandLine"),
            ])),
        ),
        "apply_patch" | "write_file" | "edit_file" | "Edit" | "Write" | "MultiEdit" => (
            AgentVerb::Edit,
            file_any(&["file_path", "path", "target_file", "Path"]),
        ),
        "read_file" | "view_file" | "Read" => {
            (AgentVerb::Read, file_any(&["file_path", "path", "Path"]))
        }
        "grep" | "glob" | "search" | "find_by_name" | "Grep" | "Glob" => (
            AgentVerb::Search,
            first_nonempty(&[
                field("pattern"),
                field("query"),
                field("Pattern"),
                file_any(&["path"]),
            ]),
        ),
        "web_search" | "WebSearch" => (
            AgentVerb::Web,
            first_nonempty(&[field("query"), field("q")]),
        ),
        // Adresin sorgu kısmı gizli anahtar taşıyabilir: yalnız sunucu adı.
        "WebFetch" => {
            let url = field("url");
            let host = url.split("://").nth(1).unwrap_or(url);
            (
                AgentVerb::Web,
                host.split(['/', '?', '#']).next().unwrap_or(""),
            )
        }
        other => (AgentVerb::Other, other.rsplit("__").next().unwrap_or(other)),
    };
    Activity {
        verb,
        target: clean(target, MAX_TARGET),
    }
}

fn from_structured_hook(json: &str, ts: u64) -> Option<Message> {
    let h: Hook = serde_json::from_str(json).ok()?;
    let session = first_nonempty(&[&h.session_id, &h.turn_id]);
    if !valid_session(session) {
        return None;
    }
    let (state, detail, activity) = match h.hook_event_name.as_str() {
        "SessionStart" | "UserPromptSubmit" | "PostToolUse" | "PreModelRequest"
        | "PostModelRequest" => (AgentState::Running, String::new(), None),
        "PreToolUse" => (
            AgentState::Running,
            String::new(),
            (!h.tool_name.is_empty()).then(|| activity(&h.tool_name, &h.tool_input)),
        ),
        "PermissionRequest" => {
            let info = first_nonempty(&[&h.tool_name, &h.message]);
            (AgentState::Waiting, clean(info, MAX_DETAIL), None)
        }
        "Stop" | "Interrupt" | "SessionEnd" => (AgentState::Done, String::new(), None),
        _ => return None,
    };
    Some(Message {
        v: 1,
        source: SOURCE.to_owned(),
        session: session.to_owned(),
        state,
        title: clean(folder_name(&h.cwd), MAX_TITLE),
        detail,
        ts,
        activity,
        pids: Vec::new(),
    })
}

fn from_notify(json: &str, ts: u64) -> Option<Message> {
    let n: Notify = serde_json::from_str(json).ok()?;
    let session = first_nonempty(&[&n.thread_id, &n.session_id, &n.turn_id]);
    if !valid_session(session) {
        return None;
    }
    let state = match n.kind.as_str() {
        "agent-turn-complete" => AgentState::Done,
        "approval-requested" | "AppResponseNeeded" => AgentState::Waiting,
        _ => return None,
    };
    Some(Message {
        v: 1,
        source: SOURCE.to_owned(),
        session: session.to_owned(),
        state,
        title: clean(folder_name(&n.cwd), MAX_TITLE),
        detail: String::new(),
        ts,
        activity: None,
        pids: Vec::new(),
    })
}

/// Codex `hooks.json` ya da `notify` girdisini genel protokole çevirir.
pub fn from_hook(json: &str, ts: u64) -> Option<Message> {
    from_structured_hook(json, ts).or_else(|| from_notify(json, ts))
}

/// Codex `Stop` hook'unda bitince notch'tan yanıt teklifi üretir.
pub fn from_stop_reply(json: &str, ts: u64) -> Option<Ask> {
    let h: Hook = serde_json::from_str(json).ok()?;
    let session = first_nonempty(&[&h.session_id, &h.turn_id]);
    if h.hook_event_name != "Stop" || h.stop_hook_active || !valid_session(session) {
        return None;
    }
    Some(Ask {
        v: 1,
        source: SOURCE.to_owned(),
        session: session.to_owned(),
        title: clean(folder_name(&h.cwd), MAX_TITLE),
        tool: String::new(),
        text: String::new(),
        allow: false,
        questions: Vec::new(),
        reply: true,
        pids: Vec::new(),
        ts,
    })
}

/// Codex `Stop` devam çıktısı (`decision: "block"` + kullanıcı yanıtı).
pub fn reply_hook_output(reply: &str) -> Option<String> {
    crate::reply::hook_output(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::parse_line;

    #[test]
    fn maps_codex_lifecycle_and_strips_private_fields() {
        let start = r#"{
            "hook_event_name": "SessionStart",
            "session_id": "codex-1",
            "cwd": "C:\\Projeler\\NotchGlow\\Notchglow",
            "transcript_path": "C:\\gizli\\transcript.jsonl",
            "model": "gpt-5"
        }"#;
        assert!(is_hook(start));
        let m = from_hook(start, 1).unwrap();
        assert_eq!(
            (
                m.source.as_str(),
                m.session.as_str(),
                m.state,
                m.title.as_str()
            ),
            ("codex", "codex-1", AgentState::Running, "Notchglow")
        );

        let pre = r#"{
            "hook_event_name": "PreToolUse",
            "session_id": "codex-1",
            "turn_id": "t-1",
            "cwd": "C:\\Projeler\\NotchGlow\\Notchglow",
            "tool_name": "exec_command",
            "tool_input": {"cmd": "cd /c/is && cargo test\necho gizli"}
        }"#;
        assert!(is_hook(pre));
        let pm = from_hook(pre, 2).unwrap();
        let act = pm.activity.as_ref().unwrap();
        assert_eq!(
            (act.verb, act.target.as_str()),
            (AgentVerb::Command, "cargo test")
        );

        let edit = r#"{
            "hook_event_name": "PreToolUse",
            "session_id": "codex-1",
            "tool_name": "write_file",
            "tool_input": {"path": "crates/ng-mod-agent/src/codex.rs", "content": "gizli icerik"}
        }"#;
        let em = from_hook(edit, 3).unwrap();
        assert_eq!(em.activity.as_ref().unwrap().target, "codex.rs");
        let line = serde_json::to_string(&em).unwrap();
        assert!(!line.contains("gizli"));
        assert_eq!(parse_line(&line), Ok(em));

        let perm = r#"{
            "hook_event_name": "PermissionRequest",
            "session_id": "codex-1",
            "turn_id": "t-2",
            "tool_name": "shell_command",
            "tool_input": {"command": "rm -rf gizli"}
        }"#;
        let wm = from_hook(perm, 4).unwrap();
        assert_eq!(
            (wm.state, wm.detail.as_str()),
            (AgentState::Waiting, "shell_command")
        );
        assert!(!serde_json::to_string(&wm).unwrap().contains("gizli"));

        let stop = r#"{
            "hook_event_name": "Stop",
            "session_id": "codex-1",
            "turn_id": "t-2",
            "last_assistant_message": "gizli yanit metni"
        }"#;
        let dm = from_hook(stop, 5).unwrap();
        assert_eq!(dm.state, AgentState::Done);
        assert!(!serde_json::to_string(&dm).unwrap().contains("gizli"));

        for end_ev in ["Interrupt", "SessionEnd"] {
            let s = format!(r#"{{"hook_event_name":"{end_ev}","session_id":"codex-1"}}"#);
            assert!(is_hook(&s));
            assert_eq!(from_hook(&s, 6).unwrap().state, AgentState::Done);
        }
    }

    #[test]
    fn maps_legacy_notify_payload_and_rejects_bad_ids() {
        let complete = r#"{
            "type": "agent-turn-complete",
            "thread-id": "thr-42",
            "turn-id": "9",
            "cwd": "D:\\Kod\\Deneme",
            "input-messages": ["gizli istem"],
            "last-assistant-message": "gizli cikti"
        }"#;
        assert!(is_hook(complete));
        let m = from_hook(complete, 10).unwrap();
        assert_eq!(
            (
                m.source.as_str(),
                m.session.as_str(),
                m.state,
                m.title.as_str()
            ),
            ("codex", "thr-42", AgentState::Done, "Deneme")
        );
        assert!(!serde_json::to_string(&m).unwrap().contains("gizli"));

        let approval = r#"{"type":"AppResponseNeeded","thread-id":"thr-42"}"#;
        assert_eq!(from_hook(approval, 11).unwrap().state, AgentState::Waiting);

        let too_long = format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{}"}}"#,
            "a".repeat(MAX_ID + 1)
        );
        assert!(from_hook(&too_long, 12).is_none());
        let empty = r#"{"hook_event_name":"SessionStart","session_id":""}"#;
        assert!(from_hook(empty, 13).is_none());
    }

    #[test]
    fn stop_reply_respects_active_guard_and_formats_block_reason() {
        let stop = r#"{"hook_event_name":"Stop","session_id":"c1","turn_id":"t1","cwd":"C:\\p\\Notchglow","stop_hook_active":false}"#;
        let offer = from_stop_reply(stop, 7).unwrap();
        assert_eq!(
            (
                offer.source.as_str(),
                offer.session.as_str(),
                offer.title.as_str(),
                offer.reply
            ),
            ("codex", "c1", "Notchglow", true)
        );
        let loop_stop = r#"{"hook_event_name":"Stop","session_id":"c1","stop_hook_active":true}"#;
        assert!(from_stop_reply(loop_stop, 8).is_none());

        let out = reply_hook_output("testleri calistir").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["decision"], "block");
        assert!(v["reason"].as_str().unwrap().contains("testleri calistir"));
    }
}
