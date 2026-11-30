// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A run lists each repo once** (R-055, R-091): `finished::own` takes the `worktree list`
//! reading the run passes in, so a run over 3 repos of 20 folders each starts exactly 3
//! `git worktree list` processes.

use purlis_core::forklock::counting;

use super::super::support;
use super::{another_clone, cut, proposed};

#[test]
fn a_run_over_three_repos_lists_each_repo_once() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    another_clone(&f, "alpha", "site");
    another_clone(&f, "alpha", "docs");
    for repo in ["api", "site", "docs"] {
        for n in 0..20 {
            cut(&f.plane, "alpha", repo, &format!("lane-{n}"));
        }
    }

    let (swept, tally) = counting::counted(|| proposed(&f.plane, &["alpha"]));

    assert_eq!(swept.proposed.len(), 60, "{:?}", swept.kept);
    let lists: Vec<&String> = tally
        .programs
        .iter()
        .filter(|program| program.contains("worktree list"))
        .collect();
    assert_eq!(lists.len(), 3, "each repo is listed once: {lists:#?}");
}
