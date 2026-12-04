// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-516** (design §12, C13): on a temp tree, the trash deletes only its own: a swapped
//! inode, a link swapped in mid-walk, a planted ULID folder, a `released` mark with its entry in
//! the trash, and another disk mounted inside (by the `Mounts` fake) each keep what is there.

use std::path::{Path, PathBuf};

use purlis_core::sweep::child;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::mounts::Mounts;
use purlis_core::sweep::{Ended, SetAsideWhy, Step, StepKind};

use super::{Bench, ts};

struct MountedAt;

impl Mounts for MountedAt {
    fn below(&self, folder: &Path) -> std::io::Result<Option<PathBuf>> {
        Ok(Some(folder.join("sub")))
    }
}

#[test]
fn the_trash_deletes_only_its_own() {
    purlis_core::unsteered!();
    let files = [("sub/kept.txt", "kept\n")];

    // A swapped inode.
    let bench = Bench::with(&["done"], &files, |_| {});
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    std::fs::rename(&entry, bench.state.join("away")).unwrap();
    std::fs::create_dir(&entry).unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.is_dir() && bench.state.join("away/sub/kept.txt").is_file());

    // A link swapped in mid-walk, after the comparison and before the delete: the link goes as
    // itself, and what it points at is never reached.
    let bench = Bench::with(&["done"], &files, |_| {});
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    let outside = bench.state.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("precious.txt"), "not purlis's\n").unwrap();
    let swap = {
        let entry = entry.clone();
        let outside = outside.clone();
        move || {
            std::fs::remove_dir_all(entry.join("sub")).unwrap();
            std::os::unix::fs::symlink(&outside, entry.join("sub")).unwrap();
        }
    };
    let out = bench.child_with(mark, &HeldWalk::new().midway(swap));
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!entry.exists());
    assert!(outside.join("precious.txt").is_file(), "never followed");

    // A planted ULID folder: no record, never touched.
    let planted = super::fresh();
    let at = bench
        .state
        .join("trash")
        .join(planted.to_string())
        .join("x");
    std::fs::create_dir_all(&at).unwrap();
    let out = bench.child(planted);
    assert_eq!(out.code, child::REFUSED, "{}", out.said);
    assert!(at.is_dir());

    // A released mark with its entry in the trash: left.
    let bench = Bench::with(&["done"], &files, |_| {});
    let (_, mark) = bench.remove("done");
    bench.append(
        mark,
        Step::Released {
            ts: ts(),
            why: "a test's".to_owned(),
        },
    );
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Nothing(_))), "{out:?}");
    assert!(bench.entry(mark, "done").join("sub/kept.txt").is_file());

    // Another disk mounted inside.
    let bench = Bench::with(&["done"], &files, |_| {});
    let (_, mark) = bench.remove("done");
    let out = bench.child_with(mark, &HeldWalk::new().with_mounts(&MountedAt));
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(bench.entry(mark, "done").join("sub/kept.txt").is_file());
    assert!(!bench.kinds(mark).contains(&StepKind::Deleting));
}
