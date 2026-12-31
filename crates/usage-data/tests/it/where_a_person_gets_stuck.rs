// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Where a person gets stuck in purlis's own screens (#10805): counted on the device under a
//! screen and a kind from closed lists, and in the summary of an active day as a range.

use jiff::Timestamp;
use purlis_usage_data::{FILE, Fact, Host, LOCK_FILE, Screen, Sends, Stuck, UsageData};
use serde_json::{Map, Value, json};

use crate::support::{Rig, at, days, hours};

const MORNING: &str = "2026-12-29T09:00:00Z";
const MIDNIGHT: &str = "2026-12-30T00:00:00Z";

const REFUSED: Fact = Fact::Stuck(Screen::Setup, Stuck::Refused);

/// A device with a yes given that morning.
fn with_a_yes() -> (Rig, UsageData) {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(MORNING)).unwrap();
    (rig, device)
}

/// What the summaries waiting at `now` say of getting stuck, with the day of each.
fn stuck(device: &UsageData, now: Timestamp) -> Vec<(String, Map<String, Value>)> {
    let Some(waiting) = device.standing(now).unwrap().waiting else {
        return Vec::new();
    };
    let body: Value = serde_json::from_str(&waiting).unwrap();
    body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| {
            let of_it = event
                .as_object()
                .unwrap()
                .iter()
                .filter(|(field, _)| {
                    ["left_unfinished", "pressed_again", "refused"]
                        .iter()
                        .any(|kind| field.ends_with(kind))
                })
                .map(|(field, value)| (field.clone(), value.clone()))
                .collect();
            (event["day"].as_str().unwrap().to_owned(), of_it)
        })
        .collect()
}

fn says(day: &str, fields: Value) -> Vec<(String, Map<String, Value>)> {
    vec![(day.to_owned(), fields.as_object().unwrap().clone())]
}

#[test]
fn a_count_leaves_as_a_range_and_a_screen_with_none_is_not_named() {
    for (times, range) in [(1, "1"), (2, "2-5"), (5, "2-5"), (6, "6+"), (300, "6+")] {
        let (rig, device) = with_a_yes();
        device.record(Fact::PersonActed, at(MORNING)).unwrap();
        for _ in 0..times {
            assert!(device.record(REFUSED, at(MORNING)).unwrap());
        }
        let held = rig.json(FILE)["counting"]["stuck"]["setup"]["refused"]
            .as_u64()
            .unwrap();
        assert!(held <= 6, "the device keeps an exact count");
        device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
        assert_eq!(
            stuck(&device, at(MIDNIGHT)),
            says("2026-12-29", json!({ "setup_refused": range }))
        );
    }
}

#[test]
fn a_screen_with_no_flow_to_finish_is_never_left_unfinished() {
    let (rig, device) = with_a_yes();
    device.record(Fact::PersonActed, at(MORNING)).unwrap();
    for screen in Screen::ALL {
        let flows = !matches!(screen, Screen::ChangeReview | Screen::Settings);
        let told = Fact::Stuck(screen, Stuck::LeftUnfinished);
        assert_eq!(device.record(told, at(MORNING)).unwrap(), flows);
    }
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    assert_eq!(
        stuck(&device, at(MIDNIGHT)),
        says(
            "2026-12-29",
            json!({
                "setup_left_unfinished": "1",
                "start_chat_left_unfinished": "1",
                "dispatch_task_left_unfinished": "1",
                "pair_phone_left_unfinished": "1",
            })
        )
    );
}

#[test]
fn getting_stuck_makes_no_day_active_and_its_counts_go_with_the_day() {
    let (rig, device) = with_a_yes();
    assert!(device.record(REFUSED, at(MORNING)).unwrap());
    device.send_due(&*rig.recording, at(MIDNIGHT)).unwrap();
    assert_eq!(stuck(&device, at(MIDNIGHT)), []);
    assert_eq!(rig.json(FILE)["counting"], Value::Null);

    // The next day is active, and says nothing of the day before.
    let next = at(MORNING) + days(1);
    device.record(Fact::PersonActed, next).unwrap();
    device
        .send_due(&*rig.recording, at(MIDNIGHT) + days(1))
        .unwrap();
    assert_eq!(
        stuck(&device, at(MIDNIGHT) + days(1)),
        says("2026-12-30", json!({}))
    );
}

#[test]
fn an_inactive_day_that_nobody_looked_at_over_midnight_is_not_carried_into_the_next() {
    let (rig, device) = with_a_yes();
    device.record(REFUSED, at(MORNING)).unwrap();
    // The next day's first act comes before any look does.
    device
        .record(Fact::PersonActed, at(MORNING) + days(1))
        .unwrap();
    device
        .send_due(&*rig.recording, at(MIDNIGHT) + days(1))
        .unwrap();
    assert_eq!(
        stuck(&device, at(MIDNIGHT) + days(1)),
        says("2026-12-30", json!({}))
    );
}

#[test]
fn nothing_is_counted_without_a_standing_yes_and_a_no_deletes_what_was() {
    let rig = Rig::new();
    let device = rig.device();
    assert!(!device.record(REFUSED, at(MORNING)).unwrap());
    assert!(!rig.dir().join(FILE).exists() && !rig.dir().join(LOCK_FILE).exists());

    device.say_yes(&[], at(MORNING)).unwrap();
    device.record(REFUSED, at(MORNING)).unwrap();
    assert!(rig.on_disk().contains("\"stuck\""));
    device.say_no(at(MORNING)).unwrap();
    assert!(!rig.on_disk().contains("\"stuck\""));
    assert!(!device.record(REFUSED, at(MORNING)).unwrap());
    assert!(!rig.on_disk().contains("\"stuck\""));
}

#[test]
fn do_not_track_counts_nothing_whatever_the_answer_was() {
    let (rig, _) = with_a_yes();
    let quiet = UsageData::at(
        rig.dir(),
        Host {
            do_not_track: true,
            ..rig.host()
        },
    );
    assert!(!quiet.record(REFUSED, at(MORNING)).unwrap());
    assert!(!rig.on_disk().contains("\"stuck\""));
}

#[test]
fn a_day_a_build_from_before_this_counted_goes_on_being_counted() {
    let (rig, device) = with_a_yes();
    device.record(Fact::PersonActed, at(MORNING)).unwrap();
    // As that build wrote it: it had no such part, and none is written while nothing is stuck.
    assert_eq!(rig.json(FILE)["counting"].get("stuck"), None);
    let device = rig.device();
    assert!(device.record(REFUSED, at(MORNING) + hours(1)).unwrap());
    assert_eq!(device.standing(at(MORNING)).unwrap().sends, Sends::Yes);
}

#[test]
fn a_screen_or_a_kind_that_is_not_on_the_list_cannot_be_said() {
    for screen in [
        "vault",
        "sandbox",
        "permissions",
        "Setup",
        "",
        "/home/someone",
    ] {
        assert!(
            serde_json::from_value::<Screen>(json!(screen)).is_err(),
            "{screen}"
        );
    }
    for kind in ["clicked", "Refused", "", "what was typed"] {
        assert!(
            serde_json::from_value::<Stuck>(json!(kind)).is_err(),
            "{kind}"
        );
    }
}
