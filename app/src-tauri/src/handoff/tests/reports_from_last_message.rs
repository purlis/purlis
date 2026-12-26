// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A task whose turns end without a report is asked for it once, and then reported for from its
//! last message (#1981): the chat that asked always hears back.
//!
//! Against the app's own records, on a pretend session host that remembers what was written to
//! each chat's terminal. What a turn ended saying reaches the app on its own line before the
//! turn's end (`dispatched::said`), as the hook channel hands it on.

use purlis_core::handback::Handback;
use purlis_core::hookwire::{Output, TurnOutput};

use super::*;

/// A steward chat and the one task it dispatched, on a pretend host.
fn a_steward_and_its_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    (plane, host, planes, id, held, steward, task)
}

/// Chat `chat`'s harness says a prompt began a turn, and the app hears it.
fn a_turn_begins(held: &Held, chat: u32) {
    the_board_hears(held, chat, Event::UserPromptSubmit);
    crate::dispatched::heard(held, &its_own(held, chat, Event::UserPromptSubmit));
}

/// Chat `chat`'s turn ends on `last`, and the app hears both, the message first.
fn its_turn_ends_saying(held: &Held, chat: u32, last: &str) {
    crate::dispatched::said(
        held,
        TurnOutput {
            chat,
            turn_output: Output::last_message(last).expect("a message"),
            speaker: purlis_core::hookwire::Speaker::default(),
        },
    );
    the_board_hears(held, chat, Event::Stop);
    crate::dispatched::heard(held, &its_own(held, chat, Event::Stop));
}

/// A report of `event` from chat `chat`'s own harness.
fn its_own(held: &Held, chat: u32, event: Event) -> purlis_core::hookwire::Report {
    use purlis_core::hookwire::Conversation;
    purlis_core::hookwire::Report {
        chat,
        event,
        conversation: held
            .board()
            .conversation(chat)
            .map_or(Conversation::Unknown, Conversation::Named),
        pid: Some(4000 + chat),
        agent: None,
        detail: purlis_core::state::Detail::default(),
    }
}

/// Everything that waits for `whose`, whole, oldest first: taken, as its next turn takes it.
fn told(held: &Held, whose: For<'_>) -> Vec<Handback> {
    purlis_core::handback::take(held.root(), whose)
}

/// The line purlis types into a task whose turn ended without its report.
fn the_report_ask() -> Vec<u8> {
    format!(
        "{}\r",
        crate::curation::bracketed(&purlis_core::dispatched::nudge(&[
            purlis_core::dispatched::Landed::ReportOwed
        ]))
    )
    .into_bytes()
}

#[test]
fn a_task_that_ends_two_turns_without_a_report_is_asked_once_then_reported_for() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Looking at the logs.");

    // Asked once, in purlis's line, and nothing reaches the chat that asked yet.
    assert_eq!(host.typed(task), vec![the_report_ask()]);
    assert!(told(&held, For::Chat(steward)).is_empty());

    // The turn that line started ends without a report too.
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Checked: 3 errors, all from the cache.");

    let word = told(&held, For::Chat(steward));
    assert_eq!(word.len(), 1, "{word:?}");
    assert_eq!(word[0].summary, "Checked: 3 errors, all from the cache.");
    assert_eq!(
        word[0].task.as_ref().map(|task| task.outcome),
        Some(Outcome::LastMessage)
    );
    // Typed once: the made report is not asked for.
    assert_eq!(host.typed(task), vec![the_report_ask()]);
    // Its record says how, and its program runs on: it may still send its own report.
    let (record_id, _) = crate::finished::task_record(&held, task).expect("it has a record");
    let recorded = |held: &Held| {
        purlis_core::dispatchrecord::read(held.root(), &record_id)
            .and_then(|record| record.report)
            .map(|report| (report.outcome, report.text))
    };
    assert_eq!(
        recorded(&held),
        Some((
            purlis_core::dispatchrecord::Outcome::LastMessage,
            "Checked: 3 errors, all from the cache.".to_owned()
        ))
    );
    assert!(open_chats(&held).contains(&task));

    // Its own report, sent later, reaches the chat that asked as well.
    let said = reports(&held, &id, task);
    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    let word = told(&held, For::Chat(steward));
    assert_eq!(word.len(), 1, "{word:?}");
    assert_eq!(
        word[0].task.as_ref().map(|task| task.outcome),
        Some(Outcome::Done)
    );
    // And it takes the made one's place on the task's dispatch record.
    assert_eq!(
        recorded(&held).map(|(outcome, _)| outcome),
        Some(purlis_core::dispatchrecord::Outcome::Done)
    );
}

#[test]
fn a_task_that_reported_is_never_asked_and_nothing_is_made_for_it() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    let said = reports(&held, &id, task);
    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    its_turn_ends_saying(&held, task, "Reported.");
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Still here.");

    assert_eq!(host.typed(task), Vec::<Vec<u8>>::new());
    let word = told(&held, For::Chat(steward));
    assert_eq!(word.len(), 1, "its own report alone: {word:?}");
    assert_eq!(
        word[0].task.as_ref().map(|task| task.outcome),
        Some(Outcome::Done)
    );
}

#[test]
fn what_a_chat_that_is_no_task_said_is_kept_masked_until_its_next_turn() {
    let (_plane, _host, _planes, _id, held, steward, _task) = a_steward_and_its_task();
    a_turn_begins(&held, steward);
    // Built here so no line holds a credential shape.
    let key = ["AK", "IA", &"Z7Q2".repeat(4)].concat();
    its_turn_ends_saying(&held, steward, &format!("Is this the key?\n{key}"));
    let kept = held
        .tasks()
        .ledger()
        .last_said(steward)
        .map(str::to_owned)
        .expect("the chat's last message is kept");
    assert!(kept.starts_with("Is this the key?\n"), "{kept}");
    assert!(!kept.contains(&"Z7Q2".repeat(4)), "{kept}");
    a_turn_begins(&held, steward);
    assert_eq!(held.tasks().ledger().last_said(steward), None);
}

#[test]
fn a_chat_that_is_no_task_waiting_on_the_person_lists_what_it_said() {
    let (_plane, _host, _planes, _id, held, steward, _task) = a_steward_and_its_task();
    a_turn_begins(&held, steward);
    its_turn_ends_saying(&held, steward, "Which branch should I use?");
    let asks = crate::asking::every_ask(&held).asks;
    let question = asks
        .iter()
        .find(|ask| ask.session == steward && ask.source == crate::asking::AskSource::Question)
        .expect("the chat waits on a reply");
    assert_eq!(
        question.last_message.as_deref(),
        Some("Which branch should I use?")
    );
}

// ----- reading what a task said and ran (#1981) ----------------------------------------------

#[test]
fn the_chat_that_asked_reads_what_its_task_said_and_ran_and_no_other_chat_does() {
    use purlis_core::dispatched::{Answered, Ran, What};
    let (plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    crate::dispatched::said(
        &held,
        TurnOutput {
            chat: task,
            turn_output: Output::Ran {
                command: "cargo test -p core".to_owned(),
                exit: Some(101),
                failed: true,
            },
            speaker: purlis_core::hookwire::Speaker::default(),
        },
    );
    its_turn_ends_saying(&held, task, "Two tests fail in core.");

    let said = asks(&held, &id, steward, What::Output { of: task });
    let Answer::Task(answered) = said else {
        panic!("answered, not {said:?}");
    };
    assert_eq!(
        *answered,
        Answered::Output {
            of: task,
            name: "check prod".to_owned(),
            finals: vec!["Two tests fail in core.".to_owned()],
            ran: vec![Ran::shown("cargo test -p core", Some(101), true)],
        }
    );

    // Another chat of the project, which did not dispatch it, is refused.
    let alpha = held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    let said = asks(&held, &id, other, What::Output { of: task });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    // And the task reads nothing of itself through it.
    let said = asks(&held, &id, task, What::Output { of: task });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
}

// ----- a task gone quiet (#1981, D-6) ----------------------------------------------------------

#[test]
fn a_task_unheard_for_its_quiet_limit_is_noted_to_the_chat_that_asked_and_on_its_tab() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);

    // Inside the limit: nothing.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(14 * 60));
    assert_eq!(held.tasks().quiet().note_of(task), None);

    // Past it: purlis's note, on its tab and for the chat that asked. Nothing ends.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(16 * 60));
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(
        shown.starts_with(&format!(
            "purlis notes that task 'check prod' (chat {task}) has shown no activity for"
        )),
        "{shown}"
    );
    assert!(
        shown.ends_with(
            "It is still running, and nothing is ended for it by purlis. The chat \
             that asked was told too."
        ),
        "{shown}"
    );
    let words = held.tasks().ledger().talk.from_person(steward);
    assert_eq!(words.len(), 1, "{words:?}");
    let told = purlis_core::dispatchtalk::person_said(&words[0]);
    assert!(
        told.starts_with(&format!(
            "⬢ purlis: task 'check prod' (chat {task}) has shown no activity for"
        )),
        "{told}"
    );
    assert!(
        told.contains("It is still running, and purlis ends nothing for it."),
        "{told}"
    );
    assert!(open_chats(&held).contains(&task), "it ends nothing");

    // Once a stretch.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(40 * 60));
    assert_eq!(held.tasks().ledger().talk.from_person(steward).len(), 1);

    // Heard from again: its tab's note comes down.
    crate::dispatched::said(
        &held,
        TurnOutput {
            chat: task,
            turn_output: Output::Ran {
                command: "ls".to_owned(),
                exit: Some(0),
                failed: false,
            },
            speaker: purlis_core::hookwire::Speaker::default(),
        },
    );
    assert_eq!(held.tasks().quiet().note_of(task), None);
}

#[test]
fn a_task_whose_turn_has_ended_is_not_noted_as_quiet() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Done for now.");
    crate::silence::look(&held, Instant::now() + Duration::from_secs(60 * 60));
    assert_eq!(held.tasks().quiet().note_of(task), None);
    assert!(
        held.tasks()
            .ledger()
            .talk
            .from_person(steward)
            .iter()
            .all(|one| !matches!(one, purlis_core::dispatchtalk::PersonSaid::Quiet { .. }))
    );
}

/// Chat `chat`'s turn ends waiting on `own` of its own, stamped on the app's clock as the app
/// applies it (#3878), and the app hears it: the board, the record and the task's watch.
fn its_turn_ends_waiting_on(held: &Held, chat: u32, own: purlis_core::ownwork::Said) {
    let mut report = its_own(held, chat, Event::Stop);
    report.detail.own_work = own;
    held.hooks().board().reported_while(
        &report,
        purlis_core::state::Waits {
            now: jiff::Timestamp::now().as_second(),
            ..Default::default()
        },
    );
    let conversation = held.board().conversation(chat);
    held.chats()
        .heard_own_work(&report, conversation.as_deref());
    crate::dispatched::heard(held, &report);
}

/// One background command of its own, which holds its turn's end for an hour (#3878).
fn one_background_command() -> purlis_core::ownwork::Said {
    purlis_core::ownwork::said(
        purlis_core::ownwork::InFlight {
            shells: 1,
            ..Default::default()
        },
        &[],
    )
}

/// A look at the operating system that finds nothing holding a task's output files.
fn nothing_runs(_: &Held, _: u32) -> purlis_core::silence::Running {
    purlis_core::silence::Running::Nothing
}

/// What task `task` is said to be to the chat that dispatched it.
fn said_to_be(held: &Held, task: u32) -> String {
    let from = held.chats().handed_from(task).expect("a task");
    let seen = crate::dispatched::seen_now(held, task);
    let state = held.tasks().ledger().state(task, &from, seen);
    crate::dispatched::said_of(held, task, state)
}

/// **Where purlis can never look, a quiet task is still noted at twenty minutes, in honest
/// words** (#9690 review): the pretend host names no process id for the task, as a host may
/// (`SessionHost::process_id`'s default), so the real look cannot be made at all. That is no
/// passing miss to wait out: the task is noted at once, saying purlis cannot tell here whether
/// its command still runs, never that it is still running.
#[test]
fn where_purlis_cannot_look_a_quiet_task_is_noted_at_twenty_minutes_saying_so_9690() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());

    crate::silence::look(&held, Instant::now() + Duration::from_secs(21 * 60));
    let words = held.tasks().ledger().talk.from_person(steward);
    assert_eq!(words.len(), 1, "noted at twenty minutes: {words:?}");
    let told = purlis_core::dispatchtalk::person_said(&words[0]);
    assert!(
        told.contains(&format!(
            "task 'check prod' (chat {task}) has had no output for 2"
        )),
        "{told}"
    );
    assert!(
        told.contains("purlis cannot tell here whether the command still runs"),
        "{told}"
    );
    // The note's own words never say the command runs. The sentence after them is purlis's
    // standard one about the TASK ("It is still running, and purlis ends nothing for it."),
    // which is true here too, so only the words before it are read.
    let (note, _) = told
        .split_once(" It is still running, and purlis ends nothing for it.")
        .expect("the note, then purlis's sentence about the task");
    assert!(!note.contains("still running"), "{told}");
    assert!(told.contains("dispatch_tell wakes it"), "{told}");
    let shown = held
        .tasks()
        .quiet()
        .note_of(task)
        .expect("noted on its tab");
    assert!(
        shown.contains("purlis cannot tell on this machine whether the command still runs"),
        "{shown}"
    );
    assert!(!shown.contains("still running"), "{shown}");
    assert!(shown.ends_with("Send it a message to wake it."), "{shown}");
    assert!(
        said_to_be(&held, task).starts_with("no output for "),
        "{}",
        said_to_be(&held, task)
    );
}

#[test]
fn a_task_waiting_on_its_background_command_with_no_output_for_twenty_minutes_is_noted_8623() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());
    assert_eq!(said_to_be(&held, task), "waiting on its own work");

    // Inside twenty minutes, as a healthy build may be: nothing.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(15 * 60));
    assert_eq!(held.tasks().quiet().note_of(task), None);
    assert_eq!(said_to_be(&held, task), "waiting on its own work");

    // Past them, with nothing holding its output file: on its row, in a note to the chat that
    // asked, and on its tab in plain words. (The pretend host names no program, so the real
    // look cannot be made, which has words of its own, #9690.)
    crate::silence::look_with(
        &held,
        Instant::now() + Duration::from_secs(21 * 60),
        &nothing_runs,
    );
    let words = held.tasks().ledger().talk.from_person(steward);
    assert_eq!(words.len(), 1, "{words:?}");
    let told = purlis_core::dispatchtalk::person_said(&words[0]);
    assert!(
        told.contains(&format!(
            "task 'check prod' (chat {task}) has had no output for 2"
        )),
        "{told}"
    );
    assert!(told.contains("dispatch_tell wakes it"), "{told}");
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(
        shown.starts_with("This task has printed nothing for 2"),
        "{shown}"
    );
    assert!(shown.ends_with("Send it a message to wake it."), "{shown}");
    assert!(!shown.contains("dispatch_tell"), "{shown}");
    assert!(
        said_to_be(&held, task).starts_with("no output for "),
        "{}",
        said_to_be(&held, task)
    );
    assert!(open_chats(&held).contains(&task), "it ends nothing");

    // Its command ends and wakes it: no longer noted, and its tab's note comes down.
    a_turn_begins(&held, task);
    assert_eq!(held.tasks().quiet().note_of(task), None);
    assert_eq!(held.tasks().quiet().no_output_for(task), None);
}

#[test]
fn a_task_that_declared_a_wait_is_not_noted_before_its_time_and_after_it_says_what_on_9559() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    let said = asks(
        &held,
        &id,
        task,
        What::Note {
            text: "Waiting on ci run 12345, for up to 45 minutes.".to_owned(),
            ack: None,
            waiting: Some(purlis_core::silence::Waiting {
                on: "ci run 12345".to_owned(),
                for_secs: 45 * 60,
            }),
        },
    );
    assert!(matches!(said, Answer::Task(_)), "{said:?}");
    its_turn_ends_waiting_on(&held, task, one_background_command());
    let quiet_words = |held: &Held| {
        held.tasks()
            .ledger()
            .talk
            .from_person(steward)
            .iter()
            .filter(|one| matches!(one, purlis_core::dispatchtalk::PersonSaid::Quiet { .. }))
            .map(purlis_core::dispatchtalk::person_said)
            .collect::<Vec<_>>()
    };

    // Twenty minutes with no output, which a task that declared nothing is noted for: nothing.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(30 * 60));
    assert_eq!(held.tasks().quiet().note_of(task), None);
    assert_eq!(quiet_words(&held), Vec::<String>::new());

    // Past its time: noted, in its own words.
    crate::silence::look(&held, Instant::now() + Duration::from_secs(46 * 60));
    let told = quiet_words(&held);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains(&format!(
            "task 'check prod' (chat {task}) said it was waiting on something, and the time it \
             gave has passed"
        )),
        "{}",
        told[0]
    );
    // Its own words, quoted as data, never in purlis's sentence.
    assert!(told[0].contains("\n> ci run 12345\n"), "{}", told[0]);
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(
        shown.starts_with("This task said it was waiting on something")
            && shown.ends_with("in its own words: \u{201c}ci run 12345\u{201d}"),
        "{shown}"
    );
}

#[test]
fn a_note_that_declares_no_wait_ends_the_one_declared_before_9559() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    let declared = asks(
        &held,
        &id,
        task,
        What::Note {
            text: "Waiting on ci run 12345, for up to 2 hours.".to_owned(),
            ack: None,
            waiting: Some(purlis_core::silence::Waiting {
                on: "ci run 12345".to_owned(),
                for_secs: 2 * 60 * 60,
            }),
        },
    );
    assert!(matches!(declared, Answer::Task(_)), "{declared:?}");
    let resumed = asks(
        &held,
        &id,
        task,
        What::Note {
            text: "CI is green; building the docs.".to_owned(),
            ack: None,
            waiting: None,
        },
    );
    assert!(matches!(resumed, Answer::Task(_)), "{resumed:?}");
    its_turn_ends_waiting_on(&held, task, one_background_command());
    crate::silence::look_with(
        &held,
        Instant::now() + Duration::from_secs(21 * 60),
        &nothing_runs,
    );
    assert!(
        held.tasks()
            .quiet()
            .note_of(task)
            .is_some_and(|shown| shown.starts_with("This task has printed nothing for 2")),
        "noted as a task that declared nothing: {:?}",
        held.tasks().quiet().note_of(task)
    );
}

#[test]
fn a_tool_a_task_begins_after_its_wait_ends_the_wait_9559() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    let declared = asks(
        &held,
        &id,
        task,
        What::Note {
            text: "Waiting on ci run 12345, for up to 2 hours.".to_owned(),
            ack: None,
            waiting: Some(purlis_core::silence::Waiting {
                on: "ci run 12345".to_owned(),
                for_secs: 2 * 60 * 60,
            }),
        },
    );
    assert!(matches!(declared, Answer::Task(_)), "{declared:?}");
    // The declaring tool comes back: the wait holds.
    crate::silence::doing(&held, task, &purlis_core::doing::Said::Ended { kind: None });
    crate::silence::look(&held, Instant::now() + Duration::from_secs(20 * 60));
    assert_eq!(held.tasks().quiet().note_of(task), None);
    // It reads a file, and goes quiet in its running turn: the wait is over.
    crate::silence::doing(
        &held,
        task,
        &purlis_core::doing::Said::Began {
            kind: purlis_core::doing::Kind::Reading,
            name: None,
        },
    );
    crate::silence::look(&held, Instant::now() + Duration::from_secs(40 * 60));
    assert!(
        held.tasks()
            .quiet()
            .note_of(task)
            .is_some_and(|shown| shown.contains("has shown no activity")),
        "noted as quiet: {:?}",
        held.tasks().quiet().note_of(task)
    );
}

#[test]
fn a_wait_a_task_declares_beyond_two_hours_is_refused_and_holds_nothing_9559() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    let said = asks(
        &held,
        &id,
        task,
        What::Note {
            text: "Back tomorrow.".to_owned(),
            ack: None,
            waiting: Some(purlis_core::silence::Waiting {
                on: "the nightly".to_owned(),
                for_secs: 2 * 60 * 60 + 1,
            }),
        },
    );
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    its_turn_ends_waiting_on(&held, task, one_background_command());
    crate::silence::look_with(
        &held,
        Instant::now() + Duration::from_secs(21 * 60),
        &nothing_runs,
    );
    assert!(
        held.tasks()
            .quiet()
            .note_of(task)
            .is_some_and(|shown| shown.starts_with("This task has printed nothing for 2")),
        "noted as a task that declared nothing"
    );
}

#[test]
fn a_task_waiting_on_a_monitor_or_a_helper_is_not_noted_8623() {
    use std::time::{Duration, Instant};
    for in_flight in [
        purlis_core::ownwork::InFlight {
            shells: 1,
            monitors: 1,
            ..Default::default()
        },
        purlis_core::ownwork::InFlight {
            helpers: 1,
            ..Default::default()
        },
    ] {
        let (_plane, _host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
        a_turn_begins(&held, task);
        its_turn_ends_waiting_on(&held, task, purlis_core::ownwork::said(in_flight, &[]));
        crate::silence::look(&held, Instant::now() + Duration::from_secs(50 * 60));
        assert_eq!(held.tasks().quiet().note_of(task), None, "{in_flight:?}");
        assert_eq!(
            said_to_be(&held, task),
            "waiting on its own work",
            "{in_flight:?}"
        );
    }
}

// ----- closing a finished task (#1981 D-4) ---------------------------------------------------

#[test]
fn the_chat_that_asked_closes_its_finished_task_and_its_row_and_nothing_else() {
    use purlis_core::dispatched::{Answered, What};
    let (plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();

    // Still owing its report: not finished, and not closed.
    let said = asks(&held, &id, steward, What::Close { of: task });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert!(open_chats(&held).contains(&task));

    // Its turns end without a report, and purlis reports for it from its last message: it is
    // finished, and stays open owing one more.
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Looked.");
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Done looking.");
    assert!(open_chats(&held).contains(&task));

    // Another chat of the project, which did not dispatch it, cannot close it.
    let alpha = held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    let said = asks(&held, &id, other, What::Close { of: task });
    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert!(open_chats(&held).contains(&task));

    let said = asks(&held, &id, steward, What::Close { of: task });
    let Answer::Task(answered) = said else {
        panic!("closed, not {said:?}");
    };
    assert_eq!(
        *answered,
        Answered::Closed {
            of: task,
            name: "check prod".to_owned()
        }
    );
    assert!(!open_chats(&held).contains(&task), "its program is ended");
    assert!(
        crate::finished::listed(&held)
            .iter()
            .all(|row| row.chat != Some(task)),
        "its row is cleared"
    );
}

/// **A close's answer reads no more records in a large store than in a small one** (#8558):
/// its task's rows are cleared by the task's own records, read through the store's summary
/// once the lock is let go. A project that has run thousands of tasks keeps thousands of
/// records, and under a machine's build load a close that read them all twice held its asker
/// past every try it made.
#[test]
fn a_close_reads_no_more_records_in_a_large_store_8558() {
    use purlis_core::dispatched::Answered;
    const SEEDED: usize = 300;
    let (_plane, _host, _planes, id, held, steward, task) = a_finished_open_task();
    let (record, _) = crate::finished::task_record(&held, task).expect("it has a record");
    seeds_ended_dispatches(&held, &record, SEEDED);
    let (said, read) = closes_counting_reads(&held, &id, steward, task);
    let Answer::Task(answered) = said else {
        panic!("closed, not {said:?}");
    };
    assert!(
        matches!(*answered, Answered::Closed { of, .. } if of == task),
        "{answered:?}"
    );
    assert!(
        read < SEEDED / 10,
        "the close's answer read {read} record files in a store of {} records",
        SEEDED + 1
    );
    assert!(
        crate::finished::listed(&held)
            .iter()
            .all(|row| row.chat != Some(task)),
        "its row is cleared"
    );
}

/// Seeds `held`'s store with `many` ended dispatches of other chats, made after dispatch
/// `model`, as a project that has run many tasks keeps them, and has the store's summary of
/// what ended written, as the next read of it writes it.
pub(super) fn seeds_ended_dispatches(held: &Held, model: &str, many: usize) {
    use purlis_core::dispatchrecord;
    let model = dispatchrecord::read(held.root(), model).expect("its record reads");
    for n in 0..many {
        let mut other = model.clone();
        other.id = dispatchrecord::mint();
        other.worker.chat.id = Some(dispatchrecord::mint());
        other.worker.chat.chat = 10_000 + u32::try_from(n).unwrap();
        other.asker.chat.id = Some(dispatchrecord::mint());
        other.ended = Some("2026-10-07T12:04:30+00:00".to_owned());
        std::fs::write(
            dispatchrecord::dir(held.root()).join(format!("{}.json", other.id)),
            serde_json::to_string_pretty(&other).expect("it serializes"),
        )
        .expect("seeded");
    }
    let _ = dispatchrecord::latest_for(held.root(), &dispatchrecord::ChatRef::default());
}

/// Chat `asker`'s close of its task `task`: what it is answered, and how many record files the
/// answer read.
pub(super) fn closes_counting_reads(
    held: &Held,
    id: &PlaneId,
    asker: u32,
    task: u32,
) -> (Answer, usize) {
    use purlis_core::dispatched::{Asked, What};
    use purlis_core::dispatchrecord::reads;
    let (asked, asking) = (kept(held), id.clone());
    bounded("the close", move || {
        let _ = reads::taken();
        let said = answer(
            &asked,
            &asking,
            &Tickets::default(),
            1,
            Ask::Task(Box::new(Asked {
                chat: asker,
                what: What::Close { of: task },
            })),
            &nothing_opens,
        );
        (said, reads::taken())
    })
}

/// A steward chat and its task, which has reported (purlis made its report from its last
/// message) and stays open: a finished task its asking chat may close.
pub(super) fn a_finished_open_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Looked.");
    a_turn_begins(&held, task);
    its_turn_ends_saying(&held, task, "Done looking.");
    assert!(open_chats(&held).contains(&task));
    (plane, host, planes, id, held, steward, task)
}

#[test]
fn a_finished_task_is_not_closed_while_it_or_the_person_is_at_it() {
    use purlis_core::dispatched::What;
    type Arrange = fn(&Plane, &PlaneId, &Held, u32, u32);
    // A finished task the person stops is ended at once (its stop has no report to wait on), so
    // a close never meets one being stopped from the window; that refusal is the lock's guard.
    let cases: [(&str, Arrange); 5] = [
        ("in a turn", |_, _, held, _, task| a_turn_begins(held, task)),
        ("a prompt showing", |_, _, held, _, task| {
            a_turn_begins(held, task);
            the_board_hears(held, task, Event::Notification);
        }),
        ("the person typed in it", |_, _, held, _, task| {
            crate::dispatched::person_typed(held, task, b"wa", Some(Some(2)));
        }),
        ("a task of its own at work", |_, id, held, _, task| {
            let _below = a_task_of(held, id, task, "look deeper");
        }),
        ("the person looking at it", |_, _, held, _, task| {
            held.chats().bring_to_front(Some(task));
        }),
    ];
    for (why, arrange) in cases {
        let (plane, _host, _planes, id, held, steward, task) = a_finished_open_task();
        arrange(&plane, &id, &held, steward, task);
        let said = asks(&held, &id, steward, What::Close { of: task });
        assert!(matches!(said, Answer::No { .. }), "{why}: {said:?}");
        assert!(open_chats(&held).contains(&task), "{why}: still open");
    }
}

#[test]
fn closing_a_task_is_pre_allowed_for_claude_code_by_its_own_name() {
    // #3785, ruled 2026-10-29: tidying its own tasks is the chat's own. The app refuses a close
    // of a task that is not finished, that the person typed in or is looking at, so the
    // harness's prompt beside it asked nothing the person decides.
    assert!(
        purlis_core::harness::claude::DISPATCH_TASK_ALLOW
            .contains(&"Bash(purlis dispatch close *)")
    );
}

/// The quiet word chat `steward` was last given, by its number, and in words.
fn last_quiet_word(held: &Held, steward: u32) -> Option<(u32, String)> {
    held.tasks()
        .ledger()
        .talk
        .from_person(steward)
        .last()
        .map(|word| (word.number(), purlis_core::dispatchtalk::person_said(word)))
}

#[test]
fn a_task_whose_command_still_runs_is_said_to_run_and_noted_again_once_it_ends_9570() {
    use std::cell::{Cell, RefCell};
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());
    // purlis cannot look here (the pretend host names no program).
    assert_eq!(
        crate::silence::still_running(&held, task),
        purlis_core::silence::Running::CannotLook
    );

    // What the operating system answers, and how often the look asked it.
    let holding: RefCell<Option<&str>> = RefCell::new(Some("cargo test -p x"));
    let asked = Cell::new(0);
    let running = |_: &Held, asked_of: u32| -> purlis_core::silence::Running {
        assert_eq!(asked_of, task);
        asked.set(asked.get() + 1);
        holding.borrow().map(str::to_owned).into()
    };
    let at = |minutes: u64| Instant::now() + Duration::from_secs(minutes * 60);

    // Inside twenty minutes nothing is asked of the operating system.
    crate::silence::look_with(&held, at(15), &running);
    assert_eq!(asked.get(), 0);
    assert_eq!(last_quiet_word(&held, steward), None);

    // Past them, with its command still holding its file: said to run, on its tab too.
    crate::silence::look_with(&held, at(21), &running);
    assert_eq!(asked.get(), 1);
    let (first, told) = last_quiet_word(&held, steward).expect("noted");
    assert!(told.contains("that is still running: `cargo`"), "{told}");
    assert!(!told.contains("may have ended"), "{told}");
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(shown.contains("that is still running"), "{shown}");

    // Each look asks again; while it runs, nothing more is said.
    crate::silence::look_with(&held, at(40), &running);
    assert_eq!(asked.get(), 2);
    assert_eq!(last_quiet_word(&held, steward).map(|(n, _)| n), Some(first));

    // It ended without waking the task: noted as having no output, as before #9570.
    *holding.borrow_mut() = None;
    crate::silence::look_with(&held, at(50), &running);
    assert_eq!(asked.get(), 3);
    let (second, told) = last_quiet_word(&held, steward).expect("noted");
    assert_ne!(second, first, "a new word");
    assert!(told.contains("may have ended without waking it"), "{told}");
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(shown.ends_with("Send it a message to wake it."), "{shown}");

    // Noted for good: nothing is asked or said again this stretch.
    crate::silence::look_with(&held, at(70), &running);
    assert_eq!(asked.get(), 3);
    assert_eq!(
        last_quiet_word(&held, steward).map(|(n, _)| n),
        Some(second)
    );
}

#[test]
fn a_task_whose_command_holds_its_file_for_two_hours_is_noted_as_possibly_stuck_9570() {
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());
    let running =
        |_: &Held, _: u32| purlis_core::silence::Running::Command("cargo test -p x".to_owned());
    let at = |minutes: u64| Instant::now() + Duration::from_secs(minutes * 60);

    crate::silence::look_with(&held, at(21), &running);
    let (first, _) = last_quiet_word(&held, steward).expect("noted");
    crate::silence::look_with(&held, at(100), &running);
    assert_eq!(last_quiet_word(&held, steward).map(|(n, _)| n), Some(first));
    crate::silence::look_with(&held, at(125), &running);
    let (again, told) = last_quiet_word(&held, steward).expect("noted");
    assert_ne!(again, first, "noted again");
    assert!(
        told.contains("still running but may be stuck: `cargo`"),
        "{told}"
    );
    assert!(told.contains("dispatch_tell wakes it"), "{told}");
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert!(shown.contains("The command may be stuck."), "{shown}");
}

#[test]
fn a_turn_s_roster_its_hook_never_read_is_listed_again_at_the_next_turn_9570() {
    use purlis_core::awareness::Tell;
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    let listed = |working: &purlis_core::awareness::Working| -> Vec<u32> {
        working.open_tasks.iter().map(|one| one.chat).collect()
    };
    assert_eq!(
        listed(&working(&held, &id, steward, Tell::Turn)),
        vec![task]
    );
    assert!(listed(&working(&held, &id, steward, Tell::Turn)).is_empty());

    // Its task changes, and the turn's hook hung up before the answer was written.
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());
    let asked = held
        .chats()
        .working(
            steward,
            Tell::Turn,
            &|chat| {
                let glance = held.board().glance(chat);
                (glance.state, glance.own_work)
            },
            &|_| None,
        )
        .expect("open");
    let lost = held.chats().roster_since_told(steward, asked, || false);
    assert_eq!(listed(&lost), vec![task]);

    // The next turn is told the change it never had, and the one after it is not.
    assert_eq!(
        listed(&working(&held, &id, steward, Tell::Turn)),
        vec![task]
    );
    assert!(listed(&working(&held, &id, steward, Tell::Turn)).is_empty());
}

/// **A quiet task queued for a build slot is said to wait for one** (#9561): to the chat that
/// asked and on its tab, in place of "may have ended without waking it", the steward's most
/// common false alarm. Its host is asked only as a note is about to be made.
#[test]
fn a_quiet_task_queued_for_a_build_slot_is_said_to_wait_for_one_9561() {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    a_turn_begins(&held, task);
    its_turn_ends_waiting_on(&held, task, one_background_command());
    let running = |_: &Held, _: u32| purlis_core::silence::Running::Nothing;
    let asked = Cell::new(0);
    let queued = |_: &Held, asked_of: u32| {
        assert_eq!(asked_of, task);
        asked.set(asked.get() + 1);
        Some((2, 3))
    };
    let at = |minutes: u64| Instant::now() + Duration::from_secs(minutes * 60);

    crate::silence::look_knowing_slots(&held, at(15), &running, &queued);
    assert_eq!(asked.get(), 0, "nothing to note, nothing asked");

    crate::silence::look_knowing_slots(&held, at(21), &running, &queued);
    assert_eq!(asked.get(), 1);
    let (_, told) = last_quiet_word(&held, steward).expect("noted");
    assert!(told.contains("waiting for a build slot (2 of 3)"), "{told}");
    assert!(!told.contains("without waking it"), "{told}");
    let shown = held.tasks().quiet().note_of(task).expect("noted");
    assert_eq!(
        shown,
        "This task is waiting for a build slot (2 of 3). It has printed nothing for 21 minutes, \
         and goes on once a slot is free."
    );
}
