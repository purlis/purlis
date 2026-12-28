// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the end of its request does to a task that waits on it** (#10650): the task ends with
//! its last report and is not started for it, and the chat that asked is told. How the end is
//! read is `requestends::tests`.

use super::*;

use purlis_core::dispatchrecord::{self, waiting_fixture};
use purlis_core::requestended::How;

use crate::mergewatch::CloneAt;
use crate::requestends::{OfAProject, Waiting as _, Waits};

/// `task`'s request ended as `how`, as the merge watch's consumer tells it.
fn its_request_ended(held: &Arc<Held>, task: u32, how: How) {
    let one = Waits {
        ws: "alpha".to_owned(),
        repo: "app".to_owned(),
        task,
        request: waiting_fixture::REQUEST,
    };
    OfAProject(Arc::downgrade(held)).ended(&one, "acme/app", how);
    crate::dispatched::woke_later::settled();
}

/// Whether chat `session` is open.
fn is_open(held: &Held, session: u32) -> bool {
    held.chats().recorded_chat(session).is_some()
}

/// What purlis's own notes to chat `chat`, for its next turn, say.
fn notes_to(held: &Held, chat: u32) -> Vec<String> {
    held.tasks()
        .ledger()
        .talk
        .from_person(chat)
        .iter()
        .map(purlis_core::dispatchtalk::person_said)
        .collect()
}

#[test]
fn a_hibernated_task_whose_request_ended_ends_with_no_wake_and_its_asking_chat_is_told() {
    for (how, said) in [
        (How::Merged, "merged."),
        (How::Closed, "closed without merging."),
    ] {
        let dir = tempfile::tempdir().expect("a directory");
        let host = Pretend::default();
        let (_planes, logs, held) = hibernating_on(&host, dir.path());
        let (asker, task, id) = an_asker_and_its_waiting_task(&held, dir.path());
        a_turn(&held, task);
        assert!(sleeps(&host, &held, task));
        held.tasks().on_the_clock();

        its_request_ended(&held, task, how);

        let record = recorded(&held, &id);
        assert!(!record.running(), "its record ended");
        assert_eq!(record.ended_by, None);
        assert_eq!(
            record.report.expect("purlis's words, as it kept none").text,
            format!("Request {} of `acme/app` {said}", waiting_fixture::REQUEST)
        );
        assert!(becomes(|| !is_open(&held, task)), "the task closed");
        assert_eq!(wake_runs(&logs), 0, "nothing was started for it");
        let line =
            purlis_core::dispatched::nudge(&[purlis_core::dispatched::Landed::RequestEnded(task)]);
        assert!(
            becomes(|| typed_lines(&host, asker)
                .iter()
                .any(|one| one.contains(&line))),
            "{:?}",
            typed_lines(&host, asker)
        );
        let told = notes_to(&held, asker);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains(said), "{told:?}");
    }
}

#[test]
fn a_task_whose_request_ended_in_its_turn_ends_as_that_turn_does() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let (_asker, task, id) = an_asker_and_its_waiting_task(&held, dir.path());
    a_turn_begins(&held, task);
    held.tasks().on_the_clock();

    its_request_ended(&held, task, How::Merged);

    assert!(!recorded(&held, &id).running());
    std::thread::sleep(purlis_core::dispatched::A_TURN_SETTLES_WITHIN * 2);
    assert!(is_open(&held, task), "its turn goes on");

    its_turn_ends_with(&held, task, purlis_core::ownwork::Said::default());

    assert!(becomes(|| !is_open(&held, task)), "and it ends with it");
}

#[test]
fn a_task_that_waits_on_another_request_or_on_none_is_left_as_it_is() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let (asker, task, id) = an_asker_and_its_waiting_task(&held, dir.path());
    let other = purlis_core::reopen::Owed::Waiting {
        request: waiting_fixture::REQUEST + 1,
    };
    held.chats().owes(task, other);

    its_request_ended(&held, task, How::Merged);

    assert!(recorded(&held, &id).running());
    assert!(is_open(&held, task));
    assert_eq!(notes_to(&held, asker), Vec::<String>::new());
}

/// R-205, R-206: the merge watch is told which clone a task waits on a request of as the
/// project's chats are back at a launch, and that none is once the task ends.
#[test]
fn the_merge_watch_is_told_what_waits_from_the_launch_and_until_the_task_ends() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let told: Arc<Mutex<Vec<Vec<CloneAt>>>> = Arc::default();
    crate::requestends::follow(&held, {
        let told = Arc::clone(&told);
        Arc::new(move |clones| told.lock().unwrap().push(clones.into_iter().collect()))
    });
    let (_asker, task, id) = an_asker_and_its_waiting_task(&held, dir.path());
    // The record a dispatch into a branch folder of `app` writes.
    let mut record = recorded(&held, &id);
    record.place.workspace = Some("alpha".to_owned());
    record.place.worktree = Some(dispatchrecord::Worktree {
        repo: "app".to_owned(),
        piece: "form".to_owned(),
        branch: Some("form".to_owned()),
        there_before: false,
        removed: None,
        kept: Vec::new(),
        rest: Default::default(),
    });
    let file = dispatchrecord::dir(held.root()).join(format!("{id}.json"));
    assert!(file.is_file(), "{}", file.display());
    std::fs::write(file, serde_json::to_string(&record).expect("a record")).expect("written");

    held.who_is_open_is_known();
    crate::dispatched::woke_later::settled();

    let last = || told.lock().unwrap().last().cloned();
    assert_eq!(
        last(),
        Some(vec![CloneAt {
            plane: held.root().to_path_buf(),
            ws: "alpha".to_owned(),
            repo: "app".to_owned(),
        }])
    );

    its_request_ended(&held, task, How::Merged);

    assert_eq!(last(), Some(vec![]));
}

/// R-154: the watch of merge queues reads a request for its time in a queue, and tells the chats
/// that queued it. What it reads ends no task.
#[test]
fn a_queued_request_the_queues_watch_reads_as_closed_ends_no_task() {
    use purlis_core::forge::pr::{Landing, Repo as OnForge};
    use purlis_core::mergehold::{HeadSha, MergeKey, Repo};
    let dir = tempfile::tempdir().expect("a directory");
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on(&host, dir.path());
    let (asker, task, id) = an_asker_and_its_waiting_task(&held, dir.path());
    let key = MergeKey {
        repo: Repo::try_from("acme/app").expect("a repo"),
        number: waiting_fixture::REQUEST,
        head: HeadSha::try_from("a".repeat(40)).expect("a head"),
        base: "main".try_into().expect("a base"),
    };
    let on = OnForge {
        forge: purlis_core::forge::Forge {
            kind: purlis_core::forge::Kind::GitHub,
            host: "github.com".to_owned(),
        },
        path: "acme/app".to_owned(),
    };

    crate::mergeholds::MergeHolds::queue_ends_in_a_test(&held, asker, &key, &on, Landing::Closed);

    assert!(recorded(&held, &id).running());
    let still = held.chats().handed_from(task).map(|from| from.report);
    assert_eq!(still, Some(waiting_fixture::WAITING));
}
