// SPDX-License-Identifier: MIT
//! Hook istemcisi (A-01; ADR 0033): Claude Code'un standart girdiye yazdığı hook olayını
//! genel protokole çevirip kanala yollar. Agent'ı asla bekletmez ve bozmaz: NotchGlow
//! kapalıysa ya da girdi tanınmıyorsa sessizce vazgeçer.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::claude::from_hook;
use crate::module::pipe_name;
use crate::protocol::Message;

/// Girdiden okunan en çok bayt (araç girdisi büyük dosya içerebilir).
const MAX_INPUT: u64 = 8 * 1024 * 1024;
/// Kanal meşgulse (başka bir hook yazıyor) en çok bu kadar beklenir.
const BUSY_WAIT: Duration = Duration::from_secs(1);
/// `ERROR_PIPE_BUSY`.
const PIPE_BUSY: i32 = 231;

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

/// Hook girdisini okur ve gösterilecek bir durumsa yollar.
pub fn run_hook(input: impl Read, dev: bool) -> bool {
    let mut text = String::new();
    if input.take(MAX_INPUT).read_to_string(&mut text).is_err() {
        return false;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    match (from_hook(&text, ts), pipe_name(dev)) {
        (Some(m), Some(name)) => send(&name, &m),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use ng_platform::pipe::PipeServer;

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
    fn closed_app_or_unknown_input_is_ignored() {
        let name = r"\\.\pipe\NotchGlow.Test.Yok";
        let m = from_hook(r#"{"hook_event_name":"Stop","session_id":"s"}"#, 1).unwrap();
        assert!(!send(name, &m));
        assert!(!run_hook("bozuk".as_bytes(), true));
    }
}
