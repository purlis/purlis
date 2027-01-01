// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-529: a clock jump removes and expires nothing** (design §3.6, C69, D20.3): ten years on and
//! back, held for three runs, a gap of over 30 days, and a truncated `clock.json` followed by a
//! wall time 40 days on. No hidden ref, no Removed line, no mark and no branch folder goes, and
//! once the clock is right again what is truly old still does.

use purlis_core::sweep::{Step, Trigger};

use super::{Bench, DAY, HOUR, MINUTE, START, marked, time};

#[test]
fn a_clock_jump_removes_and_expires_nothing() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    let folder = super::super::cut(&b.f.plane, &b.f.ws, &b.f.repo, "done");
    b.settled();
    let refs = [b.hidden(START - 2 * DAY, 1), b.hidden(START - 20 * DAY, 2)];
    let month = b.removed_line(START - 20 * DAY, 3);
    let ended = super::mark(&b.f.ws, "gone", START - 20 * DAY, 4);
    let records = b.records();
    purlis_core::sweep::Records::step(&records, &ended, marked(&ended)).unwrap();
    purlis_core::sweep::Records::step(
        &records,
        &ended,
        Step::Released {
            ts: time(START - 20 * DAY).to_string(),
            why: "a chat opened in it".to_owned(),
        },
    )
    .unwrap();
    let all_there = |b: &Bench, when: &str| {
        assert!(refs.iter().all(|one| b.has(one)), "{when}: a ref went");
        assert!(month.is_file(), "{when}: the month file went");
        assert!(records.file_of(ended.id).is_file(), "{when}: a mark went");
        assert!(folder.join("README.md").is_file(), "{when}: a folder went");
    };
    let years = 10 * 365 * DAY;

    b.clock.set_wall(b.wall() + years);
    b.run();
    for held in 1..=3 {
        b.run_after(30 * MINUTE);
        all_there(&b, &format!("ten years on, held for {held} runs"));
    }
    b.clock.set_wall(b.wall() - years);
    b.run();
    for held in 1..=3 {
        b.run_after(30 * MINUTE);
        all_there(&b, &format!("and back, run {held}"));
    }

    b.clock.set_wall(b.wall() + 31 * DAY);
    b.run();
    b.run_after(23 * HOUR);
    all_there(&b, "23 hours after a gap of 31 days");
    b.run_after(HOUR);
    all_there(&b, "the first pass after it");
    b.clock.set_wall(b.wall() - 31 * DAY);
    b.run();

    let file = b.state.join("clock.json");
    std::fs::write(&file, "{\"v\":1,\"wa").unwrap();
    b.clock.set_wall(b.wall() + 40 * DAY);
    b.run();
    b.run_after(DAY);
    all_there(&b, "a torn clock.json and 40 days on");
    b.clock.set_wall(b.wall() - 40 * DAY);

    // The clock is right again, and time passes.
    b.run();
    b.run_after(DAY);
    b.run_after(DAY);
    assert!(refs.iter().all(|one| b.has(one)), "24 days old at most");
    b.run_after(15 * DAY);
    b.run_after(DAY);
    assert!(!b.has(&refs[1]), "what is truly old goes");
    assert!(b.has(&refs[0]), "and what is not stays");
}

#[test]
fn broken_jump_a_clock_jump_removes_and_expires_nothing() {
    purlis_core::sweep::broken::now("jump");
    a_clock_jump_removes_and_expires_nothing();
}
