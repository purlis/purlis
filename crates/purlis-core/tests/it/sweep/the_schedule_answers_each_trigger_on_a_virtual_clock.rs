// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The schedule is a pure machine** (R-079, design §3.3, §13): on T1's `VirtualClock`, in
//! milliseconds, `next_due` and `due` answer each of V2.1's trigger rows with no thread and no
//! sleep. It reads no clock but the `now` it is given: the clock's monotonic reading starts
//! far from the wall's, so a schedule that read either real clock would answer a time this
//! clock never reached.

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::{Freshness, Limits, Schedule, Swept, Timestamp, Trigger};

use super::{at, every, folders};

/// Thirty minutes, the timer's period, written out: no expected value comes from `Limits`.
const THIRTY_MINUTES_MS: u64 = 30 * 60 * 1_000;

#[test]
fn the_schedule_answers_each_trigger_on_a_virtual_clock() {
    let clock = VirtualClock::new(1_764_000_000_000, 7_000);
    let t0 = Timestamp::read(&clock);
    assert_eq!(
        t0,
        at(7_000),
        "a timestamp is the clock's monotonic reading"
    );
    let mut schedule = Schedule::new(Limits::default(), vec!["alpha".to_owned()], t0);

    // Nothing told: only the timer is due, thirty minutes on.
    assert_eq!(schedule.next_due(t0), Some(at(7_000 + THIRTY_MINUTES_MS)));
    assert_eq!(schedule.due(t0), None, "nothing is due at once");

    // The project opens: due at once, every folder, cache only.
    schedule.told(Trigger::ProjectOpened, every(&["alpha"]), t0);
    assert_eq!(
        schedule.next_due(t0),
        Some(t0),
        "the open trigger is due now"
    );
    let open = schedule.due(t0).expect("the open sweep is due at once");
    assert_eq!(
        (open.trigger, open.scope, open.forge),
        (
            Trigger::ProjectOpened,
            every(&["alpha"]),
            Freshness::CacheOnly
        )
    );
    assert_eq!(
        schedule.next_due(t0),
        None,
        "nothing is due while a run is out"
    );
    assert_eq!(schedule.due(t0), None, "one run at a time");

    // Who is open is now known, told while the open run is out: once, at once, cache only.
    let t1 = at(9_000);
    schedule.told(Trigger::ProjectOpened, every(&["alpha"]), t1);
    let t2 = at(10_000);
    schedule.ran(&Swept::default(), t2);
    assert_eq!(
        schedule.next_due(t2),
        Some(t2),
        "its follow-up is due when the run ends"
    );
    let known = schedule.due(t2).expect("who is open is known: due at once");
    assert_eq!(
        (known.trigger, known.scope, known.forge),
        (
            Trigger::ProjectOpened,
            every(&["alpha"]),
            Freshness::CacheOnly
        )
    );

    // The run ends at t3. With no trigger, the timer is next, thirty minutes after it.
    let t3 = at(12_000);
    schedule.ran(&Swept::default(), t3);
    assert_eq!(
        schedule.next_due(t3),
        Some(at(12_000 + THIRTY_MINUTES_MS)),
        "after a run with no trigger the timer is due thirty minutes on"
    );

    // The startup resolution lands for two folders: due at once, those folders, cache only.
    let answered = folders(&[("alpha", "api", "one"), ("alpha", "api", "two")]);
    let t4 = at(20_000);
    schedule.told(Trigger::ProjectOpened, answered.clone(), t4);
    assert_eq!(schedule.next_due(t4), Some(t4));
    let resolved = schedule
        .due(t4)
        .expect("the startup resolution sweeps at once");
    assert_eq!(
        (resolved.trigger, resolved.scope, resolved.forge),
        (Trigger::ProjectOpened, answered, Freshness::CacheOnly)
    );
    schedule.ran(&Swept::default(), at(21_000));
    // A targeted run does not put the timer off: it read only its folders.
    assert_eq!(
        schedule.next_due(at(21_000)),
        Some(at(12_000 + THIRTY_MINUTES_MS))
    );

    // The timer: nothing a millisecond before it, every folder at it, cache only while hidden.
    let before = at(12_000 + THIRTY_MINUTES_MS - 1);
    assert_eq!(
        schedule.due(before),
        None,
        "the timer is not due a millisecond early"
    );
    let tick = at(12_000 + THIRTY_MINUTES_MS);
    let timer = schedule.due(tick).expect("the timer is due at its time");
    assert_eq!(
        (timer.trigger, timer.scope, timer.forge),
        (Trigger::Timer, every(&["alpha"]), Freshness::CacheOnly)
    );
}
