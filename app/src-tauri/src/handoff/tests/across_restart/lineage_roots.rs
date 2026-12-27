// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat started by Resume or Reopen is in the lineage of the chat it came from** (#10640):
//! it carries that chat's lineage root, or no root where that can't be read, and what it
//! dispatches copies the same. Each through the start the person presses:
//! `restored::resuming` and `finished::reopen`.

use super::super::ends_at_report::{finished_under, reports_and_ends};
use super::*;

/// The lineage root of chat `chat`, as a dispatch from it copies it.
fn root_in(held: &Held, chat: u32) -> Option<String> {
    let record = held.chats().record();
    let open: Vec<(u32, &Chat)> = record
        .chats
        .iter()
        .filter_map(|one| Some((one.number?, one)))
        .collect();
    assert!(
        open.iter().any(|(number, _)| *number == chat),
        "chat {chat} is open"
    );
    purlis_core::dispatchdecision::root_of(chat, &open)
}

fn id_in(held: &Held, chat: u32) -> String {
    held.chats()
        .recorded_chat(chat)
        .and_then(|one| one.identity.id)
        .expect("an id")
}

/// A steward chat whose task reported and ended, and the task's finished row.
fn a_finished_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, String) {
    let (plane, host, planes, id, held, steward, task) = a_steward_and_a_working_task();
    reports_and_ends(&held, &id, task);
    let row = finished_under(&held, steward).remove(0).id;
    (plane, host, planes, id, held, steward, row)
}

/// The app's records of the chats that closed are gone, as past the month one is kept.
fn forgets_the_closed_chats(held: &Held) {
    let kept = purlis_core::chatrecords::path(held.root());
    if kept.exists() {
        std::fs::remove_file(kept).expect("removed");
    }
}

#[test]
fn a_chat_resumed_from_a_chat_the_person_started_carries_that_chats_root() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, id, held, steward, _task) = a_steward_and_a_working_task();
    let root = id_in(&held, steward);
    let path = writes_its_record(&held, steward);
    closes(&held, steward).expect("closed");

    let resumed = resumes_the_steward(&held, &path).expect("it resumes");

    assert_ne!(id_in(&held, resumed), root, "a chat of its own");
    assert_eq!(root_in(&held, resumed), Some(root.clone()));
    let below = a_task_of(&held, &id, resumed, "check staging");
    assert_eq!(root_in(&held, below), Some(root), "and its task copies it");
}

#[test]
fn a_chat_resumed_from_a_task_carries_the_root_the_task_was_given() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, _id, held, steward, task) = a_steward_and_a_working_task();
    let root = id_in(&held, steward);
    let path = writes_its_record(&held, task);
    closes(&held, task).expect("closed");

    let resumed = resumes_the_steward(&held, &path).expect("it resumes");

    assert_eq!(root_in(&held, resumed), Some(root));
}

#[test]
fn a_finished_task_reopened_carries_the_root_the_task_was_given() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, id, held, steward, row) = a_finished_task();
    let root = id_in(&held, steward);

    let reopened = crate::finished::reopen(&held, &row, A_SIZE).expect("reopened");

    assert_eq!(root_in(&held, reopened), Some(root.clone()));
    let below = a_task_of(&held, &id, reopened, "check staging");
    assert_eq!(root_in(&held, below), Some(root), "and its task copies it");
}

/// R-010: nothing kept the task's root, and the walk over who asked whom still finds it.
#[test]
fn a_task_from_before_roots_were_kept_is_reopened_in_the_lineage_of_the_chat_that_asked() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, _id, held, steward, row) = a_finished_task();
    forgets_the_closed_chats(&held);

    let reopened = crate::finished::reopen(&held, &row, A_SIZE).expect("reopened");

    assert_eq!(root_in(&held, reopened), Some(id_in(&held, steward)));
}

#[test]
fn a_resume_of_a_record_no_chat_is_known_to_have_written_gives_no_root() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, id, held, _steward, _task) = a_steward_and_a_working_task();

    let resumed =
        resumes_the_steward(&held, "workspaces/alpha/sessions/nobodys.md").expect("it resumes");

    assert_eq!(root_in(&held, resumed), None);
    let below = a_task_of(&held, &id, resumed, "check staging");
    assert_eq!(root_in(&held, below), None, "and its task copies that");
}

/// A session record is a file a chat may write: one that says another chat wrote it than the app
/// does decides no lineage.
#[test]
fn a_resume_of_a_record_that_names_another_chat_than_the_app_does_gives_no_root() {
    use purlis_core::reopen::{CarriedRoot, Identity};
    let (_plane, _host, _planes, _id, held, steward, _task) = a_steward_and_a_working_task();
    let wrote = id_in(&held, steward);
    let path = writes_its_record(&held, steward);
    let carried = |named: &str| {
        let mut carried = None;
        let chat = Chat {
            identity: Identity {
                resumed_from: Some(named.to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        let _ = crate::restored::resuming(&held, &path, chat, |chat| {
            carried.clone_from(&chat.identity.root);
            Err("only what it is started as is asked".to_owned())
        });
        carried
    };

    assert_eq!(carried(&wrote), Some(CarriedRoot::Of(wrote.clone())));
    assert_eq!(
        carried("01K6E8ZK6V4Q9T0N3M2B1C5D7F"),
        Some(CarriedRoot::Unknown)
    );
}

/// Nothing kept the task's root, and another dispatch's record names the task and does not read:
/// who asked for it is in doubt.
#[test]
fn a_reopened_task_whose_asking_chat_is_in_doubt_has_no_root() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (_plane, _host, _planes, _id, held, _steward, row) = a_finished_task();
    forgets_the_closed_chats(&held);
    let task = purlis_core::dispatchrecord::read(held.root(), &row)
        .and_then(|record| record.worker.chat.id)
        .expect("the task's chat has an id");
    std::fs::write(
        purlis_core::dispatchrecord::dir(held.root()).join("01K6E8ZK6V4Q9T0N3M2B1C5D7F.json"),
        format!("{{\"worker\": {{\"chat\": {{\"id\": \"{task}\""),
    )
    .expect("written");

    let reopened = crate::finished::reopen(&held, &row, A_SIZE).expect("reopened");

    assert_eq!(root_in(&held, reopened), None);
}

#[test]
fn a_chat_resumed_before_roots_were_carried_has_none_and_neither_has_one_resumed_from_it() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let (plane, host, planes, _id, held, steward, task) = a_steward_and_a_working_task();
    // Its task is over, so the same brief after the relaunch is a new task.
    closes(&held, task).expect("closed");
    // As a build from before this left it: it says which chat it resumed, and no root.
    let mut at_quit = quits(&held);
    let was = at_quit
        .chats
        .iter_mut()
        .find(|chat| chat.number == Some(steward))
        .expect("the steward chat");
    was.identity.resumed_from = Some("01K6E8ZK6V4Q9T0N3M2B1C5D7F".to_owned());
    let (_relaunched, _planes, id, held, _opened) =
        launches_again(&plane, (host.clone(), planes, held), &at_quit);

    assert_eq!(root_in(&held, steward), None);
    let below = a_task_of(&held, &id, steward, "check staging");
    assert_eq!(root_in(&held, below), None);

    let path = writes_its_record(&held, steward);
    closes(&held, steward).expect("closed");
    let resumed = resumes_the_steward(&held, &path).expect("it resumes");
    assert_eq!(root_in(&held, resumed), None);
}
