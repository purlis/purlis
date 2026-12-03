// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune --dry-run` prints every kept folder from `Swept::kept`** (F2.1,
//! R-502): one "Kept <folder>: <why>" line for each folder the run's answer keeps, with the
//! reason that answer gives, and no other.
#![cfg(unix)]

use purlis_core::sweep::{Counting, Mode};

use super::super::support;
use super::{ahead, cut, every, swept};

#[test]
fn prune_dry_run_prints_every_kept_folder() {
    let f = support::plane_with_clone("api");
    cut(&f.plane, &f.ws, &f.repo, "done");
    ahead(&f.plane, &f.ws, &f.repo, "ahead");
    let dirty = cut(&f.plane, &f.ws, &f.repo, "dirty");
    std::fs::write(dirty.join("README.md"), "changed\n").unwrap();
    let both = ahead(&f.plane, &f.ws, &f.repo, "both");
    std::fs::write(both.join("notes.txt"), "not committed\n").unwrap();

    let (answer, said) = swept(
        &f.plane,
        every(&[&f.ws]),
        Mode::Prune {
            dry_run: true,
            keep_branches: false,
            repo: None,
        },
        &Counting::default(),
    );

    assert_eq!(answer.kept.len(), 3, "{answer:#?}");
    let wanted: Vec<String> = answer
        .kept
        .iter()
        .map(|(folder, why)| format!("Kept {} · {}: {}", folder.repo, folder.piece, why.why()))
        .collect();
    let printed: Vec<String> = said
        .iter()
        .filter(|line| line.starts_with("Kept "))
        .cloned()
        .collect();
    assert_eq!(printed, wanted, "{said:#?}");
}
