// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};

use super::*;
use crate::harness::Harness;
use crate::hookwire::{Conversation, Report, ToolCall};
use crate::state::{Board, Event, FailedTask, HowFailed, Need, State, Waits};

const CONVERSATION: &str = "0199a2f4-1c2b-7f00-8000-000000000001";
const PID: u32 = 4242;

/// A report of chat `chat`'s own harness, a Claude Code started under [`CONVERSATION`].
fn its_own(chat: u32, event: Event) -> Report {
    Report {
        chat,
        event,
        conversation: Conversation::Named(CONVERSATION.into()),
        pid: Some(PID),
        agent: None,
        detail: crate::state::Detail::default(),
    }
}

/// What a reader of chat `number` sees on `board`: its state, whether it is in the queue, its
/// reasons and rows, and the queue itself. Not when it last moved, which is this process's
/// count.
fn seen(board: &Board, number: u32) -> String {
    format!(
        "{:?} queue={:?} asking={} held={} reports={:?} stopped={:?} needs={:?} refusals={:?} \
         failed={:?} children={:?} turns={} conversation={:?}",
        board.state(number),
        board.needs_you(),
        board.asking(number),
        board.held(number),
        board.reports(number),
        board.stopped_of(number),
        board.needs_of(number),
        board.refusals(number),
        board.failed_tasks(number),
        board.children(number),
        board.turns(number),
        board.conversation(number),
    )
}

/// A board told every move `window` makes, as the session host keeps one (#2194).
fn kept_beside(window: &mut Board) -> Arc<Mutex<Board>> {
    let host = Arc::new(Mutex::new(Board::new()));
    let keeping = Arc::clone(&host);
    window.told_to(Arc::new(move |number, moved: &Move| {
        keeping.lock().unwrap().make(number, moved.clone());
    }));
    host
}

#[test]
fn a_board_told_every_move_of_another_reads_as_that_one_does() {
    let mut window = Board::new();
    let host = kept_beside(&mut window);

    window.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    window.opened(2, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    window.reported(&its_own(1, Event::UserPromptSubmit));
    window.reported_while(&its_own(1, Event::Stop), Waits::default());
    window.reported(&its_own(1, Event::UserPromptSubmit));
    window.reported(&its_own(1, Event::Notification));
    assert!(window.answered_by(1, &crate::harness::hooked::Asker::Chat));
    window.reported(&its_own(1, Event::Stop));
    window.reported(&its_own(2, Event::UserPromptSubmit));
    window.reported_while(
        &its_own(2, Event::Stop),
        Waits {
            tasks: 1,
            ..Waits::default()
        },
    );
    window.reported_back(2, "the task");
    window.stopped_below(2, "another task");
    window.task_failed(
        2,
        FailedTask::new("task-1", "the task", HowFailed::Failed, "it broke"),
    );
    window.commit_refused(1, "a key in config.toml");
    window.needs(1, Need::RootUpdateRefused);
    window.child_heard(1, "helper-1");
    window.ignored(1);
    window.exited(2, Some(0));

    for number in [1, 2] {
        assert_eq!(seen(&host.lock().unwrap(), number), seen(&window, number));
    }
    assert_eq!(window.state(2), State::Done);

    window.closed(1);
    assert_eq!(host.lock().unwrap().needs_you(), window.needs_you());
    assert_eq!(host.lock().unwrap().state(1), State::Unknown);
}

/// #10601: only the host that follows the keys reads the digest, off the line it hears.
#[test]
fn a_board_is_told_of_a_report_without_the_digest_of_its_prompt() {
    let mut board = Board::new();
    let told = Arc::new(Mutex::new(Vec::new()));
    let telling = Arc::clone(&told);
    board.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    board.told_to(Arc::new(move |_, moved: &Move| {
        telling.lock().unwrap().push(moved.clone());
    }));
    let key = crate::skillspan::PromptSalt::of_key(&"5f".repeat(32)).expect("a key");
    let mut sent = its_own(1, Event::UserPromptSubmit);
    sent.detail.whole_prompt = crate::promptline::WholePrompt::of("go on", &key).map(Box::new);
    assert!(sent.detail.whole_prompt.is_some());
    board.reported(&sent);

    let expected = Move::Reported {
        report: its_own(1, Event::UserPromptSubmit),
        waits: Waits::default(),
    };
    assert_eq!(*told.lock().unwrap(), [expected]);
}

#[test]
fn a_board_that_takes_another_whole_reads_as_that_one_does_and_moves_on_from_it() {
    let mut host = Board::new();
    host.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    host.opened(3, Some(Harness::Codex), None);
    host.reported(&its_own(1, Event::UserPromptSubmit));
    host.reported(&its_own(1, Event::Stop));
    host.commit_refused(1, "a key in config.toml");
    host.reported_back(3, "the task");

    // Across the link, as JSON.
    let kept: Kept =
        serde_json::from_value(serde_json::to_value(host.kept()).expect("said")).expect("read");
    let mut window = Board::new();
    window.opened(9, None, None);
    window.keep(kept);

    assert_eq!(window.chats().collect::<Vec<_>>(), vec![1, 3]);
    for number in [1, 3, 9] {
        assert_eq!(seen(&window, number), seen(&host, number));
    }
    assert_eq!(window.needs_you(), vec![1]);
    // Where the host's count stood, so a move made here is later than every one it kept.
    assert_eq!(window.moved_at(1), host.moved_at(1));
    assert!(window.moved_at(3) > 0);
    // The chat's own harness is still the one it adopted: another process's moves nothing.
    let nested = Report {
        pid: Some(PID + 1),
        ..its_own(1, Event::UserPromptSubmit)
    };
    assert!(!window.reported(&nested));
    assert!(window.reported(&its_own(1, Event::UserPromptSubmit)));
    assert_eq!(window.state(1), State::Running);
    assert!(window.moved_at(1) > host.moved_at(3));
}

/// A tool call of chat `chat`'s, as its hook sends one.
fn a_tool_call(chat: u32, decision: crate::hookwire::Decision, rule: Option<&str>) -> ToolCall {
    ToolCall {
        chat,
        tool_hook: "pretooluse".into(),
        tool: Some("Bash".into()),
        call: None,
        args: None,
        decision,
        rule: rule.map(str::to_owned),
        arm: None,
        hook_ms: 1,
        agent: None,
        at_ms: 0,
        skill: None,
    }
}

#[test]
fn with_no_window_the_host_moves_its_board_by_what_the_lines_say() {
    use crate::hookwire::relay::Heard;
    use crate::hookwire::{CommitRefused, Decision, Doing};

    let mut board = Board::new();
    board.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));

    assert!(board.hear(&Heard::Report(its_own(1, Event::UserPromptSubmit))));
    assert!(board.hear(&Heard::Report(its_own(1, Event::Stop))));
    // With nobody to say what it waits on, the end of its turn is the person's.
    assert_eq!(board.state(1), State::Waiting);
    assert_eq!(board.needs_you(), vec![1]);

    assert!(board.hear(&Heard::Refused(CommitRefused {
        chat: 1,
        commit_refused: "a key in config.toml".into(),
    })));
    assert_eq!(board.refusals(1), vec!["a key in config.toml".to_owned()]);

    // A refused root update is the chat's to retry with `purlis worktree update` (#3877): it
    // raises nothing for the person, and neither does any other refusal.
    for rule in [crate::rootupdate::REASON, "another"] {
        assert!(!board.hear(&Heard::Tool(a_tool_call(1, Decision::Deny, Some(rule)))));
    }
    assert_eq!(board.needs_of(1), Vec::<Need>::new());

    assert!(board.hear(&Heard::Tool(ToolCall {
        agent: Some("helper-1".into()),
        ..a_tool_call(1, Decision::Allow, None)
    })));
    assert_eq!(board.children(1).len(), 1);

    // The chat asks mid-turn, and a tool of its own run says it got past the prompt.
    board.hear(&Heard::Report(its_own(1, Event::UserPromptSubmit)));
    board.hear(&Heard::Report(its_own(1, Event::Notification)));
    assert!(board.waits_on_its_prompt(1));
    let speaker = crate::hookwire::Speaker {
        pid: Some(PID),
        conversation: Conversation::Named(CONVERSATION.into()),
    };
    let tool = |doing| {
        Heard::Doing(Doing {
            chat: 1,
            doing,
            agent: None,
            helpers_unnamed: false,
            speaker: speaker.clone(),
        })
    };
    board.hear(&tool(crate::doing::Said::Began {
        kind: crate::doing::Kind::Command,
        name: None,
    }));
    assert!(board.hear(&tool(crate::doing::Said::Ended { kind: None })));
    assert!(!board.waits_on_its_prompt(1));

    // A line that moves no board.
    assert!(!board.hear(&Heard::AskerGone { connection: 3 }));
}

#[test]
fn what_a_chat_last_said_is_kept_beside_and_taken_whole_by_the_next_window() {
    // #4709: the window keeps a chat's last turn-end messages, masked already, and tells the
    // host each change; a window that holds the project again takes them with the board.
    let mut window = Board::new();
    let host = kept_beside(&mut window);
    window.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    window.keep_said(1, &["Which host?".to_owned(), "Should I push?".to_owned()]);
    assert_eq!(
        host.lock().unwrap().said_of(1),
        ["Which host?", "Should I push?"]
    );

    let kept: Kept =
        serde_json::from_value(serde_json::to_value(host.lock().unwrap().kept()).expect("said"))
            .expect("read");
    let mut next = Board::new();
    next.keep(kept);
    assert_eq!(next.said_of(1), ["Which host?", "Should I push?"]);

    // Cleared as the window clears it, and gone with the chat.
    window.keep_said(1, &[]);
    assert!(host.lock().unwrap().said_of(1).is_empty());
    window.keep_said(1, &["Again?".to_owned()]);
    window.closed(1);
    assert!(host.lock().unwrap().said_of(1).is_empty());
}

#[test]
fn with_no_window_the_host_keeps_what_a_turn_ended_saying_masked_and_a_reply_clears_it() {
    use crate::hookwire::relay::Heard;
    use crate::hookwire::{Output, Speaker, TurnOutput};
    let mut board = Board::new();
    board.opened(1, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
    board.hear(&Heard::Report(its_own(1, Event::UserPromptSubmit)));
    board.hear(&Heard::Report(its_own(1, Event::Stop)));
    let token = format!("{}{}", "ghp_", "0123456789abcdefghijABCDEFGHIJ012345");
    let ended = |text: String, speaker: Speaker| {
        Heard::Output(TurnOutput {
            chat: 1,
            turn_output: Output::Final { text },
            speaker,
        })
    };
    // A harness nested in the chat says nothing for it.
    board.hear(&ended("Not mine.".to_owned(), Speaker::default()));
    assert!(board.said_of(1).is_empty());
    let its_run = Speaker {
        pid: Some(PID),
        conversation: Conversation::Named(CONVERSATION.into()),
    };
    board.hear(&ended(format!("Is {token} the one to use?"), its_run));
    let said = board.said_of(1);
    assert_eq!(said.len(), 1);
    assert!(!said[0].contains(&token), "{}", said[0]);
    assert!(said[0].starts_with("Is "), "{}", said[0]);

    // The person's next turn is their answer.
    board.hear(&Heard::Report(its_own(1, Event::UserPromptSubmit)));
    assert!(board.said_of(1).is_empty());
}

#[test]
fn a_board_too_large_for_the_link_with_what_chats_said_is_still_taken_without_it() {
    let mut board = Board::new();
    for chat in 1..=400 {
        board.opened(chat, Some(Harness::ClaudeCode), Some(CONVERSATION.into()));
        board.keep_said(chat, &["word ".repeat(800), "more ".repeat(800)]);
    }
    let lean = board.kept().without_said();
    assert_eq!(lean.chats().count(), 400);
    let read: Kept =
        serde_json::from_value(serde_json::to_value(lean).expect("said")).expect("read");
    let mut next = Board::new();
    next.keep(read);
    assert!(next.said_of(1).is_empty());
    assert_eq!(next.chats().count(), 400);
}

/// A reopen record holding `chats`, each as its number and, for a task, the chat that dispatched
/// it and whether the person asked for it from that chat's tab, its report still due: the
/// records a window keeps of what a chat waits on (#2244).
pub(crate) fn a_record_holding(chats: &[(u32, Option<(u32, bool)>)]) -> crate::reopen::Record {
    use crate::reopen::{Chat, HandedFrom, Mode, Owed, Record};
    Record {
        chats: chats
            .iter()
            .map(|&(number, from)| Chat {
                program: "claude".into(),
                number: Some(number),
                from: from.map(|(asker, by_person)| HandedFrom {
                    chat: asker,
                    id: None,
                    name: format!("chat {asker}"),
                    workspace: crate::active::Place::Workspace("alpha".to_owned()),
                    report: Owed::Due,
                    mode: Mode::Task,
                    depth: 1,
                    root: None,
                    above: None,
                    by_person,
                    long: false,
                    policy: None,
                }),
                ..Default::default()
            })
            .collect(),
        dealt: chats.iter().map(|&(number, _)| number).max().unwrap_or(0),
        ..Default::default()
    }
}

/// A board with `chats` open on it, as the host keeps one a window has left.
fn a_board_with(chats: &[u32]) -> Board {
    let mut board = Board::new();
    for &chat in chats {
        board.make(
            chat,
            Move::Opened {
                reports_its_process: true,
                conversation: Some(CONVERSATION.into()),
                kept_from_the_window: false,
            },
        );
    }
    board
}

/// Whether the host runs chat `number`'s program: every one, for a board whose chats all run
/// on its own machine.
fn every_chat_runs_here(_number: u32) -> bool {
    true
}

/// What says what a chat waits on by `record`, every chat's program run by the host.
fn on_this_host(record: &crate::reopen::Record) -> ByTheRecord<'_> {
    ByTheRecord {
        record,
        runs_here: &every_chat_runs_here,
    }
}

/// Chat `chat`'s turn, begun and ended, heard with no window there by `record`.
fn a_turn_by(board: &mut Board, record: &crate::reopen::Record, chat: u32) {
    for event in [Event::UserPromptSubmit, Event::Stop] {
        heard_by(board, record, chat, event);
    }
}

/// Chat `chat`'s program ended with no window there, as the host's board is told it.
fn ended_by(board: &mut Board, record: &crate::reopen::Record, chat: u32) {
    board.exited(chat, Some(0));
    board.settle_by_the_record(&on_this_host(record));
}

#[test]
fn by_the_record_a_turn_that_ends_while_its_task_works_is_held_until_the_task_ends() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);

    a_turn_by(&mut board, &record, 1);

    assert_eq!(board.state(1), State::Waiting);
    assert!(board.held(1), "{}", seen(&board, 1));
    assert!(board.needs_you().is_empty(), "{}", seen(&board, 1));

    ended_by(&mut board, &record, 2);

    assert!(!board.held(1));
    assert_eq!(board.needs_you(), [1], "nothing is left for it to wait on");
}

#[test]
fn a_window_that_comes_back_takes_the_held_end_and_no_item_while_the_task_works() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut host = a_board_with(&[1, 2]);
    a_turn_by(&mut host, &record, 1);

    // The window's board, as it holds the project again: its own records then say when the
    // task ends, and only its settle, on that end, makes the held end the person's.
    let mut window = Board::new();
    window.keep(host.kept());

    assert!(window.held(1));
    assert!(window.needs_you().is_empty(), "{}", seen(&window, 1));
    window.exited(2, Some(0));
    assert!(window.needs_you().is_empty(), "{}", seen(&window, 1));
    assert!(window.rested(1));
    assert_eq!(window.needs_you(), [1]);
}

#[test]
fn by_the_record_a_tasks_turn_is_held_while_the_chat_that_dispatched_it_is_mid_turn() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);
    heard_by(&mut board, &record, 1, Event::UserPromptSubmit);

    a_turn_by(&mut board, &record, 2);

    assert!(board.held(2), "its next move is its dispatcher's");
    assert!(board.needs_you().is_empty(), "{}", seen(&board, 2));

    ended_by(&mut board, &record, 1);

    assert_eq!(board.needs_you(), [2]);
}

#[test]
fn by_the_record_a_task_the_person_asked_for_holds_nothing() {
    let record = a_record_holding(&[(1, None), (2, Some((1, true)))]);
    let mut board = a_board_with(&[1, 2]);

    a_turn_by(&mut board, &record, 1);
    a_turn_by(&mut board, &record, 2);

    let mut raised = board.needs_you();
    raised.sort_unstable();
    assert_eq!(raised, [1, 2]);
}

#[test]
fn by_the_record_a_task_whose_program_ended_holds_nothing() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);
    ended_by(&mut board, &record, 2);

    a_turn_by(&mut board, &record, 1);

    assert_eq!(board.needs_you(), [1]);
}

#[test]
fn by_the_record_a_task_further_down_still_at_work_holds_the_turn() {
    // 3 was dispatched by 2, which was dispatched by 1: 2 has ended, 3 still works.
    let record = a_record_holding(&[(1, None), (2, Some((1, false))), (3, Some((2, false)))]);
    let mut board = a_board_with(&[1, 2, 3]);
    ended_by(&mut board, &record, 2);

    a_turn_by(&mut board, &record, 1);

    assert!(board.held(1), "{}", seen(&board, 1));
    ended_by(&mut board, &record, 3);
    assert_eq!(board.needs_you(), [1]);
}

#[test]
fn with_no_record_every_end_of_turn_is_the_persons() {
    let mut board = a_board_with(&[1, 2]);

    board.hear(&crate::hookwire::relay::Heard::Report(its_own(
        1,
        Event::UserPromptSubmit,
    )));
    board.hear(&crate::hookwire::relay::Heard::Report(its_own(
        1,
        Event::Stop,
    )));

    assert_eq!(board.needs_you(), [1]);
}

/// Chat `chat`'s report of `event`, heard with no window there by `record`.
fn heard_by(board: &mut Board, record: &crate::reopen::Record, chat: u32, event: Event) {
    board.hear_by(
        &crate::hookwire::relay::Heard::Report(its_own(chat, event)),
        0,
        Some(&on_this_host(record)),
    );
}

#[test]
fn a_task_held_on_its_dispatcher_is_raised_once_the_dispatchers_own_end_is_held_on_it() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);
    heard_by(&mut board, &record, 1, Event::UserPromptSubmit);

    // The task ends its turn without its report while its dispatcher is mid-turn.
    a_turn_by(&mut board, &record, 2);
    assert!(board.held(2), "{}", seen(&board, 2));

    // Then the dispatcher's turn ends while the task still owes: nothing moves either again.
    heard_by(&mut board, &record, 1, Event::Stop);

    assert!(board.held(1), "its task still owes: {}", seen(&board, 1));
    assert!(!board.held(2), "{}", seen(&board, 2));
    assert_eq!(board.needs_you(), [2], "one of the two is the person's");
}

#[test]
fn a_tasks_end_is_the_persons_while_its_dispatchers_own_end_is_held_on_it() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);

    // The dispatcher ends its turn first, held on the task that still owes.
    a_turn_by(&mut board, &record, 1);
    assert!(board.held(1), "{}", seen(&board, 1));

    // Then the task ends its turn without its report.
    a_turn_by(&mut board, &record, 2);

    assert!(board.held(1), "{}", seen(&board, 1));
    assert!(!board.held(2), "{}", seen(&board, 2));
    assert_eq!(board.needs_you(), [2], "one of the two is the person's");
}

#[test]
fn by_the_record_a_task_held_on_its_dispatcher_is_raised_whatever_ends_the_dispatchers_turn() {
    let record = a_record_holding(&[(1, None), (2, Some((1, false)))]);
    let mut board = a_board_with(&[1, 2]);
    heard_by(&mut board, &record, 1, Event::UserPromptSubmit);
    a_turn_by(&mut board, &record, 2);
    assert!(board.held(2), "{}", seen(&board, 2));

    // An API error ends the dispatcher's turn, in place of its `Stop`.
    heard_by(&mut board, &record, 1, Event::StopFailure);

    assert!(!board.held(2), "{}", seen(&board, 2));
    let mut raised = board.needs_you();
    raised.sort_unstable();
    assert_eq!(raised, [1, 2]);
}
