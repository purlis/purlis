// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A line lands in the month file of its time** (R-153): `<state>/removed-folders/<ws>/<yyyy-mm>.jsonl`,
//! by its `ts` in UTC, so the last second of October and the first of November are in two files.

use super::{WS, line_at, month_file, store};

#[test]
fn a_removed_line_lands_in_the_month_file_of_its_time() {
    purlis_core::unsteered!();
    let (_dir, removed) = store();
    let october = line_at("2026-10-31T23:59:59Z", 1);
    let november = line_at("2026-11-01T00:00:00Z", 2);
    removed.append(WS, &october).expect("appended");
    removed.append(WS, &november).expect("appended");

    let in_file = |month: &str| -> Vec<purlis_core::sweep::RemovedLine> {
        std::fs::read_to_string(month_file(&removed, month))
            .expect("the month's file")
            .lines()
            .map(|line| serde_json::from_str(line).expect("a whole line"))
            .collect()
    };
    assert_eq!(in_file("2026-10"), std::slice::from_ref(&october));
    assert_eq!(in_file("2026-11"), std::slice::from_ref(&november));
    assert_eq!(
        removed.file_of(WS, "2026-10-31T23:59:59Z").unwrap(),
        month_file(&removed, "2026-10")
    );
    // A time with an offset is filed by its UTC month.
    assert_eq!(
        removed.file_of(WS, "2026-11-01T00:30:00+01:00").unwrap(),
        month_file(&removed, "2026-10")
    );
    assert!(removed.file_of(WS, "not a time").is_err());
    let mut ids: Vec<_> = std::fs::read_dir(removed.folder().join(WS))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        ["2026-10.jsonl", "2026-11.jsonl"],
        "nothing else is made"
    );
}
