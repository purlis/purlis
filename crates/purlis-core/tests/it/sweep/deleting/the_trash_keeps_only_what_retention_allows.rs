// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-169's later part, for the trash**: an empty `<trash>/<mark>/` is removed with `rmdir`
//! after its entry; `trash/` keeps an entry until it is deleted, and a set-aside one while it
//! exists.

use purlis_core::sweep::Ended;

use super::Bench;

#[test]
fn the_trash_keeps_only_what_retention_allows() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done", "other"]);
    let (_, mark) = bench.remove("done");
    let folder = bench.state.join("trash").join(mark.to_string());
    assert!(folder.join("done").is_dir(), "kept until it is deleted");
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!folder.exists(), "its empty mark folder goes with it");

    let (_, other) = bench.remove("other");
    let entry = bench.entry(other, "other");
    std::fs::write(entry.join("late.md"), "new\n").unwrap();
    let out = bench.child(other);
    assert!(matches!(out.ended, Some(Ended::SetAside(_))), "{out:?}");
    for _ in 0..2 {
        bench.child(other);
        assert!(entry.join("late.md").is_file(), "a set-aside entry stays");
    }
}
