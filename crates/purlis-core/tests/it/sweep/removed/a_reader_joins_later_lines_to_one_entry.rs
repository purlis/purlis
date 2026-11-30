// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The reader joins later lines to one entry** (R-160): a duplicate line, a `freed_for` and a
//! `branch_for` appended in the next month's file join the one entry, which carries the later
//! `bytes_freed` and the corrected `branch`; a `restored` line sets the view's restored mark; an
//! orphan `freed_for` is skipped, and not counted as unreadable.

use purlis_core::sweep::BranchFate;

use super::{WS, id_at, keep_for, line_at, month_file, store, time};

#[test]
fn a_reader_joins_later_lines_to_one_entry() {
    purlis_core::unsteered!();
    let (_dir, removed) = store();
    let first = line_at("2026-11-29T09:12:03Z", 1);
    let other = line_at("2026-11-29T10:00:00Z", 2);
    removed.append(WS, &first).unwrap();
    removed.append(WS, &other).unwrap();

    // Recovery writes the first line again, in December; then the joins land there too.
    let december = time("2026-12-01T08:00:00Z");
    let mut again = first.clone();
    again.ts = "2026-12-01T08:00:00Z".to_owned();
    again.checkout_bytes = 1;
    removed.append(WS, &again).unwrap();
    removed
        .freed(WS, first.id, 28_311_552_000, december)
        .unwrap();
    removed
        .branch_for(WS, first.id, BranchFate::Deleted, december)
        .unwrap();
    removed.restored(WS, other.id, december).unwrap();
    let orphan = id_at("2026-10-01T00:00:00Z", 9);
    removed.freed(WS, orphan, 5, december).unwrap();
    assert!(
        std::fs::read_to_string(month_file(&removed, "2026-12"))
            .unwrap()
            .contains("\"freed_for\""),
        "the joins go to the current month's file"
    );

    let read = removed
        .read(WS, time("2026-12-02T00:00:00Z"), keep_for())
        .unwrap();
    assert_eq!(read.unreadable, 0, "an orphan join is skipped, not counted");
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [other.id, first.id],
        "one entry per mark, newest first"
    );
    let joined = &read.entries[1];
    assert_eq!(
        joined.checkout_bytes, first.checkout_bytes,
        "the first line is the one kept"
    );
    assert_eq!(joined.bytes_freed, Some(28_311_552_000));
    assert_eq!(joined.branch, BranchFate::Deleted);
    assert_eq!(joined.restored, None);
    let restored = &read.entries[0];
    assert_eq!(restored.restored.as_deref(), Some("2026-12-01T08:00:00Z"));
    assert_eq!(restored.bytes_freed, None);
    assert_eq!(restored.branch, BranchFate::Kept);
}
