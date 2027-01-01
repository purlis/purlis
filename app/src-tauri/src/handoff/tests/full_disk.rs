// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task's full disk is told to the chat that asked, by purlis** (#9010, D-DISK-14): with no
//! act of the task's, whatever waits in its queue, once a fall, and for no chat that is no task.

use std::path::Path;

use purlis_core::dispatchtalk::{PersonSaid, person_said};

use super::*;

const GB: u64 = 1_000_000_000;

/// One look, with every disk of 1 TB having `gb` free.
fn look(held: &Held, gb: u64) {
    crate::taskdisk::look_with(
        held,
        &|_: &Path| Ok((gb * GB, 1_000 * GB)),
        &|pool: &str| panic!("no task runs on {pool}"),
    );
}

/// One look, this machine's disk having plenty free and every pool's `gb` of 1 TB, or `None` where
/// its runner does not say. Answers how often a pool was asked.
fn look_on_pools(held: &Held, gb: Option<u64>) -> usize {
    let asked = std::cell::Cell::new(0);
    crate::taskdisk::look_with(
        held,
        &|_: &Path| Ok((900 * GB, 1_000 * GB)),
        &|pool: &str| {
            assert_eq!(pool, "builds");
            asked.set(asked.get() + 1);
            gb.map(|gb| (gb * GB, 1_000 * GB))
                .ok_or_else(|| std::io::Error::other("no link"))
        },
    );
    asked.get()
}

/// What purlis told chat `chat` of its tasks' disks, oldest first.
fn disk_words(held: &Held, chat: u32) -> Vec<String> {
    held.tasks()
        .ledger()
        .talk
        .from_person(chat)
        .iter()
        .filter(|one| matches!(one, PersonSaid::DiskFull { .. }))
        .map(person_said)
        .collect()
}

/// What the window says of chat `chat`'s disk.
fn shown(held: &Held, chat: u32) -> Option<String> {
    held.noticed()
        .all()
        .into_iter()
        .find(|one| one.session == chat)
        .and_then(|one| one.disk_full)
        .map(|full| full.said)
}

#[test]
fn a_task_s_full_disk_is_told_once_to_the_chat_that_asked_and_shown_on_the_task() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);

    look(&held, 100);
    assert_eq!(disk_words(&held, steward), Vec::<String>::new());
    assert_eq!(shown(&held, task), None);

    look(&held, 1);
    let told = disk_words(&held, steward);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains(&format!(
            "The disk task 'check prod' (chat {task}) works on is almost full: 1 GB free. Its \
             commands may fail."
        )),
        "{told:?}"
    );
    assert_eq!(
        shown(&held, task).as_deref(),
        Some("The disk this task works on is almost full: 1 GB free. Its commands may fail.")
    );

    // Once, for as long as it stays full: the note kept is the first one.
    look(&held, 0);
    assert_eq!(disk_words(&held, steward), told);

    // It recovers, so the window's word comes down; it falls again, and is told again.
    look(&held, 100);
    assert_eq!(shown(&held, task), None);
    look(&held, 2);
    let again = disk_words(&held, steward);
    assert!(again[0].contains("2 GB free"), "{again:?}");
}

#[test]
fn a_chat_at_rest_is_typed_a_line_that_its_task_s_disk_is_almost_full() {
    let (_plane, host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    rests(&held, steward);
    look(&held, 1);
    let line = purlis_core::dispatched::nudge(&[purlis_core::dispatched::Landed::DiskFull(task)]);
    let typed = host.typed(steward);
    assert!(
        typed
            .iter()
            .any(|bytes| String::from_utf8_lossy(bytes).contains(&line)),
        "{typed:?}"
    );
}

#[test]
fn it_arrives_while_the_task_s_own_queue_is_full() {
    use purlis_core::dispatchqueue::{MOST_QUEUED, Queued, queue};
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    let to_the_asker = || Queued::Answer {
        to: steward,
        text: "x".to_owned(),
    };
    // Where the project's socket has a queue at all (a long temporary folder has none).
    if queued_by(&held, task, to_the_asker()).is_some() {
        let socket = held.hooks().socket().expect("listening").to_path_buf();
        let token = held.hooks().token_for(task);
        for _ in 1..MOST_QUEUED {
            queue(&socket, task, &token, to_the_asker(), 1).expect("queued");
        }
        assert!(
            queue(&socket, task, &token, to_the_asker(), 1).is_err(),
            "the task can queue no more"
        );
    }
    look(&held, 1);
    assert_eq!(disk_words(&held, steward).len(), 1);
}

#[test]
fn nothing_is_told_of_a_chat_that_is_no_task() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, steward);
    works(&held, task);
    look(&held, 1);
    // The task's note is the only one, and the window shows nothing on the chat that asked.
    let told = disk_words(&held, steward);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains(&format!("(chat {task})")), "{told:?}");
    assert_eq!(shown(&held, steward), None);
    assert_eq!(disk_words(&held, task), Vec::<String>::new());
}

/// **A task on a pool whose disk is full** (#10756): its runner's host says so, so the chat that
/// asked is told once, though the task's own chat can start no command to say it.
#[test]
fn a_task_on_a_full_pool_is_told_of_once_though_its_chat_can_start_no_command() {
    let (_plane, host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    host.runs_on_pool(task, "builds");
    assert_eq!(look_on_pools(&held, Some(100)), 1);
    assert_eq!(disk_words(&held, steward), Vec::<String>::new());

    look_on_pools(&held, Some(1));
    let told = disk_words(&held, steward);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("is almost full: 1 GB free"), "{told:?}");
    assert!(shown(&held, task).is_some());
    look_on_pools(&held, Some(0));
    assert_eq!(disk_words(&held, steward), told);
}

#[test]
fn a_pools_runner_that_does_not_say_is_no_recovery() {
    let (_plane, host, _planes, _id, held, _steward, task) = a_steward_and_its_task();
    works(&held, task);
    host.runs_on_pool(task, "builds");
    look_on_pools(&held, Some(1));
    look_on_pools(&held, None);
    assert!(shown(&held, task).is_some());
    look_on_pools(&held, Some(100));
    assert_eq!(shown(&held, task), None);
}

#[test]
fn a_pool_is_asked_once_a_look_whatever_number_of_tasks_run_on_it() {
    let (_plane, host, _planes, id, held, steward, task) = a_steward_and_its_task();
    let other = a_task_of(&held, &id, steward, "check staging");
    for task in [task, other] {
        works(&held, task);
        host.runs_on_pool(task, "builds");
    }
    assert_eq!(look_on_pools(&held, Some(1)), 1);
    assert_eq!(disk_words(&held, steward).len(), 2);
}

#[test]
fn a_task_started_again_keeps_its_mark_and_is_not_told_of_twice() {
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_its_task();
    works(&held, task);
    look(&held, 1);
    let said = shown(&held, task);
    assert!(said.is_some());
    let again = task + 100;
    crate::taskdisk::followed(&held, task, again);
    assert_eq!(shown(&held, again), said);
    assert_eq!(shown(&held, task), None);
    crate::taskdisk::forget(&held, again);
    assert_eq!(shown(&held, again), None);
    assert_eq!(disk_words(&held, steward).len(), 1);
}
