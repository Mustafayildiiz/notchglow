// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Claude'un çoktan seçmeli sorusu (ADR 0035): `PreToolUse` / `AskUserQuestion` hook
//! girdisinden notch'ta gösterilecek soruları çıkarır ve seçimleri hook çıktısına çevirir.
//!
//! Kural: soru ve seçenek adları ekrana tam sığmıyorsa notch hiç karışmaz, soru terminalde
//! sorulur. Seçenek açıklaması uzunsa kısaltılır.

use ng_core::agent_text_weight as weight;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::permission::Ask;
use crate::protocol::{MAX_ID, MAX_TITLE, clean};

pub const TOOL: &str = "AskUserQuestion";
/// Soru metninin en büyük genişlik ağırlığı (panelde beş satır).
pub const MAX_QUESTION: usize = 220;
/// Seçenek adının en büyük ağırlığı (tek satır).
pub const MAX_LABEL: usize = 52;
/// Açıklamanın en büyük ağırlığı (iki satır); uzunu "…" ile biter.
pub const MAX_DESCRIPTION: usize = 90;
const MAX_QUESTIONS: usize = 4;
const MAX_OPTIONS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub options: Vec<Choice>,
    #[serde(default)]
    pub multi: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

/// Görünmeyen ya da yön çeviren karakter yok.
fn readable(text: &str) -> bool {
    !text.chars().any(|c| {
        c.is_control() && !matches!(c, '\n' | '\r' | '\t')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}')
    })
}

/// Tek satıra indirilmiş metin; boş, okunmaz ya da `max`'tan geniş olan `None`.
fn whole(text: &str, max: usize) -> Option<String> {
    let t = clean(text, max + 1);
    (readable(text) && !t.is_empty() && weight(&t) <= max).then_some(t)
}

fn shortened(text: &str) -> String {
    let mut t = clean(text, MAX_DESCRIPTION + 1);
    if weight(&t) <= MAX_DESCRIPTION {
        return t;
    }
    while weight(&t) > MAX_DESCRIPTION - 2 {
        t.pop();
    }
    format!("{}\u{2026}", t.trim_end())
}

/// Sorular protokol sınırları içinde mi (kanalın iki ucu da denetler).
pub fn fits(questions: &[Question]) -> bool {
    (1..=MAX_QUESTIONS).contains(&questions.len())
        && questions.iter().all(|q| {
            whole(&q.text, MAX_QUESTION).is_some()
                && (2..=MAX_OPTIONS).contains(&q.options.len())
                && q.options.iter().all(|o| {
                    whole(&o.label, MAX_LABEL).is_some()
                        && readable(&o.description)
                        && weight(&o.description) <= MAX_DESCRIPTION
                })
        })
}

#[derive(Deserialize)]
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

#[derive(Deserialize)]
struct RawQuestion {
    question: String,
    options: Vec<RawOption>,
    #[serde(default, rename = "multiSelect")]
    multi: bool,
}

#[derive(Deserialize)]
struct RawOption {
    label: String,
    #[serde(default)]
    description: String,
    /// Önizleme notch'a sığmaz: böyle soru terminalde sorulur.
    preview: Option<Value>,
}

/// Notch'a gidecek soru ve çıktı için saklanan özgün araç girdisi.
pub fn from_hook(json: &str, ts: u64) -> Option<(Ask, Value)> {
    let h: Hook = serde_json::from_str(json).ok()?;
    if h.hook_event_name != "PreToolUse"
        || h.tool_name != TOOL
        || h.session_id.is_empty()
        || h.session_id.chars().count() > MAX_ID
        || h.tool_input.get("answers").is_some_and(|a| !a.is_null())
    {
        return None;
    }
    let raw: Vec<RawQuestion> =
        serde_json::from_value(h.tool_input.get("questions")?.clone()).ok()?;
    // Yanıtlar soru metnine göre eşlenir: aynı metinli iki soru ayırt edilemez.
    if raw
        .iter()
        .enumerate()
        .any(|(i, q)| raw[..i].iter().any(|p| p.question == q.question))
    {
        return None;
    }
    let questions = raw
        .iter()
        .map(|q| {
            let options = q
                .options
                .iter()
                .map(|o| {
                    if o.preview.is_some() || !readable(&o.description) {
                        return None;
                    }
                    Some(Choice {
                        label: whole(&o.label, MAX_LABEL)?,
                        description: shortened(&o.description),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Question {
                text: whole(&q.question, MAX_QUESTION)?,
                options,
                multi: q.multi,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    if !fits(&questions) {
        return None;
    }
    let folder = h
        .cwd
        .rsplit(['/', '\\'])
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    let ask = Ask {
        v: 1,
        source: crate::claude::SOURCE.to_owned(),
        session: h.session_id,
        title: clean(folder, MAX_TITLE),
        tool: TOOL.to_owned(),
        text: questions[0].text.clone(),
        allow: false,
        questions,
        reply: false,
        pids: Vec::new(),
        ts,
    };
    Some((ask, h.tool_input))
}

/// Seçim sıra numaralarından hook çıktısı. Adlar özgün girdiden alınır; her soru için
/// geçerli bir seçim yoksa `None` (soru terminalde sorulur).
pub fn hook_output(input: &Value, picks: &[Vec<u8>]) -> Option<String> {
    let questions = input.get("questions")?.as_array()?;
    if questions.len() != picks.len() {
        return None;
    }
    let mut answers = Map::new();
    for (q, pick) in questions.iter().zip(picks) {
        let multi = q.get("multiSelect").and_then(Value::as_bool) == Some(true);
        if pick.is_empty() || (!multi && pick.len() != 1) {
            return None;
        }
        let options = q.get("options")?.as_array()?;
        let labels = pick
            .iter()
            .map(|&i| options.get(usize::from(i))?.get("label")?.as_str())
            .collect::<Option<Vec<_>>>()?;
        answers.insert(
            q.get("question")?.as_str()?.to_owned(),
            Value::String(labels.join(", ")),
        );
    }
    let mut updated = input.as_object()?.clone();
    updated.insert("answers".to_owned(), Value::Object(answers));
    Some(
        json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": updated,
        }})
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(questions: Value) -> Option<(Ask, Value)> {
        let h = json!({
            "hook_event_name": "PreToolUse", "session_id": "s", "cwd": "C:/is/proje",
            "tool_name": TOOL, "tool_input": { "questions": questions },
        });
        from_hook(&h.to_string(), 5)
    }

    fn two() -> Value {
        json!([
            { "question": "Hangi biçim?", "header": "Biçim", "multiSelect": false,
              "options": [{ "label": "TOML", "description": "elle" }, { "label": "JSON" }] },
            { "question": "Hangi denetimler?", "multiSelect": true,
              "options": [{ "label": "Test" }, { "label": "Clippy" }, { "label": "Lisans" }] },
        ])
    }

    #[test]
    fn picks_become_answers_keyed_by_question() {
        let (ask, input) = hook(two()).unwrap();
        assert_eq!((ask.questions.len(), ask.title.as_str()), (2, "proje"));
        assert!(!ask.allow);
        let out: Value =
            serde_json::from_str(&hook_output(&input, &[vec![1], vec![0, 2]]).unwrap()).unwrap();
        let o = &out["hookSpecificOutput"];
        assert_eq!(o["permissionDecision"], "allow");
        assert_eq!(o["updatedInput"]["questions"], two());
        assert_eq!(o["updatedInput"]["answers"]["Hangi biçim?"], "JSON");
        assert_eq!(
            o["updatedInput"]["answers"]["Hangi denetimler?"],
            "Test, Lisans"
        );
        assert!(hook_output(&input, &[vec![1]]).is_none(), "eksik yanıt");
        assert!(hook_output(&input, &[vec![0, 1], vec![0]]).is_none());
        assert!(hook_output(&input, &[vec![5], vec![0]]).is_none());
        assert!(hook_output(&input, &[vec![0], vec![]]).is_none());
    }

    #[test]
    fn what_does_not_fit_is_asked_in_the_terminal() {
        let one = |question: String, label: String, extra: Value| {
            let mut o = json!({ "label": label });
            o.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            hook(json!([{ "question": question, "options": [o, { "label": "b" }] }]))
        };
        let ok = || "Soru?".to_owned();
        assert!(one(ok(), "a".into(), json!({})).is_some());
        assert!(one("s".repeat(MAX_QUESTION + 1), "a".into(), json!({})).is_none());
        assert!(one(ok(), "a".repeat(MAX_LABEL + 1), json!({})).is_none());
        assert!(one(ok(), "a\u{202e}".into(), json!({})).is_none());
        assert!(one(ok(), "a".into(), json!({ "preview": "x" })).is_none());
        let long = one(ok(), "a".into(), json!({ "description": "ş".repeat(300) })).unwrap();
        let d = &long.0.questions[0].options[0].description;
        assert!(d.ends_with('\u{2026}') && weight(d) <= MAX_DESCRIPTION);
        assert!(hook(json!([])).is_none());
        // Başka araç ya da olay: hiçbir zaman "izin" üretilmez.
        let bash = r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"Bash","tool_input":{"questions":[]}}"#;
        assert!(from_hook(bash, 1).is_none());
    }
}
