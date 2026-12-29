// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A day the person used purlis leaves as one summary once it is over (#10711): whatever restarts,
//! crashes or does to the clock comes between, one day is told once, and never as an exact count.

use jiff::{SignedDuration, Timestamp};
use purlis_usage_data::{
    Agent, Carried, FILE, Fact, Feature, Host, LOCK_FILE, Milestone, Outcome, Sends, Thing,
    UsageData, Used,
};
use serde_json::{Value, json};

use crate::support::{ANSWERED, Rig, at, days, hours, minutes};

const MORNING: &str = "2026-12-29T09:00:00Z";
const MIDNIGHT: &str = "2026-12-30T00:00:00Z";

fn chat(which: u64) -> Fact {
    Fact::Used(Used::Feature(Feature::Chats, Thing(which)))
}

/// A device with a yes given that morning.
fn with_a_yes() -> (Rig, UsageData) {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(MORNING)).unwrap();
    (rig, device)
}

/// The person sends a line to chat `which`.
fn sends_a_line(device: &UsageData, which: u64, now: Timestamp) {
    for fact in [
        Fact::PersonActed,
        Fact::Used(Used::Agent(Agent::ClaudeCode)),
        chat(which),
    ] {
        device.record(fact, now).unwrap();
    }
}

/// Every summary that left or waits, as its day and its chats.
fn told(rig: &Rig, now: Timestamp) -> Vec<(String, String)> {
    let waiting = rig.device().standing(now).unwrap().waiting;
    rig.recording
        .received()
        .into_iter()
        .map(|request| request.body)
        .chain(waiting)
        .flat_map(|body| {
            let body: Value = serde_json::from_str(&body).unwrap();
            body["events"].as_array().unwrap().clone()
        })
        .filter(|event| event["event"] == "daily_summary")
        .map(|event| {
            let of = |field: &str| event[field].as_str().unwrap().to_owned();
            (of("day"), of("chats"))
        })
        .collect()
}

fn days_of(told: &[(String, String)]) -> Vec<&str> {
    told.iter().map(|(day, _)| day.as_str()).collect()
}

fn one(day: &str, chats: &str) -> Vec<(String, String)> {
    vec![(day.to_owned(), chats.to_owned())]
}

#[test]
fn an_active_day_leaves_once_and_only_when_it_is_over() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    assert_eq!(rig.run(&device, at(MORNING), hours(15)), 0);
    assert_eq!(told(&rig, at("2026-12-29T23:59:59Z")), []);

    assert_eq!(rig.run(&device, at(MIDNIGHT), days(5)), 1);
    assert_eq!(told(&rig, at(MIDNIGHT) + days(5)), one("2026-12-29", "1"));
}

#[test]
fn purlis_left_open_with_agents_at_work_and_nobody_there_is_no_active_day() {
    let (rig, device) = with_a_yes();
    for hour in 0..72 {
        let now = at(MORNING) + hours(hour);
        // An agent runs on, and gives tasks of its own.
        device
            .record(Fact::Used(Used::Agent(Agent::Codex)), now)
            .unwrap();
        for feature in [Feature::Tasks, Feature::Browser, Feature::Skills] {
            let thing = Thing(hour.unsigned_abs());
            device
                .record(Fact::Used(Used::Feature(feature, thing)), now)
                .unwrap();
        }
        rig.run(&device, now, hours(1));
    }
    assert_eq!(told(&rig, at(MORNING) + days(3)), []);
}

#[test]
fn what_agents_did_is_in_the_summary_of_a_day_the_person_acted_in() {
    let (rig, device) = with_a_yes();
    for task in 0..3 {
        let task = Used::Feature(Feature::Tasks, Thing(task));
        device.record(Fact::Used(task), at(MORNING)).unwrap();
    }
    device
        .record(Fact::PersonActed, at(MORNING) + hours(8))
        .unwrap();
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    let waits = device.standing(at(MIDNIGHT)).unwrap().waiting.unwrap();
    assert!(waits.contains(r#""tasks":"2-5""#), "{waits}");
}

#[test]
fn midnight_with_purlis_open_ends_one_day_and_begins_the_next() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at("2026-12-29T23:59:59Z"));
    // The next line comes before any look does.
    for which in [1, 2] {
        sends_a_line(&device, which, at(MIDNIGHT));
    }
    let later = at(MIDNIGHT) + days(1);
    device.send_due(&*rig.recording, later).unwrap();
    assert_eq!(
        told(&rig, later),
        [
            ("2026-12-29".to_owned(), "1".to_owned()),
            ("2026-12-30".to_owned(), "2-5".to_owned())
        ]
    );
}

#[test]
fn a_restart_neither_loses_what_was_counted_nor_counts_a_chat_again() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    drop(device);
    for restart in 1..4 {
        // The same chat, put back.
        sends_a_line(&rig.device(), 1, at(MORNING) + hours(restart));
    }
    // And one more restart over midnight.
    rig.run(&rig.device(), at(MIDNIGHT), minutes(1));
    rig.run(&rig.device(), at(MIDNIGHT) + hours(1), days(3));
    assert_eq!(told(&rig, at(MIDNIGHT) + days(4)), one("2026-12-29", "1"));
}

#[test]
fn a_crash_as_the_day_is_written_loses_no_day_and_makes_no_second() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    let before = std::fs::read(rig.dir().join(FILE)).unwrap();

    // Killed before the rename: the file is as it was, with what was being written beside it.
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    let after = std::fs::read(rig.dir().join(FILE)).unwrap();
    std::fs::write(rig.dir().join(FILE), before).unwrap();
    std::fs::write(rig.dir().join(".unfinished-abc"), &after[..after.len() / 2]).unwrap();
    rig.device()
        .send_due(&*rig.recording, at(MIDNIGHT) + minutes(5))
        .unwrap();
    assert_eq!(told(&rig, at(MIDNIGHT)), one("2026-12-29", "1"));

    // Killed after it: the day is taken.
    std::fs::write(rig.dir().join(FILE), after).unwrap();
    rig.run(&rig.device(), at(MIDNIGHT) + minutes(10), days(3));
    assert_eq!(told(&rig, at(MIDNIGHT) + days(4)), one("2026-12-29", "1"));
}

#[test]
fn a_change_of_time_zone_in_either_direction_loses_no_day_and_counts_none_twice() {
    // The wall clock of someone who flies: each moment as their computer shows it. West over the
    // date line the local date is had twice, and east over it one is skipped.
    for flight in [
        // Auckland to Honolulu: the 30th, then the 29th again.
        ["2026-12-30T08:00:00+13:00", "2026-12-29T20:00:00-10:00"],
        // Honolulu to Auckland: the 29th, then the 31st.
        ["2026-12-29T13:00:00-10:00", "2026-12-31T09:00:00+13:00"],
    ] {
        let rig = Rig::new();
        let device = rig.device();
        let [left, landed] = flight.map(at);
        device.say_yes(&[], left).unwrap();
        sends_a_line(&device, 1, left);
        sends_a_line(&device, 2, landed);
        device.send_due(&*rig.recording, landed + days(1)).unwrap();
        let told = told(&rig, landed + days(1));
        // One summary for each UTC day there was a use in, whatever the wall said.
        let mut utc = flight.map(|moment| at(moment).to_string()[..10].to_owned());
        utc.sort();
        assert_eq!(days_of(&told), utc, "{flight:?}");
    }
}

#[test]
fn a_clock_moved_back_over_midnight_tells_neither_day_twice() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    // Fast by ten minutes: a line on the 30th, and then it is the 29th again.
    sends_a_line(&device, 1, at("2026-12-30T00:05:00Z"));
    sends_a_line(&device, 2, at("2026-12-29T23:55:00Z"));
    rig.run(&device, at("2026-12-29T23:55:00Z"), minutes(10));
    // And the 30th goes on being counted.
    sends_a_line(&device, 3, at("2026-12-30T10:00:00Z"));
    rig.run(&device, at("2026-12-30T10:00:00Z"), days(4));
    assert_eq!(
        told(&rig, at(MORNING) + days(5)),
        [
            // Without the line that came once the 29th was over: a count that is missing.
            ("2026-12-29".to_owned(), "1".to_owned()),
            ("2026-12-30".to_owned(), "2-5".to_owned())
        ]
    );
}

#[test]
fn a_clock_that_was_days_ahead_for_a_while_stops_the_counting_for_no_longer_than_two_days() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    sends_a_line(&device, 1, at(MORNING) + days(300));
    // Put right. The 29th is lost: by the wrong clock its summary had waited far too long.
    let mut now = at(MORNING) + hours(1);
    while now < at(MORNING) + days(5) {
        sends_a_line(&device, 1, now);
        device.send_due(&*rig.recording, now).unwrap();
        now += minutes(10);
    }
    let told = told(&rig, now);
    let days = days_of(&told);
    assert!(
        !days.iter().any(|day| day.starts_with("2027-10")),
        "{days:?}"
    );
    assert_eq!(
        days,
        ["2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02"]
    );
}

#[test]
fn a_day_counts_different_things_and_stops_at_six() {
    for (chats, range) in [(1, "1"), (2, "2-5"), (5, "2-5"), (6, "6+"), (500, "6+")] {
        let (rig, device) = with_a_yes();
        for which in 0..chats {
            // Each more than once.
            sends_a_line(&device, which, at(MORNING));
            sends_a_line(&device, which, at(MORNING) + hours(1));
        }
        let kept = rig.json(FILE);
        let held = kept["counting"]["features"]["chats"].as_array().unwrap();
        assert!(held.len() <= 6, "the device keeps an exact count");
        rig.run(&device, at(MIDNIGHT), days(2));
        assert_eq!(told(&rig, at(MIDNIGHT) + days(2)), one("2026-12-29", range));
    }
}

#[test]
fn the_counts_go_from_the_device_as_their_day_is_over() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 987_654_321, at(MORNING));
    assert!(rig.on_disk().contains("987654321"));
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    assert!(!rig.on_disk().contains("987654321"));
    assert_eq!(rig.json(FILE)["counting"], Value::Null);
}

#[test]
fn a_day_that_is_seven_days_old_when_purlis_opens_again_is_dropped_with_its_counts() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    for (opened, waits) in [(days(6), 1), (days(7), 0)] {
        let copy = Rig::new();
        std::fs::copy(rig.dir().join(FILE), copy.dir().join(FILE)).unwrap();
        let now = at(MORNING) + opened;
        copy.device().send_due(&*copy.recording, now).unwrap();
        assert_eq!(told(&copy, now).len(), waits);
        assert_eq!(copy.json(FILE)["counting"], Value::Null);
    }
}

#[test]
fn a_day_that_can_no_longer_leave_is_dropped_under_do_not_track_too() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    let quiet = UsageData::at(
        rig.dir(),
        Host {
            do_not_track: true,
            ..rig.host()
        },
    );
    let now = at(MORNING) + days(1);
    sends_a_line(&quiet, 2, now);
    quiet.send_due(&*rig.recording, now).unwrap();
    assert_eq!(rig.json(FILE)["counting"]["day"], "2026-12-29");
    quiet
        .send_due(&*rig.recording, at(MORNING) + days(7))
        .unwrap();
    assert_eq!(rig.json(FILE)["counting"], Value::Null);
    assert_eq!(rig.recording.received().len(), 0);
}

#[test]
fn nothing_is_counted_before_a_yes_and_a_no_deletes_what_was() {
    let rig = Rig::new();
    let device = rig.device();
    sends_a_line(&device, 1, at(MORNING));
    assert!(!rig.dir().join(FILE).exists() && !rig.dir().join(LOCK_FILE).exists());

    device.say_yes(&[], at(MORNING)).unwrap();
    sends_a_line(&device, 987_654_321, at(MORNING));
    device.say_no(at(MORNING)).unwrap();
    assert!(!rig.on_disk().contains("987654321"));
    sends_a_line(&device, 2, at(MORNING));
    assert_eq!(rig.json(FILE)["counting"], Value::Null);

    // A new yes that day counts from then on.
    device.say_yes(&[], at(MORNING) + hours(1)).unwrap();
    assert_eq!(device.standing(at(MORNING)).unwrap().sends, Sends::Yes);
    sends_a_line(&device, 3, at(MORNING) + hours(2));
    rig.run(&device, at(MIDNIGHT), days(2));
    assert_eq!(told(&rig, at(MIDNIGHT) + days(2)), one("2026-12-29", "1"));
}

#[test]
fn a_day_that_was_told_is_not_told_again_after_a_no_and_a_new_yes() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    device.say_no(at(MIDNIGHT)).unwrap();
    // The clock is put back into the day that was told.
    let back = at("2026-12-29T23:50:00Z");
    device.say_yes(&[], back).unwrap();
    sends_a_line(&device, 1, back);
    rig.run(&device, back, days(2));
    assert_eq!(told(&rig, back + days(2)), []);
}

#[test]
fn a_summary_no_answer_came_for_is_tried_again_with_the_same_event_id() {
    let (rig, device) = with_a_yes();
    rig.recording.answers_next(Carried::NoAnswer);
    sends_a_line(&device, 1, at(MORNING));
    assert_eq!(rig.run(&device, at(MIDNIGHT), days(3)), 2);
    let sent = rig.recording.received();
    assert_eq!(sent[0].body, sent[1].body);
}

#[test]
fn a_summary_and_a_milestone_leave_in_the_one_send_of_a_day() {
    let (rig, device) = with_a_yes();
    device.record(ANSWERED, at(MORNING)).unwrap();
    for day in 0..6 {
        sends_a_line(&device, 1, at(MORNING) + days(day));
        rig.run(&device, at(MORNING) + days(day), days(1));
    }
    let sent = device.standing(at(MORNING) + days(6)).unwrap().sent;
    let mut on: Vec<String> = sent
        .iter()
        .map(|one| one.at.to_string()[..10].to_owned())
        .collect();
    let sends = on.len();
    on.dedup();
    assert_eq!(on.len(), sends, "two sends in a day");
}

#[test]
fn a_day_ending_does_not_make_a_send_leave_at_midnight() {
    // It waits its random time like any event: a draw of six hours.
    let rig = Rig::new();
    let mut host = rig.host();
    let six_hours = u128::try_from(SignedDuration::from_hours(6).as_secs()).unwrap();
    host.random = Box::new(move || Ok(six_hours));
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(MORNING)).unwrap();
    sends_a_line(&device, 1, at(MORNING));
    assert_eq!(rig.run(&device, at(MORNING), hours(20)), 0);
    assert_eq!(rig.run(&device, at("2026-12-30T05:00:00Z"), hours(2)), 1);
}

#[test]
fn what_a_newer_build_counts_is_kept_and_leaves_the_yes_standing() {
    let (rig, device) = with_a_yes();
    sends_a_line(&device, 1, at(MORNING));
    rig.edit(FILE, |kept| {
        kept["counting"]["features"]["a_feature_to_come"] = json!([1]);
    });
    let counting = rig.json(FILE)["counting"].clone();
    let device = rig.device();
    assert_eq!(device.standing(at(MORNING)).unwrap().sends, Sends::Yes);
    sends_a_line(&device, 2, at(MORNING));
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    // It would lose some of it, so the newer build tells it.
    assert_eq!(rig.json(FILE)["counting"], counting);
    // And no longer than an event waits.
    device
        .send_due(&*rig.recording, at(MORNING) + days(7))
        .unwrap();
    assert_eq!(rig.json(FILE)["counting"], Value::Null);
}

#[test]
fn a_new_id_takes_nothing_that_was_counted_under_the_one_before() {
    let (rig, device) = with_a_yes();
    rig.edit(FILE, |kept| kept["id"]["made"] = json!("2025-11-30"));
    sends_a_line(&device, 1, at(MORNING));
    // Thirteen months to the day.
    sends_a_line(&device, 2, at("2026-12-30T10:00:00Z"));
    rig.run(&device, at("2026-12-30T10:00:00Z"), days(3));
    assert_eq!(told(&rig, at(MORNING) + days(4)), one("2026-12-30", "1"));
}

#[test]
fn counting_changes_neither_when_a_waiting_send_leaves_nor_what_is_told_once() {
    let (rig, device) = with_a_yes();
    device.record(ANSWERED, at(MORNING)).unwrap();
    let due = rig.json(FILE)["send_at"].clone();
    sends_a_line(&device, 1, at(MORNING) + minutes(5));
    let kept = rig.json(FILE);
    assert_eq!(kept["send_at"], due);
    assert_eq!(kept["once"], json!(["first_chat_answered"]));
    let shown = device.standing(at(MORNING)).unwrap();
    assert!(!shown.waiting.unwrap().contains("daily_summary"));
    assert_eq!(
        device
            .record(
                Fact::milestone(Milestone::FirstChatAnswered),
                at(MORNING) + minutes(6)
            )
            .unwrap(),
        false
    );
    assert_ne!(
        device
            .send_due(&*rig.recording, at(MORNING) + minutes(7))
            .unwrap(),
        Some(Outcome::Refused)
    );
}
