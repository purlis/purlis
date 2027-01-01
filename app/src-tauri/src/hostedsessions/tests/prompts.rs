// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which session host this window asks whether a chat's prompt is empty** (#10601): its own, of a
//! version that can say.

use purlis_session_protocol::session::PromptHolds;
use purlis_session_protocol::version::{Speaks, Version};

use super::*;
use crate::host::IfEmpty;

/// A host that says what a chat's prompt holds as the test sets it, and keeps what it was asked.
#[derive(Clone)]
struct Says {
    host: Hosting,
    /// What it says, or none: its answer is lost.
    holds: Option<PromptHolds>,
    /// Whether it never answers.
    is_silent: bool,
    asked: Arc<Mutex<Vec<Command>>>,
}

impl Says {
    fn new(holds: Option<PromptHolds>) -> Says {
        Says {
            host: Hosting::running_with(
                crate::sessionhost::Composes::as_the_tests_ship(),
                StandIns::default(),
            ),
            holds,
            is_silent: false,
            asked: Arc::default(),
        }
    }
}

impl session::Host for Says {
    async fn call(
        &self,
        command: Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let is_a_question = matches!(command, Command::PromptOf { .. });
        if !is_a_question && !matches!(command, Command::TypeIfEmpty { .. }) {
            return self.host.call(command, peer).await;
        }
        self.asked.lock().unwrap().push(command);
        if self.is_silent {
            std::future::pending::<()>().await;
        }
        let holds = self.holds.ok_or_else(|| session::Refusal {
            code: session::NOT_ANSWERED.into(),
            why: "said by the link".into(),
            data: None,
        })?;
        Ok(if is_a_question {
            Answer::Prompt { holds }
        } else {
            Answer::TypedIfEmpty {
                typed: holds == PromptHolds::Nothing,
            }
        })
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.host.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.host.subscribe(since, peer).await
    }
}

/// What a window of `host`, of `version`, says with `says` of a chat it started there.
fn of_a_chat_on<T>(
    host: Says,
    version: Version,
    says: impl FnOnce(&HostedSessions, u32) -> T,
) -> T {
    let runtime = a_runtime();
    let connection = in_memory_through(
        host,
        Speaks::new([version]),
        |link| link,
        None,
        runtime.handle(),
    );
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let chat = sessions
        .open(None, &a_shell("read line"), &|_| {})
        .expect("it starts");
    says(&sessions, chat)
}

/// What a window makes of a host of `version` that says `holds`: whether a chat's prompt is empty,
/// what a line typed only there comes to, and how often the host was asked.
fn asked_of(
    version: Version,
    holds: Option<PromptHolds>,
) -> (bool, Result<IfEmpty, String>, usize) {
    let host = Says::new(holds);
    let asked = Arc::clone(&host.asked);
    let (is_empty, typed) = of_a_chat_on(host, version, |sessions, chat| {
        (
            sessions.prompt_is_empty(chat),
            sessions.input_if_empty(chat, b"a line\r", true),
        )
    });
    let times = asked.lock().unwrap().len();
    (is_empty, typed, times)
}

#[test]
fn this_windows_own_host_is_asked_whether_a_prompt_is_empty() {
    let knows = session::KNOWS_PROMPTS;
    assert_eq!(
        asked_of(knows, Some(PromptHolds::Nothing)),
        (true, Ok(IfEmpty::Typed), 2)
    );
    for holds in [PromptHolds::Something, PromptHolds::NotKnown] {
        assert_eq!(
            asked_of(knows, Some(holds)),
            (false, Ok(IfEmpty::NotTyped), 2),
            "{holds:?}"
        );
    }
}

/// The line may have been typed, so it is not said to have been kept out.
#[test]
fn an_answer_that_was_lost_says_neither_that_a_prompt_is_empty_nor_that_a_line_was_kept_out() {
    let (is_empty, typed, times) = asked_of(session::KNOWS_PROMPTS, None);

    assert!(!is_empty);
    assert!(typed.is_err(), "{typed:?}");
    assert_eq!(times, 2);
}

/// The phone is answered within 30 seconds, and the prompt is asked of more than once in them.
#[test]
fn a_host_that_does_not_answer_is_waited_for_a_few_seconds_and_says_nothing_of_the_prompt() {
    let host = Says {
        is_silent: true,
        ..Says::new(Some(PromptHolds::Nothing))
    };
    let asked = Arc::clone(&host.asked);

    let (is_empty, took) = of_a_chat_on(host, session::KNOWS_PROMPTS, |sessions, chat| {
        let began = std::time::Instant::now();
        (sessions.prompt_is_empty(chat), began.elapsed())
    });

    assert!(!is_empty);
    assert_eq!(asked.lock().unwrap().len(), 1, "it was asked");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn a_host_older_than_the_question_is_not_asked() {
    let older = Version {
        minor: session::KNOWS_PROMPTS.minor - 1,
        ..session::KNOWS_PROMPTS
    };
    assert_eq!(
        asked_of(older, Some(PromptHolds::Nothing)),
        (false, Ok(IfEmpty::CannotAsk), 0)
    );
}

/// A runner would refuse both, and a refusal reads as a line that may have been typed.
#[test]
fn a_runner_is_not_asked() {
    let (sessions, _confines, _runs, _dir, _runtime) = on_a_runner();
    let chat = sessions
        .open(None, &a_shell("read line"), &|_| {})
        .expect("it starts on the runner");

    assert!(!sessions.prompt_is_empty(chat));
    assert_eq!(
        sessions.input_if_empty(chat, b"a line\r", true),
        Ok(IfEmpty::CannotAsk)
    );
}

/// The host and its hook channel here are the ones the app starts; only the chats' programs are
/// stand-ins.
#[cfg(unix)]
#[test]
fn a_window_that_came_back_is_told_by_its_host_what_a_prompt_holds() {
    use purlis_session_protocol::session::Whose;
    let log = purlis_core::hookchannel::EventLog::opening(|| {
        Err(std::io::Error::other("a test keeps no event log"))
    });
    let runs = StandIns::default();
    let host = Comeback {
        hosting: Hosting::hearing_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
            crate::sessionhost::hook_channels(&log),
        ),
        runs,
        ..Comeback::new()
    };
    std::fs::create_dir_all(host.root.join(".purlis").join("app")).unwrap();
    let starts = |window: &AWindow, number| {
        let claude_code = Opening {
            harness: Some(purlis_core::harness::Harness::ClaudeCode),
            ..a_shell("read line")
        };
        window
            .sessions
            .open(Some(number), &claude_code, &|_| {})
            .expect("it starts");
        host.runs.last()
    };
    let (untouched, half_written) = (3, 4);
    let first = host.window();
    let at_an_empty_prompt = starts(&first, untouched);
    let with_words = starts(&first, half_written);
    first
        .sessions
        .input_of(half_written, Whose::Person, b"half a thought")
        .expect("typed");
    first.crashes();

    let back = host.window();
    for chat in [untouched, half_written] {
        assert!(back.sessions.left_running(chat));
        back.sessions
            .reattach(chat, &|_| {})
            .expect("it is reattached");
    }

    assert!(back.sessions.prompt_is_empty(untouched));
    assert!(!back.sessions.prompt_is_empty(half_written));
    // The window did not see the keys typed before, so it knows of neither prompt.
    assert_eq!(
        back.sessions.input_if_empty(untouched, b"a line\r", false),
        Ok(IfEmpty::Typed)
    );
    assert_eq!(at_an_empty_prompt.seen().typed, b"a line\r");
    for known_empty in [false, true] {
        assert_eq!(
            back.sessions
                .input_if_empty(half_written, b"a line\r", known_empty),
            Ok(IfEmpty::NotTyped),
            "{known_empty}"
        );
    }
    assert_eq!(with_words.seen().typed, b"half a thought");
}
