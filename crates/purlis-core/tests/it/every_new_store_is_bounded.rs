// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every new store of the Repos view effort is bounded** (ADR 0086 row D4, design §8.2; R-250,
//! R-482).
//!
//! One row per store: the row names the store, builds it on a temp data or state folder, runs
//! its retention rule, and asserts what is kept and what goes. [`STORES`] names every store, and
//! the table fails when a store has no row, or a row's case is not its own store's, so a store
//! cannot be listed without its case. Later tickets add a row each and change nothing else: R1.2
//! the removal path's stores, M5 `folder-readings/`, C3.2 the merge watch's watermark.

#[cfg(unix)]
use std::collections::BTreeSet;

#[cfg(unix)]
use purlis_core::measure::sizes::{FolderSizes, Sizes};
#[cfg(unix)]
use purlis_core::sweep::Folder;

/// Every store the effort adds that grows, by its path under its home.
#[cfg(unix)]
const STORES: [&str; 1] = ["folder-sizes/"];

/// Each store's case: builds it, runs its retention rule, and asserts what stays and what goes.
/// A row's case: it builds its store, bounds it, asserts, and answers the store's name.
#[cfg(unix)]
type Case = fn() -> &'static str;

#[cfg(unix)]
const ROWS: [(&str, Case); 1] = [("folder-sizes/", folder_sizes)];

/// The sizes file is kept on Unix only before G1.
#[cfg(unix)]
#[test]
fn every_new_store_is_bounded() {
    purlis_core::unsteered!();
    let listed: BTreeSet<&str> = STORES.into_iter().collect();
    let rowed: BTreeSet<&str> = ROWS.iter().map(|(store, _)| *store).collect();
    assert_eq!(listed, rowed, "every store has exactly one row");
    assert_eq!(rowed.len(), ROWS.len(), "and no store two");
    let mut run = BTreeSet::new();
    for (store, case) in ROWS {
        // Each case answers the store it built and bounded, so a row whose case is another
        // store's, or that never reaches its assertions, fails here.
        assert_eq!(case(), store, "the row's case is its own store's");
        run.insert(store);
    }
    assert_eq!(run, listed, "every row ran");
}

#[cfg(unix)]
/// `folder-sizes/`: an entry for a folder that no longer exists is dropped, and one for a folder
/// that exists is kept.
fn folder_sizes() -> &'static str {
    let data = tempfile::tempdir().unwrap();
    let plane = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(plane.path()).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let there = folder("there");
    let gone = folder("gone");
    std::fs::create_dir_all(
        purlis_core::worktree::path_for(&plane, "alpha", "api", "there").unwrap(),
    )
    .unwrap();
    let figures = FolderSizes {
        total: Some(4096),
        build_outputs: Some(0),
        measured_at: 1,
        dirty: false,
    };
    let mut sizes = Sizes::load(data.path(), &plane);
    sizes.set(there.clone(), figures);
    sizes.set(gone.clone(), figures);
    sizes.save().unwrap();

    let mut kept = Sizes::load(data.path(), &plane);
    kept.keep_existing(&plane);
    kept.save().unwrap();

    let after = Sizes::load(data.path(), &plane);
    assert_eq!(
        after.get(&there),
        Some(&figures),
        "a folder that exists keeps its sizes"
    );
    assert_eq!(
        after.get(&gone),
        None,
        "a folder that is gone loses its entry"
    );
    "folder-sizes/"
}
