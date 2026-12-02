// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Single flight** (R-080, D7.2, design §3.3): while a run is out, every trigger told merges
//! into one `Pending`, its scopes joined, a full sweep absorbing a targeted one, and the first
//! trigger kept. Exactly one follow-up runs after the run.

use purlis_core::sweep::{Limits, Schedule, Swept, Trigger};

use super::{at, every, folders};

#[test]
fn five_triggers_during_a_run_yield_one_follow_up_with_the_joined_scope_and_the_first_trigger() {
    let mut schedule = Schedule::new(
        Limits::default(),
        vec!["alpha".to_owned(), "beta".to_owned()],
        at(0),
    );
    schedule.told(Trigger::ProjectOpened, every(&["alpha", "beta"]), at(0));
    let first = schedule.due(at(0)).expect("the open sweep runs");
    assert_eq!(first.trigger, Trigger::ProjectOpened);

    // Five triggers while it is out: the timer, then two folders, then three more.
    schedule.told(Trigger::Timer, every(&["alpha"]), at(100));
    schedule.told(
        Trigger::ProjectOpened,
        folders(&[("alpha", "api", "one"), ("beta", "site", "two")]),
        at(200),
    );
    schedule.told(
        Trigger::ProjectOpened,
        folders(&[("beta", "site", "three")]),
        at(300),
    );
    schedule.told(Trigger::SettingChanged, every(&["beta"]), at(400));
    schedule.told(
        Trigger::ProjectOpened,
        folders(&[("alpha", "api", "four")]),
        at(500),
    );
    assert_eq!(
        schedule.due(at(600)),
        None,
        "nothing runs beside the run that is out"
    );

    schedule.ran(&Swept::default(), at(1_000));
    let follow_up = schedule
        .due(at(1_000))
        .expect("one follow-up runs after the run");
    assert_eq!(
        follow_up.trigger,
        Trigger::Timer,
        "the first trigger that caused it"
    );
    assert!(
        !follow_up.timer_only(),
        "the four told after it are its causes too"
    );
    assert_eq!(
        follow_up.scope,
        every(&["alpha", "beta"]),
        "the scopes joined: every folder of both workspaces absorbs the folders named"
    );
    assert_eq!(schedule.due(at(1_000)), None, "exactly one follow-up");
    schedule.ran(&Swept::default(), at(2_000));
    assert_eq!(schedule.due(at(2_000)), None, "and none after it");
}
