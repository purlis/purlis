// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::time::Instant;

use purlis_core::harness::hooked::HookAsks;
use purlis_session_protocol::asks::{AskAnswered, AskDigest};

use super::*;

/// A window that shows the asks it is given.
struct Shows(Vec<AskShown>);

impl AsksHere for Shows {
    fn shown(&self) -> Option<Vec<AskShown>> {
        Some(self.0.clone())
    }

    fn carry(&self, _answer: &AnswerToCarry) -> AskOutcome {
        AskOutcome::Done {}
    }
}

/// A host that answers each command with the next of its answers, and keeps what it was sent.
#[derive(Clone)]
struct Scripted {
    holds_asks: bool,
    answers: Arc<Mutex<VecDeque<Result<Answer, session::Refusal>>>>,
    sent: Arc<Mutex<Vec<Command>>>,
}

impl Scripted {
    fn new(answers: Vec<Result<Answer, session::Refusal>>) -> Self {
        Self {
            holds_asks: true,
            answers: Arc::new(Mutex::new(answers.into())),
            sent: Arc::default(),
        }
    }

    fn sent(&self) -> Vec<Command> {
        self.sent.lock().unwrap().clone()
    }
}

impl Host for Scripted {
    fn project(&self) -> &str {
        "P"
    }

    fn holds_asks(&self) -> bool {
        self.holds_asks
    }

    fn call(&self, command: Command, _within: Duration) -> Result<Answer, session::Refusal> {
        self.sent.lock().unwrap().push(command);
        self.answers.lock().unwrap().pop_front().expect("an answer")
    }
}

fn an_ask() -> AskShown {
    AskShown {
        ask: "A".into(),
        chat: 3,
        chain: Vec::new(),
        says: "Run a command: ls".into(),
        choices: Vec::new(),
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

fn held() -> Result<Answer, session::Refusal> {
    Ok(Answer::AsksHeld(AsksNowHeld {
        store: "S".into(),
        asks: vec![AskDigest {
            ask: "A".into(),
            digest: "D".into(),
        }],
    }))
}

fn came_to(outcome: AskOutcome) -> Result<Answer, session::Refusal> {
    Ok(Answer::AskAnswered(Box::new(AskAnswered::from(outcome))))
}

fn refused(code: &str) -> Result<Answer, session::Refusal> {
    Err(session::Refusal {
        code: code.into(),
        why: "no".into(),
        data: None,
    })
}

fn showing(asks: Vec<AskShown>) -> AsksInTheHost {
    let in_the_host = AsksInTheHost::default();
    in_the_host.kept_by(Arc::new(Shows(asks)));
    in_the_host
}

#[test]
fn the_windows_answer_goes_through_the_host_with_the_digest_the_host_gave() {
    let host = Scripted::new(vec![held(), came_to(AskOutcome::Done {})]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host.clone()), 3, "A", "allow");

    assert_eq!(answered, Some(Ok(())));
    let sent = host.sent();
    let Command::Answer {
        chat,
        ask,
        answer,
        once: Some(once),
    } = &sent[1]
    else {
        panic!("{sent:?}")
    };
    assert_eq!(
        (chat.as_str(), ask.as_str(), answer.as_str()),
        ("3", "A", "allow")
    );
    assert_eq!((once.store.as_str(), once.digest.as_str()), ("S", "D"));
}

#[test]
fn an_answer_that_came_second_says_who_answered_first() {
    let host = Scripted::new(vec![
        held(),
        came_to(AskOutcome::AnsweredElsewhere {
            by: "approval".into(),
        }),
    ]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host), 3, "A", "allow");

    assert_eq!(
        answered,
        Some(Err(
            "This ask was answered first from a terminal, so your answer was not used.".to_owned()
        ))
    );
}

#[test]
fn the_window_answers_its_chats_ask_itself_where_no_host_holds_it() {
    let asks = || showing(vec![an_ask()]);
    let older = Scripted {
        holds_asks: false,
        ..Scripted::new(Vec::new())
    };
    assert_eq!(asks().answer(|| Some(older), 3, "A", "allow"), None);
    assert_eq!(asks().answer(|| None::<Scripted>, 3, "A", "allow"), None);
    let too_many = Scripted::new(vec![refused(session::TOO_LARGE)]);
    assert_eq!(asks().answer(|| Some(too_many), 3, "A", "allow"), None);
    let another = Scripted::new(vec![held()]);
    assert_eq!(asks().answer(|| Some(another), 3, "B", "allow"), None);
}

#[test]
fn an_answer_the_host_never_spoke_of_again_is_never_given_a_second_way() {
    let host = Scripted::new(vec![held(), refused("")]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host), 3, "A", "allow");

    assert_eq!(answered, Some(Err(NOT_KNOWN.to_owned())));
}

#[test]
fn a_project_with_no_ask_and_none_given_before_asks_nothing_of_the_host() {
    let asks = showing(Vec::new());
    assert!(
        asks.give(|| -> Option<Scripted> { panic!("the host was reached") })
            .is_none()
    );
}

fn raised(payload: serde_json::Value) -> Vec<AskShown> {
    let hooks = HookAsks::new(Arc::new(purlis_core::harness::asks::Asks::new()));
    let now = Instant::now();
    hooks
        .raise(
            "3",
            purlis_core::harness::hooked::Source::ClaudeCode,
            &payload,
            now,
        )
        .expect("held");
    shown(&hooks, now)
}

fn bash(command: &str) -> serde_json::Value {
    serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": command},
    })
}

fn allows_outside_the_window(ask: &AskShown) -> bool {
    ask.choices
        .iter()
        .any(|choice| choice.allows && !choice.in_the_window)
}

#[test]
fn a_command_shown_whole_may_be_allowed_by_another_client() {
    let asks = raised(bash("ls -la"));

    assert_eq!(asks[0].chat, 3);
    assert_eq!(asks[0].says, "Run a command: ls -la");
    assert!(allows_outside_the_window(&asks[0]), "{:?}", asks[0]);
}

#[test]
fn what_is_not_shown_whole_is_allowed_in_the_window_alone_and_denied_anywhere() {
    for payload in [
        bash("ls\nrm -rf x"),
        bash(&format!("echo {}", "x".repeat(400))),
        bash("echo a\u{200B}b"),
        serde_json::json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "Write",
            "tool_input": {"file_path": "/w/a.txt", "content": "a"},
        }),
    ] {
        let asks = raised(payload);
        assert!(!allows_outside_the_window(&asks[0]), "{:?}", asks[0]);
        assert!(
            asks[0]
                .choices
                .iter()
                .any(|choice| !choice.allows && !choice.in_the_window),
            "{:?}",
            asks[0]
        );
    }
}

#[test]
fn an_ask_given_again_later_is_the_same_ask() {
    let hooks = HookAsks::new(Arc::new(purlis_core::harness::asks::Asks::new()));
    let now = Instant::now();
    hooks
        .raise(
            "3",
            purlis_core::harness::hooked::Source::ClaudeCode,
            &bash("ls"),
            now,
        )
        .expect("held");

    assert_eq!(
        shown(&hooks, now),
        shown(&hooks, now + Duration::from_secs(2))
    );
}

#[test]
fn only_a_scope_that_answers_asks_is_an_answerer() {
    assert!(answerer("local-ui").is_some());
    assert!(answerer("approval").is_some());
    for other in ["terminal", "fleet-mcp", "remote-link", "editor", "a phone"] {
        assert!(answerer(other).is_none(), "{other}");
    }
}
