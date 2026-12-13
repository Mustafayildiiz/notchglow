// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Bitince yanıtlama (ADR 0037): Claude Code `Stop` hook girdisinden notch'ta gösterilecek
//! son sözü çıkarır, notch'ta yazılan taslağı tutar ve yanıtı hook çıktısına çevirir.
//! Son söz ve taslak veridir, log'a yazılmaz (NF-09).

use std::time::Duration;

use ng_core::ReplyKey;
use serde::Deserialize;

use crate::permission::Ask;
use crate::protocol::{MAX_DETAIL, MAX_ID, MAX_TITLE, clean};

/// Notch yanıtlamaya bu kadar süre sunar; yazmaya başlanmazsa agent biter.
pub const OFFER: Duration = Duration::from_secs(20);
/// Yazarken süre durur; üst sınır.
pub const WRITING: Duration = Duration::from_secs(600);
/// Hook istemcisinin beklediği süre. `settings.json`'daki `timeout` bundan büyük olmalı.
pub const CLIENT_WAIT: Duration = Duration::from_secs(610);
/// Taslağın en çok karakteri.
pub const MAX_REPLY: usize = 2000;

#[derive(Debug, Deserialize)]
struct Hook {
    hook_event_name: String,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    last_assistant_message: String,
}

/// Sözün sonu: soru ve öneri çoğunlukla oradadır.
fn tail(text: &str) -> String {
    let all = clean(text, usize::MAX);
    let n = all.chars().count();
    // Sınırın biraz altında: uygulamadaki kırpma bir daha kesmesin.
    let max = MAX_DETAIL - 40;
    if n <= max {
        return all;
    }
    let end: String = all.chars().skip(n - max).collect();
    let end = end.split_once(' ').map_or(end.as_str(), |(_, rest)| rest);
    format!("\u{2026}{end}")
}

/// Hook girdisi `Stop` ise yanıt isteği.
pub fn from_hook(json: &str, ts: u64) -> Option<Ask> {
    let h: Hook = serde_json::from_str(json).ok()?;
    if h.hook_event_name != "Stop"
        || h.session_id.is_empty()
        || h.session_id.chars().count() > MAX_ID
    {
        return None;
    }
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
        tool: String::new(),
        text: tail(&h.last_assistant_message),
        allow: false,
        questions: Vec::new(),
        reply: true,
        pids: Vec::new(),
        ts,
    })
}

/// Yanıtla Claude'un devam etmesini sağlayan hook çıktısı.
pub fn hook_output(reply: &str) -> Option<String> {
    let reply = reply.trim();
    (!reply.is_empty()).then(|| {
        serde_json::json!({
            "decision": "block",
            "reason": format!("The user replied from NotchGlow:\n{reply}"),
        })
        .to_string()
    })
}

/// Notch'ta yazılan taslak. `at`, imlecin bayt konumudur (her zaman karakter sınırında).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub at: usize,
}

impl Draft {
    fn previous(&self) -> usize {
        self.text[..self.at]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.at
            + self.text[self.at..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn insert(&mut self, c: char) {
        // Satır sonu dışındaki denetim karakterleri yazılmaz.
        if (c.is_control() && c != '\n') || self.text.chars().count() >= MAX_REPLY {
            return;
        }
        self.text.insert(self.at, c);
        self.at += c.len_utf8();
    }

    /// Düzenleme tuşunu uygular; taslağı ilgilendirmeyen tuş yok sayılır.
    pub fn apply(&mut self, key: ReplyKey, clipboard: impl FnOnce() -> Option<String>) {
        match key {
            ReplyKey::Insert(c) => self.insert(c),
            ReplyKey::Backspace if self.at > 0 => {
                self.at = self.previous();
                self.text.remove(self.at);
            }
            ReplyKey::Delete if self.at < self.text.len() => {
                self.text.remove(self.at);
            }
            ReplyKey::Left => self.at = self.previous(),
            ReplyKey::Right => self.at = self.next(),
            ReplyKey::Home => self.at = 0,
            ReplyKey::End => self.at = self.text.len(),
            ReplyKey::Paste => {
                if let Some(text) = clipboard() {
                    text.replace("\r\n", "\n")
                        .replace(['\r', '\t'], " ")
                        .chars()
                        .for_each(|c| self.insert(c));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(keys: &[ReplyKey]) -> Draft {
        let mut d = Draft::default();
        for &k in keys {
            d.apply(k, || Some("a\r\nb\u{7}".to_owned()));
        }
        d
    }

    #[test]
    fn editing_respects_character_boundaries() {
        use ReplyKey::*;
        let d = typed(&[Insert('ş'), Insert('ü'), Left, Insert('x')]);
        assert_eq!((d.text.as_str(), d.at), ("şxü", 3));
        assert_eq!(typed(&[Insert('ş'), Backspace, Backspace]).text, "");
        assert_eq!(typed(&[Insert('ğ'), Home, Delete, Delete]).text, "");
        assert_eq!(typed(&[Left, Right, End, Delete]).at, 0);
        assert_eq!(typed(&[Paste]).text, "a\nb");
        assert_eq!(typed(&[Insert('\u{1b}')]).text, "");
        let mut long = typed(&[]);
        for _ in 0..MAX_REPLY + 5 {
            long.apply(Insert('a'), || None);
        }
        assert_eq!(long.text.len(), MAX_REPLY);
    }

    #[test]
    fn only_a_stop_event_offers_a_reply() {
        let said = format!("{} İstersen PR açabilirim.", "uzun ".repeat(100));
        let json = serde_json::json!({
            "hook_event_name": "Stop", "session_id": "s", "cwd": "C:/is/proje",
            "stop_hook_active": true, "last_assistant_message": said,
        });
        let a = from_hook(&json.to_string(), 5).unwrap();
        assert!(a.reply && !a.allow);
        assert!(a.text.starts_with('\u{2026}') && a.text.ends_with("PR açabilirim."));
        let checked = a.clone().checked().unwrap();
        assert_eq!(checked.text, a.text, "uygulama bir daha kesmez");
        let other = r#"{"hook_event_name":"SubagentStop","session_id":"s"}"#;
        assert!(from_hook(other, 1).is_none());
    }

    #[test]
    fn the_reply_makes_claude_continue() {
        let out = hook_output("  evet, \"push\" et \n").unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["decision"], "block");
        assert!(v["reason"].as_str().unwrap().ends_with("evet, \"push\" et"));
        assert!(hook_output("  \n ").is_none());
    }
}
