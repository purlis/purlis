// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! F3 (#8165): today's lines, Earlier and its pages, by the day it is where the person is
//! (R-170, R-294, R-309).

use jiff::tz::TimeZone;

use super::*;
use crate::reposmodel::{RemovedRestore, SetAsideNote};
use crate::sweep::{BranchFate, SetAsideWhy};

/// Noon on 29 November 2026 in Yerevan, four hours ahead of UTC.
fn now() -> Now {
    Now {
        at: "2026-11-29T08:00:00Z".parse().expect("a time"),
        zone: TimeZone::fixed(jiff::tz::offset(4)),
    }
}

/// The line of a folder removed at `at`, its id the `n`th of that moment.
fn removed(at: &str, n: u128) -> Line {
    let at: Timestamp = at.parse().expect("a time");
    let ms = u64::try_from(at.as_millisecond()).expect("after the epoch");
    Line {
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: format!("fix-{n}"),
        },
        entry: RemovedEntry {
            id: ulid::Ulid::from_parts(ms, n).to_string(),
            at,
            repo: "api".to_owned(),
            title: None,
            branch_name: format!("fix-{n}"),
            last_commit: None,
            name: format!("Fix {n}"),
            why_said: "You removed it".to_owned(),
            freed: None,
            why: RemovedWhy::YouRemoved,
            branch: BranchFate::Kept,
            tip_moved: false,
            restore: RemovedRestore::Can,
            set_aside: None,
            busy: None,
            row: None,
        },
        restored: None,
        checkout_bytes: 1_000.0,
        place_empty: true,
    }
}

fn ids(entries: &[RemovedEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.name.as_str()).collect()
}

#[test]
fn today_is_the_person_s_own_day_and_the_rest_is_under_earlier() {
    let lines = [
        // 00:30 on the 29th where the person is, and still the 28th in UTC.
        removed("2026-11-28T20:30:00Z", 1),
        // 23:30 on the 28th there.
        removed("2026-11-28T19:30:00Z", 2),
        removed("2026-10-31T08:00:00Z", 3),
        // Past the 30 days, in a month file not yet expired.
        removed("2026-10-29T08:00:00Z", 4),
    ];
    let (today, under) = shown(&lines, &now(), &Limits::default());
    assert_eq!((ids(&today), under), (vec!["Fix 1"], 2));
    let page = earlier(&lines, None, &now(), &Limits::default());
    assert_eq!(ids(&page), ["Fix 2", "Fix 3"]);
}

#[test]
fn earlier_is_paged_by_the_last_line_held_with_none_twice_or_left_out() {
    let lines: Vec<Line> = (0..120)
        .rev()
        .map(|n| removed("2026-11-20T08:00:00Z", n))
        .collect();
    let mut seen = Vec::new();
    let mut before: Option<String> = None;
    let mut sizes = Vec::new();
    loop {
        let page = earlier(&lines, before.as_deref(), &now(), &Limits::default());
        let Some(last) = page.last() else { break };
        before = Some(last.id.clone());
        sizes.push(page.len());
        seen.extend(page.into_iter().map(|entry| entry.id));
    }
    assert_eq!(sizes, [50, 50, 20]);
    let all: Vec<String> = lines.iter().map(|line| line.entry.id.clone()).collect();
    assert_eq!(seen, all, "every line once, newest first");
}

#[test]
fn a_set_aside_line_stays_past_the_thirty_days_and_its_bytes_are_counted() {
    let mut old = removed("2026-09-01T08:00:00Z", 1);
    old.entry.set_aside = Some(SetAsideNote {
        why: SetAsideWhy::ChangedAfterRemoval,
        path: "/state/trash/01/fix-1".to_owned(),
    });
    let lines = [old, removed("2026-11-29T07:00:00Z", 2)];
    assert_eq!(shown(&lines, &now(), &Limits::default()).1, 1, "kept");
    // Its own alone: a line whose folder went has nothing left on the disk.
    assert_eq!(set_aside_bytes(&lines, &|_| None).to_string(), "1000");
    assert_eq!(set_aside_bytes(&lines, &|_| Some(7.0)).to_string(), "7");
}

#[test]
fn the_next_midnight_is_the_person_s() {
    let midnight = next_midnight(&now()).expect("a day after");
    assert_eq!(midnight.to_string(), "2026-11-29T20:00:00Z");
}
