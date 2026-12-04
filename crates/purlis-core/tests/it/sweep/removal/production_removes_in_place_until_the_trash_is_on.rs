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
