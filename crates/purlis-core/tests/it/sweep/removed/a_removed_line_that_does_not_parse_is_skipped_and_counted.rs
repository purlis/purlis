// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A line that does not parse is skipped and counted** (R-161, R-501's later part): one garbage
//! line between two good ones reads as two entries and a count of 1, and doctor's row says so word
//! for word (its own case is in `doctor::tests`).

use purlis_core::sweep::removed::said;

use super::{WS, keep_for, line_at, month_file, store, time};

#[test]
fn a_removed_line_that_does_not_parse_is_skipped_and_counted() {
    purlis_core::unsteered!();
    let (_dir, removed) = store();
    let one = line_at("2026-11-29T09:00:00Z", 1);
    let two = line_at("2026-11-29T10:00:00Z", 2);
    removed.append(WS, &one).unwrap();
    let file = month_file(&removed, "2026-11");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("{\"v\":1,\"id\":\"not a ulid\"}\n");
    std::fs::write(&file, text).unwrap();
    removed.append(WS, &two).unwrap();

    let read = removed
        .read(WS, time("2026-11-30T00:00:00Z"), keep_for())
        .unwrap();
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [two.id, one.id]
    );
    assert_eq!(read.unreadable, 1);
    assert_eq!(
        removed.unreadable().unwrap().lines,
        1,
        "doctor's count, over every workspace"
    );
    assert_eq!(
        said::could_not_read(1),
        "Removed lines purlis could not read: 1"
    );
}
