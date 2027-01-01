// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A refusal for want of room says what holds the runner's disk (#10752): branch folders,
//! repositories, caches and profiles, each with its size. One that could not be measured is left
//! out, and what a clearing took is not said to be there. A window that asks is told the build
//! outputs beside the branch folders they are in (#10756).

use purlis_host::Clears as _;
use purlis_session_protocol::session::{DiskHeld, Holder, HolderKind};

use super::{Bench, GB, WS};

/// What holds the disk, once it is measured, in whole GB. The measuring is a thread's
/// of its own, so this gives way until it has ended.
fn held(bench: &Bench) -> Vec<(HolderKind, u64)> {
    let projects = bench.root.join("data/projects");
    loop {
        if let Some(holders) = bench.runner.holders(&projects) {
            return holders
                .into_iter()
                .map(|Holder { kind, bytes }| (kind, bytes.div_ceil(GB)))
                .collect();
        }
        std::thread::yield_now();
    }
}

/// `gb` in the folder `at` of the runner's data home.
fn holds(bench: &Bench, at: &str, gb: u64) {
    bench.output(&bench.root.join("data").join(at), gb);
}

fn worktrees() -> String {
    format!("projects/{}/workspaces/{WS}/.worktrees", super::PROJECT)
}

#[test]
fn what_holds_the_disk_is_measured_by_kind() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    bench.built("one", 5);
    holds(&bench, "projects", 330);
    holds(&bench, &worktrees(), 310);
    holds(&bench, "cache-homes", 12);
    holds(&bench, "profiles", 3);
    holds(&bench, "codex-homes", 1);
    assert_eq!(
        held(&bench),
        [
            (HolderKind::BranchFolders, 310),
            (HolderKind::Repositories, 20),
            (HolderKind::Caches, 12),
            (HolderKind::Profiles, 4),
        ]
    );
}

#[test]
fn a_kind_that_could_not_be_measured_is_left_out_and_never_said_to_be_nothing() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    bench.built("one", 5);
    // Its folder is there and `du` had no line for it, so what is left of the projects is not
    // known either.
    holds(&bench, "projects", 330);
    holds(&bench, "cache-homes", 12);
    holds(&bench, "codex-homes", 1);
    std::fs::create_dir_all(bench.root.join("data/profiles")).unwrap();
    assert_eq!(held(&bench), [(HolderKind::Caches, 12)]);
}

#[test]
fn it_is_measured_once_until_a_clearing_took_some_of_it() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let ended = bench.built("ended", 6);
    bench.knows("a", &ended, true);
    holds(&bench, "cache-homes", 12);
    let times = || {
        let caches = bench.root.join("data/cache-homes");
        let measured = bench.disk.measured.lock().unwrap();
        measured.iter().filter(|path| **path == caches).count()
    };
    held(&bench);
    held(&bench);
    assert_eq!(times(), 1);
    bench.makes_room(0, 5);
    held(&bench);
    assert_eq!(times(), 2, "what went is not said to be there");
}

/// What the runner answers a window that asks what holds its disk, once it is measured.
fn answered(bench: &Bench) -> DiskHeld {
    let projects = bench.root.join("data/projects");
    loop {
        let said = bench.runner.disk_held(&projects, true);
        if said.holders.is_some() {
            return said;
        }
        std::thread::yield_now();
    }
}

fn in_gb(said: &DiskHeld) -> Vec<(HolderKind, u64)> {
    let all = said.holders.iter().flatten();
    all.map(|one| (one.kind, one.bytes.div_ceil(GB))).collect()
}

#[test]
fn a_window_that_asks_is_told_what_is_free_and_the_build_outputs_beside_the_branch_folders() {
    purlis_core::unsteered!();
    let bench = Bench::new(21, 387);
    bench.built("one", 5);
    let two = bench.built("two", 7);
    bench.output(&two.join("node_modules"), 2);
    std::fs::write(two.join("package.json"), "{}").unwrap();
    holds(&bench, "projects", 330);
    holds(&bench, &worktrees(), 310);
    let said = answered(&bench);
    assert_eq!((said.free, said.size), (Some(21 * GB), Some(387 * GB)));
    assert_eq!(
        in_gb(&said),
        [
            (HolderKind::BranchFolders, 310),
            (HolderKind::BuildOutputs, 14),
            (HolderKind::Repositories, 20),
            // No folder of theirs is here: that is known, and is not "not read".
            (HolderKind::Caches, 0),
            (HolderKind::Profiles, 0),
        ]
    );
}

#[test]
fn build_outputs_one_of_which_was_not_measured_are_left_out() {
    purlis_core::unsteered!();
    let bench = Bench::new(21, 387);
    let one = bench.built("one", 5);
    // `du` has no line for it.
    std::fs::create_dir_all(one.join("node_modules/x")).unwrap();
    std::fs::write(one.join("node_modules/x/made.txt"), "1").unwrap();
    std::fs::write(one.join("package.json"), "{}").unwrap();
    holds(&bench, "projects", 330);
    holds(&bench, &worktrees(), 310);
    let said = answered(&bench);
    let kinds: Vec<_> = in_gb(&said).into_iter().map(|(kind, _)| kind).collect();
    assert!(kinds.contains(&HolderKind::BranchFolders), "{kinds:?}");
    assert!(!kinds.contains(&HolderKind::BuildOutputs), "{kinds:?}");
}

#[test]
fn asked_not_to_measure_it_says_what_is_free_and_starts_no_walk() {
    purlis_core::unsteered!();
    let bench = Bench::new(21, 387);
    bench.built("one", 5);
    let projects = bench.root.join("data/projects");
    let said = bench.runner.disk_held(&projects, false);
    assert_eq!((said.free, said.holders), (Some(21 * GB), None));
    let measured = answered(&bench);
    let walks = || bench.disk.measured.lock().unwrap().len();
    let so_far = walks();
    let again = bench.runner.disk_held(&projects, false);
    assert_eq!(again, measured, "what was measured before is said again");
    assert_eq!(walks(), so_far);
    // However long ago: one asked to measure would say nothing until it has.
    bench.clock.advance(ELEVEN_MINUTES);
    assert_eq!(bench.runner.disk_held(&projects, false), measured);
}

#[test]
fn free_space_that_cannot_be_read_is_left_out() {
    purlis_core::unsteered!();
    let bench = Bench::new(21, 387);
    bench
        .disk
        .unreadable
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let projects = bench.root.join("data/projects");
    assert_eq!(
        bench.runner.disk_held(&projects, false),
        DiskHeld::default()
    );
}

/// Longer than a measurement is kept.
const ELEVEN_MINUTES: u64 = 11 * 60 * 1_000;

/// A walk a window asked for lists build outputs first, which a send that is refused meanwhile does
/// not wait for.
#[test]
fn a_refusal_names_what_was_measured_last_while_a_window_has_it_measured_again() {
    purlis_core::unsteered!();
    let bench = Bench::new(21, 387);
    bench.built("one", 5);
    holds(&bench, "projects", 330);
    holds(&bench, &worktrees(), 310);
    let first = held(&bench);
    let projects = bench.root.join("data/projects");
    bench.clock.advance(ELEVEN_MINUTES);
    let gate = bench.disk.gate.lock().unwrap();
    assert_eq!(bench.runner.disk_held(&projects, true).holders, None);
    let meanwhile = bench.runner.holders(&projects);
    drop(gate);
    let meanwhile: Vec<_> = meanwhile
        .expect("what was measured last")
        .into_iter()
        .map(|one| (one.kind, one.bytes.div_ceil(GB)))
        .collect();
    assert_eq!(meanwhile, first);
}
