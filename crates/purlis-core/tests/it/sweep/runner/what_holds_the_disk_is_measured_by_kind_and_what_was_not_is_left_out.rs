// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A refusal for want of room says what holds the runner's disk (#10752): branch folders,
//! repositories, caches and profiles, each with its size. One that could not be measured is left
//! out, and what a clearing took is not said to be there.

use purlis_host::Clears as _;
use purlis_session_protocol::session::{Holder, HolderKind};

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
