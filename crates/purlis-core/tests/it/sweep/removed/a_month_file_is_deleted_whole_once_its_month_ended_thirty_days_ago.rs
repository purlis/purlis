// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Expiry deletes whole month files** (R-154): under agreeing clocks the October file is still
//! there on 30 November and gone at the first run after 1 December 00:00; with the clocks
//! disagreeing nothing goes; no file is ever rewritten; and a line whose mark is 31 days old is
//! not shown, even inside the current month's file.

use std::os::unix::fs::MetadataExt as _;

use purlis_core::forge::budget::{Time, VirtualClock};
use purlis_core::sweep::removed::{self, Clocks};

use super::{WS, keep_for, line_at, month_file, store, time};

fn now_of(clock: &VirtualClock) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(i64::try_from(clock.wall()).unwrap()).unwrap()
}

#[test]
fn a_month_file_is_deleted_whole_once_its_month_ended_thirty_days_ago() {
    purlis_core::unsteered!();
    let (_dir, removed) = store();
    removed
        .append(WS, &line_at("2026-10-15T12:00:00Z", 1))
        .unwrap();
    removed
        .append(WS, &line_at("2026-11-02T12:00:00Z", 2))
        .unwrap();
    let october = month_file(&removed, "2026-10");
    let november = month_file(&removed, "2026-11");
    let november_was = (
        std::fs::metadata(&november).unwrap().ino(),
        std::fs::read(&november).unwrap(),
    );

    let ms = |at: &str| u64::try_from(time(at).as_millisecond()).unwrap();
    let clock = VirtualClock::new(ms("2026-11-30T12:00:00Z"), 0);
    let gone = removed::expire(&removed, now_of(&clock), keep_for(), Clocks::Agree)
        .unwrap()
        .gone;
    assert!(gone.is_empty(), "{gone:?}");
    assert!(
        october.exists(),
        "the October file is still there on 30 November"
    );

    clock.advance(ms("2026-12-01T00:00:01Z") - ms("2026-11-30T12:00:00Z"));
    let gone = removed::expire(&removed, now_of(&clock), keep_for(), Clocks::Disagree)
        .unwrap()
        .gone;
    assert!(gone.is_empty(), "the clocks disagree: {gone:?}");
    assert!(october.exists());

    let gone = removed::expire(&removed, now_of(&clock), keep_for(), Clocks::Agree)
        .unwrap()
        .gone;
    assert_eq!(gone, std::slice::from_ref(&october));
    assert!(
        !october.exists(),
        "deleted at the first agreeing run after 1 December 00:00"
    );
    assert_eq!(
        (
            std::fs::metadata(&november).unwrap().ino(),
            std::fs::read(&november).unwrap()
        ),
        november_was,
        "the file that stays is never rewritten"
    );

    // A line 31 days old by its mark is not shown, though its file is the current month's.
    let (_dir, removed) = store();
    let mut old = line_at("2026-11-01T00:00:00Z", 3);
    old.ts = "2026-12-02T00:00:00Z".to_owned();
    removed.append(WS, &old).unwrap();
    let young = line_at("2026-12-02T00:00:00Z", 4);
    removed.append(WS, &young).unwrap();
    let read = removed
        .read(WS, time("2026-12-02T00:00:01Z"), keep_for())
        .unwrap();
    assert_eq!(
        read.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [young.id],
        "the mark is 31 days old"
    );
}
