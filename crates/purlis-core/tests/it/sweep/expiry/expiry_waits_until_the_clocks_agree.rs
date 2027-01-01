// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-167: expiry waits until the clocks agree** (design §3.6, D20.3, D25.2): hidden refs and
//! Removed files go only once two runs 30 minutes apart by the monotonic clock agree with the wall
//! clock, never on a launch's first run, and 24 observed hours after a wall gap of over 30 days,
//! which a `clock.json` that is missing or cannot be read counts as. What goes was already older
//! than 29 days at the daily pass before, so a clock that is wrong for a day takes nothing.

use purlis_core::sweep::Trigger;

use super::{Bench, DAY, HOUR, MINUTE, START};

#[test]
fn expiry_waits_until_the_clocks_agree() {
    purlis_core::unsteered!();
    for trigger in [Trigger::Timer, Trigger::ProjectOpened] {
        let mut b = Bench::new(trigger);
        let old = b.hidden(START - 31 * DAY, 1);
        // September ended 54 days before.
        let month = b.removed_line(START - 70 * DAY, 2);
        let kept = |b: &Bench, when: &str| {
            assert!(b.has(&old) && month.is_file(), "{trigger:?}: {when}");
        };
        b.run();
        kept(&b, "a launch's first run");
        b.run_after(30 * MINUTE);
        kept(&b, "with no clock.json, not before 24 observed hours");
        b.run_after(DAY);
        kept(&b, "the first daily pass only notes its time");
        b.run_after(DAY);
        assert!(!b.has(&old), "{trigger:?}: the ref goes at the next");
        assert!(!month.exists(), "{trigger:?}: and the month file");
    }
}

#[test]
fn a_launch_s_first_run_expires_nothing() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let old = b.hidden(START - 35 * DAY, 1);
    b.clock.advance(DAY);
    b.launched_again();
    b.run();
    assert!(b.has(&old), "the first run");
    b.run_after(29 * MINUTE);
    assert!(b.has(&old), "29 minutes after it");
    b.run_after(MINUTE);
    assert!(!b.has(&old), "30 minutes after it");
}

#[test]
fn clocks_that_disagree_expire_nothing() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let old = b.hidden(START - 35 * DAY, 1);
    b.clock.set_wall(b.wall() + DAY);
    b.run();
    assert!(b.has(&old), "the wall clock went a day on alone");
    b.run_after(59 * MINUTE);
    assert!(b.has(&old), "59 minutes steady");
    b.run_after(MINUTE);
    assert!(!b.has(&old), "an hour steady");
}

#[test]
fn a_gap_of_over_thirty_days_waits_twenty_four_observed_hours() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let old = b.hidden(START - 35 * DAY, 1);
    let young = b.hidden(START - 5 * DAY, 2);
    b.clock.set_wall(b.wall() + 40 * DAY);
    b.run();
    b.run_after(23 * HOUR);
    assert!(b.has(&old), "23 observed hours");
    b.run_after(HOUR);
    assert!(!b.has(&old), "24 observed hours");
    assert!(
        b.has(&young),
        "5 days old at the pass before the clock went on, whatever it says now"
    );
}

#[test]
fn a_clock_file_that_is_gone_or_torn_counts_as_such_a_gap() {
    purlis_core::unsteered!();
    for torn in [false, true] {
        let mut b = Bench::new(Trigger::ProjectOpened);
        b.settled();
        let old = b.hidden(START - 35 * DAY, 1);
        let young = b.hidden(START - 5 * DAY, 2);
        let file = b.state.join("clock.json");
        if torn {
            let whole = std::fs::read(&file).expect("every run writes it");
            std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
        } else {
            std::fs::remove_file(&file).expect("every run writes it");
        }
        b.clock.set_wall(b.wall() + 40 * DAY);
        b.run();
        b.run_after(23 * HOUR);
        b.run_after(HOUR);
        assert!(b.has(&old) && b.has(&young), "torn: {torn}: 24 hours");
        // The clock is put right: the time the wrong one noted is never read.
        b.clock.set_wall(b.wall() - 40 * DAY);
        b.run();
        b.run_after(DAY);
        b.run_after(DAY);
        assert!(!b.has(&old), "torn: {torn}: it expires in the end");
        assert!(b.has(&young), "torn: {torn}: and the young one stays");
    }
}

#[test]
fn what_was_twenty_nine_days_old_at_the_pass_before_is_kept() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let pass = b.wall();
    let under = b.hidden(pass - 29 * DAY + HOUR, 1);
    let over = b.hidden(pass - 29 * DAY - HOUR, 2);
    b.run_after(12 * HOUR);
    assert!(b.has(&over), "once a day: not after twelve hours");
    b.run_after(15 * HOUR);
    assert!(!b.has(&over), "older than 29 days at the pass before");
    assert!(
        b.has(&under),
        "30 days old by now, and not yet 29 at the pass before"
    );
}

#[test]
fn broken_first_expiry_waits_until_the_clocks_agree() {
    purlis_core::sweep::broken::now("first");
    expiry_waits_until_the_clocks_agree();
}

#[test]
fn broken_launch_a_launch_s_first_run_expires_nothing() {
    purlis_core::sweep::broken::now("launch");
    a_launch_s_first_run_expires_nothing();
}

#[test]
fn broken_agree_clocks_that_disagree_expire_nothing() {
    purlis_core::sweep::broken::now("agree");
    clocks_that_disagree_expire_nothing();
}

#[test]
fn broken_gap_a_gap_of_over_thirty_days_waits_twenty_four_observed_hours() {
    purlis_core::sweep::broken::now("gap");
    a_gap_of_over_thirty_days_waits_twenty_four_observed_hours();
}

#[test]
fn broken_torn_a_clock_file_that_is_gone_or_torn_counts_as_such_a_gap() {
    purlis_core::sweep::broken::now("torn");
    a_clock_file_that_is_gone_or_torn_counts_as_such_a_gap();
}

#[test]
fn broken_now_what_was_twenty_nine_days_old_at_the_pass_before_is_kept() {
    purlis_core::sweep::broken::now("now");
    what_was_twenty_nine_days_old_at_the_pass_before_is_kept();
}
