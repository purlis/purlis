// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! When a send leaves: once a day at most, after a random delay, for a week at most.

use jiff::{SignedDuration, Timestamp};
use purlis_usage_data::{Carried, LOOK_EVERY, Outcome, SENT_FILE, UsageData};

use crate::support::{ANSWERED, Rig, at, days, hours};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

/// A device whose every random draw is `bits`, with a yes and a fact waiting.
fn waiting(rig: &Rig, bits: u128) -> UsageData {
    let mut host = rig.host();
    host.random = Box::new(move || Ok(bits));
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    device
}

/// How long after [`DAY_ONE`] something left.
fn left_after(rig: &Rig, device: &UsageData) -> SignedDuration {
    let mut now = at(DAY_ONE);
    while device.send_due(&*rig.recording, now).unwrap().is_none() {
        now += LOOK_EVERY;
        assert!(now < at(DAY_ONE) + days(8), "it never left");
    }
    now.duration_since(at(DAY_ONE))
}

#[test]
fn it_waits_a_random_delay_of_at_most_a_day() {
    for (drawn_secs, left) in [(0, hours(0)), (5 * 3600, hours(5)), (23 * 3600, hours(23))] {
        let rig = Rig::new();
        let device = waiting(&rig, drawn_secs);
        assert_eq!(left_after(&rig, &device), left);
    }
}

#[test]
fn a_day_has_one_send_at_most_whatever_came_of_it() {
    for answer in [
        Carried::Answered(200),
        Carried::Answered(400),
        Carried::NoAnswer,
    ] {
        let rig = Rig::new();
        let device = waiting(&rig, 0);
        rig.recording.answers_next(answer);
        assert_eq!(rig.run(&device, at(DAY_ONE), hours(14)), 1, "{answer:?}");
        // Nor does more to send, nor a no and a yes between them.
        for no_between in [false, true] {
            let now = at(DAY_ONE) + hours(1);
            if no_between {
                device.say_no(now).unwrap();
                device.say_yes(&[], now).unwrap();
            }
            rig.forget_what_was_told();
            assert!(device.record(ANSWERED, now).unwrap());
            assert_eq!(rig.run(&device, now, hours(13)), 0, "{answer:?}");
        }
        assert_eq!(rig.run(&device, at(DAY_ONE) + hours(15), hours(1)), 1);
    }
}

#[test]
fn no_answer_is_sent_again_another_day_with_the_same_bytes() {
    let rig = Rig::new();
    let device = waiting(&rig, 0);
    rig.recording.answers_next(Carried::NoAnswer);
    rig.recording.answers_next(Carried::NoAnswer);

    assert_eq!(rig.run(&device, at(DAY_ONE), days(5)), 3);

    let sent = rig.recording.received();
    assert_eq!(sent[0], sent[1]);
    assert_eq!(sent[1], sent[2]);
    let outcomes: Vec<Outcome> = device
        .standing(at(DAY_ONE) + days(5))
        .unwrap()
        .sent
        .iter()
        .map(|one| one.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [Outcome::NoAnswer, Outcome::NoAnswer, Outcome::Taken]
    );
}

#[test]
fn a_refusal_is_not_sent_again() {
    for status in [301, 400, 401, 429, 500, 503] {
        let rig = Rig::new();
        let device = waiting(&rig, 0);
        rig.recording.answers_next(Carried::Answered(status));
        assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 1, "{status}");
        let standing = device.standing(at(DAY_ONE) + days(3)).unwrap();
        assert_eq!(standing.sent[0].outcome, Outcome::Refused);
    }
}

#[test]
fn what_has_waited_seven_days_is_dropped_unsent() {
    let rig = Rig::new();
    let device = waiting(&rig, 0);
    // The device was off until then.
    let still = at("2027-01-02T23:00:00Z");
    assert!(device.standing(still).unwrap().waiting.is_some());
    let seven_days_on = at("2027-01-03T00:00:00Z");
    assert_eq!(device.standing(seven_days_on).unwrap().waiting, None);
    assert_eq!(rig.run(&device, seven_days_on, days(8)), 0);
}

#[test]
fn it_is_dropped_from_the_disk_while_do_not_track_pauses_a_yes() {
    let rig = Rig::new();
    drop(waiting(&rig, 0));
    let mut host = rig.host();
    host.do_not_track = true;
    let paused = UsageData::at(rig.dir(), host);
    assert!(rig.on_disk().contains("event_id"));
    rig.run(&paused, at("2027-01-03T00:00:00Z"), hours(1));
    assert!(!rig.on_disk().contains("event_id"));
    assert!(rig.recording.received().is_empty());
}

#[test]
fn a_send_that_came_due_while_purlis_was_closed_does_not_say_when_it_opened() {
    let rig = Rig::new();
    let device = waiting(&rig, 40 * 60);
    let opened = at(DAY_ONE) + hours(30);
    assert_eq!(device.send_due(&*rig.recording, opened).unwrap(), None);
    // It waits a random time again, of at most an hour.
    assert_eq!(rig.run(&device, opened, SignedDuration::from_mins(40)), 0);
    let due = opened + SignedDuration::from_mins(40);
    assert_eq!(
        device.send_due(&*rig.recording, due).unwrap(),
        Some(Outcome::Taken)
    );
}

#[test]
fn a_send_that_came_due_minutes_before_purlis_opened_does_not_leave_as_it_opens() {
    let rig = Rig::new();
    drop(waiting(&rig, 40 * 60));
    // Opened again half an hour after the send came due.
    let mut host = rig.host();
    host.random = Box::new(|| Ok(40 * 60));
    let opened_again = UsageData::at(rig.dir(), host);
    let opened = at(DAY_ONE) + SignedDuration::from_mins(70);
    assert_eq!(
        rig.run(&opened_again, opened, SignedDuration::from_mins(40)),
        0
    );
    assert_eq!(rig.run(&opened_again, opened, hours(1)), 1);
}

/// A phone's purlis is open for a minute at a time, so a second wait would keep nearly every send
/// from leaving. The first one, drawn as the event is made, stands.
#[test]
fn a_phone_sends_what_came_due_as_it_is_next_opened() {
    let rig = Rig::new();
    let mut host = rig.phone();
    host.random = Box::new(|| Ok(40 * 60));
    let phone = UsageData::at(rig.dir(), host);
    phone.say_yes(&[], at(DAY_ONE)).unwrap();
    phone.record(ANSWERED, at(DAY_ONE)).unwrap();

    let look = |now| phone.send_due(&*rig.recording, now).unwrap();
    assert_eq!(look(at(DAY_ONE) + SignedDuration::from_mins(39)), None);
    let opened = at(DAY_ONE) + hours(5);
    assert_eq!(look(opened), Some(Outcome::Taken));

    // And no second one that day, however often it is opened.
    rig.forget_what_was_told();
    assert!(phone.record(ANSWERED, opened).unwrap());
    assert_eq!(look(opened + hours(9)), None);
}

#[test]
fn a_send_purlis_died_in_the_middle_of_is_listed_and_is_that_days_send() {
    struct Dies;
    impl purlis_usage_data::Carrier for Dies {
        fn carry(&self, _: &purlis_usage_data::Request) -> Carried {
            panic!("purlis died")
        }
    }
    let rig = Rig::new();
    let device = waiting(&rig, 0);
    let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        device.send_due(&Dies, at(DAY_ONE))
    }));
    assert!(died.is_err());

    let sent = device.standing(at(DAY_ONE)).unwrap().sent;
    assert_eq!(sent.len(), 1, "what may have left is listed");
    assert_eq!(sent[0].outcome, Outcome::NoAnswer);
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(14)), 0);
    assert_eq!(rig.run(&device, at(DAY_ONE) + hours(14), days(2)), 1);
    assert_eq!(rig.recording.received()[0].body, sent[0].bytes);
}

#[test]
fn a_no_given_while_a_send_is_under_way_leaves_nothing_of_it() {
    struct SaysNo<'a>(&'a UsageData, Timestamp, Carried);
    impl purlis_usage_data::Carrier for SaysNo<'_> {
        fn carry(&self, _: &purlis_usage_data::Request) -> Carried {
            // Nothing is held while it is carried, or this would never return.
            self.0.say_no(self.1).unwrap();
            self.2
        }
    }
    for answer in [Carried::NoAnswer, Carried::Answered(200)] {
        let rig = Rig::new();
        let device = waiting(&rig, 0);
        device
            .send_due(&SaysNo(&device, at(DAY_ONE), answer), at(DAY_ONE))
            .unwrap();
        let standing = device.standing(at(DAY_ONE)).unwrap();
        assert_eq!((standing.waiting, standing.id), (None, None));
        assert!(!rig.dir().join(SENT_FILE).exists(), "{answer:?}");
    }
}

#[test]
fn a_send_its_carrier_refuses_to_make_is_not_listed_and_waits_for_another_day() {
    let rig = Rig::new();
    let device = waiting(&rig, 0);
    rig.recording.answers_next(Carried::NotSent);
    assert_eq!(device.send_due(&*rig.recording, at(DAY_ONE)).unwrap(), None);
    let standing = device.standing(at(DAY_ONE)).unwrap();
    assert!(standing.sent.is_empty(), "nothing left");
    assert!(standing.waiting.is_some());
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(14)), 0);
    assert_eq!(rig.run(&device, at(DAY_ONE) + hours(14), days(2)), 1);
}
