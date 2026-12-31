// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What becomes of a waiting task as the chats above it end, and who is told** (#10649). These
//! are about waiting and telling alone: who may merge what is tested with the merges.

use super::wake_rights::{a_chat, a_working_task, dispatched_by, tells, was_sent, words_for};
use super::*;
use crate::anystep::AnyStep;

use purlis_core::dispatched::{Answered, What};
use purlis_core::dispatchrecord::{self, Mode, Opening, Outcome, Worktree, waiting_fixture};
use purlis_core::dispatchtalk::PersonSaid;
use purlis_core::hookwire::Answer;
use purlis_core::inboxupdates::{Kind, Update};

type Updates = Arc<Mutex<Vec<Update>>>;

/// A project on the pretend host, and the Updates it keeps.
fn a_project(host: &Pretend, dir: &Path) -> (Planes, Arc<Held>, Updates) {
    let updates = Updates::default();
    let telling = Arc::clone(&updates);
    let (planes, _logs, held) = hibernating_on_with(host, dir, |planes| {
        planes.telling_question_updates(Arc::new(move |_, update| {
            telling.lock().expect("the updates").push(update);
            true
        }))
    });
    (planes, held, updates)
}

/// The Updates kept so far.
fn kept(updates: &Updates) -> Vec<Update> {
    updates.lock().expect("the updates").clone()
}

/// A task of `asker`'s asleep while it waits on request `request` of `app`, its dispatch changed by
/// `change` first.
fn a_task_waiting_on(
    host: &Pretend,
    held: &Held,
    dir: &Path,
    asker: u32,
    request: u64,
    change: impl FnOnce(&mut Opening),
) -> u32 {
    let waiting = purlis_core::reopen::Owed::Waiting { request };
    let task = a_task_heard_at_rest(held, dir, asker, waiting);
    dispatched_by(held, asker, task, |opening| {
        opening.place.worktree = Some(Worktree {
            repo: "app".to_owned(),
            piece: format!("work-{request}"),
            branch: Some(format!("task/work-{request}")),
            there_before: false,
            removed: None,
            kept: Vec::new(),
            rest: Default::default(),
        });
        change(opening);
    });
    held.tasks()
        .ledger()
        .started(task, std::time::SystemTime::now());
    a_turn(held, task);
    assert!(sleeps(host, held, task), "it waits asleep");
    task
}

/// Chat `chat`'s tab is closed, and whatever that woke is done.
fn closes(held: &Held, chat: u32) {
    held.close_chat_by_the_person(chat).expect("it closes");
    crate::dispatched::woke_later::settled();
}

/// Whether chat `chat` is still open.
fn is_open(held: &Held, chat: u32) -> bool {
    held.chats().recorded_chat(chat).is_some()
}

/// The name chat `chat` is shown under.
fn name(held: &Held, chat: u32) -> String {
    held.chats().shown_name(chat).expect("its name")
}

/// The dispatch record chat `chat` works or worked.
fn its_record(held: &Held, chat: &dispatchrecord::ChatRef) -> dispatchrecord::Record {
    dispatchrecord::latest_for(held.root(), chat).expect("its record")
}

#[test]
fn with_its_asking_chat_ended_a_task_waits_on_and_the_nearest_chat_above_is_told_once() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let middle = a_working_task(&held, dir.path(), top);
    let asker = a_working_task(&held, dir.path(), middle);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let (ended, waits) = (name(&held, asker), name(&held, task));

    closes(&held, asker);

    assert!(sleeps(&host, &held, task), "it waits on, asleep");
    assert!(kept(&updates).is_empty());
    assert_eq!(
        words_for(&held, middle),
        [format!(
            "⬢ purlis: `{ended}` ended. `{waits}` (chat {task}) still waits on request 12 of \
             `app`, and this chat can send it a fix with `dispatch_tell`. This line is purlis's \
             own."
        )]
    );
    assert!(words_for(&held, top).is_empty(), "the nearest alone");
    // That its own task was ended, and what became of the one below: each once, whether its line
    // for the first was typed before the second was left for it, or one line says both (#11028).
    let typed = typed_lines(&host, middle);
    for said in [
        format!("the person ended a task this chat dispatched (chat {asker})"),
        format!("that waited on its request (chat {task})"),
    ] {
        let times: usize = typed.iter().map(|line| line.matches(&said).count()).sum();
        assert_eq!(times, 1, "{said}: {typed:?}");
    }

    // An unrelated chat's end tells nobody again.
    let other = a_chat(&held, dir.path());
    closes(&held, other);
    assert_eq!(words_for(&held, middle).len(), 1);
}

#[test]
fn the_chat_two_steps_up_is_told_and_its_tell_wakes_the_task() {
    // With B-06b (#10646).
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});

    closes(&held, asker);
    assert_eq!(words_for(&held, top).len(), 1);

    assert!(was_sent(&tells(&held, top, task)));
    assert!(held.hibernated().woken_as(task).is_some(), "it is awake");
}

#[test]
fn every_waiting_task_ends_when_no_chat_above_is_left_with_one_update_naming_their_requests() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let tasks: Vec<u32> = [18, 12, 15]
        .into_iter()
        .map(|request| a_task_waiting_on(&host, &held, dir.path(), asker, request, |_| {}))
        .collect();
    // One below a waiting task ends with it, in the same Update.
    let below = a_task_waiting_on(&host, &held, dir.path(), tasks[0], 21, |_| {});
    let me = crate::dispatches::chat_ref(&held, tasks[0]).expect("its chat");
    let unrelated = a_chat(&held, dir.path());
    let other = a_task_waiting_on(&host, &held, dir.path(), unrelated, 30, |_| {});

    closes(&held, asker);
    assert!(tasks.iter().all(|task| is_open(&held, *task)));
    closes(&held, top);

    assert!(tasks.iter().all(|task| !is_open(&held, *task)));
    assert!(!is_open(&held, below));
    assert!(sleeps(&host, &held, other), "another lineage's waits on");
    assert_eq!(kept(&updates).len(), 1, "{:?}", kept(&updates));
    // Its record says it reported, and never that it went without a report.
    let record = its_record(&held, &me);
    let report = record.report.expect("it ends with a report");
    assert_eq!(report.outcome, Outcome::Done);
    assert_eq!(
        report.text,
        "The task reported done, and ended while it waited on request 18."
    );
    assert_eq!(record.ended_by, None);
}

/// R-267. What is kept is all this reads, so each part of it can fail here alone.
#[test]
fn the_update_for_tasks_that_ended_with_a_chat_is_one_task_done_update_keyed_by_that_chat() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 18, |_| {});
    for request in [12, 15] {
        a_task_waiting_on(&host, &held, dir.path(), asker, request, |_| {});
    }
    // One below a waiting task ends with it, in the same Update.
    a_task_waiting_on(&host, &held, dir.path(), task, 21, |_| {});
    let (ended, id) = (name(&held, asker), the_id_of(&held, asker));

    closes(&held, asker);

    let kept: Vec<(Kind, String, String)> = kept(&updates)
        .into_iter()
        .map(|one| (one.kind, one.key, one.says))
        .collect();
    assert_eq!(
        kept,
        [(
            Kind::TaskDone,
            format!("waiting-ended:{id}"),
            format!(
                "`{ended}` ended. 4 tasks waiting on requests ended: requests 12, 15, 18 and 21 \
                 of `app`. Merge them in the Review tab."
            )
        )]
    );
}

#[test]
fn a_waiting_task_that_is_closed_ends_with_its_last_report_moved_out_of_the_earlier_ones() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    for text in ["Built it.", "Fixed it."] {
        crate::dispatches::reported_while_waiting(&held, task, Outcome::Done, text, None);
    }

    closes(&held, task);

    let record = its_record(&held, &me);
    let earlier: Vec<&str> = record
        .earlier
        .iter()
        .map(|one| one.report.text.as_str())
        .collect();
    assert_eq!(record.report.expect("its report").text, "Fixed it.");
    assert_eq!(earlier, ["Built it."]);
}

#[test]
fn a_waiting_task_of_another_persona_ends_with_its_asking_chat_and_the_chat_above_is_told() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |opening| {
        opening.asker.chat.persona = Some("steward".to_owned());
    });
    let (ended, waited) = (name(&held, asker), name(&held, task));

    closes(&held, asker);

    assert!(!is_open(&held, task));
    assert_eq!(
        words_for(&held, top),
        [format!(
            "⬢ purlis: `{ended}` ended, and `{waited}` (chat {task}) ended with it. Request 12 of \
             `app` is still open; only the person can merge it now. This line is purlis's own."
        )]
    );
    assert_eq!(kept(&updates).len(), 1);
}

#[test]
fn past_a_handoff_a_waiting_task_ends_with_its_asking_chat_and_the_chat_that_handed_off_is_told() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_chat(&held, dir.path());
    dispatched_by(&held, top, asker, |opening| opening.mode = Mode::Handoff);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});

    closes(&held, asker);

    assert!(!is_open(&held, task));
    let words = words_for(&held, top);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains("only the person can merge"), "{words:?}");
}

#[test]
fn a_dispatch_record_that_does_not_read_ends_no_waiting_task() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let torn = format!("{{ \"worker\": \"{}\"", the_id_of(&held, asker));
    std::fs::write(
        dispatchrecord::dir(held.root()).join(format!("{}.json", dispatchrecord::mint())),
        torn,
    )
    .expect("a torn record");

    closes(&held, asker);

    assert!(sleeps(&host, &held, task), "it waits on");
    assert!(kept(&updates).is_empty());
}

#[test]
fn a_chat_that_ends_during_a_launch_is_looked_at_once_the_put_back_has_settled() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let record = one_chat_on("/nowhere/a-program");
    let begun = held.begin_reopen(Ok(record), purlis_core::reopen::Choice::ReopenAll);
    assert!(held.chats().still_coming() > 0, "a chat is coming back");

    closes(&held, asker);
    assert!(sleeps(&host, &held, task), "nothing is decided yet");

    let _ = held.finish_reopen(begun, STARTING);
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task));
    assert_eq!(kept(&updates).len(), 1);
}

#[test]
fn a_launch_ends_a_waiting_task_no_open_chat_is_above_and_none_where_its_record_did_not_read() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let gone = dispatchrecord::mint();
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |opening| {
        opening.asker.chat.id = Some(gone.clone());
        opening.asker.chat.name = "steward 3".to_owned();
    });

    crate::waitends::put_back_settled(&held, false);
    crate::dispatched::woke_later::settled();
    assert!(sleeps(&host, &held, task), "the launch knows of no chat");

    crate::waitends::put_back_settled(&held, true);
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task));
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].key, format!("waiting-ended:{gone}"));
    assert!(kept[0].says.starts_with("`steward 3` ended. 1 task"));
}

#[test]
fn a_chat_that_ends_above_a_waiting_task_reads_no_more_records_in_a_large_store_8558() {
    const SEEDED: usize = 300;
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    let model = its_record(&held, &me);
    for _ in 0..SEEDED {
        let mut other = model.clone();
        other.id = dispatchrecord::mint();
        other.worker.chat.id = Some(dispatchrecord::mint());
        other.asker.chat.id = Some(dispatchrecord::mint());
        other.ended = Some("2026-10-07T12:04:30+00:00".to_owned());
        std::fs::write(
            dispatchrecord::dir(held.root()).join(format!("{}.json", other.id)),
            serde_json::to_string_pretty(&other).expect("it serializes"),
        )
        .expect("seeded");
    }
    // The store's summary of what ended is written, as the next read of it writes it.
    let _ = dispatchrecord::latest_for(held.root(), &dispatchrecord::ChatRef::default());

    // Looked at on this thread, whose reads are counted.
    held.tasks().chats_ended(vec![crate::waitends::Ended {
        id: the_id_of(&held, asker),
        name: name(&held, asker),
    }]);
    let _ = dispatchrecord::reads::taken();
    crate::waitends::look(&held, false);
    let read = dispatchrecord::reads::taken();

    assert!(read < SEEDED / 10, "it read {read} record files");
}

#[test]
fn a_waiting_task_the_person_closes_ends_and_its_asking_chat_is_told_who_can_still_merge() {
    let ways: [fn(&Arc<Held>, u32); 2] = [
        |held, task| closes(held, task),
        |held, task| {
            crate::stopping::end_task_in_a_test(held, task, crate::stopping::Way::Now, false)
                .expect("closed");
            crate::dispatched::woke_later::settled();
        },
    ];
    for closed in ways {
        for (own, who) in [
            (true, "this chat can still merge it"),
            (false, "only the person can merge it now"),
        ] {
            let dir = tempfile::tempdir().expect("a directory");
            let host = Pretend::default();
            let (_planes, held, updates) = a_project(&host, dir.path());
            let asker = a_chat(&held, dir.path());
            let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |opening| {
                if !own {
                    opening.asker.chat.persona = Some("steward".to_owned());
                }
            });
            let waited = name(&held, task);

            closed(&held, task);

            assert!(!is_open(&held, task));
            assert_eq!(
                words_for(&held, asker),
                [format!(
                    "⬢ purlis: the person closed `{waited}` (chat {task}), which had reported. \
                     Request 12 of `app` is still open; {who}. This line is purlis's own."
                )]
            );
            assert!(kept(&updates).is_empty(), "the person did it");
        }
    }
}

#[test]
fn a_waiting_task_its_asking_chat_closes_ends_and_the_answer_says_who_can_still_merge() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});

    let said = asks_after(&held, asker, What::Close { of: task });
    crate::dispatched::woke_later::settled();

    let Answer::Task(answered) = said else {
        panic!("closed, not {said:?}");
    };
    let Answered::Closed { left, .. } = *answered else {
        panic!("closed, not {answered:?}");
    };
    assert_eq!(
        left.as_deref(),
        Some("Request 12 of `app` is still open; this chat can still merge it.")
    );
    assert!(!is_open(&held, task));
    assert!(words_for(&held, asker).is_empty(), "it did it itself");
}

#[test]
fn ending_a_waiting_task_says_which_chat_can_still_merge_and_whether_any_can() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let own = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let others = a_task_waiting_on(&host, &held, dir.path(), asker, 15, |opening| {
        opening.asker.chat.persona = Some("steward".to_owned());
    });
    let working = a_working_task(&held, dir.path(), asker);
    let facts = |task| {
        let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
        (ending.can_merge, ending.any_can_merge)
    };

    assert_eq!(facts(own), (Some(name(&held, asker)), Some(true)));
    assert_eq!(facts(others), (None, Some(false)));
    assert_eq!(facts(working), (None, None));
    let waiting = waiting_fixture::WAITING;
    let unrecorded = a_task_heard_at_rest(&held, dir.path(), asker, waiting);
    assert_eq!(facts(unrecorded), (None, Some(false)), "no record says so");
}

/// What chat `task`'s row is told of its wait.
fn row_says(held: &Held, task: u32) -> Option<crate::HandedFromNote> {
    let open = held.chats().open_now();
    let open = open.iter().find(|open| open.session == task)?.clone();
    let mut outcomes = crate::dispatches::Outcomes::of(held);
    crate::with_task_standing(held, &mut outcomes, crate::drawn_of(held, open)).from
}

#[test]
fn the_row_of_a_waiting_task_says_its_request_the_requests_repo_and_when_it_last_reported() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let working = a_working_task(&held, dir.path(), asker);
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    let waiting = |task| row_says(&held, task).expect("a task").waiting;

    let id = its_record(&held, &me).id;
    let before = waiting(task).expect("it waits");
    assert_eq!(
        (before.id, before.repo.as_deref(), before.reported),
        (id.clone(), Some("app"), None)
    );

    crate::dispatches::reported_while_waiting(&held, task, Outcome::Done, "Built it.", None);
    let at = its_record(&held, &me).earlier[0].at.clone();
    let note = row_says(&held, task).expect("a task");
    assert_eq!(note.request, Some(12));
    assert_eq!(note.outcome, None);
    let after = note.waiting.expect("it waits");
    assert_eq!((after.id, after.reported), (id, Some(at)));
    assert_eq!(waiting(working), None);
}

#[test]
fn ending_a_waiting_task_says_which_request_it_waits_on() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let working = a_working_task(&held, dir.path(), asker);
    let request = |task| {
        crate::stopping::task_ending_of(&held, task)
            .expect("a task")
            .request
    };

    assert_eq!(request(task), Some(12));
    assert_eq!(request(working), None);
}

/// Checked against the close itself, so the count and what a close ends cannot come apart.
#[test]
fn closing_a_chat_says_how_many_waiting_tasks_end_with_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let first = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    // One below a waiting task ends with it.
    let below = a_task_waiting_on(&host, &held, dir.path(), first, 21, |_| {});
    let own = a_task_waiting_on(&host, &held, dir.path(), top, 15, |_| {});
    let unrelated = a_chat(&held, dir.path());
    let other = a_task_waiting_on(&host, &held, dir.path(), unrelated, 30, |_| {});
    let says = |chat| {
        let closing = crate::handoff::closing_chat_of(&held, chat);
        (closing.waiting, closing.waiting_if_stopped)
    };

    assert_eq!(says(asker), (0, 0), "the chat above can still send a fix");
    assert_eq!(says(top), (1, 3), "the working task keeps its own waiting");
    assert_eq!(says(unrelated), (1, 1));

    closes(&held, top);
    assert!(!is_open(&held, own));
    assert!(is_open(&held, first) && is_open(&held, below));
    assert_eq!(says(asker), (2, 2));
    closes(&held, asker);
    assert!(!is_open(&held, first) && !is_open(&held, below));
    assert!(is_open(&held, other));
}

/// The ways the person closes a task that waits on its request.
const WAYS_TO_CLOSE: [fn(&Arc<Held>, u32); 3] = [
    |held, task| held.close_chat_by_the_person(task).expect("it closes"),
    |held, task| assert_eq!(held.close_chat_stopping(task, true), [task]),
    |held, task| {
        crate::stopping::end_task_in_a_test(held, task, crate::stopping::Way::Now, false)
            .expect("closed");
    },
];

/// Request 12, which `task` waits on, merged, as the merge watch's consumer tells it.
fn its_request_merged(held: &Arc<Held>, task: u32) {
    use crate::requestends::{OfAProject, Waiting as _, Waits};
    let one = Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request: 12,
    };
    let merged = purlis_core::requestended::How::Merged;
    OfAProject(Arc::downgrade(held)).ended(&one, "acme/app", merged);
    crate::dispatched::woke_later::settled();
}

/// The one thing chat `asker` was told.
fn told_once(held: &Held, asker: u32) -> String {
    let told = words_for(held, asker);
    let [told] = told.as_slice() else {
        panic!("told once: {told:?}");
    };
    told.clone()
}

#[test]
fn a_waiting_task_whose_request_ended_and_which_the_person_closes_is_told_of_once_by_the_first() {
    for close in WAYS_TO_CLOSE {
        for request_first in [true, false] {
            let dir = tempfile::tempdir().expect("a directory");
            let host = Pretend::default();
            let (_planes, held, _updates) = a_project(&host, dir.path());
            let asker = a_chat(&held, dir.path());
            let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});

            if request_first {
                its_request_merged(&held, task);
            }
            close(&held, task);
            crate::dispatched::woke_later::settled();
            its_request_merged(&held, task);

            let told = told_once(&held, asker);
            let first = if request_first {
                "merged"
            } else {
                "the person closed"
            };
            assert!(told.contains(first), "{told}");
            assert_eq!(told.contains("still open"), !request_first, "{told}");
        }
    }
}

/// The request's end lands as the close waits for the lock both are decided under.
#[test]
fn a_request_that_ends_as_the_person_closes_its_task_is_not_said_to_be_still_open() {
    for close in WAYS_TO_CLOSE.into_iter().take(2) {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, held, _updates) = a_project(&host, dir.path());
        let asker = a_chat(&held, dir.path());
        let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
        let gate = crate::planes::tests_pause::hold_a_close_before_it_decides(held.root());

        let closing = {
            let held = Arc::clone(&held);
            std::thread::spawn(move || close(&held, task))
        };
        gate.reached();
        its_request_merged(&held, task);
        gate.open();
        closing.join().expect("the close ends");
        crate::dispatched::woke_later::settled();

        assert!(!is_open(&held, task));
        let told = told_once(&held, asker);
        assert!(told.contains("merged"), "{told}");
    }
}

/// Who can still merge is the merge rule's to say (`dispatchrecord::link_on`): with
/// `[merge_lineage]` a chat two steps above can, and without it only the person.
#[test]
fn a_chat_two_steps_above_a_waiting_task_can_merge_its_request_only_with_merge_lineage() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    closes(&held, asker);
    let any_step = AnyStep::accepted(held.root());
    let who_can = || {
        let ending = crate::stopping::task_ending_of(&held, task).expect("a task");
        (ending.can_merge, ending.any_can_merge)
    };
    assert_eq!(who_can(), (Some(name(&held, top)), Some(true)));
    any_step.taken_out();
    assert_eq!(who_can(), (None, Some(false)));

    // Told on this thread, where the setting is in force.
    let closing = crate::waitends::Closing::of(&held, task).expect("it waits");
    held.close_chat(task).expect("it closes");
    crate::waitends::closed_by_the_person(&held, &closing);
    let told = told_once(&held, top);
    assert!(
        told.contains("Request 12 of `app` is still open; only the person can merge it now."),
        "{told}"
    );
}

/// R-247: with its asking chat ended, a task waits for a chat two steps above it, and goes on
/// waiting once the project takes `[merge_lineage]` out again.
#[test]
fn a_waiting_task_waits_on_after_the_project_takes_merge_lineage_out() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let any_step = AnyStep::accepted(held.root());
    closes(&held, asker);
    // Looked at on this thread, where the setting is in force.
    crate::waitends::look(&held, true);
    assert!(sleeps(&host, &held, task), "it waits with the key");

    any_step.taken_out();
    crate::waitends::look(&held, true);

    assert!(sleeps(&host, &held, task), "it waits on without it");
    assert!(kept(&updates).is_empty(), "{:?}", kept(&updates));
}

/// C1-02 holds a merge of a branch purlis did not cut for the task.
#[test]
fn no_chat_can_merge_the_request_of_a_waiting_task_purlis_cut_no_branch_for() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |opening| {
        opening.place.worktree = None;
    });

    let ending = crate::stopping::task_ending_of(&held, task).expect("a task");

    assert_eq!(
        (ending.can_merge, ending.any_can_merge),
        (None, Some(false))
    );
}

#[test]
fn a_waiting_task_being_stopped_as_its_asking_chat_ends_is_left_to_its_stop_and_ends_after_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let beside = a_task_waiting_on(&host, &held, dir.path(), asker, 15, |_| {});
    let way = crate::stopping::Way::Report;
    let acts = crate::stopping::record_in_a_test(&held, task, way, false, || ()).expect("pressed");
    assert!(held.stopping().is_stopping(task));

    closes(&held, asker);
    assert!(is_open(&held, task), "its stop ends it, or leaves it");
    assert!(kept(&updates).is_empty(), "{:?}", kept(&updates));

    crate::stopping::carry_out_in_a_test(&held, acts);
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task), "no chat is left to wake it");
    assert!(!is_open(&held, beside));
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].says.contains("requests 12 and 15 of `app`"),
        "{kept:?}"
    );
}

#[test]
fn a_waiting_task_being_cancelled_as_its_asking_chat_ends_is_left_to_its_cancel() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let waiting = purlis_core::reopen::Owed::Waiting { request: 12 };
    let task = a_task_heard_at_rest(&held, dir.path(), asker, waiting);
    dispatched_by(&held, asker, task, |_| {});
    asks_after(&held, asker, What::Cancel { of: task });
    assert!(held.stopping().is_cancelling(task), "it is asked first");

    closes(&held, asker);

    assert!(held.stopping().is_cancelling(task), "its cancel goes on");
    assert!(is_open(&held, task));
    assert!(kept(&updates).is_empty(), "{:?}", kept(&updates));
}

/// The next turn of chat `chat` reads what purlis kept for it, as its prompt's hook does.
fn its_turn_reads(held: &Held, chat: u32) -> Vec<String> {
    let said = crate::turnfeed::read_from_person(held, chat);
    let numbers: Vec<u32> = said.iter().map(PersonSaid::number).collect();
    held.tasks().ledger().handed_from_person(chat, &numbers);
    said.iter()
        .map(purlis_core::dispatchtalk::person_said)
        .collect()
}

/// The close lands as the person's stop is about to end the task, and the asking chat reads of it
/// before the stop goes on: one note is kept for each task, so a second is seen only once the
/// first was read.
#[test]
fn a_task_the_person_closes_as_their_stop_of_it_ends_is_told_of_once() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let gate = crate::planes::tests_pause::hold_a_close_before_it_decides(held.root());

    let stopping = {
        let held = Arc::clone(&held);
        std::thread::spawn(move || WAYS_TO_CLOSE[2](&held, task))
    };
    gate.reached();
    assert!(is_open(&held, task), "its stop has not ended it yet");
    closes(&held, task);
    let read = its_turn_reads(&held, asker);
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(read[0].contains("the person closed"), "{read:?}");
    assert!(words_for(&held, asker).is_empty(), "it has read it");

    gate.open();
    stopping.join().expect("the stop ends");
    crate::dispatched::woke_later::settled();

    assert!(!is_open(&held, task));
    assert_eq!(words_for(&held, asker), [""; 0], "told of a second time");
}

/// Presses a stop of `task` that asks for a report, and answers what it is to carry out.
fn a_stop_begins(held: &Arc<Held>, task: u32) -> Vec<purlis_core::stops::Act> {
    let way = crate::stopping::Way::Report;
    let acts = crate::stopping::record_in_a_test(held, task, way, false, || ()).expect("pressed");
    assert!(held.stopping().is_stopping(task));
    acts
}

/// The stop is pressed once the look has read the records, and before it decides.
#[test]
fn a_stop_that_begins_in_the_middle_of_a_look_leaves_one_update_naming_every_request() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let below = a_task_waiting_on(&host, &held, dir.path(), task, 21, |_| {});
    let beside = a_task_waiting_on(&host, &held, dir.path(), asker, 15, |_| {});
    let gate = crate::planes::tests_pause::hold_a_look_before_it_decides(held.root());

    let closing = {
        let held = Arc::clone(&held);
        std::thread::spawn(move || closes(&held, asker))
    };
    gate.reached();
    let acts = a_stop_begins(&held, task);
    gate.open();
    closing.join().expect("the close ends");
    crate::dispatched::woke_later::settled();
    assert!(is_open(&held, task), "its stop ends it, or leaves it");
    assert!(kept(&updates).is_empty(), "{:?}", kept(&updates));

    crate::stopping::carry_out_in_a_test(&held, acts);
    crate::dispatched::woke_later::settled();
    for one in [task, below, beside] {
        assert!(!is_open(&held, one), "no chat is left to wake it");
    }
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].says.contains("requests 12, 15 and 21 of `app`"),
        "{kept:?}"
    );
}

#[test]
fn a_waiting_task_being_stopped_as_a_launch_settles_is_left_to_its_stop_and_ends_after_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let gone = dispatchrecord::mint();
    let [task, beside] = [12, 15].map(|request| {
        a_task_waiting_on(&host, &held, dir.path(), asker, request, |opening| {
            opening.asker.chat.id = Some(gone.clone());
            opening.asker.chat.name = "steward 3".to_owned();
        })
    });
    let acts = a_stop_begins(&held, task);

    crate::waitends::put_back_settled(&held, true);
    crate::dispatched::woke_later::settled();
    assert!(is_open(&held, task), "its stop ends it, or leaves it");
    assert!(kept(&updates).is_empty(), "{:?}", kept(&updates));

    crate::stopping::carry_out_in_a_test(&held, acts);
    crate::dispatched::woke_later::settled();
    assert!(!is_open(&held, task));
    assert!(!is_open(&held, beside));
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].says.contains("requests 12 and 15 of `app`"),
        "{kept:?}"
    );
}

#[test]
fn a_task_held_back_beside_one_being_cancelled_ends_once_that_cancel_is_over() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let waiting = purlis_core::reopen::Owed::Waiting { request: 12 };
    let task = a_task_heard_at_rest(&held, dir.path(), asker, waiting);
    dispatched_by(&held, asker, task, |_| {});
    let beside = a_task_waiting_on(&host, &held, dir.path(), asker, 15, |_| {});
    asks_after(&held, asker, What::Cancel { of: task });
    closes(&held, asker);
    assert!(is_open(&held, beside), "they are looked at together");

    crate::stopping::clock_ran_out_in_a_test(&held, task, false);
    crate::dispatched::woke_later::settled();

    assert!(!held.stopping().is_cancelling(task));
    // Its program is ended a moment later: nothing here waits for that.
    assert!(!is_open(&held, beside), "no chat is left to wake it");
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].says.contains("request 15 of `app`"), "{kept:?}");
}

#[test]
fn a_waiting_task_with_no_dispatch_record_waits_on_past_its_asking_chat_and_the_log_says_so_once() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_heard_at_rest(&held, dir.path(), asker, waiting_fixture::WAITING);
    let looks = || {
        crate::mainwatch::tests::logged(|| {
            let ended = crate::waitends::Ended {
                id: the_id_of(&held, task),
                name: "steward 3".to_owned(),
            };
            held.tasks().chats_ended(vec![ended]);
            crate::waitends::look(&held, false);
        })
    };
    let says = format!("waiting task {task} waits on");
    assert!(!looks().contains(&says), "its asking chat is open");
    // Closed while a launch puts chats back, so that only the looks here are made.
    let record = one_chat_on("/nowhere/a-program");
    let _begun = held.begin_reopen(Ok(record), purlis_core::reopen::Choice::ReopenAll);

    closes(&held, asker);

    assert!(is_open(&held, task));
    let logged = looks();
    assert!(logged.contains(&says), "{logged}");
    assert!(!looks().contains(&says), "once for each task");
    assert!(is_open(&held, task));
}

/// Each close a look makes takes the lock of its own (#10653): a stop pressed once all is decided
/// is not waited out by the closes, and what ends with one chat is still said in one Update.
#[test]
fn a_stop_that_begins_as_a_look_closes_its_tasks_leaves_one_update_naming_every_request() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let [task, beside] =
        [12, 15].map(|request| a_task_waiting_on(&host, &held, dir.path(), asker, request, |_| {}));
    let gate = crate::planes::tests_pause::hold_a_look_before_it_closes(held.root());

    let closing = {
        let held = Arc::clone(&held);
        std::thread::spawn(move || closes(&held, asker))
    };
    gate.reached();
    let acts = a_stop_begins(&held, task);
    gate.open();
    closing.join().expect("the close ends");
    crate::dispatched::woke_later::settled();
    assert!(is_open(&held, task), "its stop ends it, or leaves it");

    crate::stopping::carry_out_in_a_test(&held, acts);
    crate::dispatched::woke_later::settled();
    for one in [task, beside] {
        assert!(!is_open(&held, one), "no chat is left to wake it");
    }
    let kept = kept(&updates);
    let last = kept.last().expect("an Update");
    assert!(kept.iter().all(|one| one.key == last.key), "one: {kept:?}");
    assert!(
        last.says.contains("requests 12 and 15 of `app`"),
        "{kept:?}"
    );
}

/// A task waiting on request 12 that a stop cannot leave waiting: its host does not hibernate it.
fn a_waiting_task_that_cannot_sleep(host: &Pretend, held: &Held, dir: &Path, asker: u32) -> u32 {
    let waiting = purlis_core::reopen::Owed::Waiting { request: 12 };
    let task = a_task_heard_at_rest(held, dir, asker, waiting);
    dispatched_by(held, asker, task, |_| {});
    host.hibernates_not(task, Some("the host said no"));
    let me = crate::dispatches::chat_ref(held, task).expect("its chat");
    let record = its_record(held, &me).id;
    assert!(dispatchrecord::starts_waiting(held.root(), &record, 12).expect("written"));
    task
}

const AT_ITS_LIMIT: purlis_core::dispatchlimits::Reached =
    purlis_core::dispatchlimits::Reached::Time {
        limit: 30,
        worked: 30,
    };

/// A record that ended with its wait not marked as told is said by the next launch to have ended
/// then (#10653), so each end this app makes marks it, whoever was told or was not.
#[test]
fn every_deliberate_end_of_a_wait_is_marked_as_told_so_no_launch_says_it_again() {
    type Ends = fn(&Arc<Held>, u32, u32);
    let ends: [(&str, Ends); 9] = [
        ("the tab's close", |held, _, task| {
            WAYS_TO_CLOSE[0](held, task);
        }),
        ("stop them, and close", |held, _, task| {
            WAYS_TO_CLOSE[1](held, task);
        }),
        ("close now", |held, _, task| WAYS_TO_CLOSE[2](held, task)),
        ("a close with nobody named", |held, _, task| {
            held.close_chat(task).expect("it closes");
        }),
        ("its asking chat's close", |held, asker, task| {
            asks_after(held, asker, What::Close { of: task });
        }),
        ("its asking chats' ends", |held, asker, _| {
            let top = held.chats().handed_from(asker).expect("its asker").chat;
            WAYS_TO_CLOSE[0](held, top);
            WAYS_TO_CLOSE[0](held, asker);
        }),
        ("a stop with its asking chat", |held, asker, _| {
            let way = crate::stopping::Way::Now;
            crate::stopping::end_task_in_a_test(held, asker, way, true).expect("stopped");
        }),
        ("a limit", |held, _, task| {
            let stopped = crate::stopping::stop_at_a_limit(held, task, AT_ITS_LIMIT);
            assert_eq!(stopped, 1);
        }),
        ("its request's end", |held, _, task| {
            its_request_merged(held, task);
        }),
    ];
    for (how, end) in ends {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, held, _updates) = a_project(&host, dir.path());
        let top = a_chat(&held, dir.path());
        let asker = a_working_task(&held, dir.path(), top);
        let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
        let me = crate::dispatches::chat_ref(&held, task).expect("its chat");

        end(&held, asker, task);
        crate::dispatched::woke_later::settled();

        let record = its_record(&held, &me);
        assert!(!record.running(), "{how}: it ended");
        assert!(record.waits.expect("it waited").end_told, "{how}");
    }
}

#[test]
fn a_waiting_task_stopped_with_its_asking_chat_is_told_of_to_the_nearest_chat_left_above() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let top = a_chat(&held, dir.path());
    let asker = a_working_task(&held, dir.path(), top);
    let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);

    let way = crate::stopping::Way::Now;
    crate::stopping::end_task_in_a_test(&held, asker, way, true).expect("stopped");
    crate::dispatched::woke_later::settled();

    assert!(!is_open(&held, task) && !is_open(&held, asker));
    let told = told_once(&held, top);
    assert!(told.contains("the person closed"), "{told}");
    assert!(told.contains("only the person can merge it now"), "{told}");
}

#[test]
fn a_waiting_task_stopped_at_a_limit_that_cannot_sleep_is_told_of_as_stopped_there() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);

    let stopped = crate::stopping::stop_at_a_limit(&held, task, AT_ITS_LIMIT);
    assert_eq!(stopped, 1);
    crate::dispatched::woke_later::settled();

    assert!(!is_open(&held, task));
    let told = told_once(&held, asker);
    assert!(told.contains("at its time limit"), "{told}");
    assert!(told.contains("Request 12 is still open"), "{told}");
    assert!(!told.contains("the person closed"), "{told}");
}

/// Two dispatches of chat `asker`, of two launches: each was chat 9 of its own, both called
/// `build the form`, each waited on request 12 of its own repo, and nothing was said of its end.
fn two_ended_tasks_under_one_number(held: &Held, asker: u32) -> Vec<dispatchrecord::Record> {
    let ids = ["01K6TASKFR0MLAUNCH0000000A", "01K6TASKFR0MLAUNCH0000000B"];
    for (id, repo) in ids.into_iter().zip(["app", "docs"]) {
        let me = dispatchrecord::ChatRef {
            chat: 9,
            id: Some(id.to_owned()),
            name: "build the form".to_owned(),
            persona: None,
        };
        dispatched_by(held, asker, asker, |opening| {
            opening.worker.chat = me.clone();
            opening.place.worktree = Some(Worktree {
                repo: repo.to_owned(),
                piece: "work-12".to_owned(),
                branch: Some("task/work-12".to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            });
        });
        let (root, record) = (held.root(), its_record(held, &me).id);
        let now = jiff::Timestamp::now();
        assert!(dispatchrecord::starts_waiting(root, &record, 12).expect("written"));
        assert!(dispatchrecord::wait_over(root, &record, "Built.", None, now).expect("ended"));
    }
    let mut records = dispatchrecord::list(held.root());
    records.retain(|record| record.waits.is_some());
    assert_eq!(records.len(), 2, "precondition");
    records
}

/// A number is dealt again in another launch, so it names no task across them (#10653).
#[test]
fn two_tasks_of_different_launches_under_one_number_and_name_are_each_told_of() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let records = two_ended_tasks_under_one_number(&held, asker);
    let nothing_was_open = purlis_core::reopen::Record::default();
    let launch = purlis_core::dispatchrestart::at_launch(held.root(), &nothing_was_open, &[]);

    let unsaid = crate::waitback::ended_unsaid(&launch, &records);
    crate::waitback::tell_what_ended(&held, unsaid);
    crate::dispatched::woke_later::settled();

    let told = words_for(&held, asker);
    assert_eq!(told.len(), 2, "{told:?}");
    for repo in ["`app`", "`docs`"] {
        assert!(told.iter().any(|one| one.contains(repo)), "{told:?}");
    }
}

#[test]
fn a_resumed_chat_is_told_of_each_request_left_open_though_its_tasks_shared_a_number() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    two_ended_tasks_under_one_number(&held, asker);
    let resumed = a_chat(&held, dir.path());

    crate::waitback::resumed(&held, resumed, &the_id_of(&held, asker));

    let told = words_for(&held, resumed);
    assert_eq!(told.len(), 2, "{told:?}");
}

/// The person ends a task a launch could not start: it had reported, so it did not fail, and the
/// chat that asked is told once, by purlis's note alone.
#[test]
fn a_waiting_task_a_launch_could_not_start_ends_with_its_report_as_the_person_lets_it_go() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    crate::dispatches::reported_while_waiting(&held, task, Outcome::Done, "Built.", None);
    let chat = held.chats().recorded_chat(task).expect("it is open");
    held.chats().keep_waiting(crate::chats::WaitingChat {
        chat,
        why: "it is the person's to start".to_owned(),
        approval: None,
        told: None,
    });
    let id = the_id_of(&held, task);

    crate::restored::forgetting(&held, &id, || held.chats().forget(&id)).expect("it is waiting");
    crate::dispatched::woke_later::settled();

    let record = its_record(&held, &me);
    let report = record.report.expect("its last report");
    assert_eq!(report.outcome, Outcome::Done);
    assert_eq!(report.text, "Built.");
    assert!(record.waits.expect("it waited").end_told);
    let told = told_once(&held, asker);
    assert!(told.contains("the person closed"), "{told}");
    let to_it = purlis_core::handback::For::Chat(asker);
    let reports = purlis_core::handback::take(held.root(), to_it);
    assert!(reports.is_empty(), "told of no failure: {reports:?}");
}

/// `task`, open, is among the chats a launch could not start too.
fn is_kept_waiting_to_start(held: &Held, task: u32) -> String {
    let chat = held.chats().recorded_chat(task).expect("it is open");
    held.chats().keep_waiting(crate::chats::WaitingChat {
        chat,
        why: "it is the person's to start".to_owned(),
        approval: None,
        told: None,
    });
    the_id_of(held, task)
}

/// #11059: End task on its row, as the person letting go of it.
#[test]
fn a_waiting_task_a_launch_could_not_start_is_closed_and_not_failed_by_end_task_on_its_row() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
    let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
    crate::dispatches::reported_while_waiting(&held, task, Outcome::Done, "Built.", None);
    let id = is_kept_waiting_to_start(&held, task);

    crate::unstarted::end(&held, &id).expect("it ends");
    crate::dispatched::woke_later::settled();

    is_kept_no_more(&held);
    let record = its_record(&held, &me);
    let report = record.report.expect("its last report");
    assert_eq!((report.outcome, &*report.text), (Outcome::Done, "Built."));
    assert!(record.waits.expect("it waited").end_told);
    let told = told_once(&held, asker);
    assert!(told.contains("the person closed"), "{told}");
    let to_it = purlis_core::handback::For::Chat(asker);
    let reports = purlis_core::handback::take(held.root(), to_it);
    assert!(reports.is_empty(), "told of no failure: {reports:?}");
}

/// #11059: the asking chat has not started yet as the request merges, so it is told as it does, and
/// how the request ended is still known where the app quit before that.
#[test]
fn a_chat_that_starts_after_its_tasks_request_ended_is_told_how_even_past_a_second_quit() {
    for quits_again in [false, true] {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, held, _updates) = a_project(&host, dir.path());
        let asker = a_chat(&held, dir.path());
        let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
        let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
        // The number its task knows it by is not dealt yet.
        let from = held.chats().handed_from(task).expect("a task");
        let not_started = purlis_core::reopen::HandedFrom {
            chat: 990,
            id: Some(the_id_of(&held, asker)),
            ..from
        };
        held.chats().handed_from_for_tests(task, not_started);
        is_kept_waiting_to_start(&held, asker);

        its_request_merged(&held, task);

        let record = its_record(&held, &me);
        assert!(!record.running(), "its task ended");
        assert!(
            !record.waits.expect("it waited").end_told,
            "nobody was told"
        );
        assert_eq!(words_for(&held, asker), Vec::<String>::new());

        let kept = held.tasks().take_unsaid();
        let unsaid = if quits_again {
            let nothing_was_open = purlis_core::reopen::Record::default();
            let root = held.root();
            let launch = purlis_core::dispatchrestart::at_launch(root, &nothing_was_open, &[]);
            crate::waitback::ended_unsaid(&launch, &dispatchrecord::list(root))
        } else {
            kept
        };
        crate::waitback::tell_what_ended(&held, unsaid);
        crate::dispatched::woke_later::settled();

        let told = told_once(&held, asker);
        assert!(told.contains("request 12 of `acme/app` merged"), "{told}");
        let waits = its_record(&held, &me).waits.expect("it waited");
        assert!(waits.end_told && waits.request_ended);
    }
}

/// #11059: closed and opened again while a stop has the task, the request is open as it closes.
#[test]
fn a_request_opened_again_during_a_stop_is_said_to_be_open_as_its_task_closes() {
    use crate::requestends::{OfAProject, Waiting as _, Waits};
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_task_waiting_on(&host, &held, dir.path(), asker, 12, |_| {});
    let one = Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request: 12,
    };
    a_stop_begins(&held, task);
    let project = OfAProject(Arc::downgrade(&held));
    let closed = purlis_core::requestended::How::Closed;
    project.ended(&one, "acme/app", closed);
    let id = the_id_of(&held, task);
    assert!(held.tasks().ended_in_a_stop(&id).is_some(), "precondition");

    project.still_open(&one);
    held.close_chat_by_the_person(task).expect("it closes");
    crate::dispatched::woke_later::settled();

    let told = told_once(&held, asker);
    assert!(told.contains("still open"), "{told}");
    assert!(!told.contains("closed without merging"), "{told}");
}

/// No chat is left waiting to start, and none is left asleep.
fn is_kept_no_more(held: &Held) {
    let waiting = held.chats().waiting_to_start();
    assert!(waiting.is_empty(), "{waiting:?}");
    assert!(held.hibernated().now().is_empty(), "something sleeps");
}

/// #11132: with no running record there is nothing to end, and the task is let go all the same.
#[test]
fn end_task_lets_go_of_a_waiting_task_that_has_no_running_record() {
    for gone in [false, true] {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, held, _updates) = a_project(&host, dir.path());
        let asker = a_chat(&held, dir.path());
        let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
        let me = crate::dispatches::chat_ref(&held, task).expect("its chat");
        let (root, record) = (held.root(), its_record(&held, &me).id);
        if gone {
            let file = dispatchrecord::dir(root).join(format!("{record}.json"));
            std::fs::remove_file(file).expect("its record is removed");
        } else {
            let now = jiff::Timestamp::now();
            assert!(dispatchrecord::wait_over(root, &record, "Built.", None, now).expect("ended"));
        }
        let id = is_kept_waiting_to_start(&held, task);

        crate::unstarted::end(&held, &id).expect("it is let go");
        crate::dispatched::woke_later::settled();

        is_kept_no_more(&held);
        let to_it = purlis_core::handback::For::Chat(asker);
        let reports = purlis_core::handback::take(held.root(), to_it);
        assert!(reports.is_empty(), "told of no failure: {reports:?}");
    }
}

/// #11132: one whose running record could not be written is not let go of.
#[cfg(unix)]
#[test]
fn end_task_keeps_a_waiting_task_whose_running_record_does_not_end() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, held, _updates) = a_project(&host, dir.path());
    let asker = a_chat(&held, dir.path());
    let task = a_waiting_task_that_cannot_sleep(&host, &held, dir.path(), asker);
    let id = is_kept_waiting_to_start(&held, task);
    let records = dispatchrecord::dir(held.root());
    let may = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&records, mode).expect("its permissions");
    };

    may(0o500);
    let said = crate::unstarted::end(&held, &id);
    may(0o700);

    let said = said.expect_err("it did not end");
    assert!(said.contains("could not be ended"), "{said}");
    let waiting = held.chats().waiting_to_start();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
}
