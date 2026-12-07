// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-3: the person's terminal prune, with no app, deletes through the child** (ticket 18):
//! `purlis worktree prune` as the person runs it in a terminal (its mode and trigger), with no
//! app socket and no chat anywhere, removes the folder through the trash and hands its mark on;
//! the child, given the mark's id and the data home, finishes the entry and writes `deleted`.

use purlis_core::sweep::{Ended, Mode, StepKind, Trigger};

use super::Bench;

#[test]
fn a_terminal_prune_with_no_app_deletes_through_the_child() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let prune = Mode::Prune {
        dry_run: false,
        keep_branches: false,
        repo: None,
    };
    let (swept, mark) = bench.remove_as("done", prune, Trigger::Prune);
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    assert!(bench.entry(mark, "done").is_dir(), "moved into the trash");
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!bench.entry(mark, "done").exists());
    assert_eq!(bench.kinds(mark).last(), Some(&StepKind::Deleted));
}
