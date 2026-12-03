// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-143: by identity**: the entry replaced by another folder of the same name, which has
//! another inode, is set aside, and neither folder is deleted; also for a mark half deleted,
//! whose remainder rule passes over what is gone, so that an empty folder swapped in would pass
//! it: only the entry's identity keeps it.

use purlis_core::sweep::{Ended, SetAsideWhy, Step, StepKind};

use super::{Bench, ts};

#[test]
fn a_swapped_in_entry_is_set_aside_not_deleted() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    let aside = bench.state.join("swapped-out");
    std::fs::rename(&entry, &aside).unwrap();
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("someone-else.md"), "theirs\n").unwrap();

    let out = bench.child(mark);

    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(
        entry.join("someone-else.md").is_file(),
        "the folder swapped in stays"
    );
    assert!(
        aside.is_dir(),
        "the removed folder, elsewhere, is never reached"
    );
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Deleting), "{kinds:?}");
    assert!(!kinds.contains(&StepKind::Deleted), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&StepKind::SetAside), "{kinds:?}");

    // Half deleted, then swapped for an empty folder.
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    bench.append(mark, Step::Deleting { ts: ts() });
    let entry = bench.entry(mark, "done");
    std::fs::rename(&entry, bench.state.join("swapped-out")).unwrap();
    std::fs::create_dir(&entry).unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.is_dir(), "the empty folder swapped in stays");
    assert!(bench.state.join("swapped-out/README.md").is_file());
}
