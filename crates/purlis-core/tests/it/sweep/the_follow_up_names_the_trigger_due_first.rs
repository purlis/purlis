// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A follow-up names what made it due first** (R-080, D7.2): the timer came due while a run
//! was out, and a trigger was told after it; the follow-up is the timer's, since it was due
//! first, and the removal record's `trigger` says so.

use purlis_core::sweep::{Limits, Schedule, Swept, Trigger};

use super::{at, every, folders};

const THIRTY_MINUTES_MS: u64 = 30 * 60 * 1_000;

#[test]
fn the_follow_up_names_the_trigger_due_first() {
    let mut schedule = Schedule::new(Limits::default(), vec!["alpha".to_owned()], at(0));
    schedule.told(
        Trigger::ProjectOpened,
        folders(&[("alpha", "api", "one")]),
        at(0),
    );
    assert!(schedule.due(at(0)).is_some(), "a targeted run is out");
    // The timer's time passes while it is out, and then a trigger is told.
    schedule.told(
        Trigger::ProjectOpened,
        folders(&[("alpha", "api", "two")]),
        at(THIRTY_MINUTES_MS + 5_000),
    );
    schedule.ran(&Swept::default(), at(THIRTY_MINUTES_MS + 6_000));
    let follow_up = schedule
        .due(at(THIRTY_MINUTES_MS + 6_000))
        .expect("one follow-up");
    assert_eq!(follow_up.trigger, Trigger::Timer, "the timer was due first");
    assert_eq!(follow_up.scope, every(&["alpha"]));
}
