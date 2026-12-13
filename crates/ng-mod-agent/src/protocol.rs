// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Satır başına bir JSON mesajı (SRS 8.1 #14):
//! `{"v":1,"source":"…","session":"…","state":"running|waiting|done|error","title":"…",`
//! `"detail":"…","ts":<unix ms>}`. Bilinmeyen alanlar yok sayılır; hatalı satır atılır (A-04).

use ng_core::AgentVerb;
use serde::{Deserialize, Serialize};

/// Bir satırın en büyük boyu (bayt).
pub const MAX_LINE: usize = 8 * 1024;
/// Kimlik alanlarının en büyük karakter sayısı; uzunu reddedilir.
pub const MAX_ID: usize = 128;
/// Gösterilen metinlerin en büyük karakter sayısı; uzunu kırpılır.
pub const MAX_TITLE: usize = 80;
pub const MAX_DETAIL: usize = 200;
pub const MAX_TARGET: usize = 80;

/// Agent'ın başlattığı iş: `{"verb":"command|edit|read|search|web|task|other","target":"…"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub verb: AgentVerb,
    #[serde(default)]
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentState {
    Running,
    Waiting,
    Done,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub v: u32,
    pub source: String,
    pub session: String,
    pub state: AgentState,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
    /// Gönderenin saati (unix ms); 0: verilmedi.
    #[serde(default)]
    pub ts: u64,
    /// Doluysa bu mesaj yeni bir işin başladığını bildirir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    /// Gönderenin üst süreçleri, yakından uzağa ("Agent'a git").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pids: Vec<u32>,
}

/// Mesajın neden atıldığı (günlüğe yalnızca bu yazılır, içerik yazılmaz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    TooLong,
    Malformed,
    Version,
    Identity,
}

/// Denetim ve yön değiştirme karakterlerini atar, boşlukları teke indirir, kırpar.
pub(crate) fn clean(text: &str, max: usize) -> String {
    let bidi = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let visible: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| !c.is_control() && !bidi(c))
        .collect();
    let joined = visible
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.chars().count() <= max {
        joined
    } else {
        let mut cut: String = joined.chars().take(max.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

fn identity(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= MAX_ID && !id.chars().any(char::is_control)
}

pub fn parse_line(line: &str) -> Result<Message, Reject> {
    if line.len() > MAX_LINE {
        return Err(Reject::TooLong);
    }
    let mut m: Message = serde_json::from_str(line.trim()).map_err(|_| Reject::Malformed)?;
    // Sonraki sürümler geriye uyumludur: 1 ve üstü kabul edilir.
    if m.v == 0 {
        return Err(Reject::Version);
    }
    if !identity(&m.source) || !identity(&m.session) {
        return Err(Reject::Identity);
    }
    m.title = clean(&m.title, MAX_TITLE);
    m.detail = clean(&m.detail, MAX_DETAIL);
    if let Some(a) = &mut m.activity {
        a.target = clean(&a.target, MAX_TARGET);
    }
    m.pids.truncate(ng_platform::jump::MAX_ANCESTORS);
    Ok(m)
}
