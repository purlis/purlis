// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A task ends at its report, stays as a finished row, and can be reopened (#1485).
//!
//! Against the app's own records, on a pretend session host: the report is delivered and then
//! the program is ended; the finished row is read from the dispatch record; and a reopened
//! chat is an ordinary chat. The clock is the test's: it looks for the end
//! (`dispatched::end_look`) where it means the time to have passed.

use purlis_core::dispatched::{Answered, Looked, Waited, What};
use purlis_core::dispatchrecord;

use super::*;

/// What ends and what does not once a task has reported, on the real clock (fix round 1).
mod working_again;

/// A task on screen in a tab window (#4768): never ended under the person, and a minimised
/// window counts as nothing.
mod in_a_tab_window;

/// A window that crashed keeps the screen of a task that had finished (#6504).
mod after_a_crash;

/// A steward chat and the one task it dispatched, on a pretend host.
fn a_steward_and_its_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    (plane, host, planes, id, held, steward, task)
}

/// The task's harness says its turn ended, and the app looks at whatever waited on that, as
/// the hook channel has it do (`dispatched::heard`).
fn its_turn_ends(held: &Held, task: u32) {
    the_board_hears(held, task, Event::Stop);
    crate::dispatched::moved(held, task);
}

/// The board and the app hear chat `chat`'s harness say a prompt began a turn, as the hook
/// channel has it (`dispatched::heard`).
fn a_turn_begins(held: &Held, chat: u32) {
    use purlis_core::hookwire::Conversation;
    the_board_hears(held, chat, Event::UserPromptSubmit);
    crate::dispatched::heard(
        held,
        &purlis_core::hookwire::Report {
            chat,
            event: Event::UserPromptSubmit,
            conversation: held
                .board()
                .conversation(chat)
                .map_or(Conversation::Unknown, Conversation::Named),
            pid: Some(4000 + chat),
            agent: None,
            detail: purlis_core::state::Detail::default(),
        },
    );
}

const A_SIZE: purlis_core::engine::Size = purlis_core::engine::Size {
    columns: 80,
    rows: 24,
};

/// The moment a reported task is given to settle has passed.
fn settles(held: &Held, task: u32) {
    crate::dispatched::end_look(held, task, Looked::Settled);
}

/// The task reports mid-turn, its turn ends, and it has had its moment: purlis ends it.
pub(super) fn reports_and_ends(held: &Held, id: &PlaneId, task: u32) {
    reports_as_and_ends(held, id, task, Outcome::Done);
}

/// [`reports_and_ends`], its report saying `outcome`.
pub(super) fn reports_as_and_ends(held: &Held, id: &PlaneId, task: u32, outcome: Outcome) {
    works(held, task);
    let said = tasks_report(held, id, &Tickets::default(), task, outcome, None);
    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    its_turn_ends(held, task);
    settles(held, task);
}

pub(super) fn finished_under(held: &Held, asker: u32) -> Vec<crate::finished::FinishedTask> {
    crate::finished::listed(held)
        .into_iter()
        .filter(|row| row.asker == asker)
        .collect()
}

#[test]
fn the_report_reaches_the_asking_chat_first_and_then_the_task_s_program_is_ended() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);

    let said = reports(&held, &id, task);

    // Delivered: it waits for the steward chat's next turn, and the task's record says sent.
    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    let dir = purlis_core::handback::dir(held.root()).join(format!("chat-{steward}"));
    assert_eq!(std::fs::read_dir(&dir).expect("kept").count(), 1);
    assert_eq!(
        stands(&held, steward, task),
        Some((PersonaChatState::Reported, "reported".to_owned()))
    );
    // Its turn is not over: its program runs on, and no clock running out early ends it.
    settles(&held, task);
    assert!(open_chats(&held).contains(&task));
    // Its program still takes keys. Not the person's: a key of theirs would keep the chat.
    assert_eq!(held.chats().sessions().input(task, b"\r"), Ok(()));

    // Its harness says the turn ended. It gets a moment, and is still open in it.
    its_turn_ends(&held, task);
    assert!(open_chats(&held).contains(&task));
    settles(&held, task);

    // Ended by purlis: no longer a chat, and its program takes no more keys.
    assert!(!open_chats(&held).contains(&task));
    assert!(held.chats().sessions().input(task, b"\r").is_err());
    assert_eq!(stands(&held, steward, task), None);
    // The report is the one it sent, still there for the steward chat, and nothing says it
    // failed or went unreported.
    assert_eq!(
        waiting(&held, For::Chat(steward)),
        vec![("check prod".to_owned(), false, false)]
    );
    let record = record_of(&held, task);
    assert_eq!(
        record.report.map(|report| report.outcome),
        Some(dispatchrecord::Outcome::Done)
    );
}

#[test]
fn an_exit_that_lands_while_a_close_holds_the_lock_does_not_wait_and_says_nothing() {
    // purlis's end closes the chat under the lock a report is taken under, and ends its
    // program while it holds it. The exit is heard on another thread. It must not wait on
    // that lock (the close would be waiting on it), and must say nothing a second time.
    // Here the exit is fired on a thread of its own while this thread holds the lock, as the
    // close does: the two really overlap.
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    reports(&held, &id, task);
    its_turn_ends(&held, task);
    assert_eq!(
        waiting(&held, For::Chat(steward)).len(),
        1,
        "its one report"
    );

    let deciding = held.chats().deciding();
    bounded("the exit, heard while a close holds the lock", {
        let host = host.clone();
        move || host.program_ends(task, KILLED())
    });
    drop(deciding);

    assert_eq!(
        waiting(&held, For::Chat(steward)),
        Vec::new(),
        "no second word"
    );
    assert_eq!(
        record_of(&held, task).report.map(|report| report.outcome),
        Some(dispatchrecord::Outcome::Done)
    );
    assert_eq!(record_of(&held, task).ended_by, None);
    assert!(!held.hooks().board().needs_you().contains(&steward));
    // And the chat whose program is gone is closed by the end, as any reported task is.
    settles(&held, task);
    assert!(!open_chats(&held).contains(&task));
}

#[test]
fn a_task_on_a_harness_purlis_hears_nothing_from_is_ended_after_its_bounded_wait() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();

    // No hook has ever reported for it: nothing says when its turn ends.
    let said = reports(&held, &id, task);
    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    crate::dispatched::end_look(&held, task, Looked::Moved);
    settles(&held, task);
    assert!(open_chats(&held).contains(&task), "not before the bound");

    crate::dispatched::end_look(&held, task, Looked::WaitedOut);

    assert!(!open_chats(&held).contains(&task));
}

#[test]
fn a_task_that_has_not_reported_is_never_ended_by_this() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    rests(&held, task);

    for looked in [Looked::Moved, Looked::Settled, Looked::WaitedOut] {
        crate::dispatched::end_look(&held, task, looked);
    }

    assert!(open_chats(&held).contains(&task));
    assert_eq!(
        stands(&held, steward, task).map(|(state, _)| state),
        Some(PersonaChatState::Running)
    );
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());
}

#[test]
fn a_finished_task_stays_as_a_row_under_the_chat_that_asked_read_from_its_record() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    reports(&held, &id, task);
    // Reported, and still an open chat: drawn once, as that chat.
    assert_eq!(finished_under(&held, steward), Vec::new());
    its_turn_ends(&held, task);
    settles(&held, task);

    let rows = finished_under(&held, steward);

    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (row.name.as_str(), row.outcome.as_str(), row.folds),
        ("check prod", "done", true)
    );
    assert_eq!(row.report, "Forty are stuck.");
    assert_eq!(row.id, record_of(&held, task).id);
    // The number its chat had: what a pane left on that chat finds this row by, and never
    // by its name.
    assert_eq!(row.chat, Some(task));
    // It ended in a conversation, which is what a Reopen resumes.
    assert!(row.reopens);
    assert!(record_of(&held, task).conversation.is_some());
    // Nothing in memory is the row: the ledger forgotten, it reads the same from the store,
    // as an app started again reads it.
    crate::dispatched::closed(&held, task, None);
    assert_eq!(finished_under(&held, steward), rows);
}

#[test]
fn a_task_that_failed_is_a_row_of_its_own_and_one_whose_program_died_is_listed_too() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    let died = a_task_of(&held, &id, steward, "check staging");
    works(&held, task);
    tasks_report(&held, &id, &Tickets::default(), task, Outcome::Failed, None);
    its_turn_ends(&held, task);
    settles(&held, task);
    // The other's program ends by itself before it reports: purlis says so in its place, and
    // closes the chat whose program is gone.
    host.program_ends(died, KILLED());
    settles(&held, died);

    let rows = finished_under(&held, steward);

    assert_eq!(
        rows.iter()
            .map(|row| (row.name.as_str(), row.outcome.as_str(), row.folds))
            .collect::<Vec<_>>(),
        [
            ("check prod", "failed", false),
            ("check staging", "ended without a report", false)
        ]
    );
    assert!(!open_chats(&held).contains(&died));
}

#[test]
fn clear_finished_takes_the_rows_and_leaves_the_records() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    let row = finished_under(&held, steward).remove(0);
    let before = record_of(&held, task);

    assert_eq!(
        crate::finished::clear(&held, std::slice::from_ref(&row.id)),
        1
    );

    assert_eq!(finished_under(&held, steward), Vec::new());
    let after = record_of(&held, task);
    assert_eq!(
        after,
        dispatchrecord::Record {
            cleared: true,
            ..before
        }
    );
    // And a second press clears nothing.
    assert_eq!(crate::finished::clear(&held, &[row.id]), 0);
}

#[test]
fn the_rows_go_when_the_chat_that_asked_closes_and_the_records_stay() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    assert_eq!(finished_under(&held, steward).len(), 1);

    closes(&held, steward).expect("closed");

    // Not drawn from the moment the chat that asked has closed.
    assert_eq!(crate::finished::listed(&held), Vec::new());
    // And marked, off the lock the close held: on a thread of its own, a moment later.
    let began = Instant::now();
    while !record_of(&held, task).cleared && began.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let record = record_of(&held, task);
    assert!(record.cleared);
    assert_eq!(
        record.report.map(|report| report.text),
        Some("Forty are stuck.".to_owned())
    );
}

#[test]
fn a_task_that_ends_after_its_asking_chat_closed_forgets_what_the_two_said() {
    // #1520: the person closes the asking chat while its task is in its last turn; the task
    // ends after. Nobody is left to clear its row, so its words go as it ends.
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    let record = record_of(&held, task);
    dispatchrecord::said(
        held.root(),
        &record.id,
        purlis_core::dispatchtalk::Kind::Note,
        "Still up.",
        jiff::Timestamp::now(),
    )
    .expect("kept");

    closes(&held, steward).expect("the asking chat closed");
    if held
        .chats()
        .open_now()
        .iter()
        .any(|open| open.session == task)
    {
        closes(&held, task).expect("the task ended");
    }

    let began = Instant::now();
    let gone = |held: &Held| {
        let record = record_of(held, task);
        record.ended.is_some() && record.talk.iter().all(|said| said.text.is_empty())
    };
    while !gone(&held) && began.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let record = record_of(&held, task);
    assert!(record.ended.is_some(), "the task ended");
    assert_eq!(record.messages, 1);
    assert_eq!(record.talk[0].text, "", "its words are forgotten");
    assert!(record.cleared);
}

#[test]
fn what_the_asking_chat_asks_of_a_finished_task_is_answered_in_plain_words() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);

    // A wait is answered with its report.
    let said = asks(
        &held,
        &id,
        steward,
        What::Wait {
            of: task,
            within_secs: 1,
        },
    );
    assert!(
        matches!(&said, Answer::Task(answered)
            if matches!(&**answered, Answered::Waited { what: Waited::Reported { .. }, .. })),
        "{said:?}"
    );
    // The waiting command took it: the steward chat's next turn is not handed it again.
    assert_eq!(
        asks(&held, &id, steward, What::Read { of: task }),
        Answer::Task(Box::new(Answered::Noted))
    );
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());

    // A cancel, a follow-up and an answer each say it has finished.
    for (what, asked) in [
        (What::Cancel { of: task }, "nothing to cancel"),
        (
            What::Tell {
                to: task,
                text: "One more thing.".to_owned(),
            },
            "no turn left to read a message in",
        ),
        (
            What::Answer {
                to: task,
                text: "The second one.".to_owned(),
            },
            "no question left to answer",
        ),
    ] {
        let said = asks(&held, &id, steward, what);
        let Answer::No { why } = &said else {
            panic!("refused, not {said:?}")
        };
        assert_eq!(
            why,
            &format!(
                "'check prod' (chat {task}) has finished: it reported (done), and its program \
                 has ended, so there is {asked}. `purlis dispatch wait {task}` reads its report \
                 again. Dispatch a new task for more."
            )
        );
    }

    // And its list still has it, as finished, until its row is cleared.
    let listed = |held: &Held| match asks(held, &id, steward, What::List) {
        Answer::Task(answered) => match *answered {
            Answered::Listed { rows, .. } => rows,
            other => panic!("a list, not {other:?}"),
        },
        other => panic!("a list, not {other:?}"),
    };
    let rows = listed(&held);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].chat,
            rows[0].name.as_str(),
            rows[0].state.as_str(),
            rows[0].finished
        ),
        (task, "check prod", "reported: done", true)
    );
    let row = finished_under(&held, steward).remove(0);
    crate::finished::clear(&held, &[row.id]);
    assert_eq!(listed(&held), Vec::new());
}

#[test]
fn reopen_resumes_the_conversation_as_an_ordinary_chat_that_reports_to_nobody() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    // The steward chat's turn takes the task's one report.
    assert_eq!(waiting(&held, For::Chat(steward)).len(), 1);
    let record = record_of(&held, task);
    let conversation = record.conversation.clone().expect("it ended in one");
    let row = finished_under(&held, steward).remove(0);

    let reopened = crate::finished::reopen(
        &held,
        &row.id,
        purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        },
    )
    .expect("reopened");

    // A new chat, on the same conversation, as the persona the task ran as.
    assert_ne!(reopened, task);
    let chat = held.chats().recorded_chat(reopened).expect("open");
    assert_eq!(
        chat.resume.as_ref().map(|id| id.as_str()),
        Some(conversation.as_str())
    );
    assert_eq!(chat.persona, record.persona);
    assert_eq!(chat.label.as_deref(), Some("check prod"));
    let started = host.openings().pop().expect("started");
    assert!(
        started.args.iter().any(|arg| arg == &conversation),
        "its harness is given the conversation to resume: {:?}",
        started.args
    );
    // An ordinary chat with a tab: nobody asked for it, and it is nobody's task.
    assert_eq!(held.chats().handed_from(reopened), None);
    assert!(chat.has_tab());
    assert_eq!(stands(&held, steward, reopened), None);
    assert_eq!(held.chats().lineage(steward, None, &|_| true).running, 0);
    // It carries on from the task's chat, as a chat of its own.
    assert_ne!(chat.identity.id, record.worker.chat.id);
    assert_eq!(chat.identity.resumed_from, record.worker.chat.id);
    // Its row is not drawn while the new chat starts, and is not cleared yet: nothing says
    // the harness brought the conversation back.
    assert_eq!(finished_under(&held, steward), Vec::new());
    assert!(!record_of(&held, task).cleared);
    // A second press starts no second chat on that conversation.
    let chats_before = open_chats(&held).len();
    assert_eq!(
        crate::finished::reopen(&held, &row.id, A_SIZE).unwrap_err(),
        "That task is being reopened already: its chat is starting."
    );
    assert_eq!(open_chats(&held).len(), chats_before);
    // The new chat is heard from: the resume worked, and the row is cleared for good.
    a_turn_begins(&held, reopened);
    assert!(record_of(&held, task).cleared);
    assert_eq!(finished_under(&held, steward), Vec::new());
    assert_eq!(
        crate::finished::reopen(&held, &row.id, A_SIZE).unwrap_err(),
        "That task was reopened or cleared already, so there is no row to reopen."
    );
    assert_eq!(open_chats(&held).len(), chats_before);

    // A report from it is refused in plain words, by either command, and the chat that asked
    // is told nothing.
    let said = reports(&held, &id, reopened);
    let Answer::No { why } = &said else {
        panic!("refused, not {said:?}")
    };
    assert_eq!(
        why,
        "this chat was reopened from the finished task 'check prod'. That task has already \
         reported, and a reopened chat is an ordinary chat: no chat is waiting on a report from \
         it, and none is told. Say what you found to the person instead"
    );
    assert_eq!(waiting(&held, For::Chat(steward)), Vec::new());
    assert_eq!(
        held.hooks().board().reports(steward),
        vec!["check prod".to_owned()]
    );
    // And the task's record is as its one report left it.
    assert_eq!(
        record_of(&held, task).report.map(|report| report.text),
        Some("Forty are stuck.".to_owned())
    );
}

#[test]
fn a_task_that_cannot_be_reopened_says_why() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    // Still working: there is nothing finished to reopen.
    let running = record_of(&held, task).id;
    assert_eq!(
        crate::finished::reopen(&held, &running, size).unwrap_err(),
        "That dispatch is not a finished task, so there is nothing to reopen."
    );
    assert_eq!(
        crate::finished::reopen(&held, "01K6NOSUCHRECORD0000000000", size).unwrap_err(),
        "purlis has no record of that task, so it cannot be reopened."
    );

    // Reported, and its chat still open in its moment to settle.
    works(&held, task);
    reports(&held, &id, task);
    assert_eq!(
        crate::finished::reopen(&held, &running, size).unwrap_err(),
        "'check prod' is still open: its program has not ended yet. Open its chat instead."
    );
    its_turn_ends(&held, task);
    settles(&held, task);
    assert_eq!(finished_under(&held, steward).len(), 1);
}

#[test]
fn on_the_clock_a_task_whose_turn_has_ended_is_ended_within_moments() {
    // The one test that waits on the real clock: the settle is a thread of the app's own.
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    held.tasks().on_the_clock();
    works(&held, task);
    reports(&held, &id, task);
    assert!(open_chats(&held).contains(&task));

    let ended_at = Instant::now();
    its_turn_ends(&held, task);

    // Not at once: the harness has its moment to finish writing the conversation down.
    assert!(open_chats(&held).contains(&task));
    let bound = purlis_core::dispatched::A_TURN_SETTLES_WITHIN + std::time::Duration::from_secs(10);
    while open_chats(&held).contains(&task) && ended_at.elapsed() < bound {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!open_chats(&held).contains(&task), "never ended");
    assert!(ended_at.elapsed() >= purlis_core::dispatched::A_TURN_SETTLES_WITHIN);
}

#[test]
fn an_orphaned_task_ends_at_its_report_as_every_other_task_does() {
    // #1510 line 4, V100-64: its report reaches no chat, and is kept for the workspace and on
    // its dispatch record, where the person reads it. The task is ended as one whose report
    // reached its chat, and nobody is asked for.
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    closes(&held, steward).expect("closed, and the task kept running");
    works(&held, task);

    let said = reports(&held, &id, task);

    assert!(
        matches!(
            &said,
            Answer::Finished {
                kept_for: Some(_),
                ..
            }
        ),
        "{said:?}"
    );
    assert!(
        record_of(&held, task).report.is_some(),
        "the report is on its record"
    );
    its_turn_ends(&held, task);
    settles(&held, task);
    assert!(!open_chats(&held).contains(&task), "ended at its report");
    assert!(!held.hooks().board().needs_you().contains(&task));
}

#[test]
fn a_task_the_person_started_from_a_tab_still_waits_for_them_when_that_chat_has_gone() {
    if super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    // D-1443-9: the person's own task is theirs, wherever its report went.
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = ask_from_the_tab(&held, &id, steward, "devops", "check prod")
        .expect("it starts")
        .session;
    works(&held, task);
    held.close_chat(steward).expect("closed");

    let said = reports(&held, &id, task);

    assert!(
        matches!(
            &said,
            Answer::Reported {
                kept_for: Some(_),
                ..
            }
        ),
        "{said:?}"
    );
    its_turn_ends(&held, task);
    settles(&held, task);
    crate::dispatched::end_look(&held, task, Looked::WaitedOut);
    assert!(open_chats(&held).contains(&task));
    assert!(held.hooks().board().needs_you().contains(&task));
}

#[test]
fn a_report_that_lands_when_the_task_s_turn_is_already_over_ends_it_with_no_further_move() {
    // A report written for a task whose turn had ended (a cancelled task that sent none), or
    // sent by a command that outlived its turn: nothing more will be heard from the chat, so
    // the look made as the report is delivered is the one that settles it.
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    rests(&held, task);

    let said = reports(&held, &id, task);

    assert!(
        matches!(said, Answer::Reported { .. } | Answer::Finished { .. }),
        "{said:?}"
    );
    assert!(open_chats(&held).contains(&task), "it has its moment first");
    settles(&held, task);
    assert!(!open_chats(&held).contains(&task));
    assert_eq!(finished_under(&held, steward).len(), 1);
}

#[test]
fn a_reopen_whose_harness_could_not_bring_the_conversation_back_puts_the_row_back_saying_why() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    let row = finished_under(&held, steward).remove(0);
    assert_eq!(row.not_reopened, None);

    let reopened = crate::finished::reopen(&held, &row.id, A_SIZE).expect("started");
    assert_eq!(finished_under(&held, steward), Vec::new());
    // The harness was given the conversation and ended at once, before purlis heard a word
    // from it: it had pruned it.
    host.program_ends(reopened, KILLED());

    // The row is back, as it was, and says why. Nothing was cleared.
    let rows = finished_under(&held, steward);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, row.id);
    assert_eq!(
        rows[0].not_reopened.as_deref(),
        Some(crate::dispatched::NOT_RESUMED)
    );
    assert!(!record_of(&held, task).cleared);
    // And it can be tried again: the reason goes with the next try.
    let _ = closes(&held, reopened);
    crate::finished::reopen(&held, &row.id, A_SIZE).expect("started again");
}

#[test]
fn a_reopen_is_refused_where_the_profile_now_runs_another_harness() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    let record = record_of(&held, task);
    let ran = record
        .worker
        .harness
        .clone()
        .expect("its harness is recorded");
    // The record as it would read had the task run on another harness than its profile
    // runs today (the profile was pointed elsewhere since).
    let file = dispatchrecord::dir(held.root()).join(format!("{}.json", record.id));
    let text = std::fs::read_to_string(&file).expect("the record");
    let other = if ran == "codex" { "opencode" } else { "codex" };
    let altered = text.replace(
        &format!("\"harness\": \"{ran}\""),
        &format!("\"harness\": \"{other}\""),
    );
    assert_ne!(altered, text, "the record names its harness");
    std::fs::write(&file, altered).expect("written");
    let chats_before = open_chats(&held).len();

    let refused = crate::finished::reopen(&held, &record.id, A_SIZE).unwrap_err();

    assert!(
        refused.starts_with(&format!(
            "'check prod' cannot be reopened: it ran on {other}, and the profile '"
        )),
        "{refused}"
    );
    assert!(
        refused.ends_with("Its report is still here to read."),
        "{refused}"
    );
    // Nothing started, and the row is still there to try again once the profile is mended.
    assert_eq!(open_chats(&held).len(), chats_before);
    assert_eq!(finished_under(&held, steward).len(), 1);
}

#[test]
fn a_reopen_is_refused_where_the_project_no_longer_lists_the_task_s_profile_for_its_persona() {
    // Where #1509 meets #1485's Reopen: a finished task is started again on the profile its
    // dispatch chose, so it is held to the project's list as it reads now.
    let (plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    let record = record_of(&held, task);
    let (persona, profile) = (
        record.persona.clone().expect("it ran as a persona"),
        record.worker.profile.clone().expect("on a profile"),
    );
    let manifest = plane.root.join(purlis_core::plane::MANIFEST);
    let before = std::fs::read_to_string(&manifest).expect("the manifest");
    let listing = |profiles: &str| {
        std::fs::write(
            &manifest,
            format!("{before}\n[dispatch.profiles]\n{persona} = [{profiles}]\n"),
        )
        .expect("the manifest");
    };
    let chats_before = open_chats(&held).len();

    // The project came to list only another profile for that persona.
    listing("\"other\"");
    let refused = crate::finished::reopen(&held, &record.id, A_SIZE).unwrap_err();
    assert_eq!(
        Some(refused.clone()),
        purlis_core::dispatchprofiles::task_reopen_refusal(
            held.root(),
            Some(&persona),
            &profile,
            false
        ),
        "the core's own sentence"
    );
    assert!(
        refused.starts_with(&format!(
            "This task ran as persona '{persona}' on profile '{profile}', and the project now \
             lists only 'other' for that persona, so it was not reopened."
        )),
        "{refused}"
    );
    assert!(
        refused.ends_with("Its report is still here to read."),
        "{refused}"
    );
    // Nothing started, and the row is still there to try again.
    assert_eq!(open_chats(&held).len(), chats_before);
    assert_eq!(finished_under(&held, steward).len(), 1);
    assert!(!record_of(&held, task).cleared);

    // Listed again, the same row reopens.
    listing(&format!("\"other\", \"{profile}\""));
    let reopened = crate::finished::reopen(&held, &record.id, A_SIZE).expect("reopened");
    assert_eq!(open_chats(&held).len(), chats_before + 1);
    assert_eq!(held.chats().handed_from(reopened), None);
}

#[test]
fn a_task_that_had_reported_when_the_app_quit_is_a_finished_row_at_the_next_launch() {
    // M2. It reported, and the app quit before purlis had ended it: in its moment to settle.
    let (plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    let still_working = a_task_of(&held, &id, steward, "read the logs");
    works(&held, task);
    reports(&held, &id, task);
    its_turn_ends(&held, task);
    assert!(open_chats(&held).contains(&task), "not ended yet");
    // What a quit writes: every open chat, the reported task among them.
    let at_quit = held.chats().record();
    assert_eq!(at_quit.chats.len(), 3);
    let asker_id = held.chats().chat_at(steward).and_then(|at| at.id);

    // The next launch: the record is read, and the finished task is left out of the put-back.
    let (back, _) = crate::finished::put_back_without_the_finished(held.root(), &at_quit);

    let numbers: Vec<u32> = back.chats.iter().filter_map(|chat| chat.number).collect();
    assert_eq!(numbers, [steward, still_working]);
    // **The app that quit is gone before the next one opens the project**, as it is in life:
    // one project is never open twice in one process. Two of them would be two listeners on
    // the project's one hook socket, and the first could not be woken to stop. Bounded, so a
    // close that does not come back fails here and says so.
    bounded("the app that quit, closing its project", move || {
        drop(held);
        drop(quit);
        drop(host);
    });
    // Put back on a host of its own, as a new launch has: nothing is started for the task.
    let relaunched = Pretend::default();
    let planes = planes_on(&relaunched);
    let again = planes.open(&plane.root);
    let held = planes.held(&again).expect("held");
    let started = held.chats().put_back(&back, A_SIZE);
    assert_eq!(
        started.len(),
        2,
        "the steward chat and the task still working"
    );
    assert_eq!(relaunched.asked().len(), 2);
    // It is a finished row under the chat that asked, by that chat's id, read from the store.
    let steward_now = started
        .iter()
        .find(|open| held.chats().chat_at(open.session).and_then(|at| at.id) == asker_id)
        .expect("the steward chat is back")
        .session;
    let rows = finished_under(&held, steward_now);
    assert_eq!(
        rows.iter()
            .map(|row| (row.name.as_str(), row.how, row.reopens))
            .collect::<Vec<_>>(),
        [("check prod", crate::finished::How::Done, true)]
    );
}

#[test]
fn a_task_a_launch_leaves_out_keeps_its_closed_record() {
    // #6487. It ends for good where the put back leaves it out, never closing through
    // `close_as`, so the record a close keeps is kept here.
    let (_plane, _host, _quit, id, held, steward, task) = a_steward_and_its_task();
    let (still_working, finished, _) =
        a_reported_task_and_one_working(&_host, &held, &id, steward, task);
    let at_quit = held.chats().record();

    crate::finished::put_back_without_the_finished(held.root(), &at_quit);

    let kept = purlis_core::chatrecords::every(held.root());
    assert_eq!(
        kept.iter()
            .map(|one| (one.number, one.id.as_str()))
            .collect::<Vec<_>>(),
        [(task, finished.as_str())],
        "only the task left out, not {steward} or {still_working}, which go on"
    );
}

/// A steward chat, a task that reported and one still working, each showing a screen of its own:
/// the task's id, and the one still working's.
fn a_reported_task_and_one_working(
    host: &Pretend,
    held: &Held,
    id: &PlaneId,
    steward: u32,
    task: u32,
) -> (u32, String, String) {
    let still_working = a_task_of(held, id, steward, "read the logs");
    works(held, task);
    reports(held, id, task);
    its_turn_ends(held, task);
    host.shows(steward, "the steward's own screen\r\n");
    host.shows(task, "check prod: all green\r\n");
    host.shows(still_working, "reading the logs\r\n");
    let ulid = |chat: u32| {
        held.chats()
            .chat_at(chat)
            .and_then(|at| at.id)
            .expect("a chat's id")
    };
    (still_working, ulid(task), ulid(still_working))
}

#[test]
fn a_task_that_had_reported_when_the_app_quit_has_its_screen_kept() {
    // #6305. The next launch leaves it out of the put back (`put_back_without_the_finished`), so
    // it never closes through `close_as`: its screen is kept as the app quits, while its session
    // is still there to show it.
    let (plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    let (still_working, finished, working) =
        a_reported_task_and_one_working(&host, &held, &id, steward, task);
    let steward_id = held
        .chats()
        .chat_at(steward)
        .and_then(|at| at.id)
        .expect("id");
    let at_quit = held.chats().record();
    drop(held);

    bounded("the app quitting", move || quit.let_go_of_all());

    let root = plane.root.as_path();
    assert_eq!(
        purlis_core::chatscreens::kept(root, &finished).as_deref(),
        Some("check prod: all green\r\n"),
        "the reported task's screen is kept, so its card's *Read it* works after the launch"
    );
    // The chats the next launch puts back keep nothing: they go on.
    assert_eq!(purlis_core::chatscreens::kept(root, &working), None);
    assert_eq!(purlis_core::chatscreens::kept(root, &steward_id), None);
    // And it is the very chat the put back leaves out.
    let (back, _) = crate::finished::put_back_without_the_finished(root, &at_quit);
    let numbers: Vec<u32> = back.chats.iter().filter_map(|chat| chat.number).collect();
    assert_eq!(numbers, [steward, still_working]);
}

#[test]
fn a_task_s_screen_kept_at_a_quit_reads_on_its_card_after_the_next_launch() {
    // #6305's promise, end to end (#6451's review): the next launch's open sweeps the store
    // (`retention::on_open`) and leaves the screen its record names, and the card reads it.
    let (plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    let (_, finished, _) = a_reported_task_and_one_working(&host, &held, &id, steward, task);
    let at_quit = held.chats().record();
    drop(held);
    bounded("the app quitting", move || quit.let_go_of_all());
    drop(host);

    let relaunched = Pretend::default();
    let planes = planes_on(&relaunched);
    let again = planes.open(&plane.root);
    let held = planes.held(&again).expect("held");
    let (back, _) = crate::finished::put_back_without_the_finished(held.root(), &at_quit);
    held.chats().put_back(&back, A_SIZE);

    let crate::chatcard::ChatLookup::Ended { card } = crate::chatcard::lookup(&held, task) else {
        panic!("the finished task is a card");
    };
    assert!(card.screen_kept, "Read it is there");
    assert_eq!(
        purlis_core::chatscreens::kept(held.root(), &finished).as_deref(),
        Some("check prod: all green\r\n"),
        "and draws what the task showed"
    );
}

#[test]
fn a_quit_is_not_held_past_its_deadline_by_a_task_screen_that_will_not_come() {
    // #6451's review: a host whose view of a finished task never answers (a pool's runner on a
    // half-open link waits out its answer wait) holds the quit no longer than its deadline.
    let (_plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    a_reported_task_and_one_working(&host, &held, &id, steward, task);
    drop(held);
    host.terminal_takes(std::time::Duration::from_secs(30));

    let began = std::time::Instant::now();
    bounded("the app quitting", move || quit.let_go_of_all());

    let took = began.elapsed();
    // The read left behind ends now, not 30 s on in a folder already deleted.
    host.terminal_answers();
    let slack = std::time::Duration::from_millis(1500);
    assert!(
        took < crate::chatcard::SCREENS_KEPT_WITHIN + slack,
        "the quit took {took:?}"
    );
}

#[test]
fn a_quit_keeps_every_project_s_task_screen_within_its_one_deadline() {
    // #6508's review: the deadline was used up one project at a time, so a second project's
    // healthy host had only what the first one's ending left, and its screen was not kept. A
    // read is a watch and an unwatch, each taking a third of the deadline here, and the quiet
    // that says the screen is whole: most of the deadline, so both fit only if read together.
    let (first, second) = (a_plane_with_personas(), a_plane_with_personas());
    let (one, two) = (Pretend::default(), Pretend::default());
    let hosts = [one.clone(), two.clone()];
    let opened = std::sync::atomic::AtomicUsize::new(0);
    let quit = planes().running_sessions_on(Arc::new(move |_, _: &std::path::Path| {
        let which = opened.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::new(hosts[which.min(1)].clone())
    }));
    let mut finished = Vec::new();
    for (plane, host) in [(&first, &one), (&second, &two)] {
        let id = quit.open(&plane.root);
        let held = quit.held(&id).expect("held");
        let alpha = held.root().join("workspaces").join("alpha");
        let steward = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
        let task = a_task_of(&held, &id, steward, "check prod");
        let (_, task_id, _) = a_reported_task_and_one_working(host, &held, &id, steward, task);
        finished.push((plane.root.clone(), task_id));
    }
    let a_third = crate::chatcard::SCREENS_KEPT_WITHIN / 3;
    one.terminal_takes(a_third);
    two.terminal_takes(a_third);

    bounded("the app quitting", move || quit.let_go_of_all());

    for (root, task) in &finished {
        assert_eq!(
            purlis_core::chatscreens::kept(root, task).as_deref(),
            Some("check prod: all green\r\n"),
            "{} kept its task's screen",
            root.display()
        );
    }
}

#[test]
fn a_reported_task_keeps_no_screen_at_a_quit_where_this_machine_keeps_none() {
    let (plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    let (_, finished, _) = a_reported_task_and_one_working(&host, &held, &id, steward, task);
    // Turned off by hand in this machine's own file.
    std::fs::write(
        plane
            .root
            .join(purlis_core::settings::Which::Local.file_at(&plane.root)),
        "[task_screens]\nkeep = false\n",
    )
    .expect("written");
    drop(held);

    bounded("the app quitting", move || quit.let_go_of_all());

    assert_eq!(purlis_core::chatscreens::kept(&plane.root, &finished), None);
    assert!(
        !purlis_core::chatscreens::dir(&plane.root)
            .join(format!("{finished}.screen"))
            .exists()
    );
}

#[test]
fn a_blocked_task_and_one_the_person_took_over_keep_no_screen_at_a_quit() {
    // Both come back at the next launch, on the screen they had: nothing has ended.
    let (plane, host, quit, id, held, steward, task) = a_steward_and_its_task();
    let blocked = a_task_of(&held, &id, steward, "read the logs");
    works(&held, task);
    reports(&held, &id, task);
    assert_eq!(held.operator_input(task, b"one more thing\r"), Ok(()));
    works(&held, blocked);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        blocked,
        Outcome::Blocked,
        None,
    );
    host.shows(task, "taken over\r\n");
    host.shows(blocked, "blocked\r\n");
    let ids: Vec<String> = [task, blocked]
        .iter()
        .map(|chat| {
            held.chats()
                .chat_at(*chat)
                .and_then(|at| at.id)
                .expect("id")
        })
        .collect();
    drop(held);

    bounded("the app quitting", move || quit.let_go_of_all());

    for one in &ids {
        assert_eq!(
            purlis_core::chatscreens::kept(&plane.root, one),
            None,
            "{one}"
        );
    }
}

#[test]
fn a_task_the_person_took_over_and_a_blocked_one_come_back_at_the_next_launch() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    let blocked = a_task_of(&held, &id, steward, "read the logs");
    works(&held, task);
    reports(&held, &id, task);
    assert_eq!(held.operator_input(task, b"one more thing\r"), Ok(()));
    works(&held, blocked);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        blocked,
        Outcome::Blocked,
        None,
    );
    let at_quit = held.chats().record();

    let (back, _) = crate::finished::put_back_without_the_finished(held.root(), &at_quit);

    // Both are the chats they were: the person's work, and a task waiting on something.
    assert_eq!(back, at_quit);
}

// ----- a blocked task, and one the person took up again, report once more (#1768) ---------

#[test]
fn a_blocked_task_reports_again_when_it_has_more_to_say() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    let blocked = tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );
    assert!(matches!(blocked, Answer::Reported { .. }), "{blocked:?}");

    // Unblocked, it finishes the work and says so: one more report, delivered as any is.
    let done = reports(&held, &id, task);

    assert!(matches!(done, Answer::Finished { .. }), "{done:?}");
    assert_eq!(
        waiting(&held, For::Chat(steward)),
        vec![
            ("check prod".to_owned(), false, false),
            ("check prod".to_owned(), false, false)
        ],
        "both reports wait for the steward chat's next turn"
    );
    // Its record ends with the later report, and keeps the blocked one before it.
    let record = record_of(&held, task);
    assert_eq!(
        record.report.map(|report| report.outcome),
        Some(dispatchrecord::Outcome::Done)
    );
    assert_eq!(
        record
            .earlier
            .iter()
            .map(|earlier| earlier.report.outcome)
            .collect::<Vec<_>>(),
        [dispatchrecord::Outcome::Blocked]
    );
    // That was the one more: a third is refused.
    let third = reports(&held, &id, task);
    assert!(
        matches!(&third, Answer::No { why } if why.contains("already reported")),
        "{third:?}"
    );
}

#[test]
fn a_blocked_task_is_not_waited_on_and_is_not_reported_for_when_its_program_ends() {
    // It reported: the chat that asked does not wait on it, and an end of its program is no
    // `ended without a report` over the report it sent.
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );

    assert_eq!(
        stands(&held, steward, task),
        Some((PersonaChatState::Reported, "reported".to_owned()))
    );
    assert!(owing_below(&held, steward).is_empty());
    assert!(held.chats().owed_task_report(task).is_none());
}

#[test]
fn a_task_the_person_took_up_again_reports_once_more() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    reports(&held, &id, task);

    // A key of the person's in its pane after its report: they took it up again.
    assert_eq!(held.operator_input(task, b"one more thing\r"), Ok(()));
    let again = reports(&held, &id, task);

    // Their key stood its end down for good: this report does not bring one back.
    assert!(matches!(again, Answer::Reported { .. }), "{again:?}");
    assert_eq!(waiting(&held, For::Chat(steward)).len(), 2);
    assert_eq!(record_of(&held, task).earlier.len(), 1);
    // One more, not any number.
    let third = reports(&held, &id, task);
    assert!(
        matches!(&third, Answer::No { why } if why.contains("already reported")),
        "{third:?}"
    );
}

#[test]
fn a_task_that_reported_done_or_failed_is_still_refused_a_second_report() {
    for outcome in [Outcome::Done, Outcome::Failed] {
        let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
        works(&held, task);
        tasks_report(&held, &id, &Tickets::default(), task, outcome, None);

        let again = reports(&held, &id, task);

        assert!(
            matches!(&again, Answer::No { why } if why.contains("already reported")),
            "{outcome:?}: {again:?}"
        );
        assert!(record_of(&held, task).earlier.is_empty());
    }
}

#[test]
fn a_blocked_task_the_person_types_into_is_not_ended_at_its_later_report() {
    // The drill of #1768: blocked, unblocked by the person in its own tab, then done. Their
    // key stood the end down for good, so the done report leaves the chat open.
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    works(&held, task);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );
    assert_eq!(held.operator_input(task, b"the VPN is up, go on\r"), Ok(()));

    let done = reports(&held, &id, task);

    assert!(matches!(done, Answer::Reported { .. }), "{done:?}");
    its_turn_ends(&held, task);
    settles(&held, task);
    assert!(
        open_chats(&held).contains(&task),
        "not ended at its later report"
    );
    assert!(record_of(&held, task).kept_open);
}

#[test]
fn a_blocked_task_s_item_on_the_asking_chat_goes_when_its_later_report_lands() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );
    assert_eq!(held.hooks().board().failed_tasks(steward).len(), 1);

    reports(&held, &id, task);

    assert!(held.hooks().board().failed_tasks(steward).is_empty());
}

#[test]
fn a_later_report_kept_for_the_workspace_is_the_one_handed_to_the_asking_chat_once() {
    // The chat that asked is gone at both reports: each is kept for its workspace. Reopened, it
    // is handed the later one, and that one is no longer also waiting for the workspace.
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    closes(&held, steward).expect("closed, and the task kept running");
    works(&held, task);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );
    reports(&held, &id, task);
    let record = record_of(&held, task);

    let owing = purlis_core::dispatchrestart::take_back(held.root(), |one| one.id == record.id);

    let outcome =
        |report: &purlis_core::handback::Handback| report.task.as_ref().map(|task| task.outcome);
    assert_eq!(
        owing
            .iter()
            .map(|one| outcome(&one.report))
            .collect::<Vec<_>>(),
        [Some(Outcome::Done)]
    );
    let workspace = purlis_core::active::Place::Workspace("alpha".to_owned());
    let left = purlis_core::handback::take(held.root(), For::Place(&workspace));
    assert!(
        left.iter()
            .all(|report| outcome(report) != Some(Outcome::Done)),
        "the done report is handed once: {left:?}"
    );
}

// ----- a task owed one more report still sends notes and questions up (#1786) --------------

/// What a task is told it sent to its asking chat.
fn sent_up(said: &Answer) -> Option<purlis_core::dispatchtalk::Kind> {
    match said {
        Answer::Task(answered) => match &**answered {
            Answered::Sent { kind, .. } => Some(*kind),
            _ => None,
        },
        _ => None,
    }
}

fn a_note() -> What {
    What::Note {
        text: "half way through the logs".to_owned(),
        ack: None,
        waiting: None,
    }
}

fn a_question() -> What {
    What::Question {
        text: "Which cluster?".to_owned(),
    }
}

/// Refused as a task that has reported for good is.
fn refused_as_reported(said: &Answer) -> bool {
    *said
        == Answer::No {
            why: purlis_core::dispatchtalk::ALREADY_REPORTED.to_owned(),
        }
}

#[test]
fn a_blocked_task_may_still_send_a_note_and_a_question_until_its_later_report() {
    use purlis_core::dispatchtalk::{self, Kind};
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    tasks_report(
        &held,
        &id,
        &Tickets::default(),
        task,
        Outcome::Blocked,
        None,
    );

    let note = asks(&held, &id, task, a_note());
    let question = asks(&held, &id, task, a_question());

    assert_eq!(sent_up(&note), Some(Kind::Note), "{note:?}");
    assert_eq!(sent_up(&question), Some(Kind::Question), "{question:?}");
    // Both reach the chat that asked, as a task's that owes its report do.
    assert_eq!(
        dispatchtalk::take(held.root(), steward)
            .into_iter()
            .map(|message| (message.kind, message.chat))
            .collect::<Vec<_>>(),
        [(Kind::Note, task), (Kind::Question, task)]
    );
    // The question is one the person may answer from the window, and the asking chat too.
    assert!(crate::dispatched::question_of(&held, task).is_some());
    let answered = asks(
        &held,
        &id,
        steward,
        What::Answer {
            to: task,
            text: "The blue one.".to_owned(),
        },
    );
    assert_eq!(sent_up(&answered), Some(Kind::Answer), "{answered:?}");

    // Its one more report: from then on, as a task that has reported for good.
    reports(&held, &id, task);
    for what in [a_note(), a_question()] {
        let said = asks(&held, &id, task, what);
        assert!(refused_as_reported(&said), "{said:?}");
    }
    assert!(
        dispatchtalk::take(held.root(), steward)
            .iter()
            .all(|message| message.kind != Kind::Note && message.kind != Kind::Question)
    );
}

#[test]
fn a_task_the_person_took_up_again_may_send_a_note_until_its_later_report() {
    use purlis_core::dispatchtalk::Kind;
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
    works(&held, task);
    reports(&held, &id, task);
    let before = asks(&held, &id, task, a_note());
    assert!(refused_as_reported(&before), "{before:?}");

    assert_eq!(held.operator_input(task, b"one more thing\r"), Ok(()));
    let note = asks(&held, &id, task, a_note());

    assert_eq!(sent_up(&note), Some(Kind::Note), "{note:?}");
    reports(&held, &id, task);
    let after = asks(&held, &id, task, a_note());
    assert!(refused_as_reported(&after), "{after:?}");
}

#[test]
fn a_task_that_reported_done_or_failed_still_sends_nothing_up() {
    for outcome in [Outcome::Done, Outcome::Failed] {
        let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_its_task();
        works(&held, task);
        tasks_report(&held, &id, &Tickets::default(), task, outcome, None);

        for what in [a_note(), a_question()] {
            let said = asks(&held, &id, task, what);
            assert!(refused_as_reported(&said), "{outcome:?}: {said:?}");
        }
    }
}

/// A task that ran on pool `builds`'s runner from a workspace on this machine, finished (#9798).
fn a_finished_task_of_a_pool() -> (Plane, Pretend, Planes, Arc<Held>, String, u32) {
    let (plane, host, planes, id, held, _, task) = a_steward_and_its_task();
    host.runs_on_pool(task, "builds");
    reports_and_ends(&held, &id, task);
    let record = record_of(&held, task);
    assert_eq!(record.ran_on.as_deref(), Some("pool:builds"), "{record:?}");
    // What it is composed on from here on is the pool's runner.
    host.on_pool("builds");
    (plane, host, planes, held, record.id, task)
}

/// **Reopen starts a task that ran on a pool there, on its conversation** (#9798): the person's
/// press is all it needs, and its workspace's own place decides nothing.
#[test]
fn reopen_starts_a_pools_task_on_that_pool_on_its_conversation() {
    use purlis_core::machine::StartChoice;
    let (_plane, host, _planes, held, dispatch, task) = a_finished_task_of_a_pool();
    let conversation = record_of(&held, task)
        .conversation
        .expect("it ended in one");

    let reopened = crate::finished::reopen(&held, &dispatch, A_SIZE).expect("reopened");

    let asked = host.resumes();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].0, "builds");
    assert_eq!(asked[0].1.number, task, "the run that must have ended");
    assert_eq!(
        asked[0]
            .1
            .looked_for
            .as_ref()
            .map(|chat| chat.conversation.as_str()),
        Some(conversation.as_str())
    );
    let chat = held.chats().recorded_chat(reopened).expect("open");
    assert_eq!(chat.runs_on, Some(StartChoice::Pool("builds".into())));
    let (number, named, _) = host.named().pop().expect("started on the runner");
    assert_eq!(number, reopened);
    assert_eq!(named.resume.as_deref(), Some(conversation.as_str()));
}

/// **A task reopened on its pool runs in the runner's sandbox where Your level is no sandbox**
/// (#9794, #9798): Your level is about this machine, and the runner is never sent it.
#[test]
fn reopen_on_a_pool_never_takes_your_level_to_the_runner() {
    let (plane, host, _planes, held, dispatch, _) = a_finished_task_of_a_pool();
    crate::sandboxing::no_sandbox_here_for_tests(&plane.root);

    let reopened = crate::finished::reopen(&held, &dispatch, A_SIZE).expect("reopened");

    let (number, named, _) = host.named().pop().expect("started on the runner");
    assert_eq!(number, reopened);
    assert!(!named.without_sandbox, "in the runner's sandbox");
    let chat = held.chats().recorded_chat(reopened).expect("open");
    assert!(!chat.unsandboxed, "and its record says so");
    assert!(
        held.chats()
            .start_notes(reopened)
            .contains(&purlis_core::sandbox::IN_THE_RUNNERS_SANDBOX.to_owned()),
        "and its tab"
    );
}

/// **Where its conversation can't be had there, nothing starts anywhere** (#9798), and the row
/// is still there to press again.
#[test]
fn reopen_refused_by_its_pool_names_the_pool_and_opens_no_chat() {
    let (_plane, host, _planes, held, dispatch, task) = a_finished_task_of_a_pool();
    host.refuses_resume("pool builds's runner could not be reached: it is off");
    let (chats, openings, named) = (
        open_chats(&held).len(),
        host.openings().len(),
        host.named().len(),
    );

    let why = crate::finished::reopen(&held, &dispatch, A_SIZE).expect_err("refused");

    assert_eq!(
        why,
        "'check prod' was not reopened: pool builds's runner could not be reached: it is off"
    );
    assert_eq!(open_chats(&held).len(), chats);
    assert_eq!(
        (host.openings().len(), host.named().len()),
        (openings, named)
    );
    assert!(!record_of(&held, task).cleared);
}

/// **Where a task runs is on its record from its start** (#9798), though it only followed its
/// workspace to the pool: a launch that can't start it again has nothing else to go by.
#[test]
fn a_task_that_followed_its_workspace_to_a_pool_has_the_pool_on_its_record_at_once() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    host.runs_on_pool(steward + 1, "builds");

    let task = a_task_of(&held, &id, steward, "check prod");

    assert_eq!(task, steward + 1);
    let record = record_of(&held, task);
    assert!(record.running());
    assert_eq!(record.ran_on.as_deref(), Some("pool:builds"));
    assert_eq!(
        held.chats().recorded_chat(task).expect("open").runs_on,
        None
    );
}

/// **A record from before purlis kept where a task ran follows its workspace as before** (#9798),
/// and is refused only where that is here, a pool is kept, and its conversation was looked for
/// and is not here.
#[test]
fn a_task_whose_record_does_not_say_where_it_ran_is_refused_only_where_nothing_can_be_resumed() {
    use purlis_core::machine::StartChoice;
    let plane = a_plane_with_personas().with_a_codex_persona();
    let config = plane.root.join("claude-config");
    let local = plane.root.join(purlis_core::profiles::LOCAL_FILE);
    let mut profiles = std::fs::read_to_string(&local).expect("the local file");
    profiles.push_str(&format!(
        "\n[harness.mine]\nkind = \"claude\"\ncommand = [\"claude\"]\n\
         env = {{ CLAUDE_CONFIG_DIR = {:?} }}\n",
        config.display().to_string()
    ));
    std::fs::write(&local, profiles).expect("the profiles");
    let host = Pretend::default();
    let (planes, _config) = planes_keeping_pools(&host, &["builds"]);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = plane.root.join("workspaces/alpha");
    let steward = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    let task = a_task_of(&held, &id, steward, "check prod");
    let mut record = record_of(&held, task);
    record.ran_on = None;
    let conversation =
        purlis_core::harness::SessionId::new("0d6f3c1e-1111-4222-8333-444455556666").expect("one");
    let on =
        |profile: &str| crate::finished::starts_again_on(&held, &record, (profile, &conversation));

    let why = on("mine").expect_err("looked for, and not here");
    assert!(why.contains("does not say where it ran"), "{why}");
    assert!(!why.contains("older purlis"), "{why}");
    // A harness whose conversations can't be looked for is reopened as before.
    assert_eq!(on("cx"), Ok(None));

    let its = config.join("projects/any");
    std::fs::create_dir_all(&its).expect("its folder");
    std::fs::write(its.join(format!("{}.jsonl", conversation.as_str())), "{}\n").expect("kept");
    assert_eq!(on("mine"), Ok(None), "its conversation is here");

    // Its workspace runs on a pool: there, which is asked for the conversation before a start.
    host.on_pool("builds");
    for profile in ["mine", "cx"] {
        assert_eq!(on(profile), Ok(Some(StartChoice::Pool("builds".into()))));
    }
}

/// On a machine that keeps no pool, nothing is looked for.
#[test]
fn a_task_whose_record_does_not_say_where_it_ran_is_reopened_as_before_where_no_pool_is_kept() {
    let (_plane, _host, _planes, id, held, _, task) = a_steward_and_its_task();
    reports_and_ends(&held, &id, task);
    let record = record_of(&held, task);
    let at = dispatchrecord::dir(held.root()).join(format!("{}.json", record.id));
    let mut kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&at).expect("its record")).expect("json");
    kept.as_object_mut().expect("a record").remove("ran_on");
    std::fs::write(&at, serde_json::to_vec_pretty(&kept).expect("json")).expect("written");

    let (chat, _) = crate::finished::reopening(&held, &record.id).expect("as before");

    assert_eq!(chat.runs_on, None);
}
