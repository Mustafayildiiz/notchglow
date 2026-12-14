// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Antigravity hook girdisini genel protokole çevirir (A-01, A-03, A-04).
//!
//! Antigravity `hooks.json` sözleşmesi camelCase protojson biçimindedir (`hookEventName`,
//! `conversationId`, `workspacePaths`, `toolCall`). Gizlilik (NF-09): `lastUserInput`,
//! dosya içeriği, düzenleme gövdesi ve gizli girdiler asla okunmaz.

use ng_core::AgentVerb;
use serde::Deserialize;
use serde_json::Value;

use crate::claude::{command_line, folder_name};
use crate::permission::Ask;
use crate::protocol::{Activity, AgentState, MAX_ID, MAX_TARGET, MAX_TITLE, Message, clean};

pub const SOURCE: &str = "antigravity";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hook {
    hook_event_name: String,
    #[serde(default)]
    conversation_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    workspace_paths: Vec<String>,
    #[serde(default)]
    tool_call: Option<ToolCall>,
    #[serde(default)]
    termination_reason: String,
    #[serde(default)]
    error: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolCall {
    #[serde(default)]
    name: String,
    #[serde(default)]
    args: Value,
}

/// Girdi Antigravity hook yükü mü (`hookEventName` alanı varsa).
pub fn is_hook(json: &str) -> bool {
    serde_json::from_str::<Value>(json)
        .ok()
        .is_some_and(|v| v.get("hookEventName").is_some_and(Value::is_string))
}

fn valid_session(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= MAX_ID && !id.chars().any(char::is_control)
}

fn folder<'a>(cwd: &'a str, workspace_paths: &'a [String]) -> &'a str {
    let f = folder_name(cwd);
    if !f.is_empty() {
        return f;
    }
    workspace_paths
        .first()
        .map(|p| folder_name(p))
        .unwrap_or_default()
}

fn first_nonempty<'a>(items: &[&'a str]) -> &'a str {
    items.iter().copied().find(|s| !s.is_empty()).unwrap_or("")
}

/// Araç çağrısının notch'ta gösterilen gizlilik-güvenli özeti.
fn activity(tool: &str, args: &Value) -> Activity {
    let field = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    let file_any = |keys: &[&str]| {
        keys.iter()
            .map(|k| field(k))
            .find(|s| !s.is_empty())
            .and_then(|s| s.rsplit(['/', '\\']).next())
            .unwrap_or("")
    };
    let (verb, target) = match tool {
        "run_command" => (AgentVerb::Command, command_line(field("CommandLine"))),
        "edit_file" | "write_file" | "replace_file_content" | "multi_replace_file_content" => {
            (AgentVerb::Edit, file_any(&["Path", "TargetFile"]))
        }
        "read_file" | "view_file" | "view_file_outline" | "view_code_item" => {
            (AgentVerb::Read, file_any(&["Path", "AbsolutePath"]))
        }
        "find_by_name" | "grep_search" | "list_dir" => (
            AgentVerb::Search,
            first_nonempty(&[
                field("Query"),
                field("Pattern"),
                file_any(&["SearchPath", "DirectoryPath"]),
            ]),
        ),
        "search_web" => (AgentVerb::Web, field("query")),
        // Adresin sorgu kısmı gizli anahtar taşıyabilir: yalnız sunucu adı.
        "read_url_content" => {
            let url = field("Url");
            let host = url.split("://").nth(1).unwrap_or(url);
            (
                AgentVerb::Web,
                host.split(['/', '?', '#']).next().unwrap_or(""),
            )
        }
        "invoke_subagent" | "run_workflow" => (
            AgentVerb::Task,
            first_nonempty(&[field("Role"), field("Description"), field("TypeName")]),
        ),
        "call_mcp_tool" => (
            AgentVerb::Other,
            first_nonempty(&[field("ToolName"), field("ServerName"), "mcp"]),
        ),
        other => (AgentVerb::Other, other),
    };
    Activity {
        verb,
        target: clean(target, MAX_TARGET),
    }
}

/// Durum hook'unu genel protokole çevirir; gösterilecek bir durum değilse `None`.
pub fn from_hook(json: &str, ts: u64) -> Option<Message> {
    let h: Hook = serde_json::from_str(json).ok()?;
    if !valid_session(&h.conversation_id) {
        return None;
    }
    let (state, activity) = match h.hook_event_name.as_str() {
        "SessionStart" | "PreInvocation" => (AgentState::Running, None),
        "PreToolUse" | "PostToolUse" => match h.tool_call.as_ref() {
            Some(tc) if h.hook_event_name == "PreToolUse" && tc.name == "ask_question" => {
                (AgentState::Waiting, None)
            }
            Some(tc) if !tc.name.is_empty() && tc.name != "ask_question" => {
                (AgentState::Running, Some(activity(&tc.name, &tc.args)))
            }
            _ => (AgentState::Running, None),
        },
        "Stop" => {
            let err = h.termination_reason == "ERROR" || !h.error.is_empty();
            (
                if err {
                    AgentState::Error
                } else {
                    AgentState::Done
                },
                None,
            )
        }
        _ => return None,
    };
    let title = folder(&h.cwd, &h.workspace_paths);
    Some(Message {
        v: 1,
        source: SOURCE.to_owned(),
        session: h.conversation_id,
        state,
        title: clean(title, MAX_TITLE),
        detail: String::new(),
        ts,
        activity,
        pids: Vec::new(),
    })
}

/// Antigravity `Stop` hook'u normal bittiyse notch'tan yanıt teklifi üretir.
pub fn from_stop_reply(json: &str, ts: u64) -> Option<Ask> {
    let h: Hook = serde_json::from_str(json).ok()?;
    if h.hook_event_name != "Stop"
        || !valid_session(&h.conversation_id)
        || matches!(h.termination_reason.as_str(), "ERROR" | "USER_CANCELED")
        || !h.error.is_empty()
    {
        return None;
    }
    let title = folder(&h.cwd, &h.workspace_paths);
    Some(Ask {
        v: 1,
        source: SOURCE.to_owned(),
        session: h.conversation_id,
        title: clean(title, MAX_TITLE),
        tool: String::new(),
        text: String::new(),
        allow: false,
        questions: Vec::new(),
        reply: true,
        pids: Vec::new(),
        ts,
    })
}

/// Antigravity `Stop` devam çıktısı (`decision: "continue"`).
pub fn reply_hook_output(reply: &str) -> Option<String> {
    let reply = reply.trim();
    (!reply.is_empty()).then(|| {
        serde_json::json!({
            "decision": "continue",
            "reason": format!("The user replied from NotchGlow:\n{reply}"),
        })
        .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::parse_line;

    #[test]
    fn maps_antigravity_lifecycle_without_private_content() {
        let pre_tool = r#"{
            "hookEventName": "PreToolUse",
            "conversationId": "conv-1",
            "cwd": "C:\\Projeler\\NotchGlow\\Notchglow",
            "workspacePaths": ["C:\\Projeler\\NotchGlow\\Notchglow"],
            "lastUserInput": "gizli istem metni",
            "toolCall": {
                "name": "edit_file",
                "args": {
                    "Path": "C:\\Projeler\\NotchGlow\\Notchglow\\crates\\ng-mod-agent\\src\\lib.rs",
                    "Replacement": "gizli icerik"
                }
            }
        }"#;
        assert!(is_hook(pre_tool));
        let m = from_hook(pre_tool, 9).expect("running");
        assert_eq!(
            (
                m.source.as_str(),
                m.session.as_str(),
                m.state,
                m.title.as_str()
            ),
            ("antigravity", "conv-1", AgentState::Running, "Notchglow")
        );
        let act = m.activity.as_ref().unwrap();
        assert_eq!((act.verb, act.target.as_str()), (AgentVerb::Edit, "lib.rs"));
        let line = serde_json::to_string(&m).unwrap();
        assert!(!line.contains("gizli"));
        assert_eq!(parse_line(&line), Ok(m));
    }

    #[test]
    fn maps_workspace_fallback_tools_and_terminal_states() {
        let session = r#"{"hookEventName":"SessionStart","conversationId":"c2","workspacePaths":["D:\\Kod\\Deneme"]}"#;
        let m = from_hook(session, 1).unwrap();
        assert_eq!((m.state, m.title.as_str()), (AgentState::Running, "Deneme"));

        let pre_inv = r#"{"hookEventName":"PreInvocation","conversationId":"c2"}"#;
        assert_eq!(from_hook(pre_inv, 2).unwrap().state, AgentState::Running);

        let post_tool = r#"{"hookEventName":"PostToolUse","conversationId":"c2","toolCall":{"name":"edit_file","args":{"Path":"C:\\p\\main.rs","Replacement":"gizli"}}}"#;
        let post_m = from_hook(post_tool, 3).unwrap();
        assert_eq!(post_m.state, AgentState::Running);
        let post_act = post_m.activity.unwrap();
        assert_eq!(
            (post_act.verb, post_act.target.as_str()),
            (AgentVerb::Edit, "main.rs")
        );

        let post_inv = r#"{"hookEventName":"PostInvocation","conversationId":"c2"}"#;
        assert!(from_hook(post_inv, 4).is_none());

        let ask = r#"{"hookEventName":"PreToolUse","conversationId":"c2","toolCall":{"name":"ask_question","args":{}}}"#;
        assert_eq!(from_hook(ask, 5).unwrap().state, AgentState::Waiting);

        let web = r#"{"hookEventName":"PreToolUse","conversationId":"c2","toolCall":{"name":"read_url_content","args":{"Url":"https://ornek.test/a?token=gizli"}}}"#;
        let web_m = from_hook(web, 6).unwrap();
        assert_eq!(web_m.activity.unwrap().target, "ornek.test");

        let cmd = r#"{"hookEventName":"PreToolUse","conversationId":"c2","toolCall":{"name":"run_command","args":{"CommandLine":"cd /c/is && cargo test\necho gizli"}}}"#;
        let cmd_m = from_hook(cmd, 7).unwrap();
        assert_eq!(cmd_m.activity.unwrap().target, "cargo test");

        let stop_ok =
            r#"{"hookEventName":"Stop","conversationId":"c2","terminationReason":"NO_TOOL_CALL"}"#;
        assert_eq!(from_hook(stop_ok, 8).unwrap().state, AgentState::Done);

        let stop_err = r#"{"hookEventName":"Stop","conversationId":"c2","terminationReason":"ERROR","error":"boom"}"#;
        assert_eq!(from_hook(stop_err, 9).unwrap().state, AgentState::Error);
    }

    #[test]
    fn stop_reply_only_offers_on_clean_stop_and_emits_continue() {
        let stop_ok = r#"{"hookEventName":"Stop","conversationId":"c1","cwd":"C:\\p\\Notchglow","terminationReason":"NO_TOOL_CALL"}"#;
        let offer = from_stop_reply(stop_ok, 5).unwrap();
        assert_eq!(
            (
                offer.source.as_str(),
                offer.session.as_str(),
                offer.title.as_str(),
                offer.reply
            ),
            ("antigravity", "c1", "Notchglow", true)
        );
        let cancel =
            r#"{"hookEventName":"Stop","conversationId":"c1","terminationReason":"USER_CANCELED"}"#;
        assert!(from_stop_reply(cancel, 5).is_none());
        let err = r#"{"hookEventName":"Stop","conversationId":"c1","terminationReason":"ERROR"}"#;
        assert!(from_stop_reply(err, 5).is_none());

        let out = reply_hook_output("  devam et \n").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["decision"], "continue");
        assert!(v["reason"].as_str().unwrap().ends_with("devam et"));
        assert!(reply_hook_output("  ").is_none());
    }
}
