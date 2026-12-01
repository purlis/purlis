// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The intent record is the user's alone and follows no link**: `removing/` and the open
//! markers' folders are `0700`, each mark file, lock and marker `0600`; a mark file that is a
//! link is refused, never written or read through, and a `removing/` that is a link refuses the
//! mark.

use std::os::unix::fs::PermissionsExt as _;

use purlis_core::sweep::Records;

use super::{mark, marked, marker, state};

fn mode(path: &std::path::Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn the_intent_record_is_private_and_follows_no_link() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let m = mark("fix-a", 1);
    let held = s.records.lock_mark(&m).unwrap().unwrap();
    s.records.step(&m, marked(&m, 1)).unwrap();
    let removing = s.state.join("removing");
    assert_eq!(mode(&removing), 0o700);
    assert_eq!(mode(&removing.join("open")), 0o700);
    assert_eq!(mode(marker(&s.state, &m.folder).parent().unwrap()), 0o700);
    assert_eq!(mode(&s.records.file_of(m.id)), 0o600);
    assert_eq!(mode(&removing.join(format!("{}.lock", m.id))), 0o600);
    assert_eq!(mode(&marker(&s.state, &m.folder)), 0o600);
    assert_eq!(mode(&s.state.join("reserve")), 0o600);
    drop(held);

    // A mark file that is a link: never written through, never read through.
    let target = s.state.join("elsewhere.txt");
    std::fs::write(&target, "kept\n").unwrap();
    let n = mark("fix-b", 2);
    std::os::unix::fs::symlink(&target, s.records.file_of(n.id)).unwrap();
    assert!(s.records.step(&n, marked(&n, 1)).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "kept\n");
    assert!(s.records.read(n.id).is_err(), "refused, never read through");

    // `removing/` itself a link: the mark is refused.
    let (t, _) = state();
    std::fs::create_dir_all(&t.state).unwrap();
    let other = t.state.parent().unwrap().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::os::unix::fs::symlink(&other, t.state.join("removing")).unwrap();
    assert!(t.records.step(&m, marked(&m, 1)).is_err());
    assert!(t.records.lock_mark(&m).is_err());
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
}
