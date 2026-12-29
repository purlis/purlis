// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a computer does to time (#10806): it sleeps, and its clock is now and then wrong. Neither
//! makes a second send in a day, a send that says when purlis was opened, or a list that is lost.

use jiff::{SignedDuration, Timestamp};
use purlis_usage_data::{Carried, FILE, LOOK_EVERY, Outcome, UsageData};

use crate::support::{ANSWERED, Rig, at, days, hours, minutes};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

/// A device whose every random draw is `drawn`, with a yes.
fn said_yes(rig: &Rig, drawn: SignedDuration) -> UsageData {
    let device = drawing(rig, drawn);
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device
}

/// The same device, opened again.
fn drawing(rig: &Rig, drawn: SignedDuration) -> UsageData {
    let mut host = rig.host();
    let bits = u128::try_from(drawn.as_secs()).unwrap();
    host.random = Box::new(move || Ok(bits));
    UsageData::at(rig.dir(), host)
}

/// The days something left on, looking as often as purlis does, from `from` for `length`.
fn days_sent(
    rig: &Rig,
    device: &UsageData,
    from: Timestamp,
    length: SignedDuration,
) -> Vec<String> {
    let mut left = Vec::new();
    let mut now = from;
    while now < from + length {
        if device.send_due(&*rig.recording, now).unwrap().is_some() {
            left.push(now.to_string()[..10].to_owned());
        }
        now += LOOK_EVERY;
    }
    left
}

#[test]
fn a_nap_of_minutes_is_a_sleep_and_what_came_due_in_it_waits_again() {
    let rig = Rig::new();
    let device = said_yes(&rig, minutes(10));
    // Due at 09:10. purlis last looked at 09:00, and wakes at 09:25.
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    let woke = at(DAY_ONE) + minutes(25);
    assert_eq!(device.send_due(&*rig.recording, woke).unwrap(), None);
    assert_eq!(
        device.send_due(&*rig.recording, woke + minutes(9)).unwrap(),
        None
    );
    assert_eq!(
        device
            .send_due(&*rig.recording, woke + minutes(10))
            .unwrap(),
        Some(Outcome::Taken)
    );
}

#[test]
fn a_send_due_in_sleep_waits_again_when_a_fact_is_what_wakes_it() {
    // Whether the fact is new or was told before.
    for told_before in [false, true] {
        let rig = Rig::new();
        let device = said_yes(&rig, minutes(40));
        device.record(ANSWERED, at(DAY_ONE)).unwrap();
        if !told_before {
            rig.forget_what_was_told();
        }
        let woke = at(DAY_ONE) + hours(8);
        assert_eq!(device.record(ANSWERED, woke).unwrap(), !told_before);
        assert_eq!(
            days_sent(&rig, &device, woke, minutes(40)),
            Vec::<String>::new(),
            "it left as purlis woke"
        );
        assert_eq!(
            device
                .send_due(&*rig.recording, woke + minutes(40))
                .unwrap(),
            Some(Outcome::Taken)
        );
    }
}

#[test]
fn the_wait_after_a_sleep_is_under_an_hour_and_the_first_one_under_a_day() {
    // The draw is taken within the hour: 90 minutes is 30.
    let rig = Rig::new();
    said_yes(&rig, minutes(90))
        .record(ANSWERED, at(DAY_ONE))
        .unwrap();
    let opened = at(DAY_ONE) + hours(10);
    let device = drawing(&rig, minutes(90));
    assert_eq!(
        device.send_due(&*rig.recording, opened).unwrap(),
        None,
        "as it opens"
    );
    assert_eq!(rig.run(&device, opened, minutes(30)), 0);
    assert_eq!(rig.run(&device, opened + minutes(30), minutes(1)), 1);

    // And within the day: 30 hours is 6.
    let rig = Rig::new();
    let device = said_yes(&rig, hours(30));
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(6)), 0);
    assert_eq!(rig.run(&device, at(DAY_ONE) + hours(6), minutes(1)), 1);
}

#[test]
fn a_clock_set_back_over_midnight_makes_no_second_send_that_day() {
    let rig = Rig::new();
    let device = said_yes(&rig, SignedDuration::ZERO);
    // No answer, so it still waits.
    rig.recording.answers_next(Carried::NoAnswer);
    device.record(ANSWERED, at("2026-12-28T00:05:00Z")).unwrap();
    assert_eq!(
        device
            .send_due(&*rig.recording, at("2026-12-28T00:05:00Z"))
            .unwrap(),
        Some(Outcome::NoAnswer)
    );
    // The clock was ten minutes fast.
    rig.forget_what_was_told();
    let back = at("2026-12-27T23:55:00Z");
    device.record(ANSWERED, back).unwrap();
    assert_eq!(days_sent(&rig, &device, back, days(3)), ["2026-12-29"]);
}

#[test]
fn a_time_drawn_for_a_day_that_has_had_its_send_is_drawn_again() {
    let rig = Rig::new();
    let device = said_yes(&rig, hours(23));
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    // A clock three days fast sent on the 30th, with no answer.
    rig.recording.answers_next(Carried::NoAnswer);
    let ahead = at("2026-12-30T09:00:00Z");
    assert_eq!(device.send_due(&*rig.recording, ahead).unwrap(), None);
    // As it woke it drew 23 hours, taken within the hour: at once.
    assert_eq!(
        device.send_due(&*rig.recording, ahead).unwrap(),
        Some(Outcome::NoAnswer)
    );
    // Put right, it draws the 28th at 08:00, and is closed until the 29th.
    assert_eq!(device.send_due(&*rig.recording, at(DAY_ONE)).unwrap(), None);
    let opened = at("2026-12-29T09:00:00Z");
    assert_eq!(days_sent(&rig, &device, opened, days(3)), ["2026-12-31"]);
}

#[test]
fn what_a_clock_years_ahead_recorded_never_leaves_and_holds_up_a_day_at_most() {
    let rig = Rig::new();
    let device = said_yes(&rig, hours(5));
    // Recorded, and a send drawn, by a clock years ahead, which replaced the ID too.
    device.record(ANSWERED, at("2036-01-01T00:00:00Z")).unwrap();
    rig.forget_what_was_told();

    // Put right. For a day it could be this clock that is wrong, and nothing is kept by it.
    assert!(!device.record(ANSWERED, at(DAY_ONE)).unwrap());
    assert_eq!(rig.run(&device, at(DAY_ONE), days(1)), 0);

    // Then it waits its own random time as ever, and what was not kept is not taken as told.
    let next = at(DAY_ONE) + days(1);
    assert!(device.record(ANSWERED, next).unwrap());
    assert_eq!(rig.run(&device, next, hours(5)), 0);
    assert_eq!(rig.run(&device, next + hours(5), hours(1)), 1);
    let body = &rig.recording.received()[0].body;
    assert!(body.contains("\"day\":\"2026-12-28\""), "{body}");
    assert!(!body.contains("2036"), "a day to come is no day: {body}");
}

#[test]
fn an_id_made_by_a_clock_years_ahead_is_still_replaced_after_thirteen_months() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at("2036-01-01T00:00:00Z")).unwrap();
    let id = |now: &str| device.standing(at(now)).unwrap().id;
    let first = id(DAY_ONE);
    device.send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    device
        .send_due(&*rig.recording, at("2028-01-26T09:00:00Z"))
        .unwrap();
    assert_eq!(id("2028-01-26T09:00:00Z"), first);
    device
        .send_due(&*rig.recording, at("2028-01-27T09:00:00Z"))
        .unwrap();
    assert_ne!(id("2028-01-27T09:00:00Z"), first);
}

/// A device with one send listed and one previous ID, a little after 13 months.
fn with_a_past(rig: &Rig) -> (UsageData, Timestamp) {
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 1);
    let now = at("2028-01-27T09:00:00Z");
    device.send_due(&*rig.recording, now).unwrap();
    let standing = device.standing(now).unwrap();
    assert_eq!((standing.sent.len(), standing.previous_ids.len()), (1, 1));
    (device, now)
}

#[test]
fn a_clock_years_ahead_for_a_while_loses_neither_the_sent_list_nor_a_previous_id() {
    let rig = Rig::new();
    let (device, now) = with_a_past(&rig);
    let before = device.standing(now).unwrap();
    // It is noticed, and put right, within the day; and it happens twice.
    for ahead in ["2036-01-01T20:00:00Z", "2040-01-01T20:00:00Z"] {
        for later in [0, 1, 23] {
            device
                .send_due(&*rig.recording, at(ahead) + hours(later))
                .unwrap();
        }
        device.send_due(&*rig.recording, now).unwrap();
        let after = device.standing(now).unwrap();
        assert_eq!(after.sent, before.sent);
        assert!(
            before
                .previous_ids
                .iter()
                .all(|id| after.previous_ids.contains(id)),
            "{:?}",
            after.previous_ids
        );
    }
}

#[test]
fn a_send_made_by_a_clock_years_ahead_does_not_empty_the_list_it_joins() {
    let rig = Rig::new();
    let (device, now) = with_a_past(&rig);
    let first = device.standing(now).unwrap().sent.remove(0);
    rig.forget_what_was_told();
    let ahead = at("2036-01-01T00:00:00Z");
    device.record(ANSWERED, ahead).unwrap();
    assert_eq!(rig.run(&device, ahead, hours(1)), 1);
    let sent = device.standing(now).unwrap().sent;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], first);
}

#[test]
fn what_is_really_too_old_is_not_shown_and_is_deleted_a_day_later() {
    let rig = Rig::new();
    let (device, now) = with_a_past(&rig);
    let first = device.standing(now).unwrap().previous_ids[0].to_string();
    let old = now + days(60);
    let standing = device.standing(old).unwrap();
    assert!(standing.sent.is_empty() && standing.previous_ids.is_empty());
    device.send_due(&*rig.recording, old).unwrap();
    device.send_due(&*rig.recording, old + hours(24)).unwrap();
    assert!(!rig.on_disk().contains(&first));
}

#[test]
fn a_clock_years_ahead_takes_only_what_was_really_too_old_already() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let id = device.standing(at(DAY_ONE)).unwrap().id.unwrap();
    // One send that is too old on 27 February 2028, and one that is not for months.
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 1);
    rig.forget_what_was_told();
    let later = at("2027-12-01T09:00:00Z");
    device.record(ANSWERED, later).unwrap();
    assert_eq!(rig.run(&device, later, days(2)), 1);

    let now = at("2028-02-27T09:00:00Z");
    device.send_due(&*rig.recording, now).unwrap();
    // Within the day the first has to have been too old for.
    device
        .send_due(&*rig.recording, at("2036-01-01T00:00:00Z"))
        .unwrap();
    device.send_due(&*rig.recording, now + hours(1)).unwrap();

    let standing = device.standing(now).unwrap();
    assert_eq!(standing.sent.len(), 1);
    assert!(standing.sent[0].at >= later);
    assert!(standing.previous_ids.contains(&id));
}

#[test]
fn a_clock_years_behind_for_a_while_sends_nothing_and_loses_nothing() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(1)), 1);
    rig.forget_what_was_told();
    let next = at(DAY_ONE) + days(1);
    device.record(ANSWERED, next).unwrap();
    let before = device.standing(next).unwrap();
    assert!(before.waiting.is_some());

    assert_eq!(rig.run(&device, at("2001-01-01T00:00:00Z"), hours(2)), 0);

    assert_eq!(device.standing(next).unwrap(), before);
    assert_eq!(rig.run(&device, next, hours(2)), 1);
    assert_eq!(device.standing(next).unwrap().id, before.id);
}

#[test]
fn a_fact_told_minutes_after_a_nap_does_not_hide_the_nap() {
    let rig = Rig::new();
    let device = said_yes(&rig, minutes(10));
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    device.send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    // Asleep from 09:01, due at 09:10, awake at 09:11 with a fact, and the next look is at 09:20.
    device.record(ANSWERED, at(DAY_ONE) + minutes(11)).unwrap();
    let look = at(DAY_ONE) + minutes(20);
    assert_eq!(device.send_due(&*rig.recording, look).unwrap(), None);
    assert_eq!(rig.run(&device, look + minutes(10), minutes(1)), 1);
}

#[test]
fn a_second_fact_does_not_put_off_a_send_that_is_due() {
    let rig = Rig::new();
    let device = said_yes(&rig, minutes(10));
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    device.send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    let due = rig.json(FILE)["send_at"].clone();
    rig.forget_what_was_told();
    // Due at 09:10, and purlis was awake all along: the next look sends both.
    let second = at(DAY_ONE) + minutes(11);
    assert!(device.record(ANSWERED, second).unwrap());
    assert_eq!(rig.json(FILE)["send_at"], due);
    assert!(device.send_due(&*rig.recording, second).unwrap().is_some());
}

#[test]
fn a_nap_shorter_than_two_looks_is_a_sleep_too() {
    let rig = Rig::new();
    let device = said_yes(&rig, minutes(10));
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    device.send_due(&*rig.recording, at(DAY_ONE)).unwrap();
    // Asleep from 09:01 to 09:17, due at 09:10. A chat is answered, and the look is overdue.
    let woke = at(DAY_ONE) + minutes(18);
    device.record(ANSWERED, woke).unwrap();
    assert_eq!(device.send_due(&*rig.recording, woke).unwrap(), None);
}

#[test]
fn a_milestone_reached_under_a_clock_that_is_behind_is_told_the_next_time() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    assert!(!device.record(ANSWERED, at("2001-01-01T00:00:00Z")).unwrap());
    assert!(device.record(ANSWERED, at(DAY_ONE)).unwrap());
}

#[test]
fn what_a_clock_years_ahead_recorded_does_not_leave_with_the_look_that_corrects_the_id() {
    let rig = Rig::new();
    // No wait at all: what is there to send at a look leaves at it.
    let device = said_yes(&rig, minutes(0));
    device.record(ANSWERED, at("2036-01-01T00:00:00Z")).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 0);
}
