// SPDX-License-Identifier: LicenseRef-NotchGlow
//! İzin isteği (ADR 0034): Claude Code `PermissionRequest` hook girdisinden notch'ta
//! gösterilecek soruyu çıkarır ve verilen kararı hook çıktısına çevirir.
//!
//! Güvenlik kuralı: notch'tan izin yalnızca isteğin tamamı ekranda görünebiliyorsa verilir.
//! Gerisi (dosya içeriği, uzun komut, korumasız çalıştırma, görünmeyen karakter) terminale kalır.

use ng_core::agent_text_weight as weight;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::protocol::{MAX_DETAIL, MAX_ID, MAX_TITLE, clean};
use crate::question::{self, Question};

/// İzin verilebilen en uzun metin (ASCII dışı karakter iki sayılır): panelde tümü sığar.
pub const MAX_SHOWN: usize = 140;

/// Hook istemcisinden uygulamaya giden soru satırı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub v: u32,
    #[serde(default = "default_source")]
    pub source: String,
    pub session: String,
    #[serde(default)]
    pub title: String,
    pub tool: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub allow: bool,
    /// Doluysa izin isteği değil, çoktan seçmeli soru (ADR 0035).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Question>,
    /// Soru değil, biten oturumun yanıt teklifi (ADR 0037).
    #[serde(default)]
    pub reply: bool,
    /// Gönderenin üst süreçleri (yanıt teklifinde: agent penceresi önde mi).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pids: Vec<u32>,
    #[serde(default)]
    pub ts: u64,
}

fn default_source() -> String {
    crate::claude::SOURCE.to_owned()
}

impl Ask {
    /// Kanaldan gelen soruyu protokol sınırlarına indirir; kimliksiz ya da sürümsüzse `None`.
    /// Metin kırpılırsa izin de kalkar.
    pub fn checked(mut self) -> Option<Self> {
        let valid_id = |s: &str| {
            !s.is_empty() && s.chars().count() <= MAX_ID && !s.chars().any(char::is_control)
        };
        if self.v < 1 || !valid_id(&self.source) || !valid_id(&self.session) {
            return None;
        }
        self.title = clean(&self.title, MAX_TITLE);
        self.tool = clean(&self.tool, 40);
        let text = clean(&self.text, MAX_DETAIL);
        self.allow &= text == self.text && weight(&text) <= MAX_SHOWN;
        self.text = text;
        self.pids.truncate(16);
        if self.reply {
            self.allow = false;
            self.questions.clear();
        }
        if !self.questions.is_empty() {
            self.allow = false;
            if !question::fits(&self.questions) {
                return None;
            }
        }
        Some(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Deny,
    Terminal,
    /// Soruya seçim yapıldı; seçimler [`Answer::picks`] içinde.
    Answer,
    /// Biten oturuma yanıt yazıldı; metin [`Answer::text`] içinde.
    Reply,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub decision: Decision,
    /// Her soru için seçilen seçeneklerin sıra numaraları.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<Vec<u8>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

#[derive(Debug, Deserialize)]
struct Hook {
    hook_event_name: String,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: Value,
}

/// İzin verilebilen karakterler: görünür ASCII, satır sonu ve Latin harfleri. Gerisi
/// (görünmeyen, yön çeviren, benzeşen karakterler) gösterilen ile çalışanı ayırabilir.
fn plain(c: char) -> bool {
    matches!(c, ' '..='~' | '\n' | '\r' | '\u{c0}'..='\u{24f}')
}

/// Hook girdisi izin isteğiyse soru; soru ve plan araçları kendi akışlarında yanıtlanır.
pub fn from_hook(json: &str, ts: u64) -> Option<Ask> {
    let h: Hook = serde_json::from_str(json).ok()?;
    if h.hook_event_name != "PermissionRequest"
        || matches!(
            h.tool_name.as_str(),
            "" | "AskUserQuestion" | "ExitPlanMode"
        )
        || h.session_id.is_empty()
        || h.session_id.chars().count() > MAX_ID
    {
        return None;
    }
    let field = |k: &str| h.tool_input.get(k).and_then(Value::as_str).unwrap_or("");
    // İlk alan gösterilir; ikinci değer: araç bu alandan ibaret sayılır mı.
    let (raw, whole) = match h.tool_name.as_str() {
        "Bash" | "PowerShell" => (field("command"), true),
        "WebFetch" => (field("url"), true),
        "Read" => (field("file_path"), true),
        _ => (field("file_path"), false),
    };
    let unsandboxed = h
        .tool_input
        .get("dangerouslyDisableSandbox")
        .is_some_and(|v| v.as_bool() != Some(false));
    // Satır sonları görünür kalır: iki komut tek komut gibi okunmasın. Tek `\r` de
    // PowerShell'de yeni satırdır.
    let marked = raw
        .trim()
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], " \u{23ce} ");
    let allow = whole
        && !raw.trim().is_empty()
        && !unsandboxed
        && raw.trim().chars().all(plain)
        && weight(&marked) <= MAX_SHOWN
        // Art arda boşluklar teke indirileceği için metni gizleyebilir.
        && !marked.contains("    ");
    let folder = h
        .cwd
        .rsplit(['/', '\\'])
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    Some(Ask {
        v: 1,
        source: crate::claude::SOURCE.to_owned(),
        session: h.session_id,
        title: clean(folder, MAX_TITLE),
        tool: clean(&h.tool_name, 40),
        text: clean(&marked, MAX_DETAIL),
        allow,
        questions: Vec::new(),
        reply: false,
        pids: Vec::new(),
        ts,
    })
}

/// Karara karşılık hook çıktısı; terminale bırakılıyorsa çıktı yoktur.
pub fn hook_output(decision: Decision) -> Option<&'static str> {
    match decision {
        Decision::Allow => Some(
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#,
        ),
        Decision::Deny => Some(
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"The user denied this from NotchGlow."}}}"#,
        ),
        Decision::Terminal | Decision::Answer | Decision::Reply => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(tool: &str, input: Value) -> Option<Ask> {
        let h = serde_json::json!({
            "hook_event_name": "PermissionRequest", "session_id": "s",
            "cwd": "C:/is/proje", "tool_name": tool, "tool_input": input,
        });
        from_hook(&h.to_string(), 5)
    }

    fn bash(command: &str) -> Ask {
        hook("Bash", serde_json::json!({ "command": command })).unwrap()
    }

    #[test]
    fn a_short_command_can_be_allowed() {
        let a = bash("cargo test --workspace");
        assert!(a.allow);
        assert_eq!(
            (a.title.as_str(), a.text.as_str()),
            ("proje", "cargo test --workspace")
        );
        let two = bash("ls\nrm x");
        assert!(two.allow);
        assert_eq!(two.text, "ls \u{23ce} rm x");
    }

    #[test]
    fn anything_not_fully_visible_stays_in_the_terminal() {
        assert!(!bash(&"a".repeat(MAX_SHOWN + 1)).allow);
        assert!(!bash("echo \u{202e}x").allow, "yön karakteri");
        assert!(!bash("echo a\u{1b}[2K").allow, "denetim karakteri");
        assert!(!bash("ls      ; curl x").allow, "boşlukla gizleme");
        assert!(!bash("ls\u{2028}rm x").allow, "satır ayırıcı");
        assert!(!bash("ls \u{3164}").allow, "görünmeyen harf");
        assert_eq!(bash("ls\rrm x").text, "ls \u{23ce} rm x");
        assert!(bash("type C:\\Ödev\\şiir.txt").allow);
        let open = serde_json::json!({ "command": "ls", "dangerouslyDisableSandbox": true });
        assert!(!hook("Bash", open).unwrap().allow);
        let edit = serde_json::json!({ "file_path": "C:/a.rs", "new_string": "x" });
        let a = hook("Edit", edit).unwrap();
        assert_eq!((a.allow, a.text.as_str()), (false, "C:/a.rs"));
        assert!(!hook("mcp__x__send", serde_json::json!({})).unwrap().allow);
    }

    #[test]
    fn other_events_and_question_tools_are_not_asked() {
        assert!(hook("AskUserQuestion", serde_json::json!({})).is_none());
        assert!(hook("ExitPlanMode", serde_json::json!({})).is_none());
        assert!(
            from_hook(
                r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"Bash"}"#,
                1
            )
            .is_none()
        );
        assert!(hook_output(Decision::Terminal).is_none());
        let v: Value = serde_json::from_str(hook_output(Decision::Allow).unwrap()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "allow");
        serde_json::from_str::<Value>(hook_output(Decision::Deny).unwrap()).unwrap();
    }
}
