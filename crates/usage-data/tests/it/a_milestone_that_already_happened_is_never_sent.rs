// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Once per device means once: what had happened at the yes is noted as passed, and neither a no
//! nor a new ID makes a milestone new again.

use purlis_usage_data::{Fact, Marks, Milestone, WATCH_FILE};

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

#[test]
fn a_milestone_that_waits_is_still_sent_once_it_is_noted_as_passed() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    std::fs::remove_file(rig.dir().join(WATCH_FILE)).unwrap();
    let passed = || vec![Milestone::FirstChatAnswered];
    device
        .keep_watch(Some(&Marks::default()), passed, at(DAY_ONE))
        .unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 1);
}

#[test]
fn what_is_known_to_have_happened_is_passed_though_nothing_went_unrecorded() {
    let rig = Rig::new();
    let device = rig.device();
    // Nor does a device with no yes note any of it.
    let paired = [Milestone::PhonePaired];
    device.note_passed(&paired, at(DAY_ONE)).unwrap();
    assert_eq!(rig.on_disk(), "");
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.note_passed(&paired, at(DAY_ONE)).unwrap();
    let paired = Fact::milestone(Milestone::PhonePaired);
    assert!(!device.record(paired, at(DAY_ONE)).unwrap());
    assert!(device.record(ANSWERED, at(DAY_ONE)).unwrap());
}

#[test]
fn a_device_with_no_yes_is_asked_nothing_and_notes_nothing_as_passed() {
    let rig = Rig::new();
    let asked = || -> Vec<Milestone> { panic!("it asked what may have happened") };
    rig.device()
        .keep_watch(Some(&Marks::default()), asked, at(DAY_ONE))
        .unwrap();
    assert_eq!(rig.on_disk(), "");
}

/// One that was left out of the list would never be told.
#[test]
fn every_milestone_is_on_the_list_of_all_of_them() {
    let milestones = Fact::ALL.iter().filter_map(|fact| match fact {
        Fact::Milestone { milestone } => Some(*milestone),
        _ => None,
    });
    assert_eq!(milestones.collect::<Vec<_>>(), Milestone::ALL);
}

#[test]
fn someone_who_did_all_of_it_before_the_yes_never_looks_new() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&Milestone::ALL, at(DAY_ONE)).unwrap();
    for fact in Fact::ALL {
        assert!(!device.record(*fact, at(DAY_ONE)).unwrap(), "{fact:?}");
    }
    assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 0);
}

#[test]
fn each_milestone_is_passed_for_itself_and_the_others_are_told_once() {
    for passed in Milestone::ALL {
        let rig = Rig::new();
        let device = rig.device();
        device.say_yes(&[passed], at(DAY_ONE)).unwrap();
        for milestone in Milestone::ALL {
            let fact = Fact::milestone(milestone);
            let kept = device.record(fact, at(DAY_ONE)).unwrap();
            assert_eq!(kept, milestone != passed, "{milestone:?} after {passed:?}");
            assert!(!device.record(fact, at(DAY_ONE)).unwrap(), "{milestone:?}");
        }
    }
}
