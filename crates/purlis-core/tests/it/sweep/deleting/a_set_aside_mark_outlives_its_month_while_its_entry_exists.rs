// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-121: a set-aside mark never expires while its entry exists** (design §3.4, §3.6), on T1's
//! clock: 40 days on, a set-aside mark with its entry there, and its kept manifest, survive the
//! expiry rule; with the entry gone it expires; a mark that ended expires at its age, and one
//! still under way never does.

use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::sweep::intent::mark_expires;
use purlis_core::sweep::{Limits, Place, PlaceRoot, SetAsideWhy, Step};

#[test]
fn a_set_aside_mark_outlives_its_month_while_its_entry_exists() {
    purlis_core::unsteered!();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mark = ulid::Ulid::from_parts(clock.wall(), 7);
    let keep_for = Limits::default().keep_for;
    let aside = vec![Step::SetAside {
        ts: "2025-11-24T16:00:00Z".to_owned(),
        at: Place {
            at: PlaceRoot::State,
            path: format!("trash/{mark}/done"),
        },
        why: SetAsideWhy::ChangedAfterRemoval,
    }];
    let now = |clock: &VirtualClock| {
        jiff::Timestamp::from_millisecond(i64::try_from(clock.wall()).unwrap()).unwrap()
    };

    assert!(
        !mark_expires(mark, &aside, true, now(&clock), keep_for),
        "young"
    );
    clock.advance(40 * 24 * 60 * 60 * 1000);
    assert!(
        !mark_expires(mark, &aside, true, now(&clock), keep_for),
        "40 days on, set aside with its entry there"
    );
    assert!(
        mark_expires(mark, &aside, false, now(&clock), keep_for),
        "its entry gone"
    );
    let deleted = vec![Step::Deleted {
        ts: "2025-11-24T16:00:00Z".to_owned(),
        bytes: 0,
    }];
    assert!(mark_expires(mark, &deleted, true, now(&clock), keep_for));
    // A mark still under way, its delete waiting, never expires: the child needs its record.
    let waiting = vec![Step::Deleting {
        ts: "2025-11-24T16:00:00Z".to_owned(),
    }];
    assert!(
        !mark_expires(mark, &waiting, true, now(&clock), keep_for),
        "a delete under way"
    );
}
