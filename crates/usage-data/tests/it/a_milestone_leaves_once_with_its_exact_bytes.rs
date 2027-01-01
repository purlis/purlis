// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A yes, then a fact: one send at the next daily time, with exactly the recorded bytes.

use crate::support::{ANSWERED, Rig, at, days};

const YES: &str = "2026-12-27T09:00:00Z";
const CHAT: &str = "2026-12-27T10:15:00Z";

/// Every body the approved events make, one a line: a new field or event is a diff here.
const RECORDED: &str = include_str!("../fixtures/bodies.jsonl");

/// The recorded body of the first answered chat.
fn answered() -> &'static str {
    RECORDED
        .lines()
        .find(|body| body.contains("\"milestone\":\"first_chat_answered\""))
        .expect("it is recorded")
}

#[test]
fn the_first_answered_chat_after_a_yes_leaves_with_the_recorded_bytes() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();

    assert!(device.record(ANSWERED, at(CHAT)).unwrap(), "kept");
    assert_eq!(rig.run(&device, at(CHAT), days(3)), 1);

    assert_eq!(rig.recording.received()[0].body, answered());
}

#[test]
fn the_sent_list_holds_the_exact_bytes_that_left() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    device.record(ANSWERED, at(CHAT)).unwrap();

    let standing = device.standing(at(CHAT)).unwrap();
    assert_eq!(standing.waiting.as_deref(), Some(answered()));
    assert!(standing.sent.is_empty());

    rig.run(&device, at(CHAT), days(3));

    let standing = device.standing(at(CHAT) + days(3)).unwrap();
    assert_eq!(standing.waiting, None);
    assert_eq!(standing.sent.len(), 1);
    assert_eq!(standing.sent[0].bytes, rig.recording.received()[0].body);
}

#[test]
fn a_milestone_is_sent_once_however_often_it_happens() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    assert!(device.record(ANSWERED, at(CHAT)).unwrap());
    assert!(!device.record(ANSWERED, at(CHAT)).unwrap(), "kept again");
    rig.run(&device, at(CHAT), days(2));
    assert!(!device.record(ANSWERED, at(CHAT) + days(2)).unwrap());
    assert_eq!(rig.run(&device, at(CHAT) + days(2), days(3)), 0);
}
