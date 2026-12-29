// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A path that is no build output now is refused, whatever the caller listed** (#8206's first
//! refusal): git is read again, so tracked, changed and untracked work stays, an ignored folder
//! a task fills stays, and so does a `target/` a tracked file is in.

use std::path::PathBuf;

use purlis_core::sweep::clearing::NotCleared;

use super::{Ask, Bench};
use crate::support::git;

#[test]
fn uncommitted_work_is_never_cleared() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target", "results", "src", "app/target"]);
    let one = bench.at("one");
    std::fs::write(one.join("README.md"), "changed\n").unwrap();
    std::fs::write(one.join("app/target/kept.txt"), "mine\n").unwrap();
    git(&one, &["add", "-f", "app/target/kept.txt"]);
    let paths = [
        "results",
        "src",
        "README.md",
        "app",
        "app/target",
        "target/debug",
        "gone",
    ]
    .map(|below| one.join(below))
    .to_vec();

    let cleared = bench.clear(&Ask::default(), &paths, bench.later());

    assert_eq!(cleared.entries, Vec::<PathBuf>::new());
    assert_eq!(
        cleared.refused,
        paths
            .iter()
            .map(|path| (path.clone(), NotCleared::NotAnOutput))
            .collect::<Vec<_>>()
    );
    for path in &paths[..6] {
        assert!(path.exists(), "{}", path.display());
    }
    assert!(bench.marks().is_empty(), "nothing to clear marks nothing");
    assert_eq!(bench.asked.get(), 0, "and asks no host");
}
