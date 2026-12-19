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
    // A test settles what an answer let go itself (`settled`), so the app's own settle, on a
    // thread of its own, is not wired: two settles would race for each task, and the one that
    // took it would hide its start from the other (#9992).
    held.chats().pass_on().settles_with(Arc::new(|| {}));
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

/// The names of the tasks waiting on root `root`'s question.
fn names_of(held: &Held, root: u32) -> Vec<String> {
    shown_of(held, root)
        .waiting
        .into_iter()
        .map(|one| one.name)
        .collect()
}

/// The numbers of the tasks waiting on root `root`'s question: what an answer names back.
fn ids_of(held: &Held, root: u32) -> Vec<u32> {
    shown_of(held, root)
        .waiting
        .into_iter()
        .map(|one| one.id)
        .collect()
}

/// **Whether task `task` was passed nothing**: no root's answer started it without the sandbox.
/// Read from the pass-on's own record, not from how the run started, which on a system with no
/// sandbox backend is without the sandbox for every chat.
fn not_passed_on(held: &Held, task: u32) -> bool {
    held.chats().pass_on().standing(task) == purlis_core::sandbox::passon::Standing::Neither
}

/// Settles what an answer let go now, telling the window of each chat that started: their
/// sessions.
fn settled(held: &Held, id: &PlaneId) -> Vec<u32> {
    let started = Mutex::new(Vec::new());
    crate::passon::settle(held, id, held.chats().pass_on().now(), &|arrived| {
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
    assert_eq!(names_of(&held, root), vec!["tidy up".to_owned()]);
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
        names_of(&held, root),
        vec!["measure the fetch".to_owned(), "read the CI log".to_owned()]
    );
}

#[test]
fn run_starts_the_waiting_task_without_the_sandbox_and_it_passes_it_on_in_turn() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let answered = crate::passon::answer(&held, root, true, &ids_of(&held, root));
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
    assert!(!not_passed_on(&held, grandchild), "passed on");
}

#[test]
fn keep_starts_the_waiting_task_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    crate::passon::answer(&held, root, false, &ids_of(&held, root)).expect("kept");
    // However long the test takes to settle it, the start is the test's to see (#9992): the
    // answer's own settle, on a thread of the app's, never takes it first.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let started = settled(&held, &id);

    assert_eq!(started.len(), 1, "{started:?}");
    assert!(not_passed_on(&held, started[0]));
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
    let first = ids_of(&held, root)[..1].to_vec();
    let refused = crate::passon::answer(&held, root, true, &first);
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
    assert!(!not_passed_on(&held, task), "passed on");

    let _ = held.close_chat(root);

    assert!(crate::passon::shown(&held).is_empty(), "no root now");
    assert_eq!(
        held.chats().pass_on().standing(task),
        purlis_core::sandbox::passon::Standing::Neither,
        "its task's chain is broken"
    );
    let after = a_task_of(&held, &id, task, "and the docs");
    assert!(not_passed_on(&held, after), "sandboxed");
}

#[test]
fn a_root_closed_while_its_tasks_wait_lets_them_start_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let open_before = held.chats().open_now().len();
    let _ = held.close_chat(root);
    let started = settled(&held, &id);

    // Its asking chat is gone, so it is refused as any dispatch of a closed chat is, or
    // starts sandboxed: never without the sandbox. Either way it no longer waits.
    assert!(
        started.iter().all(|task| not_passed_on(&held, *task)),
        "{started:?}"
    );
    assert_eq!(
        held.chats().open_now().len(),
        open_before - 1 + started.len(),
        "the root closed, and only what was decided again opened"
    );
    assert!(
        crate::passon::shown(&held).is_empty(),
        "nothing waits on a question"
    );
    assert!(settled(&held, &id).is_empty(), "decided once");
}

/// Root `root` has answered Run from its menu, and a task of its own persona started without
/// the sandbox by it: that task.
fn a_passed_on_task(held: &Held, id: &PlaneId, root: u32) -> u32 {
    crate::passon::answer(held, root, true, &[]).expect("answered from its menu");
    let task = a_task_of(held, id, root, "tidy up");
    assert!(!not_passed_on(held, task), "precondition");
    task
}

/// Its task's chain is broken, and the next task it asks for starts sandboxed.
fn its_chain_is_broken(held: &Held, id: &PlaneId, task: u32, after: &str) {
    assert_eq!(
        held.chats().pass_on().standing(task),
        purlis_core::sandbox::passon::Standing::Neither,
        "{after}: its task's chain is broken"
    );
    let next = a_task_of(held, id, task, "and the docs");
    assert!(
        not_passed_on(held, next),
        "{after}: its task's next task starts sandboxed"
    );
}

#[test]
fn a_root_restarted_in_its_place_ends_its_answer() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let task = a_passed_on_task(&held, &id, root);
    held.chats().ask_restart(root).expect("the person asks");

    let again = held
        .restart_chat(root, STARTING, crate::planes::When::Now)
        .expect("it restarts");

    let crate::planes::Restarted::Started(again) = again else {
        panic!("at once, not {again:?}");
    };
    assert!(crate::passon::shown(&held).is_empty(), "no root now");
    assert_eq!(
        held.chats().pass_on().question(again),
        None,
        "its new run holds no answer"
    );
    its_chain_is_broken(&held, &id, task, "restart");
}

#[test]
fn a_root_restarted_without_the_sandbox_is_a_root_again_with_no_answer() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let task = a_passed_on_task(&held, &id, root);
    held.chats().ask_restart(root).expect("the person asks");

    let again = held
        .restart_chat_without_sandbox(root, None, STARTING)
        .expect("it restarts");

    assert_ne!(again, root);
    assert_eq!(
        held.chats().pass_on().standing(again),
        purlis_core::sandbox::passon::Standing::Root
    );
    assert_eq!(held.chats().pass_on().question(again), None, "asked again");
    its_chain_is_broken(&held, &id, task, "restart without the sandbox");
}

#[test]
fn a_root_whose_program_ends_loses_its_answer() {
    let (_plane, host, _planes, id, held, root) = a_root();
    let task = a_passed_on_task(&held, &id, root);

    host.program_exits(root, purlis_core::session::Exit::Code(0));

    assert!(crate::passon::shown(&held).is_empty(), "no root now");
    its_chain_is_broken(&held, &id, task, "its program's end");
}

#[test]
fn a_hibernated_root_loses_its_answer() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let task = a_passed_on_task(&held, &id, root);
    assert!(
        held.hibernated()
            .latch_and_intend(root, crate::hibernation::By::Operator)
    );

    // The hibernation's mark, recorded with its intent before the program is ended.
    held.chats().mark_hibernated(
        root,
        Some(crate::hibernation::mark_of(
            crate::hibernation::By::Operator,
        )),
    );

    assert!(crate::passon::shown(&held).is_empty(), "no root now");
    its_chain_is_broken(&held, &id, task, "hibernation");
}

#[test]
fn a_task_of_another_persona_is_refused_a_task_of_the_roots_persona_above_it() {
    // steward (the root) → devops → steward: the cycle rule refuses it before the pass-on is
    // read, which is stricter than starting it sandboxed.
    let (plane, _host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    for (from, to) in [("steward", "devops"), ("devops", "steward")] {
        purlis_core::sandbox::local::grant_dispatch(&plane.root, from, to)
            .expect("the person allowed it on this machine");
    }
    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        root,
        Some("devops"),
        "check the queue",
    );
    let Answer::Dispatched { chat: devops, .. } = said else {
        panic!("dispatched, not {said:?}");
    };
    assert!(not_passed_on(&held, devops), "sandboxed");

    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        devops,
        Some("steward"),
        "tidy up",
    );

    let Answer::No { why } = said else {
        panic!("refused by the cycle rule, not {said:?}");
    };
    assert!(
        why.contains("already in this chat's own chain of dispatches"),
        "{why}"
    );
}

#[test]
fn a_sandboxed_chat_of_another_persona_starts_its_task_of_the_roots_persona_sandboxed_unasked() {
    // A steward root elsewhere holds Run; a devops chat the person started sandboxed dispatches
    // a steward task. Its chain holds no root, so nothing is passed and nobody is asked.
    let (plane, _host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    purlis_core::sandbox::local::grant_dispatch(&plane.root, "devops", "steward")
        .expect("the person allowed it on this machine");
    let alpha = held.root().join("workspaces").join("alpha");
    let devops = a_chat_as(&held, &plane.root, Some("devops"), &alpha);
    assert_eq!(
        held.chats().pass_on().standing(devops),
        purlis_core::sandbox::passon::Standing::Neither,
        "precondition: no root"
    );

    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        devops,
        Some("steward"),
        "tidy up",
    );

    let Answer::Dispatched { chat, .. } = said else {
        panic!("dispatched, never asked about: {said:?}");
    };
    assert!(not_passed_on(&held, chat), "sandboxed");
    assert!(
        shown_of(&held, root).waiting.is_empty(),
        "nothing waits on the root's question"
    );
}

#[test]
fn a_task_started_sandboxed_before_a_run_passes_nothing_on_after_it() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    crate::passon::answer(&held, root, false, &ids_of(&held, root)).expect("kept");
    let kept = settled(&held, &id);
    assert_eq!(kept.len(), 1, "{kept:?}");
    let kept = kept[0];
    assert!(not_passed_on(&held, kept), "precondition");

    // The person changes the answer to Run.
    crate::passon::answer(&held, root, true, &[]).expect("answered again");

    let (said, _) = dispatch(&held, &id, &Tickets::default(), kept, None, "and the docs");
    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "never asked about: {said:?}"
    );
    let Answer::Dispatched { chat, .. } = said else {
        panic!("dispatched, not {said:?}");
    };
    assert!(
        not_passed_on(&held, chat),
        "the chain broke at the sandboxed task and never resumes below it"
    );
}

#[test]
fn a_task_that_would_start_on_a_pool_is_never_asked_about_and_never_unsandboxed() {
    let (_plane, host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    host.on_pool("builders");

    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");

    // Whatever the pool answers, the dispatch never asked it for a start without the sandbox,
    // which its runner refuses: it was never passed one.
    let words = format!("{said:?}");
    assert!(
        !words.contains("starts in its sandbox, so this one"),
        "passed a start the pool refuses: {words}"
    );
    let Answer::Dispatched { chat, .. } = said else {
        panic!("dispatched, never asked about: {said:?}");
    };
    assert!(not_passed_on(&held, chat), "sandboxed");
}

#[test]
fn each_answer_is_written_to_the_audit_log() {
    let (plane, _host, _planes, _id, held, root) = a_root();

    crate::passon::answer(&held, root, true, &[]).expect("run");
    crate::passon::answer(&held, root, false, &[]).expect("keep");

    let events = purlis_core::eventlog::read(&plane.root.join("events")).expect("the log");
    let answers: Vec<&str> = events
        .iter()
        .filter(|one| one.kind == crate::passon::AUDITED)
        .filter_map(|one| one.body.get("answer").and_then(|word| word.as_str()))
        .collect();
    assert_eq!(answers, ["run-without-the-sandbox", "keep-sandboxed"]);
}

#[test]
fn unanswered_for_ten_minutes_the_task_starts_sandboxed_and_a_later_run_moves_only_later_ones() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let start = 1_000_000;
    held.chats().pass_on().clock_at(Some(start));
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    held.chats().pass_on().clock_at(Some(start + 599));
    assert!(settled(&held, &id).is_empty(), "it still waits");
    held.chats().pass_on().clock_at(Some(start + 600));
    let started = settled(&held, &id);

    assert_eq!(started.len(), 1, "{started:?}");
    assert!(not_passed_on(&held, started[0]), "sandboxed");
    assert_eq!(
        shown_of(&held, root).state,
        crate::passon::PassOnState::Lapsed
    );
    // A task after the lapse does not wait.
    let after = a_task_of(&held, &id, root, "and the docs");
    assert!(not_passed_on(&held, after));
    // Run, answered after it, moves only the tasks after the answer.
    crate::passon::answer(&held, root, true, &[]).expect("run");
    assert!(not_passed_on(&held, started[0]));
    let later = a_task_of(&held, &id, root, "and the tests");
    assert!(held.chats().started_unsandboxed(later));
    assert!(!not_passed_on(&held, later), "passed on");
}

#[test]
fn the_persona_passed_on_is_the_one_the_root_started_as() {
    // A root that names no persona runs as the project's default at its start.
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let root = a_chat_without_sandbox_as(&held, &plane.root, None, &alpha);
    assert_eq!(
        held.chats().pass_on().root_persona(root).as_deref(),
        Some("steward"),
        "precondition: a root, as the default at its start"
    );
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");

    // The project's default moves after the answer: the chat and its task now both read as
    // devops.
    std::fs::write(
        plane.root.join(purlis_core::plane::MANIFEST),
        "[persona]\ndefault = \"devops\"\n",
    )
    .expect("the default moves");
    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        root,
        None,
        "check the queue",
    );

    let Answer::Dispatched { chat, .. } = said else {
        panic!("dispatched, never asked about: {said:?}");
    };
    assert!(
        not_passed_on(&held, chat),
        "passed on only as the persona the root started as"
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

#[test]
fn an_answer_the_audit_log_refuses_changes_nothing() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let refusing = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let refuses = Arc::clone(&refusing);
    let planes =
        planes_on(&host).recording_events(Some(crate::hooks::Events::in_the_host(move |_| {
            if refuses.load(std::sync::atomic::Ordering::SeqCst) {
                Err("the log is full".to_owned())
            } else {
                Ok(())
            }
        })));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let root = a_chat_without_sandbox_as(&held, &plane.root, Some("steward"), &alpha);
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    refusing.store(true, std::sync::atomic::Ordering::SeqCst);
    let refused = crate::passon::answer(&held, root, true, &ids_of(&held, root));

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(
        held.chats()
            .pass_on()
            .question(root)
            .and_then(|one| one.answer),
        None,
        "unanswered"
    );
    assert!(settled(&held, &id).is_empty(), "nothing started");
}

#[test]
fn under_a_policy_that_keeps_every_chat_sandboxed_an_answer_is_refused_and_nothing_waits() {
    let (plane, _host, _planes, id, held, root) = a_root();
    let manifest = plane.root.join(purlis_core::plane::MANIFEST);
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!("{text}[sandbox]\nmode = \"on\"\npolicy = \"never\"\n"),
    )
    .expect("the policy");

    let refused = crate::passon::answer(&held, root, true, &[]);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(
        held.chats()
            .pass_on()
            .question(root)
            .and_then(|one| one.answer),
        None
    );
    assert!(shown_of(&held, root).held.is_some(), "it says why");

    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "never asked about: {said:?}"
    );
}

// ---- #9842 ------------------------------------------------------------------------------------

/// What chat `asking`'s own list says of its tasks.
fn listed_for(held: &Held, id: &PlaneId, asking: u32) -> Vec<purlis_core::dispatched::Row> {
    let Answer::Task(listed) = asks(held, id, asking, What::List) else {
        panic!("a list")
    };
    let Answered::Listed { rows, .. } = *listed else {
        panic!("a list, not {listed:?}")
    };
    rows
}

#[test]
fn a_task_waiting_on_the_question_is_in_its_asking_chats_list_with_no_number() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let rows = listed_for(&held, &id, root);

    let waiting: Vec<_> = rows.iter().filter(|row| row.waits_to_start).collect();
    assert_eq!(waiting.len(), 1, "{rows:?}");
    assert_eq!((waiting[0].chat, waiting[0].name.as_str()), (0, "tidy up"));
    assert_eq!(
        waiting[0].state,
        crate::dispatched::waiting_on_the_sandbox(root)
    );
    assert!(
        purlis_core::dispatched::list_text(&rows).contains("no chat yet"),
        "never said to have a number it does not have"
    );
    // What its asking chat cancels it by (#9940).
    assert_eq!(waiting[0].waiting, Some(ids_of(&held, root)[0]));
    assert!(
        purlis_core::dispatched::list_text(&rows).contains(&format!(
            "`purlis dispatch cancel --waiting {}`",
            ids_of(&held, root)[0]
        )),
        "{}",
        purlis_core::dispatched::list_text(&rows)
    );
}

#[test]
fn a_task_let_go_by_a_lapse_that_then_waits_on_memory_still_starts_sandboxed() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let start = 1_000_000;
    held.chats().pass_on().clock_at(Some(start));
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    // The question lapses while memory is short: it is let go, and waits on memory.
    held.held_dispatches()
        .memory()
        .stand_in(Some(purlis_core::memorypressure::Memory::Short));
    held.chats().pass_on().clock_at(Some(start + 600));
    assert!(settled(&held, &id).is_empty(), "it waits on memory now");
    // Run, answered while it waits there.
    crate::passon::answer(&held, root, true, &[]).expect("run");
    held.held_dispatches()
        .memory()
        .stand_in(Some(purlis_core::memorypressure::Memory::Enough));
    let started = Mutex::new(Vec::new());
    crate::handoff::memory_freed(&held, &id, std::time::Instant::now(), &|arrived| {
        started.lock().unwrap().push(arrived.session);
    });

    let started = started.into_inner().unwrap();
    assert_eq!(started.len(), 1, "{started:?}");
    assert!(
        not_passed_on(&held, started[0]),
        "its lapse holds through the wait"
    );
}

#[test]
fn a_root_restarted_under_a_policy_that_keeps_every_chat_sandboxed_asks_nothing_and_passes_nothing()
{
    let (plane, _host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    let manifest = plane.root.join(purlis_core::plane::MANIFEST);
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!("{text}[sandbox]\nmode = \"on\"\npolicy = \"never\"\n"),
    )
    .expect("the policy");
    held.chats().ask_restart(root).expect("the person asks");

    // Refused to start at all is an answer too: then nothing runs to be offered anything.
    let Ok(crate::planes::Restarted::Started(again)) =
        held.restart_chat(root, STARTING, crate::planes::When::Now)
    else {
        return;
    };
    assert!(
        crate::passon::shown(&held)
            .iter()
            .all(|one| one.state == crate::passon::PassOnState::NotAsked),
        "no answer carried into its new run"
    );
    let (said, _) = dispatch(&held, &id, &Tickets::default(), again, None, "tidy up");
    assert!(
        !matches!(said, Answer::HeldForTheSandbox { .. }),
        "never asked about: {said:?}"
    );
    if let Answer::Dispatched { chat, .. } = said {
        assert!(not_passed_on(&held, chat), "sandboxed");
    }
}

#[test]
fn a_policy_seen_forgets_the_answer_so_lifting_it_asks_again() {
    let (plane, _host, _planes, id, held, root) = a_root();
    crate::passon::answer(&held, root, true, &[]).expect("answered from its menu");
    let manifest = plane.root.join(purlis_core::plane::MANIFEST);
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!("{text}[sandbox]\nmode = \"on\"\npolicy = \"never\"\n"),
    )
    .expect("the policy");
    // Precondition: the policy wins. The task starts sandboxed, or, on Linux, where a sandboxed
    // Claude Code chat needs a sandbox-only profile, is refused for that alone: never without it.
    match dispatch(&held, &id, &Tickets::default(), root, None, "while held").0 {
        Answer::Dispatched { chat, .. } => {
            assert!(not_passed_on(&held, chat), "precondition: the policy wins")
        }
        #[cfg(target_os = "linux")]
        Answer::No { why } if why.contains("a profile for sandboxed chats only") => {}
        other => panic!("precondition: the policy wins, not {other:?}"),
    }

    // Lifted.
    std::fs::write(&manifest, text).expect("the policy lifted");

    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "after");
    assert!(
        matches!(said, Answer::HeldForTheSandbox { .. }),
        "asked again, not run on the old answer: {said:?}"
    );
}

// ---- #9839 ------------------------------------------------------------------------------------

/// The asks registry's question about root `root`'s tasks' sandbox, where it lists one.
fn its_ask(held: &Held, root: u32) -> Option<crate::asking::Shown> {
    crate::asking::every_ask(held)
        .asks
        .into_iter()
        .find(|ask| ask.source == crate::asking::AskSource::PassOn && ask.session == root)
}

#[test]
fn the_question_is_an_ask_in_the_registry_with_its_two_answers_and_the_tasks_it_answers_for() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    assert!(its_ask(&held, root).is_none(), "nothing asked yet");
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    let ask = its_ask(&held, root).expect("Asks counts it");

    assert_eq!(
        ask.answer,
        crate::asking::AnswerPath::PassOn {
            root,
            seen: ids_of(&held, root),
            waiting: shown_of(&held, root).waiting,
        }
    );
    let options: Vec<(&str, bool, bool)> = ask
        .options
        .iter()
        .map(|one| (one.id.as_str(), one.allows, one.confirm.is_some()))
        .collect();
    assert_eq!(
        options,
        [("run", true, true), ("keep", false, false)],
        "Run asks a second time first, Keep is one press"
    );
    // The task's name is a chat's words: listed on its own, never in purlis's question.
    let crate::asking::AnswerPath::PassOn { waiting, .. } = &ask.answer else {
        unreachable!()
    };
    assert_eq!(
        waiting
            .iter()
            .map(|one| one.name.as_str())
            .collect::<Vec<_>>(),
        ["tidy up"]
    );
    assert!(
        !ask.says.contains("tidy up"),
        "the question is purlis's alone: {}",
        ask.says
    );
    assert!(ask.since.is_some());
}

#[test]
fn an_answered_question_leaves_the_registry() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    crate::passon::answer(&held, root, false, &ids_of(&held, root)).expect("kept");

    assert!(its_ask(&held, root).is_none());
}

#[test]
fn under_a_policy_that_keeps_every_chat_sandboxed_the_registry_asks_nothing() {
    let (plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let manifest = plane.root.join(purlis_core::plane::MANIFEST);
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!("{text}[sandbox]\nmode = \"on\"\npolicy = \"never\"\n"),
    )
    .expect("the policy");

    assert!(its_ask(&held, root).is_none(), "nothing is offered");
}

// ---- the review of #9936 ----------------------------------------------------------------------

#[test]
fn a_lapsed_question_with_nothing_waiting_is_no_ask_in_the_registry_and_the_pane_still_offers_it() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let start = 1_000_000;
    held.chats().pass_on().clock_at(Some(start));
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    held.chats().pass_on().clock_at(Some(start + 600));
    assert_eq!(settled(&held, &id).len(), 1, "let go by its lapse");

    assert!(
        its_ask(&held, root).is_none(),
        "nothing is blocked, so nothing counts"
    );
    assert_eq!(
        shown_of(&held, root).state,
        crate::passon::PassOnState::Lapsed,
        "the pane keeps its question"
    );
}

#[test]
fn a_task_the_person_cancels_never_starts_and_its_asking_chat_is_told() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let task = ids_of(&held, root)[0];

    let done = crate::passon::cancel(&held, root, task).expect("cancelled");

    assert!(done.contains("'tidy up' will not start"), "{done}");
    assert!(ids_of(&held, root).is_empty());
    assert!(its_ask(&held, root).is_none(), "nothing waits");
    assert!(settled(&held, &id).is_empty(), "never started");
    let told = told_on_its_next_turn(&held, root);
    assert!(
        told.iter()
            .any(|one| one.summary.contains("you cancelled it while it waited")),
        "{told:?}"
    );
    assert!(
        crate::passon::cancel(&held, root, task).is_err(),
        "a task cancelled is cancelled once"
    );
}

#[test]
fn a_wait_or_a_cancel_of_chat_0_is_refused_as_no_chat_yet() {
    let (_plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");

    for what in [
        What::Wait {
            of: 0,
            within_secs: 1,
        },
        What::Cancel { of: 0 },
    ] {
        let said = format!("{what:?}");
        assert_eq!(
            asks(&held, &id, root, what),
            Answer::No {
                why: purlis_core::dispatched::no_chat_yet()
            },
            "{said}"
        );
    }
    assert_eq!(ids_of(&held, root).len(), 1, "the waiting task still waits");
}

// ---- #9940 ------------------------------------------------------------------------------------

#[test]
fn the_asking_chat_cancels_its_own_waiting_task_by_its_number_and_it_never_starts() {
    let (plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "write it up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let [tidy, write] = ids_of(&held, root)[..] else {
        panic!("two waiting")
    };

    let said = asks(&held, &id, root, What::CancelWaiting { waiting: tidy });

    let Answer::Task(answered) = said else {
        panic!("cancelled, not {said:?}")
    };
    assert_eq!(
        *answered,
        Answered::CancelledWaiting {
            waiting: tidy,
            name: "tidy up".to_owned()
        }
    );
    assert_eq!(
        ids_of(&held, root),
        [write],
        "only that one left the question"
    );
    assert_eq!(
        held.chats()
            .pass_on()
            .question(root)
            .and_then(|one| one.answer),
        None,
        "nothing was answered"
    );
    assert!(settled(&held, &id).is_empty(), "nothing started");
    let events = purlis_core::eventlog::read(&plane.root.join("events")).expect("the log");
    let cancels: Vec<_> = events
        .iter()
        .filter(|one| one.kind == crate::passon::AUDITED)
        .filter(|one| one.body.get("asked").and_then(|word| word.as_str()) == Some("cancel"))
        .collect();
    assert_eq!(cancels.len(), 1, "audited once");
    assert_eq!(cancels[0].body["actor"], format!("chat {root}"));
    assert_eq!(cancels[0].body["waiting"], tidy);
    assert!(
        matches!(
            asks(&held, &id, root, What::CancelWaiting { waiting: tidy }),
            Answer::No { .. }
        ),
        "a task cancelled is cancelled once"
    );
}

#[test]
fn a_chat_cannot_cancel_a_waiting_task_another_chat_asked_for() {
    let (plane, _host, _planes, id, held, root) = a_root();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let task = ids_of(&held, root)[0];
    let alpha = held.root().join("workspaces").join("alpha");
    let other = a_chat_as(&held, &plane.root, Some("steward"), &alpha);

    let refused = asks(&held, &id, other, What::CancelWaiting { waiting: task });
    let gone = asks(
        &held,
        &id,
        other,
        What::CancelWaiting {
            waiting: task + 100,
        },
    );

    let (Answer::No { why: refused }, Answer::No { why: gone }) = (refused, gone) else {
        panic!("both refused")
    };
    assert_eq!(
        refused.replace(&task.to_string(), "N"),
        gone.replace(&(task + 100).to_string(), "N"),
        "another chat's task reads as one that is not there"
    );
    assert_eq!(ids_of(&held, root), [task], "it still waits");
    let events = purlis_core::eventlog::read(&plane.root.join("events")).expect("the log");
    assert!(
        !events
            .iter()
            .any(|one| one.body.get("asked").and_then(|word| word.as_str()) == Some("cancel")),
        "a refusal is not audited as a cancel"
    );
}

#[test]
fn a_chats_cancel_the_audit_log_refuses_cancels_nothing() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let refusing = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let refuses = Arc::clone(&refusing);
    let planes =
        planes_on(&host).recording_events(Some(crate::hooks::Events::in_the_host(move |_| {
            if refuses.load(std::sync::atomic::Ordering::SeqCst) {
                Err("the log is full".to_owned())
            } else {
                Ok(())
            }
        })));
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let root = a_chat_without_sandbox_as(&held, &plane.root, Some("steward"), &alpha);
    let (said, _) = dispatch(&held, &id, &Tickets::default(), root, None, "tidy up");
    assert!(matches!(said, Answer::HeldForTheSandbox { .. }), "{said:?}");
    let task = ids_of(&held, root)[0];

    refusing.store(true, std::sync::atomic::Ordering::SeqCst);
    let refused = asks(&held, &id, root, What::CancelWaiting { waiting: task });

    assert!(matches!(refused, Answer::No { .. }), "{refused:?}");
    assert_eq!(ids_of(&held, root), [task], "it still waits");
}
