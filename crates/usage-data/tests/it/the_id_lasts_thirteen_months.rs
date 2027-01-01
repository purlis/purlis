// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The ID: random, made only on the yes, replaced after 13 months, deleted with a no.

use purlis_usage_data::{FILE, Sends, UsageData};

use crate::support::{ANSWERED, Rig, at, days};

const YES: &str = "2026-12-27T09:00:00Z";
const LAST_DAY: &str = "2028-01-26T23:59:59Z";
const THIRTEEN_MONTHS_ON: &str = "2028-01-27T00:00:00Z";
/// 14 months after the last send under the first ID.
const NOTHING_LEFT_OF_IT: &str = "2028-03-01T00:00:00Z";

#[test]
fn the_id_comes_from_the_randomness_it_is_handed_and_nothing_else() {
    let (one, other) = (Rig::new(), Rig::new());
    let mut host = other.host();
    host.random = Box::new(|| Ok(u128::MAX));
    let other = UsageData::at(other.dir(), host);
    one.device().say_yes(&[], at(YES)).unwrap();
    other.say_yes(&[], at(YES)).unwrap();
    let id = |device: &UsageData| device.standing(at(YES)).unwrap().id.unwrap().to_string();
    assert_eq!(id(&one.device()), "00000000-0000-4000-8000-000000000001");
    assert_eq!(id(&other), "ffffffff-ffff-4fff-bfff-ffffffffffff");
}

#[test]
fn with_no_randomness_there_is_no_yes() {
    let rig = Rig::new();
    let mut host = rig.host();
    host.random = Box::new(|| Err(std::io::Error::other("no entropy")));
    let device = UsageData::at(rig.dir(), host);
    assert!(device.say_yes(&[], at(YES)).is_err());
    assert_eq!(device.standing(at(YES)).unwrap().sends, Sends::NotAnswered);
}

#[test]
fn it_is_replaced_after_thirteen_months_and_the_old_one_kept_while_its_data_can_exist() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    let first = device.standing(at(YES)).unwrap().id.unwrap();
    // Sent under the first ID, in 2026's last days.
    device.record(ANSWERED, at(YES)).unwrap();
    assert_eq!(rig.run(&device, at(YES), days(4)), 1);

    device.send_due(&*rig.recording, at(LAST_DAY)).unwrap();
    assert_eq!(device.standing(at(LAST_DAY)).unwrap().id, Some(first));

    // Nothing was recorded that day: looking is enough.
    device
        .send_due(&*rig.recording, at(THIRTEEN_MONTHS_ON))
        .unwrap();
    let standing = device.standing(at(THIRTEEN_MONTHS_ON)).unwrap();
    assert_ne!(standing.id, None);
    assert_ne!(standing.id, Some(first));
    assert_eq!(standing.previous_ids, [first]);

    let standing = device.standing(at(NOTHING_LEFT_OF_IT)).unwrap();
    assert!(!standing.previous_ids.contains(&first));
    device
        .send_due(&*rig.recording, at(NOTHING_LEFT_OF_IT))
        .unwrap();
    // Deleted a day after it was first found too old: a wrong clock would be put right by then.
    device
        .send_due(&*rig.recording, at(NOTHING_LEFT_OF_IT) + days(1))
        .unwrap();
    assert!(!rig.on_disk().contains(&first.to_string()));
}

#[test]
fn an_id_nothing_was_sent_under_is_not_kept_once_replaced() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    let first = device.standing(at(YES)).unwrap().id.unwrap();
    device
        .send_due(&*rig.recording, at(THIRTEEN_MONTHS_ON))
        .unwrap();
    let standing = device.standing(at(THIRTEEN_MONTHS_ON)).unwrap();
    assert!(standing.id.is_some_and(|id| id != first));
    assert!(standing.previous_ids.is_empty());
    assert!(!rig.on_disk().contains(&first.to_string()));
}

#[test]
fn no_send_ever_holds_an_id_that_was_replaced() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    let first = device.standing(at(YES)).unwrap().id.unwrap();
    // Recorded under the ID in its last hour, and due only after it was replaced.
    device.record(ANSWERED, at(LAST_DAY)).unwrap();
    rig.run(&device, at(THIRTEEN_MONTHS_ON), days(8));
    for sent in rig.recording.received() {
        assert!(!sent.body.contains(&first.to_string()));
    }
    // And the milestone is not told again under the new one.
    assert!(
        !device
            .record(ANSWERED, at(THIRTEEN_MONTHS_ON) + days(8))
            .unwrap()
    );
}

#[test]
fn a_no_deletes_every_id_what_waits_and_the_sent_list_and_hands_the_ids_back_once() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(YES)).unwrap();
    let first = device.standing(at(YES)).unwrap().id.unwrap();
    device.record(ANSWERED, at(YES)).unwrap();
    assert_eq!(rig.run(&device, at(YES), days(4)), 1);
    let now = at(THIRTEEN_MONTHS_ON);
    device.send_due(&*rig.recording, now).unwrap();
    assert_eq!(device.standing(now).unwrap().previous_ids, [first]);
    let second = device.standing(now).unwrap().id.unwrap();

    let deleted = device.say_no(now).unwrap();
    assert_eq!(deleted.ids, [first, second]);
    assert!(deleted.sent_list_left.is_none());
    assert!(device.say_no(now).unwrap().ids.is_empty(), "kept nowhere");

    let standing = device.standing(now).unwrap();
    assert_eq!((standing.id, standing.waiting), (None, None));
    assert!(standing.previous_ids.is_empty());
    let kept = rig.on_disk();
    for id in [first, second] {
        assert!(!kept.contains(&id.to_string()), "{id} is still here");
    }
    assert!(standing.sent.is_empty());
    // What stops a repeat is all that stays.
    let kept = rig.json(FILE);
    assert_eq!(kept["answer"]["yes"], false);
    assert_eq!(kept["once"], serde_json::json!(["first_chat_answered"]));
    assert_eq!(kept["last_send"], "2026-12-27");
    assert_eq!(rig.run(&device, now, days(3)), 0);

    // A yes after it starts under an ID of its own.
    device.say_yes(&[], now).unwrap();
    let third = device.standing(now).unwrap().id.unwrap();
    assert!(third != first && third != second);
}
