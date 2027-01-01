// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::{Path, PathBuf};

use super::*;

/// A report of chat `chat`'s, whose harness names no conversation and no process.
fn a_report(chat: u32, event: crate::state::Event) -> crate::hookwire::Report {
    crate::hookwire::Report {
        chat,
        event,
        conversation: crate::hookwire::Conversation::Unknown,
        pid: None,
        agent: None,
        detail: crate::state::Detail::default(),
    }
}

/// What the host's board keeps, read back as a window takes it.
fn as_a_window_takes(board: &KeptBoard) -> crate::state::Board {
    let mut taken = crate::state::Board::new();
    taken.keep(
        serde_json::from_value(board.whole().expect("a board within an answer"))
            .expect("a whole board"),
    );
    taken
}

#[test]
fn a_line_no_window_took_moves_the_hosts_board_and_one_a_window_took_does_not() {
    use crate::hookwire::relay::Heard;
    use crate::state::{Event, Move, State};
    let board = KeptBoard::default();
    board.moved(
        1,
        serde_json::to_value(Move::Opened {
            reports_its_process: false,
            conversation: None,
            kept_from_the_window: false,
        })
        .unwrap(),
    );
    let window_there = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let hand_on = board.handing_on({
        let window_there = std::sync::Arc::clone(&window_there);
        std::sync::Arc::new(move |_, _| window_there.load(std::sync::atomic::Ordering::SeqCst))
    });

    assert!(hand_on(
        1,
        &Heard::Report(a_report(1, Event::UserPromptSubmit))
    ));
    assert_eq!(
        as_a_window_takes(&board).state(1),
        State::Unknown,
        "the window's to decide"
    );

    window_there.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(!hand_on(2, &Heard::Report(a_report(1, Event::Stop))));

    let kept = as_a_window_takes(&board);
    assert_eq!(kept.state(1), State::Waiting);
    assert_eq!(kept.needs_you(), [1]);
}

#[test]
fn a_program_that_ends_with_no_window_is_told_to_the_hosts_board_with_its_code() {
    use crate::state::{Move, State};
    let board = KeptBoard::default();
    for chat in [1, 2] {
        board.moved(
            chat,
            serde_json::to_value(Move::Opened {
                reports_its_process: false,
                conversation: None,
                kept_from_the_window: false,
            })
            .unwrap(),
        );
    }

    board.ended(1, &session::Exit::Code(0));
    board.ended(2, &session::Exit::Signal("SIGKILL".into()));

    let kept = as_a_window_takes(&board);
    assert_eq!(kept.state(1), State::Done);
    assert_eq!(kept.state(2), State::Failed);
}

#[test]
fn a_move_the_host_cannot_read_moves_nothing() {
    let board = KeptBoard::default();

    assert!(!board.moved(1, serde_json::json!({"move": "something else"})));

    assert!(as_a_window_takes(&board).chats().next().is_none());
}

/// A project at a folder of its own whose reopen record holds `chats`
/// ([`crate::state::kept::tests::a_record_holding`]): the records a window keeps of what a chat
/// waits on (#2244).
fn a_project_whose_record_holds(
    chats: &[(u32, Option<(u32, bool)>)],
) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    crate::reopen::write(&root, &crate::state::kept::tests::a_record_holding(chats)).unwrap();
    (dir, root)
}

/// The host's board of the project at `root`, with `chats` opened on it by a window that has
/// gone since, each run by this host, and what hands on a line with no window to take it.
fn a_board_no_window_holds(
    root: &Path,
    chats: &[u32],
) -> (KeptBoard, crate::hookwire::relay::HandOn) {
    let board = KeptBoard::of_project_at(root);
    for &chat in chats {
        board.runs_here(chat);
        board.moved(
            chat,
            serde_json::to_value(crate::state::Move::Opened {
                reports_its_process: false,
                conversation: None,
                kept_from_the_window: false,
            })
            .unwrap(),
        );
    }
    let hand_on = board.handing_on(std::sync::Arc::new(|_, _| false));
    (board, hand_on)
}

/// Chat `chat`'s turn, begun and ended with no window there.
fn a_turn_of(hand_on: &crate::hookwire::relay::HandOn, chat: u32) {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    hand_on(1, &Heard::Report(a_report(chat, Event::UserPromptSubmit)));
    hand_on(2, &Heard::Report(a_report(chat, Event::Stop)));
}

#[test]
fn with_no_window_a_turn_that_ends_while_its_task_works_is_held_and_raised_as_the_task_ends() {
    use crate::state::State;
    let (_dir, root) = a_project_whose_record_holds(&[(1, None), (2, Some((1, false)))]);
    let (board, hand_on) = a_board_no_window_holds(&root, &[1, 2]);

    a_turn_of(&hand_on, 1);

    let kept = as_a_window_takes(&board);
    assert_eq!(kept.state(1), State::Waiting);
    assert!(kept.held(1), "its task is still at work");
    assert!(kept.needs_you().is_empty(), "{:?}", kept.needs_you());

    board.ended(2, &session::Exit::Code(0));

    let kept = as_a_window_takes(&board);
    assert!(!kept.held(1));
    assert_eq!(kept.needs_you(), [1], "nothing is left for it to wait on");
}

#[test]
fn with_no_window_a_task_and_its_dispatcher_ending_their_turns_leave_one_for_the_person() {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (_dir, root) = a_project_whose_record_holds(&[(1, None), (2, Some((1, false)))]);
    let (board, hand_on) = a_board_no_window_holds(&root, &[1, 2]);
    hand_on(1, &Heard::Report(a_report(1, Event::UserPromptSubmit)));

    // The task ends its turn without its report while its dispatcher is mid-turn, then the
    // dispatcher ends its turn while the task still owes.
    a_turn_of(&hand_on, 2);
    hand_on(2, &Heard::Report(a_report(1, Event::Stop)));

    let kept = as_a_window_takes(&board);
    assert!(kept.held(1), "its task still owes");
    assert_eq!(kept.needs_you(), [2], "the task's end is the person's");
}

#[test]
fn with_no_window_a_task_this_host_does_not_run_holds_no_turn() {
    let (_dir, root) = a_project_whose_record_holds(&[(1, None), (2, Some((1, false)))]);
    let (board, hand_on) = a_board_no_window_holds(&root, &[1, 2]);
    // The task runs on a pool, or its vendor runs it: neither its lines nor its end reach here.
    board.runs_here_no_more(2);

    a_turn_of(&hand_on, 1);

    let kept = as_a_window_takes(&board);
    assert!(!kept.held(1));
    assert_eq!(
        kept.needs_you(),
        [1],
        "nothing here would ever end its wait"
    );
}

/// Chat `chat`'s turn, begun and ended while a window held the project, its end held by the
/// window for `waits`, as the window tells the host's board.
fn a_turn_the_window_held(board: &KeptBoard, chat: u32, waits: crate::state::Waits) {
    use crate::state::{Event, Move, Waits};
    for (event, waits) in [
        (Event::UserPromptSubmit, Waits::default()),
        (Event::Stop, waits),
    ] {
        board.moved(
            chat,
            serde_json::to_value(Move::Reported {
                report: a_report(chat, event),
                waits,
            })
            .unwrap(),
        );
    }
}

#[test]
fn a_turn_the_window_held_on_a_task_that_reported_as_it_went_is_the_persons_once_it_goes() {
    use crate::state::Waits;
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let mut record =
        crate::state::kept::tests::a_record_holding(&[(1, None), (2, Some((1, false)))]);
    if let Some(from) = record.chats[1].from.as_mut() {
        from.report = crate::reopen::Owed::Sent;
    }
    crate::reopen::write(&root, &record).unwrap();
    let (board, _hand_on) = a_board_no_window_holds(&root, &[1, 2]);
    // The window held its end on the task, which reported just before the window went, and
    // the line it would have typed the dispatcher was never typed.
    a_turn_the_window_held(
        &board,
        1,
        Waits {
            tasks: 1,
            line_coming: true,
            ..Waits::default()
        },
    );
    assert!(as_a_window_takes(&board).held(1));

    board.window_went();

    let kept = as_a_window_takes(&board);
    assert!(!kept.held(1));
    assert_eq!(
        kept.needs_you(),
        [1],
        "the task's program still runs, and owes nothing"
    );
}

#[test]
fn as_the_window_goes_a_turn_held_on_a_task_still_at_work_stays_held() {
    use crate::state::Waits;
    let (_dir, root) = a_project_whose_record_holds(&[(1, None), (2, Some((1, false)))]);
    let (board, _hand_on) = a_board_no_window_holds(&root, &[1, 2]);
    a_turn_the_window_held(
        &board,
        1,
        Waits {
            tasks: 1,
            ..Waits::default()
        },
    );

    board.window_went();

    let kept = as_a_window_takes(&board);
    assert!(kept.held(1), "its task still owes and runs here");
    assert!(kept.needs_you().is_empty(), "{:?}", kept.needs_you());
}

/// A task's turn ended while the chat that dispatched it is mid-turn, with no window there: the
/// task's end is held on its dispatcher. The project's record and the host's board for it.
fn a_task_held_on_its_mid_turn_dispatcher()
-> (tempfile::TempDir, KeptBoard, crate::hookwire::relay::HandOn) {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (dir, root) = a_project_whose_record_holds(&[(1, None), (2, Some((1, false)))]);
    let (board, hand_on) = a_board_no_window_holds(&root, &[1, 2]);
    hand_on(1, &Heard::Report(a_report(1, Event::UserPromptSubmit)));
    a_turn_of(&hand_on, 2);
    assert!(
        as_a_window_takes(&board).held(2),
        "its next move is its dispatcher's"
    );
    (dir, board, hand_on)
}

#[test]
fn with_no_window_a_task_held_on_its_dispatcher_is_raised_as_an_error_ends_the_dispatchers_turn() {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (_dir, board, hand_on) = a_task_held_on_its_mid_turn_dispatcher();

    hand_on(3, &Heard::Report(a_report(1, Event::StopFailure)));

    let kept = as_a_window_takes(&board);
    assert!(!kept.held(2), "its dispatcher is in no turn now");
    let mut raised = kept.needs_you();
    raised.sort_unstable();
    assert_eq!(raised, [1, 2]);
}

#[test]
fn with_no_window_a_task_held_on_its_dispatcher_is_raised_as_a_clear_ends_the_dispatchers_turn() {
    use crate::hookwire::relay::Heard;
    use crate::state::{Detail, Event, Started, State};
    let (_dir, board, hand_on) = a_task_held_on_its_mid_turn_dispatcher();

    hand_on(
        3,
        &Heard::Report(crate::hookwire::Report {
            detail: Detail {
                started: Started::Cleared,
                ..Detail::default()
            },
            ..a_report(1, Event::SessionStart)
        }),
    );

    let kept = as_a_window_takes(&board);
    assert_eq!(kept.state(1), State::Waiting);
    assert!(!kept.held(2), "its dispatcher is in no turn now");
    assert_eq!(kept.needs_you(), [2]);
}

/// Chat `chat` opened on `board` by a window that holds the project, which takes each line
/// handed on.
fn a_board_a_window_holds(chat: u32) -> (KeptBoard, crate::hookwire::relay::HandOn) {
    let board = KeptBoard::default();
    board.moved(
        chat,
        serde_json::to_value(crate::state::Move::Opened {
            reports_its_process: false,
            conversation: None,
            kept_from_the_window: false,
        })
        .unwrap(),
    );
    let hand_on = board.handing_on(std::sync::Arc::new(|_, _| true));
    (board, hand_on)
}

#[test]
fn a_refused_commit_the_window_moved_on_before_it_went_is_raised_once() {
    use crate::hookwire::relay::Heard;
    let (board, hand_on) = a_board_a_window_holds(1);
    let refused = crate::hookwire::CommitRefused {
        chat: 1,
        commit_refused: "purlis: a token in src/lib.rs".to_owned(),
    };
    assert!(hand_on(7, &Heard::Refused(refused.clone())));
    // The window raised it on its own board and said so, then went before it replied.
    board.moved(
        1,
        serde_json::to_value(crate::state::Move::CommitRefused {
            what: refused.commit_refused.clone(),
        })
        .unwrap(),
    );

    board.unheard(7, &Heard::Refused(refused.clone()));

    assert_eq!(
        as_a_window_takes(&board).refusals(1),
        [refused.commit_refused]
    );
}

#[test]
fn a_background_turn_the_window_moved_on_before_it_went_keeps_the_persons_wait() {
    use crate::hookwire::relay::Heard;
    use crate::state::{Event, Move, Waits};
    let (board, hand_on) = a_board_a_window_holds(1);
    a_turn_the_window_held(&board, 1, Waits::default());
    assert_eq!(as_a_window_takes(&board).needs_you(), [1]);
    let began = a_report(1, Event::UserPromptSubmit);
    assert!(hand_on(7, &Heard::Report(began.clone())));
    // A line of purlis's own began it: the person's wait holds through it.
    board.moved(
        1,
        serde_json::to_value(Move::Reported {
            report: began.clone(),
            waits: Waits {
                background_turn: true,
                ..Waits::default()
            },
        })
        .unwrap(),
    );

    board.unheard(7, &Heard::Report(began));

    assert_eq!(as_a_window_takes(&board).needs_you(), [1]);
}

#[test]
fn a_line_handed_on_that_the_window_never_moved_on_is_heard_here_as_it_goes() {
    use crate::hookwire::relay::Heard;
    let (board, hand_on) = a_board_a_window_holds(1);
    let refused = crate::hookwire::CommitRefused {
        chat: 1,
        commit_refused: "purlis: a token in src/lib.rs".to_owned(),
    };
    assert!(hand_on(7, &Heard::Refused(refused.clone())));

    board.unheard(7, &Heard::Refused(refused.clone()));

    assert_eq!(
        as_a_window_takes(&board).refusals(1),
        [refused.commit_refused]
    );
}

/// The window tells the host's board it made `moved` of chat `chat`.
fn the_window_made(board: &KeptBoard, chat: u32, moved: crate::state::Move) {
    assert!(board.moved(chat, serde_json::to_value(moved).unwrap()));
}

/// A report of chat `chat`'s, as the window moved on it with nothing to wait on.
fn reported(chat: u32, event: crate::state::Event) -> crate::state::Move {
    crate::state::Move::Reported {
        report: a_report(chat, event),
        waits: crate::state::Waits::default(),
    }
}

/// A `Stop` the window moved on but did not reply to in time, then a second `Stop` the same in
/// every word, handed on as the window goes and never moved on (#2244): the second is heard here,
/// not taken for the first, so the chat does not stay running.
#[test]
fn a_stop_like_one_whose_reply_did_not_come_in_time_is_heard_here_as_the_window_goes() {
    use crate::hookwire::relay::Heard;
    use crate::state::{Event, State};
    let (board, hand_on) = a_board_a_window_holds(1);
    the_window_made(&board, 1, reported(1, Event::UserPromptSubmit));
    assert!(hand_on(7, &Heard::Report(a_report(1, Event::Stop))));
    the_window_made(&board, 1, reported(1, Event::Stop));
    board.unreplied(7);
    the_window_made(&board, 1, reported(1, Event::UserPromptSubmit));
    assert!(hand_on(8, &Heard::Report(a_report(1, Event::Stop))));

    board.unheard(8, &Heard::Report(a_report(1, Event::Stop)));

    assert_eq!(as_a_window_takes(&board).state(1), State::Waiting);
}

/// A refused commit the window never replied to in time, then a second the same in every word
/// that the window moved on before it went (#2244): the move is the second's, and the refusal
/// is raised once.
#[test]
fn a_move_is_not_taken_for_a_line_whose_reply_did_not_come_in_time() {
    use crate::hookwire::relay::Heard;
    let (board, hand_on) = a_board_a_window_holds(1);
    let refused = crate::hookwire::CommitRefused {
        chat: 1,
        commit_refused: "purlis: a token in src/lib.rs".to_owned(),
    };
    assert!(hand_on(7, &Heard::Refused(refused.clone())));
    board.unreplied(7);
    assert!(hand_on(8, &Heard::Refused(refused.clone())));
    let moved = crate::state::Move::CommitRefused {
        what: refused.commit_refused.clone(),
    };
    the_window_made(&board, 1, moved);

    board.unheard(8, &Heard::Refused(refused.clone()));

    assert_eq!(
        as_a_window_takes(&board).refusals(1),
        [refused.commit_refused]
    );
}

/// Two refused commits the same in every word wait for the window's reply, and it moves on one
/// before it goes (#2244): whichever it is told of first, the other is heard here, and the
/// refusal is raised twice in all, once for each.
#[test]
fn of_two_equal_lines_waiting_only_the_one_the_window_did_not_move_on_is_heard_here() {
    use crate::hookwire::relay::Heard;
    let (board, hand_on) = a_board_a_window_holds(1);
    let refused = crate::hookwire::CommitRefused {
        chat: 1,
        commit_refused: "purlis: a token in src/lib.rs".to_owned(),
    };
    assert!(hand_on(7, &Heard::Refused(refused.clone())));
    assert!(hand_on(8, &Heard::Refused(refused.clone())));
    let moved = crate::state::Move::CommitRefused {
        what: refused.commit_refused.clone(),
    };
    the_window_made(&board, 1, moved);

    board.unheard(8, &Heard::Refused(refused.clone()));
    board.unheard(7, &Heard::Refused(refused.clone()));

    assert_eq!(
        as_a_window_takes(&board).refusals(1),
        [refused.commit_refused.clone(), refused.commit_refused]
    );
}

/// A `Stop` of chat `chat` whose turn ends on a background shell of its own, whose wait lapses
/// in an hour (#3878).
fn a_stop_on_its_own_work(chat: u32) -> crate::hookwire::Report {
    crate::hookwire::Report {
        detail: crate::state::Detail {
            own_work: crate::ownwork::Said {
                shells: 1,
                lapses_in: Some(3600),
                ..crate::ownwork::Said::default()
            },
            ..crate::state::Detail::default()
        },
        ..a_report(chat, crate::state::Event::Stop)
    }
}

/// What the host's board keeps, read without a window taking it: a window that takes it holds
/// the project, and ends each wait on a chat's own work on time itself.
fn as_kept_here(board: &KeptBoard) -> crate::state::Board {
    let mut taken = crate::state::Board::new();
    taken.keep(board.board().kept());
    taken
}

#[test]
fn with_no_window_a_wait_on_its_own_work_lapses_at_its_limit() {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (board, hand_on) = a_board_no_window_holds(Path::new("/nowhere"), &[1]);
    hand_on(1, &Heard::Report(a_report(1, Event::UserPromptSubmit)));
    hand_on(2, &Heard::Report(a_stop_on_its_own_work(1)));
    let kept = as_kept_here(&board);
    let until = kept
        .own_work(1)
        .and_then(|work| work.until)
        .expect("a wait with a limit");
    assert!(kept.needs_you().is_empty(), "{:?}", kept.needs_you());

    board.lapse_due(until - 1);
    assert!(as_kept_here(&board).needs_you().is_empty());

    board.lapse_due(until);

    let kept = as_kept_here(&board);
    assert!(kept.own_work(1).is_none());
    assert_eq!(kept.needs_you(), [1]);
}

#[test]
fn a_wait_on_its_own_work_does_not_lapse_here_while_a_window_holds_the_project() {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (board, hand_on) = a_board_no_window_holds(Path::new("/nowhere"), &[1]);
    hand_on(1, &Heard::Report(a_report(1, Event::UserPromptSubmit)));
    hand_on(2, &Heard::Report(a_stop_on_its_own_work(1)));
    let until = as_kept_here(&board)
        .own_work(1)
        .and_then(|work| work.until)
        .expect("a wait with a limit");

    // A window takes the board, and ends the wait on time itself.
    let _ = board.whole();
    board.lapse_due(until);
    assert!(as_kept_here(&board).own_work(1).is_some());

    // It goes, and the host ends the wait from then on.
    board.window_went();
    board.lapse_due(until);
    assert_eq!(as_kept_here(&board).needs_you(), [1]);
}

/// A window takes a line, then goes before the hand-off returns (#2244): no window holds the
/// project from then, though the line was taken, so the host ends each wait on a chat's own work
/// on time.
#[test]
fn a_window_that_goes_as_it_takes_a_line_leaves_the_waits_on_own_work_to_the_host() {
    use crate::hookwire::relay::Heard;
    use crate::state::Event;
    let (board, hand_on) = a_board_no_window_holds(Path::new("/nowhere"), &[1]);
    hand_on(1, &Heard::Report(a_report(1, Event::UserPromptSubmit)));
    hand_on(2, &Heard::Report(a_stop_on_its_own_work(1)));
    let until = as_kept_here(&board)
        .own_work(1)
        .and_then(|work| work.until)
        .expect("a wait with a limit");
    let _ = board.whole();
    let to_a_window_that_goes = board.handing_on({
        let board = board.clone();
        std::sync::Arc::new(move |_, _| {
            board.window_went();
            true
        })
    });

    assert!(to_a_window_that_goes(
        3,
        &Heard::Report(a_report(1, Event::UserPromptSubmit))
    ));
    board.lapse_due(until);

    assert_eq!(as_kept_here(&board).needs_you(), [1]);
}

/// One of every move a board makes, each named by its place here. The match names every
/// variant with no catch-all, so a move added to the core does not compile until it is placed,
/// and the test below fails until it is in [`one_of_every_move`].
fn place_of(moved: &crate::state::Move) -> usize {
    use crate::state::Move;
    match moved {
        Move::Opened { .. } => 0,
        Move::Reported { .. } => 1,
        Move::Rested => 2,
        Move::TaskFailed { .. } => 3,
        Move::FailuresSeen => 4,
        Move::FailureCleared { .. } => 5,
        Move::ChildHeard { .. } => 6,
        Move::Ignored => 7,
        Move::Answered => 8,
        Move::AnsweredBy { .. } => 9,
        Move::ToolSaidBy { .. } => 10,
        Move::ChildToolSaidBy { .. } => 11,
        Move::Exited { .. } => 12,
        Move::ReportedBack { .. } => 13,
        Move::StoppedBelow { .. } => 14,
        Move::Needs { .. } => 15,
        Move::ReportedToItsAsker => 16,
        Move::CommitRefused { .. } => 17,
        Move::Closed => 18,
        Move::OwnWorkLapsed { .. } => 19,
        Move::BlockedWhileWaiting => 20,
        Move::Replied => 21,
        Move::Said { .. } => 22,
        Move::BlockWithdrawn => 23,
        Move::HookGaveUp { .. } => 24,
    }
}

/// How many places [`place_of`] names.
const EVERY_MOVE: usize = 25;

/// One of every move, in an order in which each moves something a reader can see: chat 1 takes
/// them all, and chat 2 is opened only to be closed.
fn one_of_every_move() -> Vec<(u32, crate::state::Move)> {
    use crate::doing::{Kind, Said};
    use crate::harness::hooked::Asker;
    use crate::hookwire::{Conversation, Speaker};
    use crate::state::{Event, FailedTask, HowFailed, Move, Need, Waits};
    let speaker = Speaker {
        pid: None,
        conversation: Conversation::Unknown,
    };
    let began = Said::Began {
        kind: Kind::Command,
        name: Some("cargo".into()),
    };
    vec![
        (
            1,
            Move::Opened {
                reports_its_process: false,
                conversation: Some("0199a2f4-1c2b-7f00-8000-000000000001".into()),
                kept_from_the_window: false,
            },
        ),
        (
            2,
            Move::Opened {
                reports_its_process: true,
                conversation: None,
                kept_from_the_window: false,
            },
        ),
        (
            1,
            Move::Reported {
                report: a_report(1, Event::UserPromptSubmit),
                waits: Waits::default(),
            },
        ),
        (
            1,
            Move::ToolSaidBy {
                speaker: speaker.clone(),
                said: began.clone(),
            },
        ),
        (
            1,
            Move::ChildHeard {
                agent: "helper-1".into(),
            },
        ),
        (
            1,
            Move::ChildToolSaidBy {
                agent: "helper-1".into(),
                speaker,
                said: began,
            },
        ),
        (
            1,
            Move::Reported {
                report: a_report(1, Event::Notification),
                waits: Waits::default(),
            },
        ),
        (1, Move::AnsweredBy { asker: Asker::Chat }),
        (
            1,
            Move::Reported {
                report: a_report(1, Event::Notification),
                waits: Waits::default(),
            },
        ),
        (1, Move::Answered),
        // Its permission hook gave up, and the prompt it left in the pane is answered (R-204).
        (
            1,
            Move::HookGaveUp {
                speaker: Speaker {
                    pid: None,
                    conversation: Conversation::Named(
                        "0199a2f4-1c2b-7f00-8000-000000000001".into(),
                    ),
                },
                asker: Asker::Chat,
            },
        ),
        (1, Move::Answered),
        // A turn that ends on a background shell of its own, whose wait lapses (#3878).
        (
            1,
            Move::Reported {
                report: crate::hookwire::Report {
                    detail: crate::state::Detail {
                        own_work: crate::ownwork::Said {
                            shells: 1,
                            lapses_in: Some(3600),
                            ..crate::ownwork::Said::default()
                        },
                        ..crate::state::Detail::default()
                    },
                    ..a_report(1, Event::Stop)
                },
                waits: Waits {
                    now: 1_000,
                    ..Waits::default()
                },
            },
        ),
        (
            1,
            Move::OwnWorkLapsed {
                now: 4_600,
                waits: Waits::default(),
            },
        ),
        // One that ends on a monitor, whose sandbox blocks it while it waits.
        (
            1,
            Move::Reported {
                report: crate::hookwire::Report {
                    detail: crate::state::Detail {
                        own_work: crate::ownwork::Said {
                            monitors: 1,
                            ..crate::ownwork::Said::default()
                        },
                        ..crate::state::Detail::default()
                    },
                    ..a_report(1, Event::Stop)
                },
                waits: Waits::default(),
            },
        ),
        (1, Move::BlockedWhileWaiting),
        // Its ask withdrawn as the chat stopped waiting on it (R-290): the wait is back.
        (1, Move::BlockWithdrawn),
        // A background turn over the wait that raised, which the person's line ends (#4562).
        (
            1,
            Move::Reported {
                report: a_report(1, Event::UserPromptSubmit),
                waits: Waits {
                    background_turn: true,
                    ..Waits::default()
                },
            },
        ),
        (1, Move::Replied),
        (
            1,
            Move::Reported {
                report: a_report(1, Event::Stop),
                waits: Waits {
                    tasks: 1,
                    ..Waits::default()
                },
            },
        ),
        (
            1,
            Move::ReportedBack {
                from: "the task".into(),
            },
        ),
        (
            1,
            Move::StoppedBelow {
                from: "another task".into(),
            },
        ),
        (
            1,
            Move::TaskFailed {
                failed: FailedTask::new("task-1", "the task", HowFailed::Failed, "it broke"),
            },
        ),
        (1, Move::FailuresSeen),
        (
            1,
            Move::FailureCleared {
                id: "task-1".into(),
            },
        ),
        (
            1,
            Move::CommitRefused {
                what: "a key in config.toml".into(),
            },
        ),
        (
            1,
            Move::Needs {
                need: Need::RootUpdateRefused,
            },
        ),
        (1, Move::ReportedToItsAsker),
        (
            1,
            Move::Said {
                said: vec!["Which host?".into(), "Should I push?".into()],
            },
        ),
        (1, Move::Ignored),
        (1, Move::Rested),
        (1, Move::Exited { code: Some(0) }),
        (2, Move::Closed),
    ]
}

/// A whole board as JSON, without when each chat last moved: that is each process's own count.
fn without_counts(mut whole: serde_json::Value) -> serde_json::Value {
    if let Some(chats) = whole
        .get_mut("chats")
        .and_then(serde_json::Value::as_object_mut)
    {
        for chat in chats.values_mut() {
            if let Some(chat) = chat.as_object_mut() {
                chat.remove("moved_at");
            }
        }
    }
    whole
}

#[test]
fn every_move_the_window_tells_is_read_and_made_by_the_hosts_board() {
    let moves = one_of_every_move();
    let placed: std::collections::BTreeSet<usize> =
        moves.iter().map(|(_, moved)| place_of(moved)).collect();
    assert_eq!(placed.len(), EVERY_MOVE, "one of every move is told");

    let host = KeptBoard::default();
    let mut window = crate::state::Board::new();
    for (chat, moved) in moves {
        let said = serde_json::to_value(&moved).expect("a move is said as JSON");
        assert!(host.moved(chat, said), "the host reads {moved:?}");
        window.make(chat, moved);
    }

    assert_eq!(
        without_counts(host.whole().expect("a board within an answer")),
        without_counts(serde_json::to_value(window.kept()).expect("said")),
    );
}

#[test]
fn the_socket_sits_beside_the_record_the_app_already_writes() {
    // `.charter/app/` is where M1.7 put `reopen.json`. One place for what the app keeps.
    assert_eq!(
        socket_for(Some(Path::new("/Users/o/plane"))).socket,
        PathBuf::from("/Users/o/plane/.charter/app/hooks.sock")
    );
}

#[test]
fn a_run_outside_any_plane_still_has_somewhere_to_listen() {
    // The channel is the APP's, not the plane's. A chat started outside a plane is still
    // a chat, and answering `unknown` for it because there is no `charter.toml` above it
    // would be a strange rule — it is also how this was found: it made every chat in the
    // scenario tests unknown.
    let socket = socket_for(None).socket;

    assert!(socket.starts_with(private_dir()));
    assert!(socket.as_os_str().len() <= LONGEST_SOCKET_PATH);
}

#[test]
fn a_plane_too_deep_for_a_unix_socket_path_falls_back_instead_of_failing() {
    // macOS allows 104 bytes for the whole path. A plane checked out under a long CI
    // path, or a deeply nested workspace, would otherwise get no event channel at all —
    // and the failure would look like hooks being broken rather than a path being long.
    let deep = PathBuf::from("/Users/operator").join("a".repeat(120));

    let socket = socket_for(Some(&deep)).socket;

    assert!(
        socket.as_os_str().len() <= LONGEST_SOCKET_PATH,
        "{} is {} bytes",
        socket.display(),
        socket.as_os_str().len()
    );
    assert!(socket.starts_with(private_dir()));
}

#[test]
fn the_fallback_prefers_the_runtime_directory_where_the_platform_has_one() {
    // On Linux the temp directory is `/tmp`, which everyone can write to; the standard
    // per-user place for a socket is `$XDG_RUNTIME_DIR`. macOS names no such variable and
    // its own temp directory is already per-user.
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(runtime) => assert!(socket_for(None).socket.starts_with(runtime)),
        None => assert!(socket_for(None).socket.starts_with(std::env::temp_dir())),
    }
}

#[test]
fn two_deep_planes_do_not_share_one_socket() {
    let one = PathBuf::from("/Users/operator").join("a".repeat(120));
    let two = PathBuf::from("/Users/operator").join("b".repeat(120));

    assert_ne!(socket_for(Some(&one)).socket, socket_for(Some(&two)).socket);
}

#[test]
fn a_plane_and_no_plane_do_not_share_one_socket() {
    let deep = PathBuf::from("/Users/operator").join("a".repeat(120));

    assert_ne!(socket_for(Some(&deep)).socket, socket_for(None).socket);
}

/// The device the logs here are written for.
const DEVICE: &str = "01J9ZZDEVICE0000000000000";

/// An event log in `dir`, as a host opens it the first time it is needed.
pub(super) fn a_log_in(dir: &Path) -> EventLog {
    use crate::eventlog::{ArgsKey, Log};
    let dir = dir.to_path_buf();
    EventLog::opening(move || {
        Ok(Recorder::new(
            Log::open(&dir, DEVICE)?,
            ArgsKey::open(&dir)?,
        ))
    })
}

/// Chat `number` of the project at `root` began run `run` in `log`, as a runner begins the run
/// of a chat it composes (ADR 0078, amended 2026-10-18).
fn a_run_begun(log: &EventLog, root: &Path, number: u32, run: &str) {
    a_run_begun_in(log, root, number, run, None);
}

/// [`a_run_begun`], the run in `conversation` where it names one.
fn a_run_begun_in(log: &EventLog, root: &Path, number: u32, run: &str, conversation: Option<&str>) {
    use crate::eventlog::{Attributes, Began};
    log.write(Entry::Begin {
        plane: root.to_path_buf(),
        number,
        chat: "01K6W0RKER000000000000000B".into(),
        run: run.into(),
        cause: Began::Start,
        attributes: Attributes {
            conversation: conversation.map(str::to_owned),
            ..Attributes::default()
        },
        held: false,
        trust: None,
    })
    .expect("the run begins");
}

/// Each `hook.stop` in the log in `dir`, by the run it is of.
fn stops_in(dir: &Path) -> Vec<Option<String>> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .into_iter()
        .filter(|event| event.kind == "hook.stop")
        .map(|event| event.run)
        .collect()
}

#[test]
fn a_hook_line_the_window_sends_back_by_its_own_path_is_recorded_under_the_hosts_project() {
    // A pool's runner holds the project at `<data>/projects/<id>`, and the window names it by
    // its own path on the desktop (#3304): the line is this channel's project's all the same.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    let run = "01K6W0RKRUN00000000000000B";
    a_run_begun(&log, project.path(), 1, run);
    let record = hook_lines_recorded(log, project.path());

    record(Entry::Report {
        plane: PathBuf::from("/Users/o/plane"),
        report: a_report(1, crate::state::Event::Stop),
        followed: crate::eventlog::Followed::No,
        begun: None,
    })
    .expect("it is recorded");

    assert_eq!(stops_in(data.path()), vec![Some(run.to_owned())]);
}

#[test]
fn only_a_hook_line_is_recorded_through_what_the_window_sends_back() {
    // A line's reply records that line, and no other write the window could ask of the log.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let record = hook_lines_recorded(a_log_in(data.path()), project.path());

    let refused = record(Entry::Begun {
        plane: project.path().to_path_buf(),
        number: 1,
    });

    assert!(refused.is_err(), "{refused:?}");
    assert!(
        crate::eventlog::read(data.path())
            .expect("the log reads")
            .is_empty()
    );
}

#[test]
fn a_run_a_clear_begins_is_never_under_an_id_the_log_holds_or_no_id_at_all() {
    // The window names the run a `/clear` begins, so its board and the log agree (ADR 0066).
    // An id that is no id, or one the log already holds, is not taken: the run is begun under
    // one the writer mints, and the line is still recorded.
    for named in ["01K6W0RKRUN00000000000000B", "not-an-id"] {
        let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let log = a_log_in(data.path());
        let run = "01K6W0RKRUN00000000000000B";
        a_run_begun(&log, project.path(), 1, run);
        let record = hook_lines_recorded(log, project.path());

        record(Entry::Report {
            plane: project.path().to_path_buf(),
            report: a_report_in(1, crate::state::Event::SessionStart, "conversation-b"),
            followed: crate::eventlog::Followed::Moved,
            begun: Some(named.to_owned()),
        })
        .expect("it is recorded");

        let started = runs_started_in(data.path());
        assert_eq!(started.len(), 2, "{named}: {started:?}");
        assert_ne!(started[1], run, "{named}");
        assert_ne!(started[1], named, "{named}");
        assert!(ulid::Ulid::from_string(&started[1]).is_ok(), "{started:?}");
    }
}

/// [`a_report`], its harness naming `conversation`.
fn a_report_in(
    chat: u32,
    event: crate::state::Event,
    conversation: &str,
) -> crate::hookwire::Report {
    crate::hookwire::Report {
        conversation: crate::hookwire::Conversation::Named(conversation.to_owned()),
        ..a_report(chat, event)
    }
}

/// Each `run.started` in the log in `dir`, by its run.
fn runs_started_in(dir: &Path) -> Vec<String> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .into_iter()
        .filter(|event| event.kind == "run.started")
        .filter_map(|event| event.run)
        .collect()
}

/// Each hook line's event in the log in `dir`, by its kind and run.
fn hook_lines_in(dir: &Path) -> Vec<(String, Option<String>)> {
    crate::eventlog::read(dir)
        .expect("the log reads")
        .into_iter()
        .filter(|event| event.kind.starts_with("hook."))
        .map(|event| (event.kind, event.run))
        .collect()
}

const RUN: &str = "01K6W0RKRUN00000000000000B";

#[test]
fn a_move_the_window_says_of_a_line_naming_its_runs_own_conversation_begins_no_run() {
    // The window's board said the chat moved, but the line names the conversation the chat's
    // run is in, as the host recorded it (#3394): the host records the line under that run.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());

    for followed in [
        crate::eventlog::Followed::Moved,
        crate::eventlog::Followed::FirstNamed,
    ] {
        record(Entry::Report {
            plane: project.path().to_path_buf(),
            report: a_report_in(1, crate::state::Event::Stop, "conversation-a"),
            followed,
            begun: Some(crate::reopen::mint()),
        })
        .expect("it is recorded");
    }

    assert_eq!(runs_started_in(data.path()), vec![RUN.to_owned()]);
    assert_eq!(
        hook_lines_in(data.path()),
        vec![("hook.stop".to_owned(), Some(RUN.to_owned())); 2]
    );
}

#[test]
fn a_move_the_window_says_of_a_line_naming_no_conversation_begins_no_run() {
    // Only a conversation the line names can be one the chat moved onto (#3394).
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());

    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report(1, crate::state::Event::Stop),
        followed: crate::eventlog::Followed::Moved,
        begun: Some(crate::reopen::mint()),
    })
    .expect("it is recorded");

    assert_eq!(runs_started_in(data.path()), vec![RUN.to_owned()]);
    assert_eq!(hook_lines_in(data.path()).len(), 1);
}

#[test]
fn a_line_naming_another_conversation_than_its_runs_is_a_move_though_the_window_said_first_named() {
    // A run is a stretch of one conversation (ADR 0066): a line naming another than the run's,
    // which the window's board took for the chat's first, begins the run that follows (#3394),
    // under an id the host mints.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());

    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report_in(1, crate::state::Event::SessionStart, "conversation-b"),
        followed: crate::eventlog::Followed::FirstNamed,
        begun: None,
    })
    .expect("it is recorded");

    let started = runs_started_in(data.path());
    assert_eq!(started.len(), 2, "{started:?}");
    assert_eq!(
        hook_lines_in(data.path()),
        vec![("hook.sessionstart".to_owned(), Some(started[1].clone()))]
    );
}

#[test]
fn a_move_and_a_first_name_the_window_says_where_they_can_be_are_taken() {
    // The window's board decides while it holds the project: a move onto another conversation
    // is taken with the run it named, and a first name keeps the run (#3394).
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, None);
    a_run_begun_in(
        &log,
        project.path(),
        2,
        "01K6W0RKRUN00000000000002B",
        Some("conversation-a"),
    );
    let record = hook_lines_recorded(log, project.path());
    let cleared = crate::reopen::mint();

    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report_in(1, crate::state::Event::SessionStart, "conversation-x"),
        followed: crate::eventlog::Followed::FirstNamed,
        begun: None,
    })
    .expect("it is recorded");
    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report_in(2, crate::state::Event::SessionStart, "conversation-b"),
        followed: crate::eventlog::Followed::Moved,
        begun: Some(cleared.clone()),
    })
    .expect("it is recorded");

    assert_eq!(
        runs_started_in(data.path()),
        vec![
            RUN.to_owned(),
            "01K6W0RKRUN00000000000002B".to_owned(),
            cleared
        ]
    );
}

#[test]
fn a_run_a_clear_begins_is_never_under_an_id_the_log_held_before_its_writer_opened_it() {
    // The log's writer knows only the runs it began itself, so a run the log held before the
    // host opened it is told by its id's time (#3394): an id minted before the log's newest
    // event is not taken, and the line is still recorded under a run the writer mints.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let old = crate::reopen::mint();
    {
        let before = a_log_in(data.path());
        a_run_begun(&before, project.path(), 7, &old);
    }
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());

    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report_in(1, crate::state::Event::SessionStart, "conversation-b"),
        followed: crate::eventlog::Followed::Moved,
        begun: Some(old.clone()),
    })
    .expect("it is recorded");

    let started = runs_started_in(data.path());
    assert_eq!(started.len(), 3, "{started:?}");
    assert_ne!(started[2], old);
    assert!(ulid::Ulid::from_string(&started[2]).is_ok(), "{started:?}");
}

#[test]
fn a_run_a_clear_begins_is_never_under_an_id_of_a_run_that_ended_since_the_writer_opened() {
    // A run superseded by a clear is no current run, and its id is still the log's (#3394).
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let log = a_log_in(data.path());
    let first = crate::reopen::mint();
    a_run_begun_in(&log, project.path(), 1, &first, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());
    let second = crate::reopen::mint();

    for (conversation, begun) in [("conversation-b", &second), ("conversation-c", &first)] {
        record(Entry::Report {
            plane: project.path().to_path_buf(),
            report: a_report_in(1, crate::state::Event::SessionStart, conversation),
            followed: crate::eventlog::Followed::Moved,
            begun: Some(begun.clone()),
        })
        .expect("it is recorded");
    }

    let started = runs_started_in(data.path());
    assert_eq!(started.len(), 3, "{started:?}");
    assert_eq!(started[1], second);
    assert!(started[2] != first && started[2] != second, "{started:?}");
}

#[test]
fn a_run_a_clear_begins_is_not_under_an_id_minted_within_the_clocks_margin_of_the_logs_newest() {
    // The window and the host keep time apart (#3394): an id minted only just after the newest
    // event the log held as its writer opened it may have been one of the log's by the other
    // clock, so the writer mints the run's id.
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    {
        let before = a_log_in(data.path());
        a_run_begun(&before, project.path(), 7, &crate::reopen::mint());
    }
    let log = a_log_in(data.path());
    a_run_begun_in(&log, project.path(), 1, RUN, Some("conversation-a"));
    let record = hook_lines_recorded(log, project.path());
    let named = crate::reopen::mint();

    record(Entry::Report {
        plane: project.path().to_path_buf(),
        report: a_report_in(1, crate::state::Event::SessionStart, "conversation-b"),
        followed: crate::eventlog::Followed::Moved,
        begun: Some(named.clone()),
    })
    .expect("it is recorded");

    let started = runs_started_in(data.path());
    assert_eq!(started.len(), 3, "{started:?}");
    assert_ne!(started[2], named);
}
#[test]
fn the_log_is_read_from_a_cursor_as_a_link_reads_it_and_says_where_it_ends() {
    use purlis_host::Record;
    let dir = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let log = a_log_in(dir.path());
    a_run_begun(&log, root.path(), 1, "01K6W0RKRUN0000000000000AA");

    let (device, end) = log.log_end().unwrap();
    assert_eq!(device, DEVICE);
    assert!(end >= 1, "{end}");
    let mut from_the_end = log.read_log(end).unwrap();
    assert!(
        from_the_end.read().unwrap().is_empty(),
        "nothing after the end yet"
    );
    let mut from_the_start = log.read_log(0).unwrap();

    a_run_begun(&log, root.path(), 2, "01K6W0RKRUN0000000000000BB");

    let after_the_end: Vec<u64> = from_the_end
        .read()
        .unwrap()
        .into_iter()
        .map(|pushed| match pushed {
            session::Pushed::Event(event) => {
                assert_eq!(event.device_id, DEVICE);
                event.seq
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(!after_the_end.is_empty());
    assert!(
        after_the_end.iter().all(|seq| *seq > end),
        "{after_the_end:?}"
    );
    assert_eq!(
        from_the_start.read().unwrap().len() as u64,
        end + after_the_end.len() as u64,
        "every line from the start"
    );
}

/// The environment a chat's start wires a forge route into, for `github.com`, with `count` as
/// the number of git settings it says it holds.
fn a_routed_environment(count: &str) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let helper = format!(
        "!/somewhere/purlis {}",
        crate::forge::gitcredential::SENTINEL_HELPER_ARG
    );
    [
        (crate::forge::gitcredential::SENTINEL_ENV, "the-sentinel"),
        ("GIT_CONFIG_COUNT", count),
        ("GIT_CONFIG_KEY_0", "credential.https://github.com.helper"),
        ("GIT_CONFIG_VALUE_0", helper.as_str()),
        ("GIT_CONFIG_KEY_1", "http.https://github.com/.sslCAInfo"),
        ("GIT_CONFIG_VALUE_1", "/somewhere/ca.pem"),
        ("GIT_CONFIG_KEY_2", "http.https://github.com/.proxy"),
        ("GIT_CONFIG_VALUE_2", "http://127.0.0.1:43001"),
    ]
    .into_iter()
    .map(|(key, value)| (key.into(), value.into()))
    .collect()
}

/// **A runner chat's forge route is read from the environment its start was composed with**
/// (#9923): its host's git for it goes through the chat's own proxy with its sentinel, the
/// helper being this binary. One git cannot use is a refusal, and none is none.
#[test]
fn a_chats_route_is_read_from_its_start_and_one_git_cannot_use_is_refused() {
    let routed = route_in(&a_routed_environment("3"))
        .expect("the start wired a route")
        .expect("a route git can use");
    let (config, pass) = routed.parts();
    assert!(
        pass.iter().any(
            |(key, value)| key == crate::forge::gitcredential::SENTINEL_ENV
                && value == "the-sentinel"
        ),
        "{pass:?}"
    );
    assert!(
        pass.iter()
            .any(|(key, value)| key == "HTTPS_PROXY" && value == "http://127.0.0.1:43001"),
        "{pass:?}"
    );
    let exe = std::env::current_exe().unwrap();
    assert!(
        config.iter().any(
            |setting| setting.starts_with("credential.https://github.com.helper=")
                && setting.contains(&*exe.to_string_lossy())
        ),
        "{config:?}"
    );

    // It says it holds a setting it does not.
    assert!(matches!(route_in(&a_routed_environment("4")), Some(Err(_))));
    // No sentinel: no route was wired.
    let unrouted: Vec<_> = a_routed_environment("3")
        .into_iter()
        .filter(|(key, _)| key != crate::forge::gitcredential::SENTINEL_ENV)
        .collect();
    assert!(route_in(&unrouted).is_none());
}

/// **A route wired into a chat purlis's own wrap runs is read from what the wrap carries**
/// (#10019): on a Linux runner every sandboxed chat runs in the wrap, which starts with the chat's
/// environment carried under names of its own (#2460), so its host found no route in it and
/// refused every `purlis worktree update` as having none. One git cannot use is still refused,
/// and a carried environment with no route still has none.
#[test]
fn a_route_in_a_chat_purlis_wraps_is_read_from_what_its_wrap_carries() {
    let carried = |env: Vec<(std::ffi::OsString, std::ffi::OsString)>| {
        let mut with_the_terminal = vec![("TERM".into(), "xterm-256color".into())];
        with_the_terminal.extend(env);
        purlis_linux_sandbox::carried::carried(with_the_terminal)
    };

    let routed = route_in(&carried(a_routed_environment("3")))
        .expect("the start wired a route")
        .expect("a route git can use");
    let (_, pass) = routed.parts();
    assert!(
        pass.iter().any(
            |(key, value)| key == crate::forge::gitcredential::SENTINEL_ENV
                && value == "the-sentinel"
        ),
        "{pass:?}"
    );

    assert!(matches!(
        route_in(&carried(a_routed_environment("4"))),
        Some(Err(_))
    ));
    let unrouted: Vec<_> = a_routed_environment("3")
        .into_iter()
        .filter(|(key, _)| key != crate::forge::gitcredential::SENTINEL_ENV)
        .collect();
    assert!(route_in(&carried(unrouted)).is_none());
}

/// #10269: a project opened by a host that takes a chat back keeps the chat's keys, and records
/// what it spooled meanwhile under the run it is in, though no reopen record names it.
#[cfg(unix)]
#[test]
fn a_chat_that_ran_on_keeps_its_keys_and_what_it_spooled_is_its_runs() {
    use crate::hookwire::spool;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = project.path();
    let app = root.join(".purlis").join("app");
    std::fs::create_dir_all(&app).unwrap();
    let socket = app.join("hooks.sock");
    let dir = spool::dir_for(&socket);
    let tokens = crate::hookwire::ChatTokens::spooling_into(dir.clone());
    let token = tokens.issue(4).unwrap();
    tokens.issue(5).unwrap();
    // Chat 6 is one the project's home started (#10618).
    tokens.issue(6).unwrap();
    let homes = crate::homechats::path(root);
    std::fs::create_dir_all(homes.parent().unwrap()).unwrap();
    std::fs::write(
        homes,
        r#"{"v":1,"chats":[{"id":"01K6W0RKER000000000000000C","number":6}]}"#,
    )
    .unwrap();
    let line = a_report(4, crate::state::Event::Stop);
    spool::append(&dir, 4, &token, &line).expect("spooled");
    let log = a_log_in(logs.path());

    drain_at_open_beside(
        &socket,
        root,
        log.recorder().as_deref(),
        &[RanOn {
            number: 4,
            chat: "01K6W0RKER000000000000000B".into(),
            run: Some("01K6W0RKRUN00000000000000B".into()),
            token: None,
            folder: None,
            process: std::process::id(),
            sandboxed: false,
            prompt: None,
        }],
        &|_| {},
    );

    assert_eq!(spool::chats_with_keys(&dir).unwrap(), [4, 6]);
    assert!(crate::hookwire::armed::ArmedKey::read(&socket, 4).is_some());
    let recorded = crate::eventlog::read(logs.path()).expect("the log reads");
    assert!(
        recorded
            .iter()
            .any(|event| event.run.as_deref() == Some("01K6W0RKRUN00000000000000B")),
        "{recorded:?}"
    );
}

/// #10618: whose key is an ended chat's cannot be told, so none goes.
#[cfg(unix)]
#[test]
fn no_key_goes_where_the_chats_of_the_projects_home_cannot_be_read() {
    use crate::hookwire::spool;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = project.path();
    let app = root.join(".purlis").join("app");
    std::fs::create_dir_all(&app).unwrap();
    let socket = app.join("hooks.sock");
    let dir = spool::dir_for(&socket);
    let tokens = crate::hookwire::ChatTokens::spooling_into(dir.clone());
    tokens.issue(6).unwrap();
    let homes = crate::homechats::path(root);
    std::fs::create_dir_all(homes.parent().unwrap()).unwrap();
    std::fs::write(&homes, "not json").unwrap();
    let log = a_log_in(logs.path());
    let drains = || drain_at_open_beside(&socket, root, log.recorder().as_deref(), &[], &|_| {});

    drains();
    assert_eq!(spool::chats_with_keys(&dir).unwrap(), [6]);

    std::fs::remove_file(&homes).unwrap();
    drains();
    assert!(spool::chats_with_keys(&dir).unwrap().is_empty());
}

/// What the looks of a host whose log is in `logs` found, as a window reads each.
#[cfg(unix)]
fn what_looks_found(logs: &Path) -> Vec<session::Event> {
    crate::eventlog::read(logs)
        .expect("the log reads")
        .into_iter()
        .filter(|event| event.kind == crate::sandbox::arrived::AUDITED)
        .map(|event| serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap())
        .collect()
}

/// Waits until the looks of a host whose log is in `logs` found `many`.
#[cfg(unix)]
fn once_looks_found(logs: &Path, many: usize) -> Vec<crate::sandbox::arrived::relayed::Relayed> {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let found = what_looks_found(logs);
        if found.len() >= many {
            return found
                .iter()
                .map(|event| {
                    crate::sandbox::arrived::relayed::Relayed::of(event).expect("a finding")
                })
                .collect();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{many} were not found: {found:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// #10542: a sandboxed chat that ran on from the last host is looked at as its project's channel
/// opens, since its turn may have ended while no host heard it, and at its turns' ends from then
/// on, also where the last host did not say its folder. One this host has no record of is told as a
/// check that is incomplete.
#[cfg(unix)]
#[test]
fn a_chat_that_ran_on_is_looked_at_as_its_channel_opens_and_at_its_turns_ends() {
    use crate::sandbox::arrived;
    use purlis_host::Hear as _;
    const RECORDED: &str = "01K6W0RKER000000000000000D";
    const NOT_RECORDED: &str = "01K6W0RKER000000000000000E";
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let folder = root.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let watched = arrived::Watched {
        folders: vec![folder.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&root, RECORDED, None, &watched).unwrap();
    std::fs::write(folder.join(".mcp.json"), "{}\n").unwrap();
    let token = crate::hookwire::ChatToken::from("a-token-of-its-own");
    let hear = HookChannels::keeping(a_log_in(logs.path())).looking_at_folders();
    let ran_on = |number, chat: &str, run: Option<&str>, token| RanOn {
        number,
        chat: chat.into(),
        run: run.map(str::to_owned),
        token,
        folder: None,
        process: std::process::id(),
        sandboxed: true,
        prompt: None,
    };
    hear.ran_on.lock().unwrap().insert(
        root.clone(),
        vec![
            ran_on(
                4,
                RECORDED,
                Some("01K6W0RKRUN00000000000000D"),
                Some(token.clone()),
            ),
            ran_on(5, NOT_RECORDED, None, None),
        ],
    );
    let _channel = hear
        .open("01J9PRJCT00000000000000000", &root, Arc::new(|_, _| false))
        .expect("it opens")
        .expect("a channel");

    let found = once_looks_found(logs.path(), 2);
    let of = |chat: &str| found.iter().find(|one| one.chat == chat).expect(chat);
    assert_eq!(of(RECORDED).paths, ["work/.mcp.json"]);
    assert!(!of(RECORDED).cut_short);
    assert!(of(NOT_RECORDED).paths.is_empty());
    assert!(of(NOT_RECORDED).cut_short);

    std::fs::write(folder.join(".envrc"), "x\n").unwrap();
    let _ = crate::hookwire::send(
        &socket_for(Some(&root)).socket,
        Some(&token),
        &a_report(4, crate::state::Event::Stop),
    );
    let found = once_looks_found(logs.path(), 3);
    assert_eq!(found[2].chat, RECORDED);
    assert_eq!(found[2].paths, ["work/.envrc"]);
}

/// #10542: a runner's host looks at a sandboxed chat's folders as its turn ends, and writes what
/// appeared in its event log, under the chat and for the project a window holds it by. A
/// sub-agent's end is no end of the chat's turn.
#[cfg(unix)]
#[test]
fn a_turns_end_heard_by_a_runners_host_writes_what_appeared_in_its_chats_folders() {
    use crate::sandbox::arrived;
    use purlis_host::Hear as _;
    const CHAT: &str = "01K6W0RKER000000000000000C";
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let folder = root.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let watched = arrived::Watched {
        folders: vec![folder.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&root, CHAT, None, &watched).unwrap();
    let token = crate::hookwire::ChatToken::from("a-token-of-its-own");
    let hear = HookChannels::keeping(a_log_in(logs.path())).looking_at_folders();
    hear.ran_on.lock().unwrap().insert(
        root.clone(),
        vec![RanOn {
            number: 4,
            chat: CHAT.into(),
            run: Some("01K6W0RKRUN00000000000000C".into()),
            token: Some(token.clone()),
            folder: Some(folder.clone()),
            process: std::process::id(),
            // Not looked at as the channel opens, so what is found is found at a turn's end.
            sandboxed: false,
            prompt: None,
        }],
    );
    let _channel = hear
        .open("01J9PRJCT00000000000000000", &root, Arc::new(|_, _| false))
        .expect("it opens")
        .expect("a channel");
    std::fs::write(folder.join(".envrc"), "x\n").unwrap();
    let socket = socket_for(Some(&root)).socket;
    let found = || what_looks_found(logs.path());

    // No window is there to take either line, which is not what is asked here.
    let _ = crate::hookwire::send(
        &socket,
        Some(&token),
        &crate::hookwire::Report {
            agent: Some("a-helper".into()),
            ..a_report(4, crate::state::Event::Stop)
        },
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(found().is_empty(), "a helper's end");
    let _ = crate::hookwire::send(
        &socket,
        Some(&token),
        &a_report(4, crate::state::Event::Stop),
    );

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while found().is_empty() {
        assert!(std::time::Instant::now() < deadline, "nothing was written");
        std::thread::sleep(Duration::from_millis(20));
    }
    let events = found();
    assert_eq!(events.len(), 1, "{events:?}");
    let told = arrived::relayed::Relayed::of(&events[0]).expect("a finding");
    assert_eq!(told.chat, CHAT);
    assert_eq!(told.project, "01J9PRJCT00000000000000000");
    assert_eq!(told.paths, ["work/.envrc"]);
}

/// #10601: what the last host said of a chat's prompt holds in the next one, unless a hook of the
/// chat's kept anything while no host heard it.
#[cfg(unix)]
#[test]
fn a_chat_that_ran_on_has_its_prompt_as_the_last_host_left_it() {
    use purlis_host::{HandedPrompt, Hear as _};
    use session::{PromptHolds, PromptKey};
    type Kept = fn(&Path);
    let rows: [(&str, Kept, PromptHolds); 5] = [
        ("nothing", |_| {}, PromptHolds::Nothing),
        (
            "a line of another chat's",
            |spool| {
                std::fs::create_dir_all(spool.join("5")).unwrap();
                std::fs::write(spool.join("5").join("1.json"), "{}").unwrap();
            },
            PromptHolds::Nothing,
        ),
        (
            "a line half written",
            |spool| {
                std::fs::create_dir_all(spool.join("4")).unwrap();
                std::fs::write(spool.join("4").join("1.part"), "{").unwrap();
            },
            PromptHolds::NotKnown,
        ),
        (
            "a line as an older hook kept it",
            |spool| {
                std::fs::create_dir_all(spool).unwrap();
                std::fs::write(spool.join("4.jsonl"), "{}\n").unwrap();
            },
            PromptHolds::NotKnown,
        ),
        (
            "what cannot be listed",
            |spool| {
                std::fs::create_dir_all(spool).unwrap();
                std::fs::write(spool.join("4"), "").unwrap();
            },
            PromptHolds::NotKnown,
        ),
    ];
    for (what, kept, holds) in rows {
        let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = std::fs::canonicalize(project.path()).unwrap();
        std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
        kept(&crate::hookwire::spool::dir_for(
            &socket_for(Some(&root)).socket,
        ));
        let handed = HandedPrompt {
            holds: PromptHolds::Nothing,
            harness: "codex".into(),
        };
        let ran_on = RanOn {
            number: 4,
            chat: "01K6W0RKER000000000000000B".into(),
            run: None,
            token: None,
            folder: None,
            process: std::process::id(),
            sandboxed: false,
            prompt: Some((handed, PromptKey::of("the-key-of-this-test"))),
        };
        assert!(!format!("{:?}", ran_on.prompt).contains("othing"));
        let hear = HookChannels::keeping(a_log_in(logs.path()));
        let ran_on = vec![ran_on];
        hear.ran_on.lock().unwrap().insert(root.clone(), ran_on);

        let channel = hear
            .open("project", &root, std::sync::Arc::new(|_, _| false))
            .expect("it opens")
            .expect("a channel");

        assert_eq!(channel.prompt_holds(4), holds, "{what}");
    }
}

/// The channel of the project at `root` as the next host opens it: chat 4 ran on, and its prompt
/// was known to be empty.
#[cfg(unix)]
fn opened_with_a_chat_that_ran_on(logs: &Path, root: &Path, sandboxed: bool) -> HookChannel {
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let handed = purlis_host::HandedPrompt {
        holds: session::PromptHolds::Nothing,
        harness: "codex".into(),
    };
    let ran_on = RanOn {
        number: 4,
        chat: "01K6W0RKER000000000000000B".into(),
        run: None,
        token: None,
        folder: None,
        process: std::process::id(),
        sandboxed,
        prompt: Some((handed, session::PromptKey::of("the-key-of-this-test"))),
    };
    let hear = HookChannels::keeping(a_log_in(logs));
    let ran_on = vec![ran_on];
    hear.ran_on
        .lock()
        .unwrap()
        .insert(root.to_path_buf(), ran_on);
    let channel = hear
        .opened("project", root, Arc::new(|_, _| false))
        .expect("it opens");
    let opened = crate::state::Move::Opened {
        reports_its_process: false,
        conversation: None,
        kept_from_the_window: false,
    };
    assert!(
        channel
            .board
            .moved(4, serde_json::to_value(opened).unwrap())
    );
    channel
}

/// #10601: a hook that found no host keeps its line a moment later, which may be after this host
/// looked. Whichever finds it, a look or a drain, and whatever line it is, the prompt is not known.
#[cfg(unix)]
#[test]
fn a_line_kept_after_the_next_host_looked_leaves_the_prompt_not_known() {
    use crate::hookwire::spool;
    use crate::state::Event;
    use purlis_host::Channel as _;
    use session::PromptHolds;
    for event in [Event::Notification, Event::UserPromptSubmit, Event::Stop] {
        for is_drained in [false, true] {
            let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let root = std::fs::canonicalize(project.path()).unwrap();
            let channel = opened_with_a_chat_that_ran_on(logs.path(), &root, false);
            assert_eq!(channel.prompt_holds(4), PromptHolds::Nothing);
            let dir = spool::dir_for(&channel.socket);
            let token = channel.tokens.issue(4).unwrap();
            spool::append(&dir, 4, &token, &a_report(4, event)).expect("spooled");
            if is_drained {
                channel.session_is_over(4);
                assert!(!spool::may_hold_lines(&dir, 4), "no look finds it now");
            }

            assert_eq!(
                channel.prompt_holds(4),
                PromptHolds::NotKnown,
                "{event:?}, drained: {is_drained}"
            );
        }
    }
}

/// #10601: its hooks run in its sandbox, which denies them the spool, so a line of theirs that no
/// host took leaves nothing to find.
#[cfg(unix)]
#[test]
fn a_sandboxed_chats_prompt_is_not_known_until_its_turn_ends_or_its_session_starts_here() {
    use crate::state::Event;
    use purlis_host::Channel as _;
    use session::PromptHolds;
    for (event, holds) in [
        (Event::Notification, PromptHolds::NotKnown),
        (Event::Stop, PromptHolds::Nothing),
        (Event::SessionStart, PromptHolds::Nothing),
    ] {
        let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = std::fs::canonicalize(project.path()).unwrap();
        let channel = opened_with_a_chat_that_ran_on(logs.path(), &root, true);
        assert_eq!(channel.prompt_holds(4), PromptHolds::NotKnown);

        let hearing = channel.relaying.hearing(Arc::clone(&channel.tokens));
        // Refused, as no window is there to take it: this host has heard it all the same.
        let _ = (hearing.each)(a_report(4, event));

        assert_eq!(channel.prompt_holds(4), holds, "{event:?}");
    }
}

/// #11121: with no window each line this host hears is kept by its hook too. None of those copies is a
/// line that anyone missed, before they are drained and after.
#[cfg(unix)]
#[test]
fn with_no_window_a_chats_prompt_is_known_once_its_turn_ended_here() {
    use crate::hookwire::{Delivered, deliver, spool};
    use crate::state::Event;
    use purlis_host::Channel as _;
    use session::PromptHolds;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    let channel = opened_with_a_chat_that_ran_on(logs.path(), &root, false);
    let token = channel.tokens.issue_to_this_process(4).unwrap();
    let dir = spool::dir_for(&channel.socket);

    for event in [Event::UserPromptSubmit, Event::Stop] {
        let kept = deliver(&channel.socket, Some(&token), &a_report(4, event)).expect("kept");
        assert!(matches!(kept, Delivered::Spooled(_)), "{event:?}");
    }
    assert_eq!(channel.prompt_holds(4), PromptHolds::Nothing);

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while spool::holds_lines(&dir, 4) {
        assert!(std::time::Instant::now() < deadline, "it is not drained");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(channel.prompt_holds(4), PromptHolds::Nothing, "drained");
}

/// #10601: a line this host hears once it handed a prompt on is never heard by the next, so what was
/// handed on is taken back, whatever the line is.
#[cfg(unix)]
#[test]
fn whatever_is_heard_of_a_chat_takes_back_what_its_prompt_was_handed_on_with() {
    use crate::harness::hooked::Source;
    use crate::hookwire::permission::PermissionAsked;
    use crate::hookwire::{Doing, Hearing};
    use purlis_host::Channel as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    type Says = fn(&Hearing, u32);
    let rows: [(&str, Says); 3] = [
        ("a report", |hearing, chat| {
            let _ = (hearing.each)(a_report(chat, crate::state::Event::Notification));
        }),
        ("a tool that begins", |hearing, chat| {
            (hearing.doing)(Doing {
                chat,
                doing: crate::doing::Said::Began {
                    kind: crate::doing::Kind::Command,
                    name: None,
                },
                agent: None,
                helpers_unnamed: false,
                speaker: Default::default(),
            });
        }),
        ("a permission it asks for", |hearing, chat| {
            let _ = (hearing.permission)(PermissionAsked {
                chat,
                permission_request: Source::ClaudeCode,
                payload: serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
                ran_for_ms: None,
                speaker: Default::default(),
            });
        }),
    ];
    for (what, says) in rows {
        let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = std::fs::canonicalize(project.path()).unwrap();
        let channel = opened_with_a_chat_that_ran_on(logs.path(), &root, false);
        let hearing = channel.relaying.hearing(Arc::clone(&channel.tokens));
        // At rest on the board, or nothing of its prompt is handed on.
        let _ = (hearing.each)(a_report(4, crate::state::Event::SessionStart));
        let taken_back = Arc::new(AtomicUsize::new(0));
        let counts = Arc::clone(&taken_back);
        let heard = Box::new(move || {
            counts.fetch_add(1, Ordering::SeqCst);
        });
        assert!(channel.prompt_to_keep(4, heard).is_some(), "{what}");

        says(&hearing, 5);
        assert_eq!(taken_back.load(Ordering::SeqCst), 0, "{what}: another's");
        says(&hearing, 4);
        assert_eq!(taken_back.load(Ordering::SeqCst), 1, "{what}");
        says(&hearing, 4);
        assert_eq!(taken_back.load(Ordering::SeqCst), 1, "{what}: once");
    }
}

/// #10269, #10429: a chat the last host left running has its share of the runner's memory from the
/// moment its project's channel opens, as one started here has, until the project is let go of.
#[cfg(target_os = "linux")]
#[test]
fn a_chat_that_ran_on_has_its_share_of_the_runners_memory() {
    use crate::runnermemory::{Sharing, System};
    use purlis_host::Hear as _;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    // Ends as its input closes, which it does with this test.
    let mut program = std::process::Command::new("cat");
    program
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null());
    let mut program = crate::forklock::spawn(&mut program).unwrap();
    let sharing = Sharing::default();
    let hear = HookChannels {
        sharing: Some(sharing.clone()),
        ..HookChannels::keeping(a_log_in(logs.path()))
    };
    hear.ran_on.lock().unwrap().insert(
        root.clone(),
        vec![RanOn {
            number: 4,
            chat: "01K6W0RKER000000000000000B".into(),
            run: None,
            token: None,
            folder: None,
            process: program.id(),
            sandboxed: false,
            prompt: None,
        }],
    );

    let channel = hear
        .open("project", &root, std::sync::Arc::new(|_, _| false))
        .expect("it opens")
        .expect("a channel");

    let shares: Vec<_> = sharing
        .chats()
        .into_iter()
        .map(|(owner, leader)| (owner.chat, leader))
        .collect();
    assert_eq!(shares, [(4, System::this().leader(program.id()).unwrap())]);
    drop(channel);
    assert_eq!(sharing.chats(), []);

    drop(program.stdin.take());
    program.wait().unwrap();
}

/// #10773: the channel a host opens tells its project's home which link holds it and which let it
/// go, so a window that takes the project over is waited for.
#[test]
fn the_home_is_told_by_its_channel_as_one_window_takes_over_from_another() {
    use crate::decider::{ChatFacts, Decides, Telling};
    use crate::hookwire::{Ask, AttendanceAsk};
    use purlis_host::{Asking, Decide as _, Decided, Hear as _};

    struct NoBoard;
    impl Asking for NoBoard {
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

    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let channel = HookChannels::keeping(a_log_in(logs.path()))
        .open("project", &root, std::sync::Arc::new(|_, _| false))
        .expect("it opens")
        .expect("a channel");
    let home = Decides::default().open("project", &root).expect("a home");
    channel.decides_with(std::sync::Arc::clone(&home));
    let answers = || {
        let ask = Ask::Attendance(AttendanceAsk {
            chat: 4,
            unattended: false,
            claude_code_mode: None,
        });
        home.decide(&serde_json::to_value(ask).unwrap(), &NoBoard) != Decided::NotMine
    };
    let every_chat = || {
        serde_json::to_value(Telling {
            whole: true,
            chats: vec![ChatFacts {
                chat: 4,
                attendance: Some(crate::attendance::Fact::at_start(
                    crate::attendance::Begun::Person,
                    Some(crate::harness::Harness::ClaudeCode),
                    &[],
                )),
                ..ChatFacts::default()
            }],
            ..Telling::default()
        })
        .unwrap()
    };

    channel.link_takes(1);
    channel.home_told(1, every_chat()).unwrap();
    channel.link_takes(2);
    assert!(answers(), "the window that told it is there");
    channel.link_leaves(1);
    assert!(!answers(), "and now it is not");
    channel.home_told(1, every_chat()).unwrap_err();
    channel.home_told(2, every_chat()).unwrap();
    assert!(answers());
    // The next takes over with the last one gone already.
    channel.link_leaves(2);
    channel.link_takes(3);
    assert!(!answers());
}

/// #10619: the channel a host opens hands its project's home what the window masks, tells it as a
/// chat starts and as a line that may hand a chat a value goes to the window, and names it each
/// chat whose value no window took.
#[test]
fn a_channel_tells_its_home_what_its_window_masks_and_what_may_put_that_out_of_date() {
    use crate::decider::word::Said;
    use crate::decider::{ChatFacts, Decides, HomeHolds, Telling};
    use crate::hookwire::relay::{Heard, Replied};
    use crate::hookwire::{Answer, Ask, Asking, ChatToken, VaultValueReadAsk};
    use crate::secrets::seen::given::Masks;
    use purlis_host::{Channel, Decide as _, Decider, Hear as _};
    use std::sync::OnceLock;
    const CHAT: u32 = 4;
    const LINK: u64 = 1;

    fn relied_on(home: &dyn Decider) -> bool {
        let facts = home.chat(CHAT).expect("the home has it");
        let facts: ChatFacts = serde_json::from_value(facts).unwrap();
        facts.masks_know
    }

    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let home = Decides::as_the_app(|| {})
        .open("project", &root)
        .expect("a home");
    // The window takes no value, and notes each line, and whether the home relied on its masks as it
    // came.
    let opened: Arc<OnceLock<Arc<dyn Channel>>> = Arc::default();
    let as_it_came: Arc<Mutex<Vec<(&str, bool)>>> = Arc::default();
    let hand_on: purlis_host::HandOn = {
        let (home, opened) = (Arc::clone(&home), Arc::clone(&opened));
        let as_it_came = Arc::clone(&as_it_came);
        Arc::new(move |id, heard| {
            let heard: Heard = serde_json::from_value(heard).unwrap();
            let line = match &heard {
                Heard::Ask {
                    ask: Ask::VaultValueRead(_),
                    ..
                } => "read",
                Heard::ValueUntaken(untaken) if untaken.chat == CHAT => "its chat named",
                other => panic!("{other:?}"),
            };
            as_it_came.lock().unwrap().push((line, relied_on(&*home)));
            // Only a question is answered.
            if line != "read" {
                return true;
            }
            let channel = Arc::clone(opened.get().expect("it is open"));
            std::thread::spawn(move || {
                let why = "no room".to_owned();
                let reply = Replied::Answer(Answer::No { why });
                channel.replied(id, serde_json::to_value(reply).unwrap());
            });
            true
        })
    };
    let channel = HookChannels::keeping(a_log_in(logs.path()))
        .open("project", &root, hand_on)
        .expect("it opens")
        .expect("a channel");
    assert!(opened.set(Arc::clone(&channel)).is_ok());
    channel.decides_with(Arc::clone(&home));
    let tells = |telling: Telling| -> HomeHolds {
        let told = channel.home_told(LINK, serde_json::to_value(telling).unwrap());
        serde_json::from_value(told.expect("it is taken")).unwrap()
    };
    let list = Masks::default().as_a_list(None);
    let says_that_is_all = || {
        let holds = tells(Telling::default());
        let said = Said {
            list: list.name.clone(),
            ended: holds.lines_ended.expect("it takes masks"),
            last: false,
        };
        tells(Telling {
            word: Some(said),
            ..Telling::default()
        });
        assert!(relied_on(&*home));
    };

    channel.link_takes(LINK);
    tells(Telling {
        whole: true,
        chats: vec![ChatFacts {
            chat: CHAT,
            masks_know: true,
            ..ChatFacts::default()
        }],
        ..Telling::default()
    });
    for part in &list.parts {
        let part = serde_json::to_string(part).unwrap();
        let taken = channel.home_takes_masks(LINK, &part);
        taken.expect("the home has it");
    }
    says_that_is_all();

    let reporting = channel.report_to(CHAT).unwrap();
    channel.bind(CHAT, std::process::id());
    assert!(!relied_on(&*home), "a chat started");
    says_that_is_all();

    let read = Ask::VaultValueRead(VaultValueReadAsk {
        chat: CHAT,
        value: "read-with-a-window-with-no-room-Hd6".to_owned(),
        kept_at_home: None,
    });
    let token = ChatToken::from(reporting.token.as_str());
    let answer = Asking::on(Path::new(&reporting.socket), Some(token))
        .and_then(|mut asking| asking.ask(&read, std::time::Duration::from_secs(10)))
        .expect("it is answered");
    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    let came = [("read", false), ("its chat named", false)];
    assert_eq!(*as_it_came.lock().unwrap(), came);
    assert_eq!(tells(Telling::default()).untaken, [(CHAT, None)]);
}

/// #10601: what the host types into a chat reaches what it keeps of that chat's prompt, from the
/// chat's start, and so do keys that never arrived.
#[test]
fn the_channel_follows_what_is_typed_into_a_chat_from_its_start() {
    use crate::dispatched::InPrompt;
    use purlis_host::Channel as _;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let channel = HookChannels::keeping(a_log_in(logs.path()))
        .opened("project", &root, std::sync::Arc::new(|_, _| false))
        .expect("it opens");
    assert_eq!(channel.prompts.left(4), InPrompt::NotSeen);

    channel.bind(4, std::process::id());
    assert_eq!(channel.prompts.left(4), InPrompt::Nothing);
    channel.typed(4, Some(session::Whose::Person), b"x");
    assert_eq!(channel.prompts.left(4), InPrompt::Words);
    channel.typed(4, Some(session::Whose::Person), b"\x7f");
    assert_eq!(channel.prompts.left(4), InPrompt::Nothing);
    channel.not_typed(4);
    assert_eq!(channel.prompts.left(4), InPrompt::NotKnown);
}

/// #10601: the line held until Enter is in nothing the next host is handed, and goes with the chat.
#[test]
fn the_line_being_typed_is_in_nothing_the_next_host_is_handed() {
    use crate::dispatched::InPrompt;
    use purlis_host::Channel as _;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let channel = HookChannels::keeping(a_log_in(logs.path()))
        .opened("project", &root, std::sync::Arc::new(|_, _| false))
        .expect("it opens");
    let key = "5f".repeat(32);
    channel.starts_with(
        4,
        &[
            (crate::hookwire::HARNESS_ENV.into(), "claude-code".into()),
            (crate::hookwire::PROMPT_KEY_ENV.into(), key.into()),
        ],
    );
    channel.bind(4, std::process::id());
    // Its session starts, by a board that has heard from it.
    let started = crate::hookwire::relay::Heard::Report(crate::hookwire::Report {
        conversation: crate::hookwire::Conversation::Named("its-own".to_owned()),
        pid: Some(4004),
        ..a_report(4, crate::state::Event::SessionStart)
    });
    let mut board = crate::state::Board::new();
    board.opened(4, Some(crate::harness::Harness::ClaudeCode), None);
    board.hear_at(&started, 0);
    let now = std::time::Instant::now();
    channel.prompts.heard(4, &started, now, &board);
    channel.typed(4, Some(session::Whose::Person), b"made-up");
    assert_eq!(channel.prompts.left(4), InPrompt::Words);
    assert!(channel.prompts.holds_words(4), "held for the proof");

    let handed = channel.to_keep(4).map(|kept| kept.to_string());
    assert!(!handed.unwrap_or_default().contains("made-up"));
    channel.forget(4);
    assert_eq!(channel.prompts.left(4), InPrompt::NotSeen);
}

/// A report of chat 4's own run, whose harness names its conversation and no process.
fn a_report_of_its_run(event: crate::state::Event) -> crate::hookwire::Report {
    crate::hookwire::Report {
        conversation: crate::hookwire::Conversation::Named("its-own".to_owned()),
        ..a_report(4, event)
    }
}

/// A command that chat 4's own run began.
fn a_tool_of_its_run() -> crate::hookwire::Doing {
    crate::hookwire::Doing {
        chat: 4,
        doing: crate::doing::Said::Began {
            kind: crate::doing::Kind::Command,
            name: None,
        },
        agent: None,
        helpers_unnamed: false,
        speaker: crate::hookwire::Speaker {
            pid: None,
            conversation: crate::hookwire::Conversation::Named("its-own".to_owned()),
        },
    }
}

/// Has `board` know chat 4, whose harness names no process.
fn chat_4_is_opened_on(board: &KeptBoard) {
    let opened = crate::state::Move::Opened {
        reports_its_process: false,
        conversation: None,
        kept_from_the_window: false,
    };
    assert!(board.moved(4, serde_json::to_value(opened).unwrap()));
}

/// #11120: the turn's prompt was not heard, and its first tool says that it runs. The host follows the
/// chat's prompt by it, as the window does, whether or not a window takes the line.
#[test]
fn a_turn_that_begins_by_a_tool_is_followed_here_with_a_window_and_with_none() {
    use crate::dispatched::InPrompt;
    use crate::doing::{Kind, Said};
    use crate::hookwire::relay::Heard;
    use crate::hookwire::{Conversation, Doing, Speaker};
    use std::sync::atomic::{AtomicBool, Ordering};
    let own = a_tool_of_its_run;
    let a_helper_s = Doing {
        agent: Some("a-helper".to_owned()),
        ..own()
    };
    let maybe_a_helper_s = Doing {
        helpers_unnamed: true,
        ..own()
    };
    let another_run_s = Doing {
        speaker: Speaker {
            pid: None,
            conversation: Conversation::Named("another".to_owned()),
        },
        ..own()
    };
    let a_helper_begins = Doing {
        doing: Said::Began {
            kind: Kind::Helper,
            name: None,
        },
        ..own()
    };
    let one_came_back = Doing {
        doing: Said::Ended {
            kind: Some(Kind::Command),
        },
        ..own()
    };
    for a_window in [false, true] {
        for (said, left) in [
            (own(), InPrompt::Nothing),
            (a_helper_s.clone(), InPrompt::NotKnown),
            (maybe_a_helper_s.clone(), InPrompt::NotKnown),
            (another_run_s.clone(), InPrompt::NotKnown),
            (a_helper_begins.clone(), InPrompt::NotKnown),
            (one_came_back.clone(), InPrompt::NotKnown),
        ] {
            let what = format!("{said:?}, a window: {a_window}");
            let project = tempfile::tempdir().unwrap();
            let board = KeptBoard::of_project_at(project.path());
            chat_4_is_opened_on(&board);
            let prompts = Arc::new(prompts::Prompts::default());
            prompts.starts_empty(4);
            let takes = Arc::new(AtomicBool::new(false));
            let hand_on: purlis_host::HandOn = {
                let takes = Arc::clone(&takes);
                Arc::new(move |_, _| takes.load(Ordering::SeqCst))
            };
            let hands_on = handing_on_what_prompts_hear(&board, Arc::clone(&prompts), hand_on);
            let started = a_report_of_its_run(crate::state::Event::SessionStart);
            hands_on(1, &Heard::Report(started));
            takes.store(a_window, Ordering::SeqCst);
            let board_says = prompts::chat_is(&board.board(), 4);
            let person = Some(session::Whose::Person);
            let now = std::time::Instant::now();
            prompts.typed(4, person, b"go on\r", now, board_says);
            assert_eq!(prompts.left(4), InPrompt::NotKnown, "{what}: no turn yet");

            assert_eq!(hands_on(2, &Heard::Doing(said)), a_window, "{what}");

            assert_eq!(prompts.left(4), left, "{what}");
        }
    }
}

/// #11120: a tool's line as its hook sends it, over the channel's socket: what it says is taken in by
/// the time the hook is let go.
#[cfg(unix)]
#[test]
fn a_tools_line_over_the_socket_is_taken_in_before_its_hook_is_let_go() {
    use crate::dispatched::InPrompt;
    use purlis_host::Channel as _;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    std::fs::create_dir_all(root.join(".purlis").join("app")).unwrap();
    let channel = HookChannels::keeping(a_log_in(logs.path()))
        .opened("project", &root, Arc::new(|_, _| false))
        .expect("it opens");
    chat_4_is_opened_on(&channel.board);
    channel.bind(4, std::process::id());
    let hearing = channel.relaying.hearing(Arc::clone(&channel.tokens));
    // Refused, as no window is there to take it: this host has heard it all the same.
    let _ = (hearing.each)(a_report_of_its_run(crate::state::Event::SessionStart));
    channel.typed(4, Some(session::Whose::Person), b"go on\r");
    assert_eq!(channel.prompts.left(4), InPrompt::NotKnown);

    let token = channel.tokens.issue_to_this_process(4).unwrap();
    crate::hookwire::tell_doing(&channel.socket, Some(&token), &a_tool_of_its_run()).expect("told");

    assert_eq!(channel.prompts.left(4), InPrompt::Nothing);
}

/// #11120: a tool that begins ends no doubt about a chat taken back in its sandbox. Only its turn's end
/// does.
#[cfg(unix)]
#[test]
fn a_tool_of_a_sandboxed_chat_that_ran_on_leaves_its_prompt_not_known_until_the_turn_ends() {
    use crate::state::Event;
    use purlis_host::Channel as _;
    use session::PromptHolds;
    let (logs, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(project.path()).unwrap();
    let channel = opened_with_a_chat_that_ran_on(logs.path(), &root, true);
    let hearing = channel.relaying.hearing(Arc::clone(&channel.tokens));
    let _ = (hearing.each)(a_report_of_its_run(Event::Notification));
    let speaker = a_tool_of_its_run().speaker;
    assert!(channel.board.board().spoken_by(4, &speaker));

    (hearing.doing)(a_tool_of_its_run());
    assert_eq!(channel.prompt_holds(4), PromptHolds::NotKnown);

    let _ = (hearing.each)(a_report_of_its_run(Event::Stop));
    assert_eq!(channel.prompt_holds(4), PromptHolds::Nothing);
}
