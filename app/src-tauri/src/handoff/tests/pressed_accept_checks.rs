// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pressed Accept reaches a running chat's guards, its chain and its forge route** (#7729;
//! ADR 0125 as amended 2026-11-26, R6 and R10): what the app answers a running chat's hook, what
//! its record keeps of its chain, and what its route reads, before and after the person's press,
//! and after an app restart.

use super::*;

/// The strictest chain, as the app spells it.
fn strict() -> String {
    purlis_core::enforcement::Resolved::strict().spelled()
}

/// A chat in `plane`, dispatched by the chat whose stable id is `above` under the chain policy
/// `policy`, or started by the person where `above` is `None`; `name` tells it apart.
fn a_chat(held: &Held, plane: &Plane, name: &str, above: Option<(&str, &str)>) -> u32 {
    let start = purlis_core::start::Start {
        profile: Some("work".to_owned()),
        persona: Some("ops".to_owned()),
        name: name.to_owned(),
        cwd: Some(plane.root.clone()),
        made: if crate::sandboxing::claude_is_wrapped_here_for_tests() {
            purlis_core::sandbox::Made::Window
        } else {
            purlis_core::sandbox::Made::default()
        },
        ..Default::default()
    };
    let ready = purlis_core::start::ready(&start, &plane.root).expect("the chat starts");
    let chat = Chat {
        program: ready.program.clone(),
        cwd: ready.cwd.clone(),
        name: name.to_owned(),
        resume: ready.session.clone(),
        profile: Some("work".to_owned()),
        persona: Some("ops".to_owned()),
        from: above.map(|(id, policy)| HandedFrom {
            id: Some(id.to_owned()),
            chat: 1,
            name: "steward 1".to_owned(),
            workspace: Place::PlaneRoot,
            report: Owed::Due,
            mode: Mode::Task,
            depth: 1,
            root: None,
            above: None,
            by_person: false,
            long: false,
            policy: Some(policy.to_owned()),
        }),
        ..Default::default()
    };
    held.chats()
        .start_ready(&chat, &ready, STARTING)
        .expect("it runs")
}

/// What the app answers chat `chat`'s hook: whether it says the person pressed since it started.
fn answered_pressed(held: &Held, chat: u32) -> bool {
    match policy_answer(held, chat) {
        Answer::Policy { pressed, .. } => pressed,
        other => panic!("a policy answer, not {other:?}"),
    }
}

/// Chat `chat`'s record, read back from the file a relaunch reads.
fn on_disk(held: &Held, chat: u32) -> Option<HandedFrom> {
    let again = tempfile::tempdir().expect("a project to write it in");
    purlis_core::reopen::write(again.path(), &held.chats().record()).expect("written");
    let back = purlis_core::reopen::read_or_refusal(again.path()).expect("read");
    back.chats
        .into_iter()
        .find(|one| one.number == Some(chat))
        .expect("recorded")
        .from
}

/// A project with chats in it: `parent`, which the person started; `task`, which `parent`
/// dispatched under a strict chain; and `orphan`, a task whose chat above has closed.
struct World {
    plane: Plane,
    planes: Planes,
    held: Arc<Held>,
    parent: u32,
    task: u32,
    orphan: u32,
}

fn a_world(host: &Pretend) -> World {
    let plane = Plane::new().a_persona("ops", "");
    let planes = planes_on(host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let parent = a_chat(&held, &plane, "parent", None);
    let parent_id = held.chats().id_of(parent).expect("the parent's id");
    let task = a_chat(&held, &plane, "task", Some((&parent_id, &strict())));
    let orphan = a_chat(
        &held,
        &plane,
        "orphan",
        Some(("01JCLOSEDCHATCLOSEDCHAT00", &strict())),
    );
    World {
        plane,
        planes,
        held,
        parent,
        task,
        orphan,
    }
}

#[test]
fn after_accept_a_lifted_running_chats_record_has_no_chain_policy_and_nothing_else_changed() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    let before = held.chats().handed_from(world.task).expect("dispatched");
    let orphan_before = held.chats().handed_from(world.orphan).expect("dispatched");
    assert_eq!(held.chats().chain_floor(world.task), Some(strict()));
    held.chats().accepted();
    let after = held
        .chats()
        .handed_from(world.task)
        .expect("still dispatched");
    assert_eq!(after.policy, None);
    assert_eq!(
        HandedFrom {
            policy: before.policy.clone(),
            ..after
        },
        before,
        "nothing but the chain policy changed"
    );
    assert_eq!(held.chats().chain_floor(world.task), None);
    assert_eq!(on_disk(held, world.task).expect("its from").policy, None);
    // The press reached them all, the parent too.
    for chat in [world.parent, world.task, world.orphan] {
        assert!(answered_pressed(held, chat), "chat {chat}");
    }
    let _ = &world.plane;
}

#[test]
fn a_task_whose_parent_closed_before_the_press_keeps_its_chain_floor_and_its_record() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    let before = held.chats().handed_from(world.orphan).expect("dispatched");
    held.chats().accepted();
    assert_eq!(held.chats().handed_from(world.orphan), Some(before.clone()));
    assert_eq!(held.chats().chain_floor(world.orphan), Some(strict()));
    assert_eq!(on_disk(held, world.orphan), Some(before));
    // Its hook's answer still folds the chain in, whatever the press.
    let Answer::Policy { spelled, .. } = policy_answer(held, world.orphan) else {
        panic!("a policy answer");
    };
    assert_eq!(
        purlis_core::enforcement::Resolved::parse(&spelled)
            .mode(purlis_core::enforcement::Family::GuardsGit),
        purlis_core::enforcement::Mode::Enforce
    );
}

#[test]
fn nothing_but_the_press_clears_the_chain_record() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    // Its answer, its route's floors, a report owed and a write of the record leave it.
    let _ = policy_answer(held, world.task);
    let _ = held.chats().route_floors("any", Some(&strict()));
    held.chats().owes(world.task, Owed::Sent);
    assert_eq!(held.chats().chain_floor(world.task), Some(strict()));
    assert_eq!(
        on_disk(held, world.task).expect("its from").policy,
        Some(strict())
    );
}

#[test]
fn a_chain_through_a_chat_of_another_project_keeps_its_floor_after_accept() {
    let host = Pretend::default();
    let first = a_world(&host);
    let parent_id = first.held.chats().id_of(first.parent).expect("its id");
    // A second project, whose chat names, by id, a chat open in the first.
    let other = Plane::new().a_persona("ops", "");
    let id = first.planes.open(&other.root);
    let second = first.planes.held(&id).expect("held");
    let crossing = a_chat(&second, &other, "crossing", Some((&parent_id, &strict())));
    let before = second.chats().handed_from(crossing).expect("dispatched");
    second.chats().accepted();
    assert_eq!(second.chats().handed_from(crossing), Some(before));
    assert_eq!(second.chats().chain_floor(crossing), Some(strict()));
    // And a press in the second project reaches no chat of the first.
    assert!(answered_pressed(&second, crossing));
    for chat in [first.parent, first.task] {
        assert!(!answered_pressed(&first.held, chat), "chat {chat}");
    }
    assert_eq!(first.held.chats().chain_floor(first.task), Some(strict()));
}

#[test]
fn a_chat_started_after_the_press_is_answered_no_press() {
    let host = Pretend::default();
    let world = a_world(&host);
    world.held.chats().accepted();
    let later = a_chat(&world.held, &world.plane, "later", None);
    assert!(!answered_pressed(&world.held, later));
    assert!(answered_pressed(&world.held, world.parent));
}

#[test]
fn before_the_press_no_chat_is_answered_pressed() {
    let host = Pretend::default();
    let world = a_world(&host);
    for chat in [world.parent, world.task, world.orphan] {
        assert!(!answered_pressed(&world.held, chat), "chat {chat}");
    }
}

#[test]
fn a_lifted_chats_brokered_commit_and_vault_check_run_what_its_hook_runs() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    held.chats().accepted();
    let Answer::Policy { spelled, .. } = policy_answer(held, world.task) else {
        panic!("a policy answer");
    };
    let hook = purlis_core::enforcement::Resolved::parse(&spelled);
    let in_force = purlis_core::enforcement::in_force(held.root());
    // The vault check's context, and what its brokered commit is judged under.
    let vault = crate::pooltools::desktop_ctx(held, world.task);
    assert_eq!(vault.policy, None);
    assert_eq!(in_force.clone().for_chat(vault.policy.as_deref()), hook);
    assert_eq!(crate::vaultroute::chain_policy(held, world.task), None);
    // The orphan's keep its chain, as its hook does.
    let orphan = crate::pooltools::desktop_ctx(held, world.orphan);
    assert_eq!(orphan.policy, Some(strict()));
}

#[test]
fn a_task_dispatched_after_accept_by_a_chat_dispatched_before_starts_under_the_accepted_policy() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    held.chats().accepted();
    // What a task the lifted chat dispatches inherits: the policy in force, for its chain.
    let asking =
        crate::dispatchgrants::asking_of(held.chats(), held.root(), world.task).expect("open");
    let inherits =
        purlis_core::enforcement::in_force(held.root()).for_chat(asking.policy.as_deref());
    assert_eq!(asking.policy, None);
    assert_eq!(inherits, purlis_core::enforcement::in_force(held.root()));
}

#[test]
fn after_an_app_restart_a_lifted_chat_keeps_its_cleared_record_and_is_answered_no_press() {
    let host = Pretend::default();
    let world = a_world(&host);
    world.held.chats().accepted();
    let task_id = world.held.chats().id_of(world.task).expect("its id");
    // What a relaunch reads: the project's own record on disk, cleared by the press alone.
    let record = purlis_core::reopen::read_or_refusal(world.held.root()).expect("its record");
    let task = record
        .chats
        .iter()
        .find(|one| one.identity.id.as_deref() == Some(task_id.as_str()))
        .expect("recorded");
    assert_eq!(purlis_core::reopen::chain_floor(task.from.as_ref()), None);
    let orphan_id = world.held.chats().id_of(world.orphan).expect("its id");
    let orphan = record
        .chats
        .iter()
        .find(|one| one.identity.id.as_deref() == Some(orphan_id.as_str()))
        .expect("recorded");
    assert_eq!(
        purlis_core::reopen::chain_floor(orphan.from.as_ref()),
        Some(strict().as_str())
    );
    // A new app holds no press: the hook's answer and the route of every chat it holds say none,
    // so each running chat's start floors it again until it restarts.
    let again = planes_on(&host);
    let id = again.open(&world.plane.root);
    let held = again.held(&id).expect("held again");
    assert!(!(held.chats().route_floors(&task_id, None).pressed)());
    for chat in [world.parent, world.task, world.orphan] {
        assert!(!held.chats().pressed_since_started(chat), "chat {chat}");
    }
}

#[test]
fn a_lifted_chats_route_reads_the_press_and_the_cleared_chain_and_the_orphans_keeps_its_chain() {
    let host = Pretend::default();
    let world = a_world(&host);
    let held = &world.held;
    let task_id = held.chats().id_of(world.task).expect("its id");
    let orphan_id = held.chats().id_of(world.orphan).expect("its id");
    let task_route = held.chats().route_floors(&task_id, Some(&strict()));
    let orphan_route = held.chats().route_floors(&orphan_id, Some(&strict()));
    assert!(!(task_route.pressed)());
    assert_eq!((task_route.chain)(), Some(strict()));
    held.chats().accepted();
    assert!((task_route.pressed)());
    assert_eq!((task_route.chain)(), None);
    assert!((orphan_route.pressed)());
    assert_eq!((orphan_route.chain)(), Some(strict()));
}
