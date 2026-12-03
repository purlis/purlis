// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-162's later part**: `bytes_freed` is the child's count of what it unlinked, never a
//! change in free space: the disk's free space moved by hand during the delete changes nothing.

use purlis_core::sweep::Ended;
use purlis_core::sweep::FullVolume;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::removed::Removed;

use super::Bench;

#[test]
fn bytes_freed_is_the_child_s_count() {
    purlis_core::unsteered!();
    let files = [("a.bin", "x".repeat(300)), ("b/c.bin", "y".repeat(700))];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let bench = Bench::with(&["done"], &files, |_| {});
    let (_, mark) = bench.remove("done");
    // What git checked out beside the two: the clone's README.md, and the folder's `.git` file.
    let entry = bench.entry(mark, "done");
    let beside = std::fs::metadata(entry.join("README.md")).unwrap().len()
        + std::fs::metadata(entry.join(".git")).unwrap().len();
    let volume = FullVolume::new();
    volume.set_free(Some(1));
    let moved = || volume.set_free(Some(987_654_321));
    let out = bench.child_with(mark, &HeldWalk::new().midway(moved));
    let Some(Ended::Deleted(bytes)) = out.ended else {
        panic!("{out:?}");
    };
    assert_eq!(bytes, 300 + 700 + beside, "{out:?}");
    let read = Removed::at(&bench.state)
        .read(
            &bench.f.ws,
            jiff::Timestamp::now(),
            std::time::Duration::MAX,
        )
        .unwrap();
    let line = read.entries.iter().find(|e| e.id == mark).unwrap();
    assert_eq!(line.bytes_freed, Some(bytes));
}
