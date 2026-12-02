// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merged run knows every cause** (R-080, D7.2; R-624, D25.2): the sweeper starts no
//! `Timer` run before phase 3's B5, so a run the timer and the project opening both caused must
//! not read as the timer's alone, or the open sweep would be dropped with it. The trigger is
//! still the first due (R-080); `timer_only` says whether any other trigger is merged in.

use purlis_core::sweep::{Limits, Schedule, Trigger};

use super::{at, every};

const THIRTY_MINUTES_MS: u64 = 30 * 60 * 1_000;

#[test]
fn a_timer_merged_with_the_open_sweep_is_not_timer_only() {
    let mut lone = Schedule::new(Limits::default(), vec!["alpha".to_owned()], at(0));
    let timer = lone.due(at(THIRTY_MINUTES_MS)).expect("the timer is due");
    assert_eq!(timer.trigger, Trigger::Timer);
    assert!(
        timer.timer_only(),
        "the positive control: a lone timer is the timer's only"
    );

    let mut schedule = Schedule::new(Limits::default(), vec!["alpha".to_owned()], at(0));
    schedule.told(
        Trigger::ProjectOpened,
        every(&["alpha"]),
        at(THIRTY_MINUTES_MS + 1_000),
    );
    let merged = schedule
        .due(at(THIRTY_MINUTES_MS + 1_000))
        .expect("one run is due");
    assert_eq!(merged.trigger, Trigger::Timer, "the timer was due first");
    assert!(!merged.timer_only(), "the project opening is merged in too");
}
