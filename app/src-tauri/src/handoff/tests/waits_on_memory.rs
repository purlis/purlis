// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A dispatch waits while the machine is short on memory, and starts when it is not (#1467).
//!
//! Against the app's own records, with the project's memory reader stood in for: a test's
//! project reads no machine, and its own timer leaves the looking to the test, which asks
//! [`memory_freed`] itself at the moment it names.

use purlis_core::dispatchdecision::{MEMORY_WAIT, gave_up_on_memory};
use purlis_core::handback::Answered;
use purlis_core::memorypressure::Memory;

use super::limits_where_they_bind::row_of;
use super::*;

/// The project's memory reads `memory` from now on.
fn memory_is(held: &Held, memory: Memory) {
    held.held_dispatches().memory().stand_in(Some(memory));
}

/// What the Dispatches tab lists of the dispatches that never started: state and task.
fn not_started(held: &Held) -> Vec<(String, Option<String>)> {
    crate::dispatches::not_started_rows(held)
        .into_iter()
        .map(|row| (row.state, row.task))
        .collect()
}

fn listed(state: &str, task: &str) -> Vec<(String, Option<String>)> {
    vec![(state.to_owned(), Some(task.to_owned()))]
}

/// A project with personas on a pretend session host, a steward chat in `alpha`, and memory
/// short.
fn short_with_a_steward() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, asking) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    memory_is(&held, Memory::Short);
    (plane, host, planes, id, held, asking)
}

#[test]
fn a_dispatch_the_limits_and_the_grant_allow_waits_on_memory_and_the_chat_is_told() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let before = held.chats().open_now().len();

    let (said, told) = dispatch(&held, &id, &Tickets::default(), asking, None, "tidy up");

    assert_eq!(
        said,
        Answer::WaitingOnMemory {
            to: Some("steward".to_owned())
        }
    );
    assert!(told.is_none(), "nothing arrived");
    assert_eq!(held.chats().open_now().len(), before, "nothing started");
    assert!(dispatch_records(&held).is_empty(), "nothing recorded");
    // The person sees which one waits, and on what.
    assert_eq!(not_started(&held), listed("waiting-on-memory", "tidy up"));
}

#[test]
fn once_memory_frees_the_held_dispatch_starts_on_the_brief_it_asked_and_the_chat_is_told() {
    let (_plane, host, _planes, id, held, asking) = short_with_a_steward();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "tidy up");
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    let before = held.chats().open_now().len();

    // Still short: it waits on, and nothing is told.
    memory_freed(&held, &id, Instant::now(), &nobody);
    assert_eq!(held.chats().open_now().len(), before);
    assert!(told_on_its_next_turn(&held, asking).is_empty());

    memory_is(&held, Memory::Enough);
    let arrived = Mutex::new(None);
    memory_freed(&held, &id, Instant::now(), &|it| {
        *arrived.lock().unwrap() = Some(it);
    });

    let arrived = arrived.into_inner().unwrap().expect("the window is told");
    assert_eq!(arrived.label.as_deref(), Some("tidy up"));
    assert_eq!(held.chats().open_now().len(), before + 1, "it started");
    let first = host
        .openings()
        .last()
        .and_then(|opening| opening.args.last().cloned())
        .expect("the new chat's first message");
    assert!(
        first.contains("# Check the queue"),
        "on the brief it asked: {first}"
    );
    let told = told_on_its_next_turn(&held, asking);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].answered, Some(Answered::Started));
    assert_eq!(told[0].from, "tidy up");
    assert!(not_started(&held).is_empty(), "no longer waiting");
    // Once: a second look finds nothing to start.
    memory_freed(&held, &id, Instant::now(), &nothing_opens);
    assert_eq!(held.chats().open_now().len(), before + 1);
}

#[test]
fn a_held_dispatch_is_decided_against_the_limits_again_when_memory_frees() {
    let plane = a_plane_with_personas();
    std::fs::write(
        plane.root.join(purlis_core::plane::MANIFEST),
        "[persona]\ndefault = \"steward\"\n[dispatch]\nrunning-per-chat = 1\n",
    )
    .expect("the manifest");
    let host = Pretend::default();
    let (planes, id, asking) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    memory_is(&held, Memory::Short);
    let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "tidy up");
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    // Memory frees, and another task takes the one slot before the held one is looked at.
    memory_is(&held, Memory::Enough);
    let (own, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "first in");
    assert!(matches!(own, Answer::Dispatched { .. }), "{own:?}");
    let before = held.chats().open_now().len();

    memory_freed(&held, &id, Instant::now(), &nothing_opens);

    assert_eq!(held.chats().open_now().len(), before, "the limit holds it");
    let told = told_on_its_next_turn(&held, asking);
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(
        told[0].summary,
        "it did not start: this chat already has 1 task running, and it may have 1 at once. \
         Wait for one to report, then dispatch again."
    );
}

#[test]
fn a_dispatch_still_waiting_past_the_bound_starts_nothing_and_the_chat_is_told() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "tidy up");
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    let before = held.chats().open_now().len();
    let asked_at = Instant::now();

    // Within the bound it waits on.
    memory_freed(
        &held,
        &id,
        asked_at + MEMORY_WAIT - std::time::Duration::from_secs(30),
        &nothing_opens,
    );
    assert_eq!(not_started(&held), listed("waiting-on-memory", "tidy up"));
    assert!(told_on_its_next_turn(&held, asking).is_empty());

    memory_freed(
        &held,
        &id,
        asked_at + MEMORY_WAIT + std::time::Duration::from_secs(1),
        &nothing_opens,
    );

    assert_eq!(held.chats().open_now().len(), before, "nothing started");
    let told = told_on_its_next_turn(&held, asking);
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(
        told[0].summary,
        format!("it did not start: {}", gave_up_on_memory())
    );
    assert_eq!(not_started(&held), listed("gave-up-on-memory", "tidy up"));
    // And memory freeing later starts nothing of it.
    memory_is(&held, Memory::Enough);
    memory_freed(&held, &id, Instant::now(), &nothing_opens);
    assert_eq!(held.chats().open_now().len(), before);
}

#[test]
fn a_dispatch_the_person_allowed_waits_on_memory_and_then_starts_on_the_grant_they_kept() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let (said, _) = dispatch(
        &held,
        &id,
        &Tickets::default(),
        asking,
        Some("devops"),
        "check the cluster",
    );
    assert!(matches!(said, Answer::NeedsGrant { .. }), "{said:?}");
    let pending = held.dispatch_grants().waiting(asking)[0].id;
    let before = held.chats().open_now().len();

    // Allowed on its tab, for this chat: a grant kept, which covers it when it is decided
    // again (D-1467-6).
    on_the_ground(&held, |ground| {
        held.dispatch_grants()
            .allow(ground, pending, purlis_core::sandbox::grant::Level::Chat)
    })
    .expect("allowed");

    eventually(|| {
        (not_started(&held) == listed("waiting-on-memory", "check the cluster")).then_some(())
    })
    .expect("it waits on memory");
    assert_eq!(held.chats().open_now().len(), before, "nothing started yet");
    // Told now that it waits, and that it hears more (#1617), not only once it starts.
    // **Waited for** (#1909): the Allow's answer runs on a thread of its own (`planes.rs`,
    // `answers_with`), and it lists the dispatch as waiting before it writes the chat's word,
    // so the list is full a moment before the word is there.
    let told = eventually(|| {
        let told = told_on_its_next_turn(&held, asking);
        (!told.is_empty()).then_some(told)
    })
    .expect("the asking chat is told that it waits");
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].answered, Some(Answered::WaitingOnMemory));
    assert_eq!(told[0].from, "check the cluster");
    assert_eq!(
        told[0].summary,
        "if this machine is still short on memory after 10 minutes, nothing starts and this \
         chat is told"
    );

    memory_is(&held, Memory::Enough);
    memory_freed(&held, &id, Instant::now(), &nobody);

    assert_eq!(held.chats().open_now().len(), before + 1, "it started");
    assert!(
        held.dispatch_grants().waiting(asking).is_empty(),
        "the grant they kept covers it, and they are not asked again"
    );
    let told = told_on_its_next_turn(&held, asking);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].answered, Some(Answered::Started));
}

#[test]
fn a_handoff_waits_on_memory_as_a_task_does_and_opens_once_memory_frees() {
    let plane = Plane::new();
    let host = Pretend::default();
    let planes = planes_on(&host);
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let asking = a_chat_on_work(&held, &plane.root);
    memory_is(&held, Memory::Short);
    let tickets = Tickets::default();
    let ticket = ticket(&held, &id, &tickets, asking);
    let before = held.chats().open_now().len();

    let said = answer(
        &held,
        &id,
        &tickets,
        1,
        a_named_open(asking, &ticket, stamped(asking), Some("lint")),
        &nothing_opens,
    );

    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    assert_eq!(held.chats().open_now().len(), before, "nothing opened");

    memory_is(&held, Memory::Enough);
    memory_freed(&held, &id, Instant::now(), &nobody);

    assert_eq!(held.chats().open_now().len(), before + 1, "it opened");
    let told = told_on_its_next_turn(&held, asking);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].answered, Some(Answered::Started));
}

#[test]
fn what_a_chat_that_closed_waited_on_memory_for_goes_with_it() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "tidy up");
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");

    let _ = held.close_chat(asking);
    memory_is(&held, Memory::Enough);
    let before = held.chats().open_now().len();
    memory_freed(&held, &id, Instant::now(), &nothing_opens);

    assert_eq!(held.chats().open_now().len(), before, "nothing started");
    assert!(not_started(&held).is_empty());
}

#[test]
fn a_chat_that_asks_in_a_loop_while_memory_is_short_is_refused_past_the_bound_it_may_hold() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    for n in 0..MOST_ON_MEMORY_PER_CHAT {
        let (said, _) = dispatch(
            &held,
            &id,
            &Tickets::default(),
            asking,
            None,
            &format!("task {n}"),
        );
        assert!(
            matches!(said, Answer::WaitingOnMemory { .. }),
            "{n}: {said:?}"
        );
    }

    let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, "one more");

    assert_eq!(
        said,
        Answer::No {
            why: too_many_on_memory()
        }
    );
    assert_eq!(
        held.held_dispatches().on_memory_listed().len(),
        MOST_ON_MEMORY_PER_CHAT
    );
}

#[test]
fn the_asking_chat_s_row_counts_what_waits_on_memory_and_the_window_is_told_as_it_moves() {
    use purlis_core::planechange::Kind as Changed;
    // #1617: the row says how many of the chat's dispatches wait, so the window is told the
    // rows moved each time one starts waiting and once memory frees.
    let told: Arc<Mutex<Vec<purlis_core::planechange::Change>>> = Arc::default();
    let rows_changed = {
        let told = Arc::clone(&told);
        move || {
            told.lock()
                .expect("the changes told")
                .iter()
                .filter(|change| change.kind == Changed::Chats)
                .count()
        }
    };
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let planes = planes_on(&host).telling_changes({
        let told = Arc::clone(&told);
        Arc::new(move |_, what: crate::planewatch::What| {
            told.lock()
                .expect("the changes told")
                .extend(what.unwrap_or_default());
        })
    });
    let id = planes.open(&plane.root);
    let held = planes.held(&id).expect("held");
    let alpha = held.root().join("workspaces").join("alpha");
    let asking = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    memory_is(&held, Memory::Short);
    assert!(held.held_dispatches().on_memory_by_chat().is_empty());

    let before = rows_changed();
    for task in ["tidy up", "check the queue"] {
        let (said, _) = dispatch(&held, &id, &Tickets::default(), asking, None, task);
        assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    }
    let waited = rows_changed();
    assert!(waited >= before + 2, "each wait is told");
    assert_eq!(
        held.held_dispatches().on_memory_by_chat(),
        std::collections::HashMap::from([(asking, 2)]),
        "counted by the chat that asked"
    );
    assert_eq!(
        row_of(&held, asking).waiting_on_memory,
        Some(2),
        "on its row"
    );

    // Still short: nothing moves, and nothing is told.
    memory_freed(&held, &id, Instant::now(), &nothing_opens);
    assert_eq!(rows_changed(), waited);

    memory_is(&held, Memory::Enough);
    memory_freed(&held, &id, Instant::now(), &nobody);
    assert!(held.held_dispatches().on_memory_by_chat().is_empty());
    assert_eq!(row_of(&held, asking).waiting_on_memory, None, "and off it");
    assert!(rows_changed() > waited, "the row's count going is told");
}

/// #8339 round 2: a dispatch waiting on memory and asked again with its start token, as a try
/// the app answered late is, hears the same wait and waits once: two waiting would start two
/// tasks once memory frees.
#[test]
fn a_dispatch_waiting_on_memory_asked_again_with_its_token_waits_once() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let tickets = Tickets::default();
    let token = "0123456789abcdef0123456789abcdef";

    for _try in 0..2 {
        let said = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);
        assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    }
    assert_eq!(not_started(&held), listed("waiting-on-memory", "tidy up"));
}

/// The backstop beside the token's own answer: a dispatch whose (chat, start token) already
/// waits on memory is not put in a second time, whenever it is asked. One with no token, or
/// another chat's, is its own.
#[test]
fn a_wait_on_memory_of_a_start_token_already_waiting_is_not_added_twice() {
    let waiting = HeldDispatches::default();
    let token = Some("0123456789abcdef0123456789abcdef".to_owned());
    let task = |chat: u32, start: Option<String>| Wanted {
        runs_on: None,
        start,
        chat,
        to: None,
        name: "tidy up".to_owned(),
        brief: "# Tidy up\nnow".to_owned(),
        profile: None,
        place: None,
        by: purlis_core::dispatchdecision::By::Chat,
        moved: None,
        long: false,
        lapsed: false,
    };

    for _try in 0..2 {
        waiting
            .wait_on_memory(&task(3, token.clone()))
            .expect("waits");
    }
    assert_eq!(waiting.on_memory_listed().len(), 1, "one per start token");

    waiting
        .wait_on_memory(&task(4, token.clone()))
        .expect("waits");
    for _ask in 0..2 {
        waiting.wait_on_memory(&task(3, None)).expect("waits");
    }
    assert_eq!(
        waiting.on_memory_listed().len(),
        4,
        "another chat's token and no token are their own"
    );
}

/// #8412: a dispatch that waited on memory and then started is kept under its start token as
/// any start is, for [`purlis_core::dispatchstart::KEPT_FOR`]: the same dispatch run again is
/// answered with the task it started, never "waiting on memory" while that task runs, and
/// starts nothing more.
#[test]
fn a_dispatch_started_once_memory_freed_is_found_by_its_token_and_starts_nothing_more() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let tickets = Tickets::default();
    let token = "0123456789abcdef0123456789abcdef";
    let said = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    memory_is(&held, Memory::Enough);
    let started = Mutex::new(None);
    memory_freed(&held, &id, Instant::now(), &|it| {
        *started.lock().unwrap() = Some(it.session);
    });
    let started = started.into_inner().unwrap().expect("it started");
    let before = held.chats().open_now().len();

    let again = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);

    let Answer::Dispatched {
        chat,
        note: Some(note),
        ..
    } = &again
    else {
        panic!("answered the task it started: {again:?}");
    };
    assert_eq!(*chat, started);
    assert!(note.contains("nothing more was started"), "{note}");
    assert_eq!(held.chats().open_now().len(), before, "no second task");
}

/// #8412: a dispatch that waited on memory past the bound and was given up is no longer
/// answered "waiting on memory" for its token: run again, it is decided afresh, and waits
/// again while memory is short.
#[test]
fn a_dispatch_given_up_on_memory_run_again_with_its_token_is_decided_afresh() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let tickets = Tickets::default();
    let token = "0123456789abcdef0123456789abcdef";
    let said = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    memory_freed(
        &held,
        &id,
        Instant::now() + MEMORY_WAIT + std::time::Duration::from_secs(1),
        &nothing_opens,
    );
    assert_eq!(not_started(&held), listed("gave-up-on-memory", "tidy up"));

    let again = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);

    assert!(matches!(again, Answer::WaitingOnMemory { .. }), "{again:?}");
    assert_eq!(
        held.held_dispatches().on_memory_listed().len(),
        1,
        "it waits again: the given-up one is not answered for it"
    );
}

/// #8564 round 2: a dispatch waits on memory; once that answer has run out, the same dispatch
/// run again with memory free starts its task. The queued one, decided as memory frees, is
/// refused, and that never lets the start go: its token still answers the task it started,
/// so a third run starts nothing more.
#[test]
fn a_queued_dispatch_refused_after_a_fresh_run_started_it_keeps_that_start_for_its_token() {
    let (_plane, _host, _planes, id, held, asking) = short_with_a_steward();
    let tickets = Tickets::default();
    let token = "0123456789abcdef0123456789abcdef";
    let said = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);
    assert!(matches!(said, Answer::WaitingOnMemory { .. }), "{said:?}");
    // Its brief answer has run out ([`purlis_core::dispatchstart::ANSWERED_AGAIN_FOR`]).
    held.starts().forget(asking, token, |answer| {
        matches!(answer, Answer::Dispatched { .. })
    });
    memory_is(&held, Memory::Enough);
    let fresh = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);
    let Answer::Dispatched { chat: started, .. } = fresh else {
        panic!("the fresh run starts it: {fresh:?}");
    };

    memory_freed(&held, &id, Instant::now(), &nothing_opens);
    assert!(
        held.held_dispatches().on_memory_listed().is_empty(),
        "the queued one was decided"
    );
    let before = held.chats().open_now().len();

    let again = dispatch_with_its_token(&held, &id, &tickets, asking, None, "tidy up", token);

    let Answer::Dispatched { chat, .. } = &again else {
        panic!("answered the task it started: {again:?}");
    };
    assert_eq!(*chat, started);
    assert_eq!(held.chats().open_now().len(), before, "no second task");
}
