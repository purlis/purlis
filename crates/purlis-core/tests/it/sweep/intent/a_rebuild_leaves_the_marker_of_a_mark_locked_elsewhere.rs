// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A rebuild leaves the marker of a mark locked elsewhere** (R-107, R-515): a second process
//! holds a mark's lock between step 4's append and its marker; this process's rebuild of `open/`
//! adds no marker for it, and a marker planted for it stays, since only whoever takes a mark's
//! lock may touch it. Once the holder lets go, the rebuild makes the marker the lines call for.

use purlis_core::sweep::intent::{StateRecords, recover};

use super::{TS, folder, holder, mark, marker};

const EXACT: &str = "sweep::intent::a_rebuild_leaves_the_marker_of_a_mark_locked_elsewhere::a_rebuild_leaves_the_marker_of_a_mark_locked_elsewhere";

#[test]
fn a_rebuild_leaves_the_marker_of_a_mark_locked_elsewhere() {
    if super::as_holder() {
        return;
    }
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = std::fs::canonicalize(dir.path()).unwrap().join("state");
    let records = StateRecords::at(&state);
    let held = folder("fix-held");

    let mut child = holder(&state, "between", EXACT);
    assert!(
        !marker(&state, &held).exists(),
        "between its append and its marker"
    );
    let recovered = recover(&records, TS).unwrap();
    assert!(recovered.settled.is_empty(), "a held mark is not settled");
    assert!(
        !marker(&state, &held).exists(),
        "no marker is added for a mark another holds"
    );
    // A stray marker for it, as a step 4 just made it (with a newline after its id, as a
    // hand or another writer may leave it): left as it is.
    std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700)
        .create(marker(&state, &held).parent().unwrap())
        .unwrap();
    std::fs::write(
        marker(&state, &held),
        format!("{}\n", mark("fix-held", 7).id),
    )
    .unwrap();
    recover(&records, TS).unwrap();
    assert!(marker(&state, &held).exists(), "and none is removed");

    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let recovered = recover(&records, TS).unwrap();
    assert_eq!(recovered.settled.len(), 1, "let go: the mark is settled");
    assert!(
        !marker(&state, &held).exists(),
        "a settled mark keeps no marker, and a marker whose mark is gone goes"
    );
}
