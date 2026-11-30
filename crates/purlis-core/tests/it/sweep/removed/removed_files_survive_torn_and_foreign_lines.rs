// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`removed_files_survive_torn_and_foreign_lines`** (R-526, Removed's cases; the intent
//! record's are A2.1's): a torn tail is skipped and counted; an append after it ends on its own
//! line; a garbage line is skipped and counted; an append beside an `expire` of the previous month
//! lands whole; and a `v:2` line is read by v1 under the `v` rule: the version check says the
//! store is a newer purlis's, and the reader neither fails nor counts it.

use purlis_core::sweep::removed::{self, Clocks};

use super::{WS, keep_for, line_at, month_file, store, time};

#[test]
fn removed_files_survive_torn_and_foreign_lines() {
    purlis_core::unsteered!();
    let now = time("2026-11-30T00:00:00Z");
    let (_dir, removed) = store();
    let one = line_at("2026-11-29T09:00:00Z", 1);
    removed.append(WS, &one).unwrap();
    let file = month_file(&removed, "2026-11");

    // A torn tail: half a line, no newline.
    let whole = serde_json::to_string(&line_at("2026-11-29T09:30:00Z", 9)).unwrap();
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&whole[..whole.len() / 2]);
    std::fs::write(&file, &text).unwrap();
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [one.id]
    );
    assert_eq!(read.unreadable, 1, "the torn tail");

    // An append after it ends on its own line.
    let two = line_at("2026-11-29T10:00:00Z", 2);
    removed.append(WS, &two).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.ends_with(&format!("{}\n", serde_json::to_string(&two).unwrap())));
    assert!(
        text.lines()
            .any(|l| l == serde_json::to_string(&two).unwrap()),
        "never welded onto the tail: {text}"
    );
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [two.id, one.id]
    );
    assert_eq!(
        read.unreadable, 1,
        "the old tail, now a whole line that does not parse"
    );

    // A garbage line.
    std::fs::write(&file, format!("{text}garbage\n")).unwrap();
    let three = line_at("2026-11-29T11:00:00Z", 3);
    removed.append(WS, &three).unwrap();
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(read.entries.len(), 3);
    assert_eq!(read.unreadable, 2);

    // An append beside an expiry of the previous month.
    removed
        .append(WS, &line_at("2026-10-01T00:00:00Z", 4))
        .unwrap();
    let later = time("2026-12-01T00:00:01Z");
    let four = line_at("2026-12-01T00:00:01Z", 5);
    let gone = std::thread::scope(|s| {
        let expiring = s.spawn(|| removed::expire(&removed, later, keep_for(), Clocks::Agree));
        removed.append(WS, &four).unwrap();
        expiring.join().unwrap().unwrap().gone
    });
    assert_eq!(gone, [month_file(&removed, "2026-10")]);
    let read = removed.read(WS, later, keep_for()).unwrap();
    assert!(
        read.entries.iter().any(|e| e.id == four.id),
        "the append landed whole"
    );
    assert_eq!(read.unreadable, 2);

    // A `v:2` line, read by v1.
    let (_dir, removed) = store();
    removed.append(WS, &one).unwrap();
    assert!(!removed.newer_version().unwrap());
    let file = month_file(&removed, "2026-11");
    let mut newer = serde_json::to_value(&two).unwrap();
    newer["v"] = 2.into();
    newer["something_later"] = serde_json::json!({"kind": "new"});
    let mut foreign = serde_json::json!({"v": 2, "id": "a later shape"});
    foreign["entirely"] = "new".into();
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{text}{newer}\n{foreign}\n")).unwrap();
    assert!(
        removed.newer_version().unwrap(),
        "the version check sees the newer store"
    );
    let read = removed.read(WS, now, keep_for()).unwrap();
    assert_eq!(
        read.unreadable, 0,
        "another version's lines are not unreadable"
    );
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [two.id, one.id],
        "a newer line that reads as one of this version's is shown"
    );
}
