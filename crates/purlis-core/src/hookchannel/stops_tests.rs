// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stop goes on as its chat's own lines come** (#2226): through the channel a host opens, which
//! tells its home of each only once the board the home reads has moved.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_host::{Channel as _, Decide as _};

use super::tests::a_log_in;
use super::*;
use crate::decider::{ChatFacts, Decides, HomeHolds, Telling};
use crate::hookwire::permission::PermissionAsked;
use crate::hookwire::{Conversation, Hearing, Report};
use crate::reopen::{HandedFrom, Mode, Owed};
use crate::state::{Detail, Event, Move};
use crate::stops::Way;
use crate::stops::presses::{Press, Pressed, Whose};

const ASKER: u32 = 3;
const TASK: u32 = 7;
const LINK: u64 = 1;
const RUN: &str = "run-7";

/// What was done to the task's program.
#[derive(Default)]
struct Program {
    typed: Mutex<Vec<String>>,
    ended: AtomicBool,
}

impl purlis_host::Hands for Program {
    fn program_of(&self, number: u32) -> Option<String> {
        (number == TASK).then(|| RUN.to_owned())
    }

    fn types(&self, _program: &str, bytes: &[u8]) -> Result<(), String> {
        let typed = String::from_utf8_lossy(bytes).into_owned();
        self.typed.lock().unwrap().push(typed);
        Ok(())
    }

    fn ends(&self, _program: &str, _told: bool) -> Result<(), String> {
        self.ended.store(true, Ordering::SeqCst);
        Ok(())
    }
}

impl Program {
    fn typed(&self) -> Vec<String> {
        self.typed.lock().unwrap().clone()
    }

    fn has_ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
}

/// A project's channel and its home, told by its window of a task that runs here.
struct Stage {
    channel: HookChannel,
    hearing: Hearing,
    program: Arc<Program>,
    /// Whether a window takes the next line, which it never replies to.
    a_window_takes: Arc<AtomicBool>,
    _folders: (tempfile::TempDir, tempfile::TempDir),
}

impl Stage {
    fn new() -> Self {
        let folders = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = std::fs::canonicalize(folders.1.path()).unwrap();
        std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
        let a_window_takes: Arc<AtomicBool> = Arc::default();
        let takes = Arc::clone(&a_window_takes);
        let channel = HookChannels::keeping(a_log_in(folders.0.path()))
            .opened(
                "project",
                &root,
                Arc::new(move |_, _| takes.load(Ordering::SeqCst)),
            )
            .expect("it opens");
        let home = Decides::default().open("project", &root).expect("a home");
        let program = Arc::new(Program::default());
        home.given_hands(Arc::clone(&program) as Arc<dyn purlis_host::Hands>);
        channel.decides_with(home);
        let hearing = channel.relaying.hearing(Arc::clone(&channel.tokens));
        let stage = Self {
            channel,
            hearing,
            program,
            a_window_takes,
            _folders: folders,
        };
        stage.channel.bind(TASK, std::process::id());
        let opened = Move::Opened {
            reports_its_process: false,
            conversation: None,
            kept_from_the_window: false,
        };
        stage
            .channel
            .moved(TASK, serde_json::to_value(opened).unwrap());
        stage.channel.link_takes(LINK);
        stage.tells(Telling {
            whole: true,
            chats: vec![a_task()],
            ..Telling::default()
        });
        stage
    }

    fn tells(&self, telling: Telling) -> HomeHolds {
        let telling = serde_json::to_value(telling).unwrap();
        let holds = self.channel.home_told(LINK, telling).expect("taken");
        serde_json::from_value(holds).unwrap()
    }

    /// The task's harness says `event`, on the road every line of a chat comes by.
    fn says(&self, event: Event) {
        // Refused, as no window is there to take it: the host's board has heard it all the same.
        let _ = (self.hearing.each)(Report {
            chat: TASK,
            event,
            conversation: Conversation::Unknown,
            pid: None,
            agent: None,
            detail: Detail::default(),
        });
    }

    fn is_pressed(&self) {
        let press = Press {
            id: "one".to_owned(),
            chats: vec![Pressed {
                chat: TASK,
                id: a_task().id,
                program: RUN.to_owned(),
            }],
            way: Way::Report,
            whose: Whose::Person,
            home: None,
        };
        self.tells(Telling {
            presses: vec![press],
            ..Telling::default()
        });
    }

    /// The person asks for a last report, and the task is typed its line.
    fn is_asked_for_its_report(&self) {
        self.is_pressed();
        until("its line", || {
            let typed = self.program.typed();
            typed.contains(&crate::stops::sent_as(true))
        });
    }

    fn window_goes(&self) {
        self.channel.link_leaves(LINK);
        self.channel.no_window();
    }
}

/// A chat that chat 3 dispatched as a task and that owes its report.
fn a_task() -> ChatFacts {
    ChatFacts {
        chat: TASK,
        id: Some("20261229-100007-abcd".to_owned()),
        name: "check prod".to_owned(),
        harness: Some("claude".to_owned()),
        from: Some(HandedFrom {
            chat: ASKER,
            id: Some("20261229-100003-abcd".to_owned()),
            name: "chat 3".to_owned(),
            workspace: crate::active::Place::PlaneRoot,
            report: Owed::Due,
            mode: Mode::Task,
            depth: 1,
            root: None,
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        ..ChatFacts::default()
    }
}

/// Waits until `so`, for less than any clock of a stop's own that would bring it about.
fn until(what: &str, so: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(20);
    while !so() {
        assert!(Instant::now() < by, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn with_no_window_a_stop_goes_on_as_the_turn_it_waited_for_ends() {
    let stage = Stage::new();
    stage.says(Event::UserPromptSubmit);
    stage.says(Event::Stop);
    stage.is_asked_for_its_report();
    stage.window_goes();

    stage.says(Event::UserPromptSubmit);
    assert!(!stage.program.has_ended());
    stage.says(Event::Stop);

    until("its end", || stage.program.has_ended());
}

#[test]
fn a_stop_goes_on_as_a_turns_end_that_its_window_went_with_is_heard_here() {
    let stage = Stage::new();
    stage.says(Event::UserPromptSubmit);
    stage.says(Event::Stop);
    stage.is_asked_for_its_report();
    stage.says(Event::UserPromptSubmit);

    // Handed on to the window, which goes before it replies.
    stage.a_window_takes.store(true, Ordering::SeqCst);
    std::thread::scope(|scope| {
        let says = scope.spawn(|| stage.says(Event::Stop));
        while !says.is_finished() {
            stage.window_goes();
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    until("its end", || stage.program.has_ended());
}

#[test]
fn nothing_is_typed_under_a_permission_ask_that_waits_in_the_home() {
    let stage = Stage::new();
    stage.says(Event::UserPromptSubmit);
    let asked = PermissionAsked {
        chat: TASK,
        permission_request: crate::harness::hooked::Source::ClaudeCode,
        payload: serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "npm test"}}),
        ran_for_ms: None,
        speaker: Default::default(),
    };
    let held = stage.channel.holds.hold(asked);
    assert!(matches!(held, crate::hookwire::relay::HeldHere::Held(_)));

    stage.is_pressed();

    until("its end", || stage.program.has_ended());
    assert_eq!(stage.program.typed(), Vec::<String>::new());
}

/// A line typed only at an empty prompt (#10601) is told to the channel as any other of purlis's, so
/// a stop may still write its own there. It never does where a key of the person's may be.
#[test]
fn a_stop_asks_for_a_report_after_a_line_of_purlis_s_and_not_after_a_key_of_the_person_s() {
    for (whose, is_asked) in [
        (session::Whose::Purlis, true),
        (session::Whose::Person, false),
    ] {
        let stage = Stage::new();
        stage.says(Event::UserPromptSubmit);
        stage.says(Event::Stop);
        stage.channel.typed(TASK, Some(whose), b"a line\r");

        stage.is_pressed();

        if is_asked {
            until("its line", || {
                let typed = stage.program.typed();
                typed.contains(&crate::stops::sent_as(true))
            });
        } else {
            until("its end", || stage.program.has_ended());
            assert_eq!(stage.program.typed(), Vec::<String>::new());
        }
    }
}
