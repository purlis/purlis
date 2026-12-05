// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-157: `--no-wait` leaves its entries for the app** (A4.2, #8160; review MUST 2): the
//! person's terminal prune, its queue a scripted child on T1's clock, removes a finished folder
//! through the trash and does not wait. No child is started; the entry stays in the trash with
//! its mark at `removed`; the terminal says "Left 1 removed folder in purlis's trash; …". The
//! next prune's recovery reads the `removed` row and hands the mark on to its queue, which
//! starts the child on it, given the mark's id alone.

use jiff::Timestamp;
use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::pieces::Who;
use purlis_core::prune::{self, Asked, Asker};
use purlis_core::sweep::child::DONE;
use purlis_core::sweep::here::Foreground;
use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::queue::Queue;
use purlis_core::sweep::{FullVolume, Limits, StepKind};

use super::super::super::support::{self, Fixture};
use super::Spy;

fn at() -> Timestamp {
    Timestamp::from_second(1_764_000_000).unwrap()
}

/// The person's terminal prune of `f`'s workspace, keeping branches, its entries handed to
/// `foreground`; what it said, without the bullets.
fn pruned(f: &Fixture, no_wait: bool, foreground: &Foreground<'_>) -> Vec<String> {
    let records = prune::records_for(&f.plane, false, false, at()).unwrap();
    let who = Who::here(None, None, None);
    let mut said = Vec::new();
    let code = prune::prune_with(
        &Asked {
            ws: &f.ws,
            repo: None,
            dry_run: false,
            keep_branches: true,
            no_wait,
            forge: purlis_core::finished::merged::Forge::none(),
            records: &*records,
            open: &prune::by_a_terminal,
        },
        &Asker {
            who: &who,
            live: None,
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        at(),
        foreground,
        &mut |line| said.push(line.to_string().trim_start_matches("• ").to_owned()),
    );
    assert_eq!(code, 0, "{said:?}");
    said
}

/// Each mark's id and its steps, in the project's app state.
fn marks(f: &Fixture) -> Vec<(ulid::Ulid, Vec<StepKind>)> {
    let state = purlis_core::appstate::dir(&f.plane).expect("its app state");
    StateRecords::at(&state)
        .marks()
        .unwrap()
        .into_iter()
        .map(|(id, read)| match read {
            MarkFile::Lines(lines) => (id, lines.iter().map(|l| l.step.kind()).collect()),
            MarkFile::Unreadable(_) => panic!("a mark that cannot be read"),
        })
        .collect()
}

#[test]
fn a_prune_that_does_not_wait_leaves_its_entries_for_the_app() {
    purlis_core::unsteered!();
    if !purlis_core::sweep::here::removes_through_the_trash() {
        return;
    }
    let f = support::plane_with_clone("api");
    let done = super::super::cut(&f.plane, &f.ws, &f.repo, "done");
    let exe = std::env::current_exe().unwrap();
    let limits = Limits::default();
    let room = FullVolume::new();

    // `--no-wait`: nothing started, the entry left, and said so.
    let spy = Spy::scripted(&[]);
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let said = pruned(&f, true, &Foreground::over(q));
    assert!(!done.exists(), "removed from its place: {said:?}");
    assert!(
        spy.commands.lock().unwrap().is_empty(),
        "no child: {said:?}"
    );
    let [(mark, steps)] = &marks(&f)[..] else {
        panic!("one mark: {said:?}")
    };
    assert_eq!(steps.last(), Some(&StepKind::Removed), "{steps:?}");
    let state = purlis_core::appstate::dir(&f.plane).unwrap();
    let entry = state.join("trash").join(mark.to_string()).join("done");
    assert!(entry.join("README.md").is_file(), "left in the trash");
    assert!(
        said.iter().any(|line| line
            == "Left 1 removed folder in purlis's trash; the purlis app deletes it when it next \
                opens this project."),
        "{said:?}"
    );
    assert!(
        !said.iter().any(|line| line.starts_with("Deleting ")),
        "{said:?}"
    );

    // The next prune: recovery's `removed` row hands the mark on, and its child is started on it.
    let spy = Spy::scripted(&[(0, Some(i32::from(DONE)))]);
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let said = pruned(&f, false, &Foreground::over(q));
    let started = spy.commands.lock().unwrap().clone();
    assert_eq!(started.len(), 1, "{said:?}");
    let words = &started[0].0;
    assert_eq!(
        words.last().map(|w| w.to_string_lossy().into_owned()),
        Some(mark.to_string()),
        "the child is given the mark's id: {words:?}"
    );
    assert!(
        said.iter().any(|line| line == "Deleting 1 removed folder…"),
        "{said:?}"
    );
}
