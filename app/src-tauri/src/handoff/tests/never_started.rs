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
    its_record_before_its_cut_asked(held, asker, number, name, false)
}

/// [`its_record_before_its_cut`], asked for by the person from the asking chat's tab where
/// `by_person` (#1438).
fn its_record_before_its_cut_asked(
    held: &Held,
    asker: u32,
    number: u32,
    name: &str,
    by_person: bool,
) -> String {
    let asking = crate::dispatches::chat_ref(held, asker).expect("the asking chat's ref");
    let record = dispatchrecord::open(
        held.root(),
        dispatchrecord::Opening {
            mode: dispatchrecord::Mode::Task,
            asker: dispatchrecord::Asker {
                chat: asking,
                workspace: Some("alpha".to_owned()),
                by_person,
                session_record: None,
                rest: Default::default(),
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
                rest: Default::default(),
            },
            task: Some(name.to_owned()),
            place: dispatchrecord::Place {
                workspace: Some("alpha".to_owned()),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: "purlis".to_owned(),
                    piece: "tidy-up-x1".to_owned(),
                    branch: Some("tidy-up-x1".to_owned()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                rest: Default::default(),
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
            name: "tidy up".to_owned(),
            left: None,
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

/// A task of chat `asker`'s whose start is under way, as its slot is reserved: the person
/// asked for it from `asker`'s tab where `by_person`.
fn a_starting_task(asker: u32, by_person: bool) -> Chat {
    Chat {
        name: "81".to_owned(),
        label: Some("tidy up".to_owned()),
        persona: Some("steward".to_owned()),
        from: Some(HandedFrom {
            id: None,
            chat: asker,
            name: "steward 1".to_owned(),
            workspace: Place::PlaneRoot,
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
    }
}

/// #8564 round 2: a task the person asked for from the steward's tab whose chat never started
/// is listed as theirs, and the steward cannot cancel it: its dispatch runs on.
#[test]
fn a_never_started_task_the_person_asked_for_is_theirs_and_not_cancelled_by_the_chat() {
    let (_plane, _host, _planes, id, held, steward) = a_steward();
    let record = its_record_before_its_cut_asked(&held, steward, 77, "tidy up", true);

    let listed = rows(&held, &id, steward);
    let row = listed
        .iter()
        .find(|row| row.name == "tidy up")
        .unwrap_or_else(|| panic!("listed: {listed:?}"));
    assert!(row.by_person, "{row:?}");

    let refused = asks(&held, &id, steward, What::Cancel { of: 77 });
    assert_eq!(
        refused,
        Answer::No {
            why: purlis_core::dispatched::asked_by_the_person(77)
        }
    );
    let record = dispatchrecord::read(held.root(), &record).expect("its record");
    assert!(record.running(), "its dispatch runs on");
}

/// #8564 round 2: a task the person asked for whose start is under way is listed as theirs,
/// and the steward cannot cancel it, nor keep a cancel for once it has started.
#[test]
fn a_starting_task_the_person_asked_for_is_theirs_and_not_cancelled_by_the_chat() {
    let (_plane, _host, _planes, id, held, steward) = a_steward();
    let _slot = held.chats().reserve(81, a_starting_task(steward, true));

    let row_of_81 = |held: &Held| {
        rows(held, &id, steward)
            .into_iter()
            .find(|row| row.chat == 81)
            .expect("listed")
    };
    assert!(row_of_81(&held).by_person);

    let refused = asks(&held, &id, steward, What::Cancel { of: 81 });
    assert_eq!(
        refused,
        Answer::No {
            why: purlis_core::dispatched::asked_by_the_person(81)
        }
    );
    assert_eq!(row_of_81(&held).state, "being started", "no cancel kept");
}

/// #8564 round 2: a turn's roster says of a task whose chat never started what its list row
/// says, and never that a restart orphaned it.
#[test]
fn a_turn_s_roster_says_a_never_started_task_never_started() {
    let (_plane, _host, _planes, id, held, steward) = a_steward();
    its_record_before_its_cut(&held, steward, 77, "tidy up");

    let working = super::working(&held, &id, steward, purlis_core::awareness::Tell::Turn);
    let task = working
        .open_tasks
        .iter()
        .find(|task| task.name == "tidy up")
        .unwrap_or_else(|| panic!("in its roster: {:?}", working.open_tasks));
    assert_eq!(
        task.liveness.as_ref().map(|live| live.restart),
        Some(Restart::NotStarted)
    );
    let said = purlis_core::awareness::update(&working, &jiff::Zoned::now()).expect("a roster");
    assert!(
        said.contains("chat 77 'tidy up' its chat never started"),
        "{said}"
    );
    assert!(!said.contains("orphaned by restart"), "{said}");
}

/// #8564 round 2: a cancel kept while a task's start is under way is carried out once it has
/// started, though the chat that cancelled it was started again meanwhile: for the chat
/// started in its place, which its record then names.
#[test]
fn a_cancel_kept_while_starting_holds_across_a_restart_of_the_asking_chat() {
    let (plane, _host, _planes, id, held, steward) = a_steward();
    let again = a_chat_as(&held, &plane.root, Some("steward"), &plane.root);
    let number = held.chats().next_number();
    let slot = held
        .chats()
        .reserve(number, a_starting_task(steward, false));
    let cancelled = asks(&held, &id, steward, What::Cancel { of: number });
    assert!(
        matches!(&cancelled, Answer::Task(answered) if matches!(**answered, Answered::Cancelling { .. })),
        "{cancelled:?}"
    );

    held.followed(steward, again);
    let _ = held.close_chat(steward);
    let moved = held.chats().starting_tasks_of(again);
    assert_eq!(
        moved.iter().map(|task| task.number).collect::<Vec<_>>(),
        vec![number],
        "its slot names the chat started in its place"
    );

    // Its chat starts, as the slot it was reserved under says.
    let mut its_chat = a_starting_task(again, false);
    let start = purlis_core::start::Start {
        profile: Some("work".to_owned()),
        persona: Some("steward".to_owned()),
        name: "81".to_owned(),
        cwd: Some(plane.root.clone()),
        // As `chain_policy_checks` does: on Linux a sandboxed Claude Code chat needs a
        // sandbox-only profile, which a window-made start stands for in tests.
        made: if crate::sandboxing::claude_is_wrapped_here_for_tests() {
            purlis_core::sandbox::Made::Window
        } else {
            purlis_core::sandbox::Made::default()
        },
        ..Default::default()
    };
    let ready = purlis_core::start::ready(&start, &plane.root).expect("it starts");
    its_chat.program = ready.program.clone();
    its_chat.cwd = ready.cwd.clone();
    its_chat.profile = Some("work".to_owned());
    drop(slot);
    let started = held
        .chats()
        .start_ready(&its_chat, &ready, STARTING)
        .expect("it runs");
    assert_eq!(started, number, "started under the number it was dealt");
    crate::dispatched::started(&held, started);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let state = rows(&held, &id, again)
            .into_iter()
            .find(|row| row.chat == number)
            .map(|row| row.state);
        if state
            .as_deref()
            .is_some_and(|state| state.contains("cancel"))
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cancelled once started: {state:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
