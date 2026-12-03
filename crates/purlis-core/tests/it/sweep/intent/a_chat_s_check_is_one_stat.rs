// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's check of a folder is one `stat`** (R-106): of its open marker, through a spy
//! that counts every `stat` and answers as the disk does; it never reads a mark file. A marker
//! there reads as being removed, a marker not there as not, and a `stat` that fails otherwise is
//! an error the caller holds on, never "not being removed".

use std::cell::Cell;
use std::io;

use purlis_core::sweep::Records;
use purlis_core::sweep::intent::{being_removed, being_removed_with};

use super::{folder, mark, marked, state};

#[test]
fn a_chat_s_check_is_one_stat() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let m = mark("fix-a", 1);
    s.records.step(&m, marked(&m, 1)).unwrap();

    let stats = Cell::new(0);
    let spy = |path: &std::path::Path| {
        stats.set(stats.get() + 1);
        std::fs::symlink_metadata(path)
    };
    assert!(being_removed_with(&s.state, &m.folder, &spy).unwrap());
    assert_eq!(stats.get(), 1, "one stat");
    assert!(!being_removed_with(&s.state, &folder("fix-b"), &spy).unwrap());
    assert_eq!(stats.get(), 2, "one stat each");
    assert!(being_removed(&s.state, &m.folder).unwrap());

    let refused = |_: &std::path::Path| -> io::Result<std::fs::Metadata> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    };
    assert!(
        being_removed_with(&s.state, &m.folder, &refused).is_err(),
        "a stat that fails is no answer"
    );
}
