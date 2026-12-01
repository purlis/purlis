// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch whose chat has not started is listed, cancelled and named alike** (#8371).
//!
//! A dispatch the app let through writes its worktree task's record before git cuts its folder.
//! Where the start then hangs or the asking command gives up, the name check refused a new
//! dispatch of that name while no list showed the task and no cancel took its number, and its
//! folder could not be removed. Now the three agree: a start under way is listed under its
//! number and a cancel takes it, and a task whose chat never started is listed under the
//! number its start was dealt, is never said to be a restart's orphan, and a cancel ends its
//! dispatch, which frees its folder.

use purlis_core::dispatched::{Answered, Row, What};
use purlis_core::dispatchliveness::Restart;
use purlis_core::dispatchrecord;

use super::*;

/// A project with personas on a pretend session host, and a steward chat in `alpha`.
fn a_steward() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    (plane, host, planes, id, held, steward)
}

/// Chat `asker`'s rows, as its list answers them.
fn rows(held: &Held, id: &PlaneId, asker: u32) -> Vec<Row> {
    match asks(held, id, asker, What::List) {
        Answer::Task(listed) => match *listed {
            Answered::Listed { rows, .. } => rows,
            other => panic!("a list: {other:?}"),
        },
        other => panic!("a list: {other:?}"),
    }
}

/// The record a worktree task's dispatch writes as it is let through, before its folder is
/// cut and its chat starts (#1472): its worker has the number its start was dealt and no id.
fn its_record_before_its_cut(held: &Held, asker: u32, number: u32, name: &str) -> String {
    let asking = crate::dispatches::chat_ref(held, asker).expect("the asking chat's ref");
    let record = dispatchrecord::open(
        held.root(),
        dispatchrecord::Opening {
            mode: dispatchrecord::Mode::Task,
            asker: dispatchrecord::Asker {
                chat: asking,
                workspace: Some("alpha".to_owned()),
                by_person: false,
                session_record: None,
            },
            persona: Some("steward".to_owned()),
            worker: dispatchrecord::Worker {
                chat: dispatchrecord::ChatRef {
                    chat: number,
                    id: None,
                    name: name.to_owned(),
                    persona: Some("steward".to_owned()),
                },
                harness: None,
                profile: Some("work".to_owned()),
                session_record: None,
            },
            task: Some(name.to_owned()),
            place: dispatchrecord::Place {
                workspace: Some("alpha".to_owned()),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: "purlis".to_owned(),
                    piece: "tidy-up-x1".to_owned(),
                    branch: Some("tidy-up-x1".to_owned()),
                    removed: None,
                    kept: Vec::new(),
                }),
            },
            brief: "# Tidy up".to_owned(),
            report_owed: true,
        },
        jiff::Timestamp::now(),
    )
    .expect("a record");
    assert!(dispatchrecord::before_its_start(&record));
    record.id
}

/// #8371: a dispatch that timed out and whose chat never started is listed under the number
/// its start was dealt, never as a restart's orphan when there was none; a cancel of that
/// number ends its dispatch as one that did not start, which frees its folder; and a new
/// dispatch of the same name starts.
#[test]
fn a_task_whose_chat_never_started_is_listed_cancelled_and_dispatched_again() {
    let (_plane, _host, _planes, id, held, steward) = a_steward();
    let record = its_record_before_its_cut(&held, steward, 77, "tidy up");

    let listed = rows(&held, &id, steward);
    let row = listed
        .iter()
        .find(|row| row.name == "tidy up")
        .unwrap_or_else(|| panic!("listed: {listed:?}"));
    assert_eq!(row.chat, 77, "under the number a cancel takes");
    let live = row.liveness.as_ref().expect("its liveness");
    assert_eq!(live.restart, Restart::NotStarted);
    assert!(!live.said().contains("restart"), "{}", live.said());

    let cancelled = asks(&held, &id, steward, What::Cancel { of: 77 });
    assert_eq!(
        cancelled,
        Answer::Task(Box::new(Answered::Closed {
            of: 77,
            name: "tidy up".to_owned()
        }))
    );
    let ended = dispatchrecord::read(held.root(), &record).expect("its record");
    assert!(
        !ended.running(),
        "its dispatch ended, so its folder is free"
    );
    assert!(ended.did_not_start);
    assert!(
        !rows(&held, &id, steward)
            .iter()
            .any(|row| row.name == "tidy up" && !row.finished),
        "no longer listed as open"
    );

    let (again, _) = dispatch(&held, &id, &Tickets::default(), steward, None, "tidy up");
    assert!(matches!(again, Answer::Dispatched { .. }), "{again:?}");
}

/// #8371 (dev.2641): a task whose start is under way is what a dispatch of the same name is
/// refused for, so its list lists it, under the number the refusal names, and a cancel takes
/// that number: carried out once its chat has started.
#[test]
fn a_task_still_starting_is_listed_under_the_number_its_name_is_refused_for_and_cancelled() {
    let (_plane, _host, _planes, id, held, steward) = a_steward();
    let starting = Chat {
        name: "81".to_owned(),
        label: Some("tidy up".to_owned()),
        persona: Some("steward".to_owned()),
        from: Some(HandedFrom {
            id: None,
            chat: steward,
            name: "steward 1".to_owned(),
            workspace: Place::PlaneRoot,
            report: Owed::Due,
            mode: Mode::Task,
            depth: 1,
            root: None,
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        ..Default::default()
    };
    let slot = held.chats().reserve(81, starting);
    let state_of_81 = |held: &Held| {
        rows(held, &id, steward)
            .into_iter()
            .find(|row| row.chat == 81)
            .map(|row| (row.name, row.state))
    };

    assert_eq!(
        state_of_81(&held),
        Some(("tidy up".to_owned(), "being started".to_owned()))
    );
    let (refused, _) = dispatch(&held, &id, &Tickets::default(), steward, None, "tidy up");
    let Answer::No { why } = &refused else {
        panic!("refused as open: {refused:?}");
    };
    assert!(why.contains("(chat 81,"), "{why}");

    let cancelled = asks(&held, &id, steward, What::Cancel { of: 81 });
    assert_eq!(
        cancelled,
        Answer::Task(Box::new(Answered::Cancelling {
            of: 81,
            name: "tidy up".to_owned()
        }))
    );
    assert_eq!(
        state_of_81(&held),
        Some((
            "tidy up".to_owned(),
            "being started, cancelled once it has".to_owned()
        ))
    );

    // Its start gave up: it is listed no more, and the name is free.
    drop(slot);
    assert_eq!(state_of_81(&held), None);
}
