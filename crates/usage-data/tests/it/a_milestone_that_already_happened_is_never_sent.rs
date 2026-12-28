// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Once per device means once: what had happened at the yes is noted as passed, and neither a no
//! nor a new ID makes a milestone new again.

use purlis_usage_data::Milestone;

use crate::support::{ANSWERED, Rig, at, days};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

#[test]
fn a_milestone_passed_at_the_yes_is_never_sent() {
    let rig = Rig::new();
    let device = rig.device();
    device
        .say_yes(&[Milestone::FirstChatAnswered], at(DAY_ONE))
        .unwrap();
    assert!(!device.record(ANSWERED, at(DAY_ONE)).unwrap());
    assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 0);
}

#[test]
fn a_milestone_recorded_before_a_no_is_not_sent_after_the_next_yes() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    device.say_no(at(DAY_ONE)).unwrap();
    device.say_yes(&[], at(DAY_ONE) + days(1)).unwrap();
    assert!(!device.record(ANSWERED, at(DAY_ONE) + days(1)).unwrap());
    assert_eq!(rig.run(&device, at(DAY_ONE) + days(1), days(3)), 0);
}

#[test]
fn a_second_yes_to_the_same_terms_changes_nothing() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    let before = rig.on_disk();
    device
        .say_yes(&[Milestone::FirstChatAnswered], at(DAY_ONE) + days(1))
        .unwrap();
    assert_eq!(rig.on_disk(), before);
}
