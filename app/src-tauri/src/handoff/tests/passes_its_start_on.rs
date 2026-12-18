// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat the person started without the sandbox passes it on to its own persona's tasks only by
//! their answer, asked once, and only down an unbroken chain (#7612 part 2; ADR 0067 §7 as
//! amended 2026-12-18).
//!
//! Against the app's own records on a pretend session host. A test settles what an answer let go
//! itself, at the moment it names ([`crate::passon::settle`]).

use super::*;

/// A project with personas on a pretend session host, recording events, and a steward chat in
/// `alpha` the person started without the sandbox: a root.
fn a_root() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let planes = planes_on(&host).recording_events(Some(crate::hooks::Events::here(
        purlis_core::eventlog::Recorder::new(
            purlis_core::eventlog::Log::open(&plane.root.join("events"), "DEVICE").expect("a log"),
            purlis_core::eventlog::ArgsKey::open(&plane.root.join("events")).expect("a key"),
        ),
    )));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let root = a_chat_without_sandbox_as(&held, &plane.root, Some("steward"), &alpha);
    (plane, host, planes, id, held, root)
}

/// What the window draws of root `root`: which way it went, and the tasks waiting on it.
fn shown_of(held: &Held, root: u32) -> crate::passon::PassOnShown {
    crate::passon::shown(held)
        .into_iter()
        .find(|one| one.session == root)
        .expect("a root")
}

/// Settles what an answer let go now, telling the window of each chat that started: their
/// sessions.
fn settled(held: &Held, id: &PlaneId) -> Vec<u32> {
    let started = Mutex::new(Vec::new());
    crate::passon::settle(held, id, crate::passon::now(), &|arrived| {
        started.lock().unwrap().push(arrived.session);
    });
    started.into_inner().unwrap()
}

#[test]
fn a_roots_own_persona_task_is_held_for_the_person_and_nothing_starts() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let before = held.chats().open_now().len();

    let (said, told) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");

    assert_eq!(
        said,
        Answer::HeldForTheSandbox {
            to: "steward".to_owned()
        }
    );
    assert!(told.is_none());
    assert_eq!(held.chats().open_now().len(), before, "nothing started");
    let shown = shown_of(&held, root);
    assert_eq!(shown.state, crate::passon::PassOnState::Asked);
    assert_eq!(shown.waiting, vec!["tidy up".to_owned()]);
}

#[test]
fn a_task_that_joins_is_named_in_the_same_question() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    for name in ["measure the fetch", "read the CI log"] {
        let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, name);
        assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    }
    assert_eq!(
        crate::passon::shown(&held)
            .iter()
            .filter(|one| one.session == root)
            .count(),
        1,
        "one question"
    );
    assert_eq!(
        shown_of(&held, root).waiting,
        vec!["measure the fetch".to_owned(), "read the CI log".to_owned()]
    );
}

#[test]
fn run_starts_the_waiting_task_without_the_sandbox_and_it_passes_it_on_in_turn() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let answered = crate::passon::answer(&held, root, true, &["tidy up".to_owned()]);
    assert!(answered.is_ok(), "{answered:?}");
    let started = settled(&held, &id);

    assert_eq!(started.len(), 1, "{started:?}");
    let task = started[0];
    assert!(held.chats().started_unsandboxed(task), "passed on");
    assert_eq!(
        held.chats().pass_on().standing(task),
        purlis_core::sandbox::passon::Standing::Inherited { root }
    );
    assert_eq!(shown_of(&held, root).state, crate::passon::PassOnState::Run);
    assert!(
        crate::passon::shown(&held)
            .iter()
            .all(|one| one.session != task),
        "a task that inherited it is never a root of its own"
    );
    // Its next task follows the answer at once, asking nobody.
    let (next, _) = dispatch(&held, &id, &Tickets::default(), task, None, "and the docs");
    let Answer::Dispatched {
        chat: grandchild, ..
    } = next
    else {
        panic!("dispatched, not {next:?}");
    };
    assert!(held.chats().started_unsandboxed(grandchild));
}

#[test]
fn keep_starts_the_waiting_task_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    crate::passon::answer(&held, root, false, &["tidy up".to_owned()]).expect("kept");
    let started = settled(&held, &id);

    assert_eq!(started.len(), 1, "{started:?}");
    assert!(!held.chats().started_unsandboxed(started[0]));
    assert_eq!(
        held.chats().pass_on().standing(started[0]),
        purlis_core::sandbox::passon::Standing::Neither
    );
}

#[test]
fn an_answer_to_tasks_the_person_did_not_read_answers_nothing() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    for name in ["one", "two"] {
        let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, name);
        assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    }
    let refused = crate::passon::answer(&held, root, true, &["one".to_owned()]);
    assert!(refused.is_err(), "{refused:?}");
    assert!(settled(&held, &id).is_empty(), "nothing started");
    assert_eq!(
        shown_of(&held, root).state,
        crate::passon::PassOnState::Asked
    );
}

#[test]
fn a_task_to_another_persona_is_never_held_on_the_question() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        root,
        Some("devops"),
        "check the queue",
    );
    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "another persona breaks the chain: {said:?}"
    );
    assert_eq!(
        shown_of(&held, root).state,
        crate::passon::PassOnState::NotAsked
    );
}

#[test]
fn closing_the_root_ends_its_answer_and_its_tasks_after_start_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    let task = a_task_of(&held, &id, root, "tidy up");
    assert!(held.chats().started_unsandboxed(task));

    let _ = held.close_chat(root);

    assert!(crate::passon::shown(&held).is_empty(), "no root now");
    assert_eq!(
        held.chats().pass_on().standing(task),
        purlis_core::sandbox::passon::Standing::Neither,
        "its task's chain is broken"
    );
    let after = a_task_of(&held, &id, task, "and the docs");
    assert!(!held.chats().started_unsandboxed(after), "sandboxed");
}

#[test]
fn a_root_closed_while_its_tasks_wait_lets_them_start_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let _ = held.close_chat(root);
    let started = settled(&held, &id);

    // Its asking chat is gone, so it is refused as any dispatch of a closed chat is, or
    // starts sandboxed: never without the sandbox.
    assert!(
        started
            .iter()
            .all(|task| !held.chats().started_unsandboxed(*task)),
        "{started:?}"
    );
}

#[test]
fn a_question_is_answered_only_by_the_window() {
    // The command is the window's alone: no chat, command line or hook reaches it.
    assert!(
        purlis_session_protocol::ui::WINDOW_ONLY.contains(&"answer_pass_on"),
        "answer_pass_on is window-only"
    );
}
