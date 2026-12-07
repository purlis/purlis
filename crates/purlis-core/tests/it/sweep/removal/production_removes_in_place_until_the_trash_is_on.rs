// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-622, D24.7: production removes through the trash once A4.2 switches it on** (#8160): the
//! person's terminal prune ([`purlis_core::prune::prune`]) and the explorer's Remove
//! ([`purlis_core::dispatchplace::remove_from_the_explorer`]), each over the project's real
//! records, move the folder into the trash where [`removes_through_the_trash`] says removals go
//! through it (macOS and Linux), and delete it where it stands where it does not (Windows, until
//! G1). A test's data home is never the one the deleting child finds, so the entry is deleted in
//! this process, under the core's lock: no trash entry is left.

use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::{StepKind, removes_through_the_trash};
use purlis_core::worktree::git::Isolated;

use super::super::super::support;
use super::cut;

/// The steps of each mark the project's state holds.
fn kinds(f: &support::Fixture) -> Vec<Vec<StepKind>> {
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    StateRecords::at(&state)
        .marks()
        .unwrap()
        .into_iter()
        .map(|(_, read)| match read {
            MarkFile::Lines(lines) => lines.iter().map(|l| l.step.kind()).collect(),
            MarkFile::Unreadable(_) => panic!("a mark that cannot be read"),
        })
        .collect()
}

/// What a removal through the production path writes, on this machine.
fn want() -> Vec<StepKind> {
    if removes_through_the_trash() {
        vec![
            StepKind::Marked,
            StepKind::Moved,
            StepKind::Branch,
            StepKind::Removed,
            StepKind::Deleting,
            StepKind::Deleted,
        ]
    } else {
        vec![
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed,
        ]
    }
}

fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

#[test]
fn production_removes_in_place_until_the_trash_is_on() {
    purlis_core::unsteered!();

    // The person's terminal prune.
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let records = purlis_core::prune::records_for(&f.plane, false, false, at()).unwrap();
    let who = purlis_core::pieces::Who::here(None, None, None);
    let mut said = Vec::new();
    let code = purlis_core::prune::prune(
        &purlis_core::prune::Asked {
            ws: &f.ws,
            repo: None,
            dry_run: false,
            keep_branches: true,
            no_wait: false,
            forge: purlis_core::finished::merged::Forge::none(),
            records: &*records,
            open: &purlis_core::prune::by_a_terminal,
        },
        &purlis_core::prune::Asker {
            who: &who,
            live: None,
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        at(),
        &mut |line| said.push(line.to_string()),
    );
    assert_eq!(code, 0, "{said:?}");
    assert!(!done.exists(), "{said:?}");
    assert_eq!(kinds(&f), [want()], "the terminal prune: {said:?}");

    // The explorer's Remove.
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let open = purlis_core::dispatchplace::OpenChats::nobody;
    let removed = purlis_core::dispatchplace::remove_from_the_explorer(
        &f.plane,
        &f.ws,
        &f.repo,
        "done",
        false,
        || true,
        purlis_core::finished::merged::Forge::none(),
        &purlis_core::dispatchplace::ExplorerRemove {
            open: &open,
            isolation: &Isolated::default(),
            now: at(),
            queue: None,
        },
    );
    assert_eq!(removed, Ok(()));
    assert!(!done.exists());
    assert_eq!(kinds(&f), [want()], "the explorer's Remove");
}

/// **R-622's unit case**: the function is false on Windows and true on macOS and Linux, whatever
/// machine reads it.
#[test]
fn windows_keeps_remove_as_until_its_tests_gate() {
    use purlis_core::background::Platform;
    use purlis_core::sweep::removes_through_the_trash_on;

    purlis_core::unsteered!();
    assert!(!removes_through_the_trash_on(Platform::Windows));
    assert!(removes_through_the_trash_on(Platform::MacOs));
    assert!(removes_through_the_trash_on(Platform::Linux));
    assert_eq!(
        removes_through_the_trash(),
        removes_through_the_trash_on(Platform::this())
    );
}

/// **Only the person's own terminal prune starts a deleting child** (A4.2, D28.34; "a chat can
/// never start it"): a chat's prune the app brokers deletes its entries in the app's process,
/// under the core's lock, and a chat's own prune records nothing, so reaches no trash; a dry
/// run removes nothing.
#[test]
fn only_the_person_s_own_prune_starts_a_deleting_child() {
    use purlis_core::prune::starts_a_deleting_child;

    purlis_core::unsteered!();
    assert!(
        starts_a_deleting_child(true, false, false),
        "the person's terminal"
    );
    assert!(
        !starts_a_deleting_child(true, true, true),
        "a chat's, brokered"
    );
    assert!(!starts_a_deleting_child(true, true, false), "brokered");
    assert!(!starts_a_deleting_child(true, false, true), "a chat's own");
    assert!(
        !starts_a_deleting_child(false, false, false),
        "nothing removed"
    );
}

/// **D28.34, as `prune` wires it** (review of #9005, delta SHOULD B): each prune, run whole over
/// a finished folder, asks for its foreground with the child allowed only where it is the
/// person's own terminal prune that removes: never the app's brokered prune for a chat, never a
/// chat's own, never a dry run. The predicate alone is tested above; this is what `prune` hands
/// on.
#[test]
fn a_prune_asks_for_the_deleting_child_only_where_it_is_the_person_s_own() {
    use purlis_core::pieces::Who;
    use purlis_core::prune::{self, Asked, Asker};

    purlis_core::unsteered!();
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let cases: [(&str, bool, bool, bool, bool); 4] = [
        // (who, brokered, a chat, dry run, may start)
        ("the person's terminal", false, false, false, true),
        (
            "the app's brokered prune for a chat",
            true,
            true,
            false,
            false,
        ),
        ("a chat's own", false, true, false, false),
        ("a dry run", false, false, true, false),
    ];
    for (whose, brokered, a_chat, dry_run, may) in cases {
        let f = support::plane_with_clone("api");
        cut(&f, "done");
        let records = prune::records_for(&f.plane, a_chat && !brokered, dry_run, at).unwrap();
        let who = Who::here(None, None, None).for_chat(a_chat.then(|| "chat-7".to_owned()));
        let mut asked_for = Vec::new();
        prune::prune_through(
            &Asked {
                ws: &f.ws,
                repo: None,
                dry_run,
                keep_branches: true,
                no_wait: false,
                forge: purlis_core::finished::merged::Forge::none(),
                records: &*records,
                open: &prune::by_a_terminal,
            },
            &Asker {
                who: &who,
                live: None,
                brokered,
                stands_in: None,
            },
            &f.plane,
            at,
            &mut |_| {},
            |may_start, then| {
                asked_for.push(may_start);
                purlis_core::sweep::here::with_foreground(&f.plane, false, then)
            },
        );
        assert_eq!(asked_for, [may], "{whose}");
    }
}
