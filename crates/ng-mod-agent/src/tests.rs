// SPDX-License-Identifier: LicenseRef-NotchGlow
use std::time::{Duration, Instant};

use crate::claude::from_hook;
use crate::protocol::{MAX_LINE, MAX_TITLE};
use crate::sessions::{MAX_SESSIONS, lifetime};
use crate::{AgentState, Message, Reject, Tracker, parse_line};

fn msg(session: &str, state: AgentState, ts: u64) -> Message {
    Message {
        v: 1,
        source: "x".into(),
        session: session.into(),
        state,
        title: String::new(),
        detail: String::new(),
        ts,
        activity: None,
        pids: Vec::new(),
    }
}

#[test]
fn parses_the_protocol_and_ignores_unknown_fields() {
    let m = parse_line(
        r#"{"v":2,"source":"claude-code","session":"a","state":"waiting","title":"  iki\n\u202e  satır ","new":1}"#,
    )
    .expect("geçerli");
    assert_eq!(m.state, AgentState::Waiting);
    assert_eq!(m.title, "iki satır");
    assert_eq!((m.detail.as_str(), m.ts), ("", 0));
}

#[test]
fn rejects_bad_input() {
    assert_eq!(parse_line("{"), Err(Reject::Malformed));
    assert_eq!(
        parse_line(r#"{"v":1,"source":"a","session":"b","state":"sleeping"}"#),
        Err(Reject::Malformed)
    );
    assert_eq!(
        parse_line(r#"{"v":0,"source":"a","session":"b","state":"done"}"#),
        Err(Reject::Version)
    );
    assert_eq!(
        parse_line(r#"{"v":1,"source":"","session":"b","state":"done"}"#),
        Err(Reject::Identity)
    );
    assert_eq!(parse_line(&"a".repeat(MAX_LINE + 1)), Err(Reject::TooLong));
    let long = format!(
        r#"{{"v":1,"source":"a","session":"b","state":"done","title":"{}"}}"#,
        "ş".repeat(500)
    );
    assert_eq!(parse_line(&long).unwrap().title.chars().count(), MAX_TITLE);
}

#[test]
fn tracks_sessions_and_ignores_late_messages() {
    let mut t = Tracker::default();
    let now = Instant::now();
    assert!(t.apply(msg("a", AgentState::Running, 10), now));
    assert!(t.apply(msg("b", AgentState::Done, 10), now));
    assert_eq!(t.headline(now), Some(AgentState::Running));
    assert!(t.apply(msg("b", AgentState::Waiting, 20), now));
    assert_eq!(t.headline(now), Some(AgentState::Waiting));
    assert!(
        !t.apply(msg("b", AgentState::Running, 15), now),
        "eski mesaj"
    );
    assert!(
        !t.apply(msg("a", AgentState::Running, 30), now),
        "değişiklik yok"
    );
    assert_eq!(t.ordered(now).len(), 2);
}

#[test]
fn finished_sessions_stay_until_dismissed_or_stale() {
    let mut t = Tracker::default();
    let now = Instant::now();
    t.apply(msg("a", AgentState::Running, 0), now);
    t.apply(msg("b", AgentState::Done, 0), now);
    let hour = Duration::from_secs(60 * 60);
    assert!(!t.dismiss(|s| s.session == "a"), "çalışan kaldırılamaz");
    // Sessiz kalan çalışan oturum düşer, biten bir saat sonra da durur.
    assert!(t.expire(now + hour));
    assert_eq!(t.headline(now), Some(AgentState::Done));
    assert_eq!(t.next_expiry(), Some(now + lifetime(AgentState::Done)));
    assert!(t.expire(now + lifetime(AgentState::Done)));
    assert_eq!((t.headline(now), t.next_expiry()), (None, None));
    t.apply(msg("c", AgentState::Done, 0), now);
    assert!(t.dismiss(|s| s.session == "c"));
    assert_eq!(t.headline(now), None);
}

#[test]
fn full_list_drops_the_least_important() {
    let mut t = Tracker::default();
    let now = Instant::now();
    t.apply(msg("bitti", AgentState::Done, 0), now);
    for i in 1..MAX_SESSIONS {
        t.apply(msg(&i.to_string(), AgentState::Running, 0), now);
    }
    t.apply(msg("yeni", AgentState::Waiting, 0), now);
    let ids: Vec<_> = t.ordered(now).iter().map(|s| s.session.clone()).collect();
    assert_eq!(ids.len(), MAX_SESSIONS);
    assert!(!ids.contains(&"bitti".to_owned()));
}

#[test]
fn claude_hooks_map_without_private_content() {
    let run = from_hook(
        r#"{"hook_event_name":"PreToolUse","session_id":"s","cwd":"C:\\Projeler\\NotchGlow\\","tool_input":{"command":"gizli"}}"#,
        5,
    )
    .expect("çalışıyor");
    assert_eq!(
        (run.state, run.title.as_str()),
        (AgentState::Running, "NotchGlow")
    );
    assert!(run.detail.is_empty());
    // Üretilen satır protokolün kendisinden geçer.
    let line = serde_json::to_string(&run).unwrap();
    assert_eq!(parse_line(&line), Ok(run));
    let hook = |e: &str, extra: &str| {
        from_hook(
            &format!(r#"{{"hook_event_name":"{e}","session_id":"s"{extra}}}"#),
            0,
        )
        .map(|m| m.state)
    };
    assert_eq!(
        hook("UserPromptSubmit", r#","prompt":"gizli""#),
        Some(AgentState::Running)
    );
    assert_eq!(hook("Stop", ""), Some(AgentState::Done));
    assert_eq!(
        hook(
            "Notification",
            r#","notification_type":"permission_prompt""#
        ),
        Some(AgentState::Waiting)
    );
    assert_eq!(
        hook("Notification", r#","notification_type":"idle_prompt""#),
        None
    );
    assert_eq!(hook("SessionStart", ""), None);
}

#[test]
fn tool_calls_are_summarised_and_kept_as_history() {
    let hook = |tool: &str, input: &str| {
        crate::claude::from_hook(
            &format!(
                r#"{{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"{tool}","tool_input":{input}}}"#
            ),
            0,
        )
        .unwrap()
    };
    let target = |m: &Message| m.activity.clone().unwrap().target;
    let web = hook("WebFetch", r#"{"url":"https://ornek.test/a?key=gizli"}"#);
    assert_eq!(target(&web), "ornek.test");
    let edit = hook("Edit", r#"{"file_path":"C:\\is\\src\\lib.rs"}"#);
    assert_eq!(target(&edit), "lib.rs");
    let run = hook(
        "Bash",
        r#"{"command":"cd /c/is && cargo test\necho gizli"}"#,
    );
    assert_eq!(target(&run), "cargo test");

    let mut t = Tracker::default();
    let now = Instant::now();
    t.apply(edit, now);
    t.apply(run, now);
    let s = t.ordered(now)[0];
    assert!(s.busy);
    assert_eq!(s.steps[0].0.target, "cargo test");
}

#[test]
fn an_old_error_stops_leading() {
    let mut t = Tracker::default();
    let now = Instant::now();
    t.apply(msg("a", AgentState::Running, 0), now);
    t.apply(msg("b", AgentState::Error, 0), now);
    assert_eq!(t.headline(now), Some(AgentState::Error));
    let later = now + crate::sessions::ERROR_LIT;
    assert_eq!(t.headline(later), Some(AgentState::Running));
    assert_eq!(t.ordered(later).len(), 2, "listede kalır");
}

#[test]
fn finished_cards_of_one_project_do_not_pile_up() {
    let mut t = Tracker::default();
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    let in_project = |session, state, ts| Message {
        title: "proje".into(),
        ..msg(session, state, ts)
    };
    let left = |t: &Tracker, now| {
        let mut v: Vec<String> = t.ordered(now).iter().map(|s| s.session.clone()).collect();
        v.sort();
        v
    };
    // "b", "a" bitmeden önce de çalışıyordu: "a"nın bitişi görünür kalır.
    t.apply(in_project("b", AgentState::Running, 1), at(0));
    t.apply(in_project("a", AgentState::Done, 1), at(1));
    assert!(!t.collapse(|_| false));
    // "b" de bitince yalnız o kalır.
    t.apply(in_project("b", AgentState::Done, 2), at(2));
    assert!(!t.collapse(|s| s.session == "a"), "korunan kalır");
    assert!(t.collapse(|_| false));
    assert_eq!(left(&t, at(2)), ["b"]);
    // Bitişten sonra açılan oturum eski kartın yerini alır; başka proje ve agent kalır.
    t.apply(msg("baska", AgentState::Done, 1), at(3));
    t.apply(
        Message {
            source: "y".into(),
            ..in_project("d", AgentState::Done, 1)
        },
        at(3),
    );
    t.apply(in_project("c", AgentState::Running, 3), at(4));
    assert!(t.collapse(|_| false));
    assert_eq!(left(&t, at(4)), ["baska", "c", "d"]);
}

#[test]
fn claude_and_antigravity_sessions_coexist_by_source() {
    let mut t = Tracker::default();
    let now = Instant::now();
    let c = from_hook(
        r#"{"hook_event_name":"UserPromptSubmit","session_id":"same","cwd":"C:\\p\\Notchglow"}"#,
        1,
    )
    .unwrap();
    let a = crate::antigravity::from_hook(
        r#"{"hookEventName":"SessionStart","conversationId":"same","cwd":"C:\\p\\Notchglow"}"#,
        1,
    )
    .unwrap();
    let x = crate::codex::from_hook(
        r#"{"hook_event_name":"SessionStart","session_id":"same","cwd":"C:\\p\\Notchglow"}"#,
        1,
    )
    .unwrap();
    t.apply(c, now);
    t.apply(a, now);
    t.apply(x, now);
    let ordered = t.ordered(now);
    assert_eq!(ordered.len(), 3);
    let sources: Vec<&str> = ordered.iter().map(|s| s.source.as_str()).collect();
    assert!(
        sources.contains(&"claude-code")
            && sources.contains(&"antigravity")
            && sources.contains(&"codex")
    );
    let d = crate::module::detail(&t, now);
    assert!(d.rows.iter().any(|r| r.agent == "Antigravity"));
    assert!(d.rows.iter().any(|r| r.agent == "Claude Code"));
    assert!(d.rows.iter().any(|r| r.agent == "Codex"));
}
