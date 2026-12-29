// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The list is closed: every field that can leave is on ADR 0083's, and the bytes of every fact
//! are recorded.

use std::collections::BTreeSet;
use std::sync::Mutex;

use purlis_usage_data::{Fact, Milestone, UsageData, Version};
use serde_json::Value;

use crate::support::{Rig, at};

/// **Every field that may leave** (ADR 0083, amended 2026-12-27). Another is a change to that
/// record first.
const APPROVED: &[&str] = &[
    // Which event, and the fields of its own.
    "event",
    "milestone",
    // What every event says.
    "event_id",
    "day",
    "id",
    "format",
    "version",
    "channel",
    "os",
    "os_version",
    "device",
];

const RECORDED: &str = include_str!("../fixtures/bodies.jsonl");

const NOW: &str = "2026-12-27T10:15:00Z";

/// The body each fact makes, on a device of its own.
fn bodies() -> Vec<String> {
    Fact::ALL
        .iter()
        .map(|fact| {
            let rig = Rig::new();
            let device: UsageData = rig.device();
            device.say_yes(&[], at(NOW)).unwrap();
            assert!(device.record(*fact, at(NOW)).unwrap());
            device.standing(at(NOW)).unwrap().waiting.unwrap()
        })
        .collect()
}

/// Where each fact is in [`Fact::ALL`]. A new one does not compile here until it has a place, and
/// then has no recorded bytes until it is in the list too.
const fn place(fact: Fact) -> usize {
    match fact {
        Fact::Milestone {
            milestone: Milestone::FirstChatAnswered,
        } => 0,
    }
}

#[test]
fn the_list_of_facts_holds_every_one() {
    const LAST: usize = place(Fact::milestone(Milestone::FirstChatAnswered));
    assert_eq!(Fact::ALL.len(), LAST + 1);
    for (at, fact) in Fact::ALL.iter().enumerate() {
        assert_eq!(place(*fact), at);
    }
}

#[test]
fn every_facts_bytes_are_the_recorded_ones() {
    assert_eq!(bodies(), RECORDED.lines().collect::<Vec<_>>());
}

#[test]
fn every_field_that_can_leave_is_on_the_approved_list() {
    let mut seen = BTreeSet::new();
    for body in bodies() {
        let body: Value = serde_json::from_str(&body).unwrap();
        for event in body["events"].as_array().unwrap() {
            for (field, value) in event.as_object().unwrap() {
                assert!(
                    APPROVED.contains(&field.as_str()),
                    "{field} is not a field ADR 0083 lets leave"
                );
                assert!(!value.is_object() && !value.is_array(), "{field} is nested");
                seen.insert(field.clone());
            }
        }
    }
    let approved: BTreeSet<String> = APPROVED.iter().map(|&f| f.to_owned()).collect();
    assert_eq!(seen, approved, "the list names a field nothing says");
}

/// The event a device sends that draws `id` for its ID and `event` for the event, at `now`.
fn event(id: u128, event: u128, now: &str, version: &str) -> Value {
    let draws = Mutex::new(vec![0, event, id]);
    let rig = Rig::new();
    let mut host = rig.host();
    host.random = Box::new(move || Ok(draws.lock().unwrap().pop().expect("a draw")));
    host.build.as_mut().unwrap().about.version = version.parse().unwrap();
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(now)).unwrap();
    assert!(device.record(Fact::ALL[0], at(now)).unwrap());
    let body: Value =
        serde_json::from_str(&device.standing(at(now)).unwrap().waiting.unwrap()).unwrap();
    body["events"][0].clone()
}

#[test]
fn an_event_id_is_a_random_draw_of_its_own_and_comes_from_nothing_else() {
    let one = event(1, 2, NOW, "0.5.2");
    // Another device, day and version, and the same draw for the event.
    let elsewhere = event(9, 2, "2027-02-03T04:05:06Z", "0.6.0");
    assert_eq!(one["event_id"], elsewhere["event_id"]);
    assert_ne!(one["id"], elsewhere["id"]);
    // The same device, moment and version, and another draw.
    let again = event(1, 3, NOW, "0.5.2");
    assert_eq!(one["id"], again["id"]);
    assert_ne!(one["event_id"], again["event_id"]);
}

#[test]
fn a_day_leaves_and_no_time_does() {
    for body in bodies() {
        assert!(body.contains("\"day\":\"2026-12-27\""), "{body}");
        assert!(!body.contains("10:15"), "{body}");
    }
}

#[test]
fn a_version_is_numbers_and_takes_no_other_text() {
    for version in ["0.5.2", "1.0.0", "0.5.2-dev.4711"] {
        assert_eq!(version.parse::<Version>().unwrap().to_string(), version);
    }
    for other in [
        "",
        "0.5",
        "0.5.2.1",
        "0.5.2-dev",
        "0.5.2-dev.",
        "0.5.2-/home/someone",
        "0.5.2-dev.1 someone",
        "v0.5.2",
        "0.5.x",
    ] {
        assert!(other.parse::<Version>().is_err(), "{other:?}");
    }
}
