// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-144: unchanged since judged**: a file added in the trash sets the entry aside as
//! `ChangedAfterRemoval` and nothing is deleted; agreement writes `deleting` before the first
//! unlink; a child stopped after `deleting` and half its unlinks is finished by a second, by the
//! remainder rule. Also R-511's later part: a write after `removed` and before the child.

use purlis_core::sweep::{Ended, SetAsideWhy, Step, StepKind};

use super::{Bench, ts};

/// Two subfolders of three files each.
const SHAPED: [(&str, &str); 6] = [
    ("a/0.txt", "kept\n"),
    ("a/1.txt", "kept\n"),
    ("a/2.txt", "kept\n"),
    ("b/0.txt", "kept\n"),
    ("b/1.txt", "kept\n"),
    ("b/2.txt", "kept\n"),
];

fn shaped() -> Bench {
    Bench::with(&["done"], &SHAPED, |_| {})
}

#[test]
fn a_changed_entry_is_set_aside_and_a_half_deleted_one_is_finished() {
    purlis_core::unsteered!();

    // A file added in the trash after removed: set aside, nothing deleted.
    let bench = shaped();
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    std::fs::write(entry.join("a/late.md"), "new work\n").unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.join("a/late.md").is_file());
    assert!(entry.join("b/2.txt").is_file());
    assert!(!bench.kinds(mark).contains(&StepKind::Deleting));

    // Half deleted after deleting: the second child finishes it.
    let bench = shaped();
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    bench.append(mark, Step::Deleting { ts: ts() });
    std::fs::remove_dir_all(entry.join("a")).unwrap();
    std::fs::remove_file(entry.join("b/0.txt")).unwrap();
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!entry.exists());
    let kinds = bench.kinds(mark);
    assert_eq!(
        kinds.iter().filter(|k| **k == StepKind::Deleting).count(),
        1,
        "the remainder rule writes no second deleting: {kinds:?}"
    );
    assert_eq!(kinds.last(), Some(&StepKind::Deleted), "{kinds:?}");

    // A file added to a half-deleted entry: set aside.
    let bench = shaped();
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    bench.append(mark, Step::Deleting { ts: ts() });
    std::fs::remove_dir_all(entry.join("a")).unwrap();
    std::fs::write(entry.join("b/late.md"), "new work\n").unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.join("b/late.md").is_file());
    assert!(entry.join("b/1.txt").is_file());
}
