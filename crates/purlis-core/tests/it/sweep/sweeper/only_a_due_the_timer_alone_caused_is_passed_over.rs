// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Only a due the timer alone caused is passed over** (R-624, D25.2): the sweeper runs a due
//! whose trigger is the timer when a project's open is merged into it, so the open sweep is not
//! dropped; it passes over a lone timer's; and an app without the lock passes over every due.

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Standing, passes_over};
use purlis_core::sweep::{Limits, Schedule, Scope, Timestamp, Trigger};

use super::timer;

#[test]
fn only_a_due_the_timer_alone_caused_is_passed_over() {
    let every = || Scope::Every {
        ws: vec!["alpha".to_owned()],
    };
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut lone = Schedule::new(
        Limits::default(),
        vec!["alpha".to_owned()],
        Timestamp::read(&clock),
    );
    let mut merged = Schedule::new(
        Limits::default(),
        vec!["alpha".to_owned()],
        Timestamp::read(&clock),
    );
    clock.advance(timer() + 1_000);
    let now = Timestamp::read(&clock);
    let lone = lone.due(now).expect("the timer is due");
    merged.told(Trigger::ProjectOpened, every(), now);
    let merged = merged.due(now).expect("one run is due");
    assert_eq!(merged.trigger, Trigger::Timer, "the timer was due first");

    assert!(
        passes_over(&lone, &Standing::Sweeps),
        "a lone timer's due runs nothing"
    );
    assert!(
        !passes_over(&merged, &Standing::Sweeps),
        "the open sweep merged into the timer's due runs"
    );
    assert!(passes_over(&merged, &Standing::AnotherWindow));
    assert!(passes_over(
        &merged,
        &Standing::Unwritable("read-only".to_owned())
    ));
}
