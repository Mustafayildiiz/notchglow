// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Hook istemcisi (A-01; ADR 0033): Claude Code'un standart girdiye yazdığı hook olayını
//! genel protokole çevirip kanala yollar. Agent'ı asla bekletmez ve bozmaz: NotchGlow
//! kapalıysa ya da girdi tanınmıyorsa sessizce vazgeçer.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ng_platform::jump::ancestors;
use ng_platform::pipe::server_exe;

use crate::antigravity;
use crate::claude::from_hook;
use crate::codex;
use crate::module::{ask_name, pipe_name};
use crate::permission::{self, Answer, Ask, Decision};
use crate::protocol::Message;
use crate::question;
use crate::reply;

/// Hook kaynağını açıkça belirtir; `Auto` girdi şemasından algılar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HookSource {
    #[default]
    Auto,
    Claude,
    Antigravity,
    Codex,
}

/// Girdiden okunan en çok bayt (araç girdisi büyük dosya içerebilir).
const MAX_INPUT: u64 = 8 * 1024 * 1024;
/// Kanal meşgulse (başka bir hook yazıyor) en çok bu kadar beklenir.
const BUSY_WAIT: Duration = Duration::from_secs(1);
/// `ERROR_PIPE_BUSY`.
const PIPE_BUSY: i32 = 231;
/// Notch'tan yanıt bu kadar beklenir; sonra soru terminale kalır.
pub const ANSWER_WAIT: Duration = Duration::from_secs(55);
/// Çoktan seçmeli soru okunup yanıtlanacağı için daha uzun beklenir (en çok dört soru).
pub const QUESTION_WAIT: Duration = Duration::from_secs(90);

/// Soruyu yollar ve yanıtı bekler. Karşıdaki süreç bu exe değilse yanıtına güvenilmez.
fn ask(name: &str, question: &Ask, wait: Duration) -> Option<Answer> {
    let mut line = serde_json::to_vec(question).ok()?;
    line.push(b'\n');
    let mut pipe = OpenOptions::new().read(true).write(true).open(name).ok()?;
    // Kısa ad, bağlantı noktası ve harf büyüklüğü farkları yok sayılır.
    let ours = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    if std::fs::canonicalize(server_exe(&pipe)?).ok()? != ours {
        return None;
    }
    pipe.write_all(&line).ok()?;
    let (tx, rx) = mpsc::channel();
    // Süre dolarsa okuma iş parçacığı sürecin çıkışıyla biter.
    thread::spawn(move || {
        let mut reply = String::new();
        let _ = BufReader::new(pipe).read_line(&mut reply);
        let _ = tx.send(reply);
    });
    let reply = rx.recv_timeout(wait).ok()?;
    let answer: Answer = serde_json::from_str(reply.trim()).ok()?;
    // İkinci savunma: tamamı görünmeyen istek için "izin" kabul edilmez.
    (question.allow || answer.decision != Decision::Allow).then_some(answer)
}

/// Mesajı kanala yazar. Kanal yoksa hemen `false`.
pub fn send(name: &str, message: &Message) -> bool {
    let Ok(mut line) = serde_json::to_vec(message) else {
        return false;
    };
    line.push(b'\n');
    let end = Instant::now() + BUSY_WAIT;
    loop {
        match OpenOptions::new().write(true).open(name) {
            Ok(mut pipe) => return pipe.write_all(&line).is_ok(),
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && Instant::now() < end => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return false,
        }
    }
}

fn read_input(input: impl Read) -> Option<(String, u64)> {
    let mut text = String::new();
    input.take(MAX_INPUT).read_to_string(&mut text).ok()?;
    // Bazı kabuklar girdinin başına BOM ekler.
    let text = text.trim_start_matches('\u{feff}').to_owned();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    Some((text, ts))
}

/// Soru hook'u (`--agent-ask`): notch'ta yanıtlanırsa seçimleri taşıyan çıktıyı döner.
/// Durum hook'undan ayrıdır: yalnızca çıktısı beklenen (eşzamanlı) hook soru sorar.
pub fn run_question(input: impl Read, dev: bool) -> Option<String> {
    let (text, ts) = read_input(input)?;
    let (question, original) = question::from_hook(&text, ts)?;
    let answer = ask(&ask_name(dev)?, &question, QUESTION_WAIT)?;
    if answer.decision != Decision::Answer {
        return None;
    }
    question::hook_output(&original, &answer.picks)
}

/// Yanıt hook'u (`--agent-reply`, `Stop`): notch'ta yanıt yazılırsa agent devam eder.
/// NotchGlow kapalıysa hemen döner; Antigravity katı JSON çıktısı beklediği için `{}` döner.
pub fn run_reply(input: impl Read, dev: bool) -> Option<String> {
    run_reply_with(input, dev, HookSource::Auto)
}

/// Açık kaynak seçimiyle `Stop` yanıt hook'u (`--agent-reply --source <kaynak>`).
pub fn run_reply_with(input: impl Read, dev: bool, source: HookSource) -> Option<String> {
    let (text, ts) = read_input(input)?;
    let text = text.as_str();
    match source {
        HookSource::Codex => {
            if let Some(mut offer) = codex::from_stop_reply(text, ts) {
                offer.pids = ancestors();
                let answer = ask(&ask_name(dev)?, &offer, reply::CLIENT_WAIT)?;
                if answer.decision != Decision::Reply {
                    return None;
                }
                return codex::reply_hook_output(&answer.text);
            }
            None
        }
        HookSource::Claude => {
            if let Some(mut offer) = reply::from_hook(text, ts) {
                offer.pids = ancestors();
                let answer = ask(&ask_name(dev)?, &offer, reply::CLIENT_WAIT)?;
                if answer.decision != Decision::Reply {
                    return None;
                }
                return reply::hook_output(&answer.text);
            }
            None
        }
        HookSource::Antigravity => {
            if let Some(mut offer) = antigravity::from_stop_reply(text, ts)
                && let Some(name) = ask_name(dev)
            {
                offer.pids = ancestors();
                if let Some(answer) = ask(&name, &offer, reply::CLIENT_WAIT)
                    && answer.decision == Decision::Reply
                    && let Some(out) = antigravity::reply_hook_output(&answer.text)
                {
                    return Some(out);
                }
            }
            Some("{}".to_owned())
        }
        HookSource::Auto => {
            if codex::is_hook(text) {
                if let Some(mut offer) = codex::from_stop_reply(text, ts) {
                    offer.pids = ancestors();
                    let answer = ask(&ask_name(dev)?, &offer, reply::CLIENT_WAIT)?;
                    if answer.decision != Decision::Reply {
                        return None;
                    }
                    return codex::reply_hook_output(&answer.text);
                }
                return None;
            }
            if let Some(mut offer) = reply::from_hook(text, ts) {
                offer.pids = ancestors();
                let answer = ask(&ask_name(dev)?, &offer, reply::CLIENT_WAIT)?;
                if answer.decision != Decision::Reply {
                    return None;
                }
                return reply::hook_output(&answer.text);
            }
            if antigravity::is_hook(text) {
                if let Some(mut offer) = antigravity::from_stop_reply(text, ts)
                    && let Some(name) = ask_name(dev)
                {
                    offer.pids = ancestors();
                    if let Some(answer) = ask(&name, &offer, reply::CLIENT_WAIT)
                        && answer.decision == Decision::Reply
                        && let Some(out) = antigravity::reply_hook_output(&answer.text)
                    {
                        return Some(out);
                    }
                }
                return Some("{}".to_owned());
            }
            None
        }
    }
}

/// Hook girdisini okur: durumsa yollar, izin isteğiyse yanıt bekler. Dönen metin hook'un
/// standart çıktısıdır.
pub fn run_hook(input: impl Read, dev: bool) -> Option<&'static str> {
    run_hook_with(input, dev, HookSource::Auto)
}

/// Açık kaynak seçimiyle durum/izin hook'u (`--agent-hook --source <kaynak>`).
pub fn run_hook_with(input: impl Read, dev: bool, source: HookSource) -> Option<&'static str> {
    let (text, ts) = read_input(input)?;
    let text = text.as_str();
    match source {
        HookSource::Codex => {
            if let Some(mut message) = codex::from_hook(text, ts)
                && let Some(name) = pipe_name(dev)
            {
                message.pids = ancestors();
                send(&name, &message);
            }
            None
        }
        HookSource::Claude => {
            if let Some(question) = permission::from_hook(text, ts) {
                let answer = ask(&ask_name(dev)?, &question, ANSWER_WAIT)?;
                return permission::hook_output(answer.decision);
            }
            if let Some(mut message) = from_hook(text, ts) {
                message.pids = ancestors();
                if let Some(name) = pipe_name(dev) {
                    send(&name, &message);
                }
            }
            None
        }
        HookSource::Antigravity => {
            if let Some(mut message) = antigravity::from_hook(text, ts)
                && let Some(name) = pipe_name(dev)
            {
                message.pids = ancestors();
                send(&name, &message);
            }
            Some("{}")
        }
        HookSource::Auto => {
            if codex::is_hook(text) {
                if let Some(mut message) = codex::from_hook(text, ts)
                    && let Some(name) = pipe_name(dev)
                {
                    message.pids = ancestors();
                    send(&name, &message);
                }
                return None;
            }
            if let Some(question) = permission::from_hook(text, ts) {
                let answer = ask(&ask_name(dev)?, &question, ANSWER_WAIT)?;
                return permission::hook_output(answer.decision);
            }
            if let Some(mut message) = from_hook(text, ts) {
                message.pids = ancestors();
                if let Some(name) = pipe_name(dev) {
                    send(&name, &message);
                }
                return None;
            }
            if antigravity::is_hook(text) {
                if let Some(mut message) = antigravity::from_hook(text, ts)
                    && let Some(name) = pipe_name(dev)
                {
                    message.pids = ancestors();
                    send(&name, &message);
                }
                return Some("{}");
            }
            None
        }
    }
}

/// Codex `config.toml` `notify` komutundan argüman olarak gelen JSON yükünü yollar (`--codex-notify`).
pub fn run_codex_notify(payload: &str, dev: bool) -> bool {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    let payload = payload.trim_start_matches('\u{feff}');
    if let Some(mut message) = codex::from_hook(payload, ts)
        && let Some(name) = pipe_name(dev)
    {
        message.pids = ancestors();
        return send(&name, &message);
    }
    false
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use ng_platform::pipe::{AskServer, PipeServer};

    use super::*;
    use crate::protocol::{AgentState, MAX_LINE, parse_line};

    #[test]
    fn hook_event_arrives_as_a_protocol_line() {
        let name = format!(r"\\.\pipe\NotchGlow.Test.Client.{}", std::process::id());
        let (tx, rx) = mpsc::channel();
        let _server = PipeServer::new(&name, MAX_LINE, move |l| {
            let _ = tx.send(String::from_utf8_lossy(l).into_owned());
        })
        .unwrap();
        let hook = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","cwd":"C:\\is\\proje","prompt":"gizli"}"#;
        let m = from_hook(hook, 7).unwrap();
        assert!(send(&name, &m));
        let line = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!line.contains("gizli"), "istem metni yollanmaz");
        let got = parse_line(&line).unwrap();
        assert_eq!(
            (got.state, got.title.as_str()),
            (AgentState::Running, "proje")
        );
    }

    #[test]
    fn a_reply_comes_back_through_the_ask_pipe() {
        let name = format!(r"\\.\pipe\NotchGlow.Test.Reply.{}", std::process::id());
        let _server = AskServer::new(&name, MAX_LINE, move |line, responder| {
            assert!(String::from_utf8_lossy(line).contains("\"reply\":true"));
            responder.reply(br#"{"decision":"reply","text":"devam et"}"#);
            Box::new(|| {})
        })
        .unwrap();
        let hook = r#"{"hook_event_name":"Stop","session_id":"s1"}"#;
        let offer = reply::from_hook(hook, 7).unwrap();
        let answer = ask(&name, &offer, Duration::from_secs(10)).unwrap();
        assert_eq!(answer.decision, Decision::Reply);
        let out = reply::hook_output(&answer.text).unwrap();
        assert!(out.contains("block") && out.contains("devam et"));
    }

    #[test]
    fn antigravity_hooks_emit_empty_json_or_continue_without_blocking() {
        let hook = br#"{"hookEventName":"PreToolUse","conversationId":"c1","toolCall":{"name":"run_command","args":{"CommandLine":"cargo test"}}}"#;
        assert_eq!(run_hook(&hook[..], true), Some("{}"));
        let stop =
            br#"{"hookEventName":"Stop","conversationId":"c1","terminationReason":"NO_TOOL_CALL"}"#;
        assert_eq!(run_hook(&stop[..], true), Some("{}"));
        // Teklifte test pipe yoksa bile Antigravity katı JSON beklediği için `{}` döner.
        assert_eq!(run_reply(&stop[..], true).as_deref(), Some("{}"));

        let name = format!(
            r"\\.\pipe\NotchGlow.Test.AntigravityReply.{}",
            std::process::id()
        );
        let _server = AskServer::new(&name, MAX_LINE, move |line, responder| {
            let s = String::from_utf8_lossy(line);
            assert!(s.contains("\"source\":\"antigravity\""));
            assert!(s.contains("\"reply\":true"));
            responder.reply(br#"{"decision":"reply","text":"testleri calistir"}"#);
            Box::new(|| {})
        })
        .unwrap();
        let offer = antigravity::from_stop_reply(std::str::from_utf8(stop).unwrap(), 7).unwrap();
        let answer = ask(&name, &offer, Duration::from_secs(10)).unwrap();
        let out = antigravity::reply_hook_output(&answer.text).unwrap();
        assert!(out.contains("\"decision\":\"continue\"") && out.contains("testleri calistir"));
    }

    #[test]
    fn closed_app_or_unknown_input_is_ignored() {
        let name = r"\\.\pipe\NotchGlow.Test.Yok";
        let m = from_hook(r#"{"hook_event_name":"Stop","session_id":"s"}"#, 1).unwrap();
        assert!(!send(name, &m));
        assert!(run_hook("bozuk".as_bytes(), true).is_none());
        assert!(!run_codex_notify("bozuk", true));
    }

    #[test]
    fn explicit_codex_source_overrides_claude_event_name() {
        let hook = br#"{"hook_event_name":"PreToolUse","session_id":"c1","cwd":"C:\\p\\Notchglow","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#;
        // Kaynak belirtilince aynı olay adı Codex olarak eşlenir ve boş döndürür.
        assert!(run_hook_with(&hook[..], true, HookSource::Codex).is_none());
        let parsed = codex::from_hook(std::str::from_utf8(hook).unwrap(), 1).unwrap();
        assert_eq!(parsed.source, "codex");
    }
}
