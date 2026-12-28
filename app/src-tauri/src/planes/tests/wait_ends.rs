// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What becomes of a waiting task as the chats above it end, and who is told** (#10649). These
//! are about waiting and telling alone: who may merge what is tested with the merges.

use super::wake_rights::{a_chat, a_working_task, dispatched_by, tells, was_sent, words_for};
use super::*;

use purlis_core::dispatched::{Answered, What};
use purlis_core::dispatchrecord::{self, Mode, Opening, Outcome, Worktree, waiting_fixture};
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
    let (ended, id) = (name(&held, top), the_id_of(&held, top));

    closes(&held, asker);
    assert!(tasks.iter().all(|task| is_open(&held, *task)));
    closes(&held, top);

    assert!(tasks.iter().all(|task| !is_open(&held, *task)));
    assert!(!is_open(&held, below));
    assert!(sleeps(&host, &held, other), "another lineage's waits on");
    let kept = kept(&updates);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].kind, Kind::TaskDone);
    assert_eq!(kept[0].key, format!("waiting-ended:{id}"));
    assert_eq!(
        kept[0].says,
        format!(
            "`{ended}` ended. 4 tasks waiting on requests ended: requests 12, 15, 18 and 21 of \
             `app`. Merge them in the Review tab."
        )
    );
    // Its record says it reported, and never that it went without a report.
    let record = its_record(&held, &me);
    let report = record.report.expect("it ends with a report");
    assert_eq!(report.outcome, Outcome::Done);
    assert!(!report.text.contains("without"), "{}", report.text);
    assert_eq!(record.ended_by, None);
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
