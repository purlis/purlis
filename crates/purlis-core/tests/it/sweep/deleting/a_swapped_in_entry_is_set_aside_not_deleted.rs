// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-143: by identity**: the entry replaced by another folder of the same name, which has
//! another inode, is set aside, and neither folder is deleted.

use purlis_core::sweep::{Ended, SetAsideWhy, StepKind};

use super::Bench;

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
}
