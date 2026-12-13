// SPDX-License-Identifier: LicenseRef-NotchGlow
use std::fs;
use std::path::PathBuf;

use ng_core::{EventBus, PomodoroField, Waker};

use super::*;

struct NoWake;
impl Waker for NoWake {
    fn wake(&self) {}
}

fn drain(bus: &EventBus) -> Vec<Event> {
    let mut out = Vec::new();
    bus.drain(|e| out.push(e));
    out
}

fn send(m: &mut PomodoroModule, bus: &EventBus, c: PomodoroCommand) -> Vec<Event> {
    let events = bus.sender();
    m.on_event(
        &Event::Command {
            module: ID,
            command: Command::Pomodoro(c),
        },
        &mut Ctx { events: &events },
    );
    drain(bus)
}

fn detail(events: &[Event]) -> PomodoroDetail {
    match events {
        [Event::Present { view, .. }] => view.pomodoro().unwrap(),
        other => panic!("tek sunum beklenir: {other:?}"),
    }
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ng-pom-mod-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::FILE_NAME)
}

fn start(path: PathBuf, bus: &EventBus) -> (PomodoroModule, Vec<Event>) {
    let mut m = PomodoroModule::new(Settings {
        path: Some(path),
        sound: false,
    });
    m.start(&mut Ctx {
        events: &bus.sender(),
    })
    .unwrap();
    let ev = drain(bus);
    (m, ev)
}

#[test]
fn running_session_is_offered_again_after_restart() {
    let path = temp("restart");
    let bus = EventBus::new(Box::new(NoWake));
    let (mut m, ev) = start(path.clone(), &bus);
    assert!(matches!(detail(&ev), PomodoroDetail::Setup { .. }));
    send(&mut m, &bus, PomodoroCommand::Preset(25));
    send(
        &mut m,
        &bus,
        PomodoroCommand::Adjust(PomodoroField::Break, 1),
    );
    assert!(!path.exists(), "girişler saklanmaz");
    let ev = send(&mut m, &bus, PomodoroCommand::Start);
    assert!(matches!(
        detail(&ev),
        PomodoroDetail::Session { paused: false, .. }
    ));
    assert!(path.exists());
    m.shutdown();
    drop(m);

    let (mut m, ev) = start(path.clone(), &bus);
    assert!(matches!(
        detail(&ev),
        PomodoroDetail::Resume { expired: false, .. }
    ));
    // Cevapsız kapanış soruyu korur.
    m.shutdown();
    drop(m);
    let (mut m, ev) = start(path.clone(), &bus);
    assert!(matches!(detail(&ev), PomodoroDetail::Resume { .. }));
    let ev = send(&mut m, &bus, PomodoroCommand::DiscardSaved);
    assert!(matches!(detail(&ev), PomodoroDetail::Setup { .. }));
    assert!(!path.exists());
}

#[test]
fn ignores_meaningless_commands() {
    let bus = EventBus::new(Box::new(NoWake));
    let (mut m, _) = start(temp("noop"), &bus);
    assert!(send(&mut m, &bus, PomodoroCommand::Pause).is_empty());
    assert!(send(&mut m, &bus, PomodoroCommand::SetSound(true)).is_empty());
    assert!(m.settings.sound);
}

#[test]
fn view_carries_elapsed_time() {
    let mut e = Engine::default();
    let now = SystemTime::now();
    assert!(view(&e, now, Instant::now()).idle());
    e.command(PomodoroCommand::Preset(25), now);
    e.command(PomodoroCommand::Adjust(PomodoroField::Break, 1), now);
    e.command(PomodoroCommand::Start, now);
    let v = view(&e, now + Duration::from_secs(60), Instant::now());
    let p = v.progress.unwrap();
    assert_eq!(p.position, Duration::from_secs(60));
    assert_eq!(p.duration, Duration::from_secs(25 * 60));
    assert!(v.live && !v.idle());
}
