// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The open read's ceiling `k`** (R-626, design §12, §8.2): `sweep::run` in `Mode::Propose`,
//! on the test's thread inside one counted scope, over the 168-folder fixture in two repos
//! (R-569), with a forge that asks nothing. The process starts per folder, the two
//! `worktree list` starts aside, are exactly [`K`]. This is the one place `k` is defined:
//! phase 2's M5 and phase 3's B5 lower it, and never raise it.

use purlis_core::forklock::counting;

use super::super::support;
use super::{another_clone, cut, proposed};

/// **`k`**: the processes the open read starts per folder, measured on this fixture by the
/// run of 2026-11-30 (V1.2, #8129): 34. Lowered to 23 by D2 (#8162, 2026-12-01): a folder's
/// reading takes its ignored paths from its one `at_risk`, where it read a second.
const K: usize = 23;

/// The fixture's folders: 168, as the smart-ide case holds, in two repos.
const FOLDERS: usize = 168;

#[test]
fn the_open_read_starts_at_most_k_processes_per_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    another_clone(&f, "alpha", "site");
    for n in 0..FOLDERS {
        let repo = if n % 2 == 0 { "api" } else { "site" };
        cut(
            &f.plane,
            "alpha",
            repo,
            &format!("a-long-lane-name-for-the-repos-view-effort-{n}"),
        );
    }

    let (swept, tally) = counting::counted(|| proposed(&f.plane, &["alpha"]));

    assert_eq!(swept.proposed.len(), FOLDERS, "{:?}", swept.kept);
    let lists = tally
        .programs
        .iter()
        .filter(|program| program.contains("worktree list"))
        .count();
    assert_eq!(lists, 2, "the positive control: each repo is listed, once");
    // The listing's own starts aside: each repo's `worktree list` and the clone checks it runs.
    let (_, listing) = counting::counted(|| purlis_core::finished::folders(&f.plane, "alpha"));
    assert!(listing.started >= lists && tally.started >= listing.started);
    let per_folder = tally.started - listing.started;
    assert_eq!(
        per_folder,
        K * FOLDERS,
        "the open read starts {} processes per folder ({} in all), and k is {K}: lower K when \
         a change lowers it, never raise it",
        per_folder as f64 / FOLDERS as f64,
        per_folder
    );
}
