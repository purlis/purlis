// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The asks of a home with no window, each heard and answered with no socket: the same through a
//! real host is `purlis_serve_holds_a_permission_ask_with_no_window`, in `purlis-cli`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::decider::word::Said;
use crate::decider::{Home, Telling};
use crate::harness::model::Choice;
use crate::hookwire::permission::{Left, Waiting};
use crate::hookwire::{Ask, VaultValueReadAsk};
use crate::secrets::seen::given::Masks;
use purlis_session_protocol::auth::Scope;

const CHAT: u32 = 3;
/// The link of the window that tells the home its chats.
const WINDOW: u64 = 1;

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

/// A home at `root` in a process that is purlis's app, told of nothing yet.
fn the_apps_home(root: &Path) -> Home {
    Home::of_the_app(root, Arc::default())
}

/// The window on `link`, which told `home` its chats, gives it all it masks, and says so: its last
/// word, where it is about to go.
fn gives_all_it_masks(home: &Home, link: u64, last: bool) {
    let list = Masks::default().as_a_list(None);
    for part in &list.parts {
        home.takes_masks(link, part).expect("it takes masks");
    }
    let holds = home.keep(link, Telling::default()).expect("it is there");
    let said = Said {
        list: list.name,
        ended: holds.lines_ended.expect("it takes masks"),
        last,
    };
    let word = Telling {
        word: Some(said),
        ..Telling::default()
    };
    home.keep(link, word).expect("it is taken");
}

/// The asks of a home at `root` that was told of `chats`, and how often it said they moved.
fn a_home(root: &Path, chats: Vec<ChatFacts>) -> (Arc<HomeAsks>, Arc<AtomicUsize>) {
    let home = the_apps_home(root);
    has_only(&home, chats);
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
fn a_second_answer_does_nothing_and_hears_who_answered_first() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    let first = to_carry(&asks, "deny", Scope::Approval);
    let second = to_carry(&asks, "allow", Scope::LocalUi);

    assert_eq!(asks.answer(&first), AskOutcome::Done {});
    let outcome = asks.answer(&second);

    let by = "approval".to_owned();
    assert_eq!(outcome, AskOutcome::AnsweredElsewhere { by });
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

#[test]
fn a_value_only_a_chat_told_is_masked_for_every_client() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let value = "told-by-a-chat-of-the-home-7Qx";
    let teller = crate::secrets::seen::Teller::default();
    assert_eq!(teller.tell(value), Ok(()));

    let _waiting = held(&asks, CHAT, &format!("deploy --with {value}"));

    let said = serde_json::to_string(&asks.shown()).unwrap();
    assert!(!said.contains(value), "{said}");
    assert!(said.contains("deploy --with"), "{said}");
}

fn a_task_of(chat: u32) -> crate::reopen::HandedFrom {
    crate::reopen::HandedFrom {
        chat,
        id: None,
        name: String::new(),
        workspace: crate::active::Place::PlaneRoot,
        report: crate::reopen::Owed::Due,
        mode: crate::reopen::Mode::Task,
        depth: 1,
        root: None,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    }
}

#[test]
fn a_chat_in_the_chain_is_named_by_its_number_where_the_masks_may_not_know_its_values() {
    let root = tempfile::tempdir().unwrap();
    let asker = ChatFacts {
        name: "plan the release".to_owned(),
        masks_know: false,
        ..known(CHAT + 1)
    };
    let tasked = ChatFacts {
        from: Some(a_task_of(CHAT + 1)),
        ..known(CHAT)
    };
    let (asks, _) = a_home(root.path(), vec![asker, tasked]);
    let _one = held(&asks, CHAT, "npm test");
    let _other = held(&asks, CHAT + 1, "npm test");

    let shown = asks.shown();

    assert_eq!(shown[0].chain, ["chat 4", "ship it"]);
    assert_eq!(shown[1].chain, ["chat 4"]);
}

/// The ask of `command` timed out in the home, with no window.
fn lapsed(asks: &HomeAsks, command: &str) {
    let waiting = held(asks, CHAT, command);
    (waiting.left)(Left::TimedOut);
}

#[test]
fn an_answer_kept_here_goes_once_a_window_took_the_same_request() {
    for kept in ["deny", "allow"] {
        let root = tempfile::tempdir().unwrap();
        let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
        lapsed(&asks, "npm test");
        let outcome = asks.answer(&to_carry(&asks, kept, Scope::Approval));
        assert_eq!(outcome, AskOutcome::KeptForTheRetry {});

        asks.a_window_took(&asks_to_run(CHAT, "npm test"));

        let again = held(&asks, CHAT, "npm test");
        assert_eq!(chosen(&again), None, "the person is asked again: {kept}");
        assert_eq!(asks.shown().len(), 1);
    }
}

#[test]
fn an_ask_that_timed_out_here_goes_once_a_window_took_the_same_request() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);
    lapsed(&asks, "npm test");
    let answer = to_carry(&asks, "allow", Scope::Approval);
    lapsed(&asks, "npm run lint");
    let before = moves.load(Ordering::SeqCst);

    asks.a_window_took(&asks_to_run(CHAT, "npm test"));

    let left = asks.shown();
    assert_eq!(left.len(), 1, "another request's stays");
    assert_eq!(left[0].says, "Run a command: npm run lint");
    assert_eq!(moves.load(Ordering::SeqCst), before + 1);
    assert_eq!(asks.answer(&answer), AskOutcome::Gone {});
    let before = moves.load(Ordering::SeqCst);
    asks.a_window_took(&asks_to_run(CHAT, "npm run build"));
    assert_eq!(moves.load(Ordering::SeqCst), before, "nothing moved");
}

const CONVERSATION: &str = "11111111-2222-4333-8444-555555555555";

/// The run chat [`CHAT`] adopted.
fn its_run() -> crate::hookwire::Speaker {
    crate::hookwire::Speaker {
        pid: Some(4242),
        conversation: crate::hookwire::Conversation::Named(CONVERSATION.to_owned()),
    }
}

fn a_report(event: crate::state::Event) -> crate::hookwire::Report {
    crate::hookwire::Report {
        chat: CHAT,
        event,
        conversation: its_run().conversation,
        pid: its_run().pid,
        agent: None,
        detail: crate::state::Detail::default(),
    }
}

/// A board with chat [`CHAT`] in a turn.
fn a_board_with_a_turn() -> KeptBoard {
    let board = KeptBoard::default();
    {
        let mut on = board.board();
        let claude = Some(crate::harness::Harness::ClaudeCode);
        on.opened(CHAT, claude, Some(CONVERSATION.to_owned()));
        on.reported(&a_report(crate::state::Event::UserPromptSubmit));
    }
    board
}

/// The window that holds the project told `home` that `chats` are every chat it has, and gave it all
/// it masks.
fn has_only(home: &Home, chats: Vec<ChatFacts>) {
    home.held_by(WINDOW);
    home.keep(
        WINDOW,
        Telling {
            whole: true,
            chats,
            ..Telling::default()
        },
    )
    .expect("it is taken");
    gives_all_it_masks(home, WINDOW, false);
}

fn the_asks_of(root: &Path, home: &Arc<Home>, board: KeptBoard) -> Arc<HomeAsks> {
    let decider: TheDecider = Arc::default();
    let given: Arc<dyn purlis_host::Decider> = Arc::clone(home) as _;
    assert!(decider.set(given).is_ok());
    let log = EventLog::opening(|| Err(std::io::Error::other("a test keeps none")));
    HomeAsks::new(root, log, board, decider)
}

#[test]
fn a_chat_left_out_of_a_telling_as_it_asks_loses_that_ask_alone_and_waits_in_its_pane() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    has_only(&home, vec![known(CHAT)]);
    let board = a_board_with_a_turn();
    let asks = the_asks_of(root.path(), &home, board.clone());
    let first = held(&asks, CHAT, "npm test");
    // The window tells its chats without this one just as the next ask is raised.
    asks.moved_tells({
        let home = Arc::clone(&home);
        Arc::new(move || has_only(&home, Vec::new()))
    });

    let second = asks.hold(PermissionAsked {
        speaker: its_run(),
        ..asks_to_run(CHAT, "npm run lint")
    });

    assert!(matches!(second, HeldHere::LeftToItsPane));
    has_only(&home, vec![known(CHAT)]);
    let left = asks.shown();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].says, "Run a command: npm test");
    assert!(board.board().waits_in_its_terminal(CHAT));
    let outcome = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert_eq!(outcome, AskOutcome::Done {});
    assert_eq!(chosen(&first).as_deref(), Some("allow"));
}

#[test]
fn an_answer_moves_the_board_past_its_prompt_and_an_ask_past_the_most_waits_in_the_pane() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    has_only(&home, vec![known(CHAT)]);
    let board = a_board_with_a_turn();
    let asks = the_asks_of(root.path(), &home, board.clone());
    let first = held(&asks, CHAT, "npm test");
    board
        .board()
        .reported(&a_report(crate::state::Event::Notification));
    assert!(board.board().waits_on_its_prompt(CHAT));

    asks.answer(&to_carry(&asks, "allow", Scope::Approval));

    assert_eq!(chosen(&first).as_deref(), Some("allow"));
    assert!(!board.board().waits_on_its_prompt(CHAT));

    let most = crate::harness::hooked::MOST_OPEN_ASKS;
    let _open: Vec<Waiting> = (0..most)
        .map(|nth| held(&asks, CHAT, &format!("echo {nth}")))
        .collect();
    assert!(!board.board().waits_in_its_terminal(CHAT));
    let one_more = asks.hold(PermissionAsked {
        speaker: its_run(),
        ..asks_to_run(CHAT, "echo one more")
    });
    assert!(matches!(one_more, HeldHere::LeftToItsPane));
    assert_eq!(asks.shown().len(), most);
    assert!(board.board().waits_in_its_terminal(CHAT));
}

#[test]
fn a_phones_answer_reaches_the_chats_hook_and_the_next_client_hears_a_phone_gave_it() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    let by_a_phone = AnswerToCarry {
        by: "phone:01JB2Z3V5K7M9P1R3T5W7Y9A2A".to_owned(),
        ..to_carry(&asks, "deny", Scope::Phone)
    };
    let after = to_carry(&asks, "allow", Scope::Approval);

    assert_eq!(asks.answer(&by_a_phone), AskOutcome::Done {});

    assert_eq!(chosen(&waiting).as_deref(), Some("deny"));
    let by = "phone".to_owned();
    assert_eq!(asks.answer(&after), AskOutcome::AnsweredElsewhere { by });
}

#[test]
fn what_the_home_is_told_moves_the_asks_only_where_it_holds_one() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);
    asks.may_have_moved();
    assert_eq!(moves.load(Ordering::SeqCst), 0, "it holds none");

    let waiting = held(&asks, CHAT, "npm test");
    asks.may_have_moved();
    assert_eq!(moves.load(Ordering::SeqCst), 2, "raised, then told");
    (waiting.left)(Left::TimedOut);
    asks.may_have_moved();
    assert_eq!(moves.load(Ordering::SeqCst), 4, "one that lapsed is shown");
}

#[test]
fn a_channel_that_stops_lets_every_hook_go_with_no_option() {
    let root = tempfile::tempdir().unwrap();
    let (asks, _) = a_home(root.path(), vec![known(CHAT), known(CHAT + 1)]);
    let waiting = [held(&asks, CHAT, "npm test"), held(&asks, CHAT + 1, "ls")];

    asks.let_go();

    for one in waiting {
        assert!(matches!(
            one.answered.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }
    assert!(asks.shown().is_empty());
}

#[test]
fn a_chat_told_by_a_window_that_went_keeps_its_asks_and_shows_a_mask_until_the_next_one_tells() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    home.held_by(WINDOW);
    has_only(&home, vec![known(CHAT)]);
    let asks = the_asks_of(root.path(), &home, KeptBoard::default());
    let first = held(&asks, CHAT, "npm test");
    let says =
        |asks: &HomeAsks| -> Vec<String> { asks.shown().into_iter().map(|one| one.says).collect() };
    assert_eq!(says(&asks), ["Run a command: npm test"]);

    home.held_by(WINDOW + 1);
    home.let_go_by(WINDOW);

    let mask = crate::secrets::forphone::MASK;
    assert_eq!(says(&asks), [mask]);
    assert_eq!(asks.shown()[0].chain, ["chat 3"]);
    let allowed = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert!(matches!(allowed, AskOutcome::Refused { .. }), "{allowed:?}");
    let _second = held(&asks, CHAT, "npm run lint");
    assert_eq!(says(&asks), [mask, mask], "it is the home's to hold still");

    let every = Telling {
        whole: true,
        chats: vec![known(CHAT)],
        ..Telling::default()
    };
    home.keep(WINDOW + 1, every).expect("it is taken");
    assert_eq!(says(&asks), [mask, mask], "it has not said that is all");
    gives_all_it_masks(&home, WINDOW + 1, false);
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
    let outcome = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert_eq!(outcome, AskOutcome::Done {});
    assert_eq!(chosen(&first).as_deref(), Some("allow"));
}

#[test]
fn what_changes_the_homes_facts_has_its_asks_read_again() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);
    let _waiting = held(&asks, CHAT, "npm test");
    let before = moves.load(Ordering::SeqCst);

    assert!(asks.telling(|home| home.held_by(WINDOW)).is_some());
    assert!(asks.telling(|home| home.let_go_by(WINDOW)).is_some());

    assert_eq!(moves.load(Ordering::SeqCst), before + 2);
}

/// The one ask of [`CHAT`] in the home of `asks` is a mask, and a client's Allow of it is refused
/// and never reaches `waiting`.
fn is_a_mask_nobody_allows_elsewhere(asks: &HomeAsks, waiting: &Waiting) {
    assert_eq!(asks.shown()[0].says, crate::secrets::forphone::MASK);
    let allowed = asks.answer(&to_carry(asks, "allow", Scope::Approval));
    assert!(matches!(allowed, AskOutcome::Refused { .. }), "{allowed:?}");
    assert_eq!(chosen(waiting), None);
}

/// A home whose window closed in good order as [`CHAT`]'s ask of `npm test` waits in it, shown whole.
fn a_home_left_alone(root: &Path) -> (Arc<Home>, Arc<HomeAsks>, Waiting) {
    let home = Arc::new(the_apps_home(root));
    home.held_by(WINDOW);
    has_only(&home, vec![known(CHAT)]);
    gives_all_it_masks(&home, WINDOW, true);
    let asks = the_asks_of(root, &home, KeptBoard::default());
    home.let_go_by(WINDOW);
    let waiting = held(&asks, CHAT, "npm test");
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
    (home, asks, waiting)
}

/// [`CHAT`]'s own process says, on its hook's line, that it read `value`: whether the home tells the
/// window that it masks it.
fn reads(asks: &HomeAsks, value: &str) -> bool {
    reads_in(asks, CHAT, value)
}

/// [`reads`], in chat `chat`.
fn reads_in(asks: &HomeAsks, chat: u32, value: &str) -> bool {
    struct Alone;
    impl purlis_host::Asking for Alone {
        fn board(&self) -> serde_json::Value {
            serde_json::Value::Null
        }
        fn connection(&self) -> u64 {
            1
        }
        fn still_waits(&self) -> bool {
            true
        }
    }
    let read = Ask::VaultValueRead(VaultValueReadAsk {
        chat,
        value: value.to_owned(),
        kept_at_home: None,
    });
    let read = serde_json::to_value(read).unwrap();
    let decided = asks.telling(|home| home.decide(&read, &Alone));
    // The window is asked too.
    match decided.expect("there is a decider") {
        purlis_host::Decided::KeptHere(_) => true,
        purlis_host::Decided::NotMine => false,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_clients_allow_reaches_the_chat_with_no_window() {
    let root = tempfile::tempdir().unwrap();
    let (_home, asks, waiting) = a_home_left_alone(root.path());
    let allowed = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert_eq!(allowed, AskOutcome::Done {});
    assert_eq!(chosen(&waiting).as_deref(), Some("allow"));
}

#[test]
fn a_window_that_went_with_no_last_word_leaves_a_deny_only() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    home.held_by(WINDOW);
    has_only(&home, vec![known(CHAT)]);
    let asks = the_asks_of(root.path(), &home, KeptBoard::default());
    let waiting = held(&asks, CHAT, "npm test");
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");

    home.let_go_by(WINDOW);

    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    let denied = asks.answer(&to_carry(&asks, "deny", Scope::Approval));
    assert_eq!(denied, AskOutcome::Done {});
}

#[test]
fn an_ask_is_masked_again_for_every_client_as_a_line_that_may_hand_a_value_goes() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
    let before = moves.load(Ordering::SeqCst);

    let line = asks.a_value_may_go(false);

    assert!(line.is_some());
    assert_eq!(
        moves.load(Ordering::SeqCst),
        before + 1,
        "each reads it again"
    );
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    drop(line);
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn a_chat_that_starts_has_every_ask_masked_until_the_window_says_again_that_is_all() {
    let root = tempfile::tempdir().unwrap();
    let (home, asks, waiting) = a_home_left_alone(root.path());

    asks.telling(|home| home.starts(CHAT + 1));

    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    home.held_by(WINDOW);
    gives_all_it_masks(&home, WINDOW, false);
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
}

#[test]
fn a_value_learned_after_the_window_closed_is_never_shown() {
    let root = tempfile::tempdir().unwrap();
    let (_home, asks, first) = a_home_left_alone(root.path());
    let value = "learned-with-no-window-there-3Vq";

    assert!(reads(&asks, value));

    let _second = held(&asks, CHAT, &format!("deploy --with {value}"));
    let said = serde_json::to_string(&asks.shown()).unwrap();
    assert!(!said.contains(value), "{said}");
    assert!(
        said.contains("deploy --with"),
        "the home masks it itself: {said}"
    );
    let allowed = asks.answer(&to_carry(&asks, "allow", Scope::Approval));
    assert_eq!(allowed, AskOutcome::Done {}, "the other holds none");
    assert_eq!(chosen(&first).as_deref(), Some("allow"));
}

#[test]
fn what_the_home_could_not_keep_leaves_a_deny_only_whoever_comes_in_that_project_alone() {
    let (root, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (home, asks, waiting) = a_home_left_alone(root.path());
    let (_other, its_asks, its_waiting) = a_home_left_alone(other.path());

    assert!(!reads(&asks, ""));

    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    home.held_by(WINDOW);
    gives_all_it_masks(&home, WINDOW, false);
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    let allowed = its_asks.answer(&to_carry(&its_asks, "allow", Scope::Approval));
    assert_eq!(allowed, AskOutcome::Done {});
    assert_eq!(chosen(&its_waiting).as_deref(), Some("allow"));
}

#[test]
fn a_chat_that_told_more_than_is_kept_of_one_leaves_a_deny_only() {
    let root = tempfile::tempdir().unwrap();
    let (_home, asks, waiting) = a_home_left_alone(root.path());
    let most = crate::secrets::seen::VALUES_A_CHAT_TELLS;
    for at in 0..most {
        assert!(reads(&asks, &format!("n{at:04}-of-as-many-as-are-kept")));
    }
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");

    assert!(!reads(&asks, "and-one-more-than-that-Wd7"));

    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn a_closed_chats_value_that_is_let_go_of_for_room_leaves_a_deny_only() {
    let root = tempfile::tempdir().unwrap();
    let (_home, asks, waiting) = a_home_left_alone(root.path());
    let closes = |chat: u32, value: &str| {
        reads_in(&asks, chat, value);
        asks.telling(|home| home.closed(chat));
    };
    // However many closed, what each read is still masked.
    for chat in 100..200 {
        closes(chat, &format!("read-by-chat-{chat:03}-and-closed"));
    }
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");

    // Then more bytes than there is room for.
    for (at, chat) in (200..220).enumerate() {
        // One byte over and over, so there is no part of it to look for.
        closes(chat, &"z".repeat(crate::secrets::seen::A_CHATS_OWN - at));
    }

    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn a_line_no_window_took_shows_every_client_the_ask_whole_again() {
    let root = tempfile::tempdir().unwrap();
    let (_home, asks, waiting) = a_home_left_alone(root.path());
    let moves = Arc::new(AtomicUsize::new(0));
    asks.moved_tells({
        let moves = Arc::clone(&moves);
        Arc::new(move || {
            moves.fetch_add(1, Ordering::SeqCst);
        })
    });
    let line = asks.a_value_may_go(false).expect("a line");
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
    let before = moves.load(Ordering::SeqCst);

    line.nobody_took_it();

    assert_eq!(moves.load(Ordering::SeqCst), before + 1);
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
}

#[test]
fn an_ask_stays_whole_while_a_chat_only_waits_and_is_masked_as_what_it_waited_for_goes_back() {
    let root = tempfile::tempdir().unwrap();
    let (asks, moves) = a_home(root.path(), vec![known(CHAT)]);
    let waiting = held(&asks, CHAT, "npm test");
    let before = moves.load(Ordering::SeqCst);

    let line = asks.a_value_may_go(true).expect("a line");

    line.handed_on();
    assert_eq!(asks.shown()[0].says, "Run a command: npm test");
    assert_eq!(moves.load(Ordering::SeqCst), before);
    drop(line);
    assert_eq!(moves.load(Ordering::SeqCst), before + 1, "each reads it");
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn a_chat_that_read_a_value_no_window_took_is_named_to_the_next_one() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    let id = Some("01J9CHAT000000000000000000".to_owned());
    let chat = ChatFacts {
        id: id.clone(),
        ..known(CHAT)
    };
    has_only(&home, vec![chat.clone()]);
    let whole = |link, chats| {
        let every = Telling {
            whole: true,
            chats,
            ..Telling::default()
        };
        home.held_by(link);
        home.keep(link, every).expect("it is taken")
    };
    assert!(whole(WINDOW, vec![chat.clone()]).untaken.is_empty());
    let asks = the_asks_of(root.path(), &home, KeptBoard::default());
    home.let_go_by(WINDOW);

    reads(&asks, "read-with-no-window-there-Xe8");
    asks.telling(|home| home.no_window_took_the_value(CHAT, "read-with-no-window-there-Xe8"));

    // Named to one that has not put the chat back yet, and again once it did.
    let named = [(CHAT, id)];
    assert_eq!(whole(WINDOW + 1, Vec::new()).untaken, named);
    assert_eq!(whole(WINDOW + 1, vec![chat]).untaken, named);
}

#[test]
fn a_home_opened_again_says_when_it_began_and_relies_on_nothing_said_to_the_last() {
    let root = tempfile::tempdir().unwrap();
    let (first, _asks, _waiting) = a_home_left_alone(root.path());
    first.held_by(WINDOW);
    let its = first.keep(WINDOW, Telling::default()).expect("it is there");
    std::thread::sleep(std::time::Duration::from_millis(5));

    let again = Arc::new(the_apps_home(root.path()));
    again.held_by(WINDOW);
    let every = Telling {
        whole: true,
        chats: vec![known(CHAT)],
        ..Telling::default()
    };
    let holds = again.keep(WINDOW, every).expect("it is taken");

    assert!(holds.since > its.since, "{holds:?} after {its:?}");
    let asks = the_asks_of(root.path(), &again, KeptBoard::default());
    let waiting = held(&asks, CHAT, "npm test");
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn a_telling_on_its_way_as_its_link_ended_brings_no_word_and_no_masks() {
    let root = tempfile::tempdir().unwrap();
    let home = the_apps_home(root.path());
    has_only(&home, vec![known(CHAT)]);
    home.let_go_by(WINDOW);
    let list = Masks::default().as_a_list(None);
    assert!(home.takes_masks(WINDOW, &list.parts[0]).is_err());
    let late = Telling {
        word: Some(Said {
            list: list.name,
            ended: 0,
            last: true,
        }),
        ..Telling::default()
    };
    assert!(home.keep(WINDOW, late).is_err());
}

#[test]
fn a_home_that_is_not_the_apps_takes_no_masks_and_shows_no_ask_whole() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(Home::of(root.path()));
    let every = Telling {
        whole: true,
        chats: vec![known(CHAT)],
        ..Telling::default()
    };
    let holds = home.keep(WINDOW, every).expect("it is taken");
    assert_eq!(holds.lines_ended, None, "so it is given none");
    let list = Masks::default().as_a_list(None);
    assert!(home.takes_masks(WINDOW, &list.parts[0]).is_err());
    let asks = the_asks_of(root.path(), &home, KeptBoard::default());
    let waiting = held(&asks, CHAT, "npm test");
    is_a_mask_nobody_allows_elsewhere(&asks, &waiting);
}

#[test]
fn an_allow_refused_as_the_homes_trust_ran_out_has_every_client_shown_the_mask() {
    let root = tempfile::tempdir().unwrap();
    let home = Arc::new(the_apps_home(root.path()));
    home.held_by(WINDOW);
    has_only(&home, vec![known(CHAT)]);
    let asks = the_asks_of(root.path(), &home, KeptBoard::default());
    let _waiting = held(&asks, CHAT, "npm test");
    let seen_whole = to_carry(&asks, "allow", Scope::Approval);
    let moves = Arc::new(AtomicUsize::new(0));
    asks.moved_tells({
        let moves = Arc::clone(&moves);
        Arc::new(move || {
            moves.fetch_add(1, Ordering::SeqCst);
        })
    });
    // Behind the asks' back, as time passing is.
    home.let_go_by(WINDOW);
    assert_eq!(moves.load(Ordering::SeqCst), 0);

    let allowed = asks.answer(&seen_whole);

    assert!(matches!(allowed, AskOutcome::Refused { .. }), "{allowed:?}");
    assert_eq!(moves.load(Ordering::SeqCst), 1);
}
