// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The asks of a home with no window, each heard and answered with no socket: the same through a
//! real host is `purlis_serve_holds_a_permission_ask_with_no_window`, in `purlis-cli`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::decider::{Home, Telling};
use crate::harness::model::Choice;
use crate::hookwire::permission::{Left, Waiting};
use purlis_session_protocol::auth::Scope;

const CHAT: u32 = 3;

/// A chat the window told the home of, whose every value the masks know.
fn known(chat: u32) -> ChatFacts {
    ChatFacts {
        chat,
        name: "ship it".to_owned(),
        harness: Some("claude-code".to_owned()),
        masks_know: true,
        ..ChatFacts::default()
    }
}

/// The asks of a home at `root` that was told of `chats`, and how often it said they moved.
fn a_home(root: &Path, chats: Vec<ChatFacts>) -> (Arc<HomeAsks>, Arc<AtomicUsize>) {
    let home = Home::of(root);
    home.keep(Telling {
        whole: true,
        chats,
        ..Telling::default()
    });
    let decider: TheDecider = Arc::default();
    let given: Arc<dyn purlis_host::Decider> = Arc::new(home);
    assert!(decider.set(given).is_ok());
    let log = EventLog::opening(|| Err(std::io::Error::other("a test keeps none")));
    let asks = HomeAsks::new(root, log, KeptBoard::default(), decider);
    let moves = Arc::new(AtomicUsize::new(0));
    asks.moved_tells({
        let moves = Arc::clone(&moves);
        Arc::new(move || {
            moves.fetch_add(1, Ordering::SeqCst);
        })
    });
    (asks, moves)
}

fn asks_to_run(chat: u32, command: &str) -> PermissionAsked {
    PermissionAsked {
        chat,
        permission_request: Source::ClaudeCode,
        payload: serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}}),
        ran_for_ms: None,
        speaker: Default::default(),
    }
}

fn held(asks: &HomeAsks, chat: u32, command: &str) -> Waiting {
    match asks.hold(asks_to_run(chat, command)) {
        HeldHere::Held(waiting) => waiting,
        HeldHere::NotItsChat => panic!("the chat is the home's"),
        HeldHere::LeftToItsPane => panic!("the ask is held"),
    }
}

/// The host's word that the one ask held was answered `answer` by a client of `scope`.
fn to_carry(asks: &HomeAsks, answer: &str, scope: Scope) -> AnswerToCarry {
    let shown = asks.shown();
    AnswerToCarry {
        question: 0,
        project: "P".to_owned(),
        chat: shown[0].chat,
        ask: shown[0].ask.clone(),
        digest: String::new(),
        answer: answer.to_owned(),
        by: scope.word().to_owned(),
    }
}

fn chosen(waiting: &Waiting) -> Option<String> {
    waiting.answered.try_recv().ok().map(|one: Choice| one.id)
}

#[test]
fn a_chats_ask_is_shown_and_the_answer_reaches_its_hook() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);

    let waiting = held(&asks, CHAT, "npm test");

    assert_eq!(moves.load(Ordering::SeqCst), 1);
    let shown = asks.shown();
    assert_eq!(shown[0].chat, CHAT);
    assert_eq!(shown[0].says, "Run a command: npm test");
    assert_eq!(shown[0].chain, ["ship it"]);
    let outcome = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert_eq!(outcome, AskOutcome::Done {});
    assert_eq!(chosen(&waiting).as_deref(), Some("allow"));
    assert!(asks.shown().is_empty());
}

#[test]
fn a_second_answer_does_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    let first = to_carry(&asks, "deny", Scope::Approval);
    let second = to_carry(&asks, "allow", Scope::LocalUi);

    assert_eq!(asks.answer(&first), AskOutcome::Done {});
    let outcome = asks.answer(&second);

    assert_eq!(
        outcome.class(),
        purlis_session_protocol::asks::OutcomeClass::NothingDone,
        "{outcome:?}"
    );
    assert_eq!(chosen(&waiting).as_deref(), Some("deny"));
}

#[test]
fn a_chat_the_home_was_not_told_of_is_not_its_to_hold() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    assert!(matches!(
        asks.hold(asks_to_run(CHAT + 1, "npm test")),
        HeldHere::NotItsChat
    ));
}

#[test]
fn a_hook_that_names_another_harness_than_its_chats_is_left_to_its_pane() {
    let root = tempfile::tempdir().unwrap();
    let codex = ChatFacts {
        harness: Some("codex".to_owned()),
        ..known(CHAT)
    };
    let shell = ChatFacts {
        harness: None,
        ..known(CHAT + 1)
    };
    let (asks, _) = a_home(root.path(), vec![codex, shell]);
    for chat in [CHAT, CHAT + 1] {
        assert!(matches!(
            asks.hold(asks_to_run(chat, "npm test")),
            HeldHere::LeftToItsPane
        ));
    }
    assert!(asks.shown().is_empty());
}

#[test]
fn a_value_the_home_read_is_masked_for_every_client() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let value = "wren-harbor-quilt-58213";
    crate::secrets::seen::remember(value);

    let _waiting = held(&asks, CHAT, &format!("deploy --with {value}"));

    let said = serde_json::to_string(&asks.shown()).unwrap();
    assert!(!said.contains(value), "{said}");
    assert!(said.contains("deploy --with"), "{said}");
}

#[test]
fn a_chat_whose_values_the_masks_may_not_know_shows_a_mask_and_is_allowed_in_a_window_alone() {
    let root = tempfile::tempdir().unwrap();
    let unknown = ChatFacts {
        masks_know: false,
        ..known(CHAT)
    };
    let (asks, _) = a_home(root.path(), vec![unknown]);
    let waiting = held(&asks, CHAT, "deploy --with a-value-nobody-told");

    assert_eq!(asks.shown()[0].says, crate::secrets::forphone::MASK);
    let allowed = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert!(matches!(allowed, AskOutcome::Refused { .. }), "{allowed:?}");
    assert_eq!(chosen(&waiting), None);
    let denied = asks.answer(&to_carry(&asks, "deny", Scope::Approval));
    assert_eq!(denied, AskOutcome::Done {});
    assert_eq!(chosen(&waiting).as_deref(), Some("deny"));
}

#[test]
fn a_client_that_answers_no_ask_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");

    for scope in [Scope::Terminal, Scope::FleetMcp, Scope::Editor] {
        let outcome = asks.answer(&to_carry(&asks, "allow", scope));
        assert!(matches!(outcome, AskOutcome::Refused { .. }), "{outcome:?}");
    }
    assert_eq!(chosen(&waiting), None);
}

#[test]
fn an_ended_chats_ask_takes_no_answer() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT), known(CHAT + 1)]);
    let waiting = held(&asks, CHAT, "npm test");
    let answer = to_carry(&asks, "allow", Scope::Approval);
    let _another = held(&asks, CHAT + 1, "npm run lint");

    asks.chat_ended(CHAT);

    assert_eq!(moves.load(Ordering::SeqCst), 3);
    assert_eq!(asks.answer(&answer), AskOutcome::Gone {});
    assert_eq!(chosen(&waiting), None);
    let left = asks.shown();
    assert_eq!((left.len(), left[0].chat), (1, CHAT + 1));
}

#[test]
fn an_ask_that_timed_out_is_answered_on_its_chats_same_request() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    (waiting.left)(Left::TimedOut);
    assert!(asks.shown()[0].timed_out.is_some());

    let outcome = asks.answer(&to_carry(&asks, "allow", Scope::Approval));

    assert_eq!(outcome, AskOutcome::KeptForTheRetry {});
    let again = held(&asks, CHAT, "npm test");
    assert_eq!(chosen(&again).as_deref(), Some("allow"));
    let third = held(&asks, CHAT, "npm test");
    assert_eq!(chosen(&third), None, "it is spent once");
}

#[test]
fn a_hook_that_went_away_takes_its_ask_with_it() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    let answer = to_carry(&asks, "allow", Scope::Approval);

    (waiting.left)(Left::Closed);

    assert!(asks.shown().is_empty());
    assert_eq!(asks.answer(&answer), AskOutcome::Gone {});
}
