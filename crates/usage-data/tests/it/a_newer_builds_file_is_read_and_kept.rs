// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A stable build and a dev build share one folder (#10806, as #10696 has it for the other shared
//! files): what the newer one writes and the older one does not know is never read as "not
//! answered", never sent by a build that cannot say it whole, and kept when the file is rewritten.

use purlis_usage_data::{Blocked, FILE, Fact, GitReason, SENT_FILE, Sends, UsageData};
use serde_json::{Value, json};

use crate::support::{ANSWERED, Rig, at, days, hours};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

const NO_GIT: Fact = Fact::SetupBlocked(Blocked::Git(GitReason::NotInstalled));

/// A device with a yes and a fact waiting, and beside it what only a newer build knows: an event
/// of another kind, a known event with one more field, and a field of each object.
fn after_a_newer_build() -> (Rig, Vec<Value>) {
    let rig = Rig::new();
    rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
    rig.device().record(ANSWERED, at(DAY_ONE)).unwrap();
    let mut newer = Vec::new();
    rig.edit(FILE, |kept| {
        let ours = kept["waiting"][0].clone();
        let mut kind = ours.clone();
        kind["event"] = json!("weekly_summary");
        kind["chats"] = json!("2-5");
        kind["event_id"] = json!("newer-kind");
        let mut field = ours;
        field["of_the_event"] = json!(true);
        field["event_id"] = json!("00000000-0000-4000-8000-0000000000ff");
        newer = vec![kind, field];
        kept["waiting"]
            .as_array_mut()
            .unwrap()
            .extend(newer.clone());
        kept["of_the_file"] = json!({"a": 1});
        kept["answer"]["of_the_answer"] = json!("b");
        kept["answer"]["terms"]["of_the_terms"] = json!("c");
        kept["id"]["of_the_id"] = json!("d");
    });
    (rig, newer)
}

#[test]
fn a_kind_or_a_field_it_does_not_know_leaves_the_yes_standing() {
    let (rig, _) = after_a_newer_build();
    let standing = rig.device().standing(at(DAY_ONE)).unwrap();
    assert_eq!(standing.sends, Sends::Yes);
    assert!(standing.id.is_some());
}

#[test]
fn what_it_does_not_know_is_not_sent_and_is_kept_when_it_writes() {
    let (rig, newer) = after_a_newer_build();
    let device = rig.device();
    let shown = device.standing(at(DAY_ONE)).unwrap().waiting.unwrap();
    // It sends its own, whole, and rewrites the file as it does.
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 1);
    let sent = &rig.recording.received()[0].body;
    assert_eq!(*sent, shown);
    for unknown in ["weekly_summary", "of_the_event", "newer-kind"] {
        assert!(!sent.contains(unknown), "{sent}");
    }
    let kept = rig.json(FILE);
    assert_eq!(kept["waiting"], json!(newer));
    assert_eq!(kept["last_send"], "2026-12-27", "it was rewritten");
    assert_eq!(kept["of_the_file"], json!({"a": 1}));
    assert_eq!(kept["answer"]["of_the_answer"], "b");
    assert_eq!(kept["answer"]["terms"]["of_the_terms"], "c");
    assert_eq!(kept["id"]["of_the_id"], "d");
}

#[test]
fn what_it_does_not_know_still_waits_seven_days_at_most() {
    let (rig, _) = after_a_newer_build();
    let device = rig.device();
    device
        .send_due(&*rig.recording, at(DAY_ONE) + days(7))
        .unwrap();
    assert_eq!(rig.json(FILE)["waiting"], json!([]));
}

#[test]
fn a_no_deletes_what_it_does_not_know_too() {
    let (rig, _) = after_a_newer_build();
    rig.device().say_no(at(DAY_ONE)).unwrap();
    let kept = rig.on_disk();
    for unknown in ["weekly_summary", "of_the_event", "of_the_file", "of_the_id"] {
        assert!(!kept.contains(unknown), "{unknown}: {kept}");
    }
}

#[test]
fn a_send_it_cannot_read_does_not_empty_the_sent_list() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(rig.run(&device, at(DAY_ONE), hours(1)), 1);
    let mut newer = Vec::new();
    rig.edit(SENT_FILE, |list| {
        let ours = list["sent"][0].clone();
        let mut outcome = ours.clone();
        outcome["outcome"] = json!("taken_in_part");
        let mut field = ours;
        field["took_ms"] = json!(12);
        newer = vec![outcome, field];
        list["sent"].as_array_mut().unwrap().extend(newer.clone());
        list["of_the_list"] = json!(1);
    });
    // The two it can read are shown.
    assert_eq!(device.standing(at(DAY_ONE)).unwrap().sent.len(), 2);

    rig.forget_what_was_told();
    let next = at(DAY_ONE) + days(1);
    device.record(ANSWERED, next).unwrap();
    assert_eq!(rig.run(&device, next, hours(1)), 1);
    let list = rig.json(SENT_FILE);
    assert_eq!(list["sent"].as_array().unwrap().len(), 4);
    assert_eq!(list["sent"][1], newer[0]);
    assert_eq!(list["sent"][2], newer[1]);
    assert_eq!(list["of_the_list"], 1);
}

#[test]
fn a_build_with_nothing_of_its_own_to_send_leaves_the_time_the_newer_one_drew() {
    let (rig, newer) = after_a_newer_build();
    rig.edit(FILE, |kept| {
        kept["waiting"] = json!(newer);
        kept["send_at"] = json!("2026-12-28T04:00:00Z");
    });
    let device = rig.device();
    // Also once it is due: it is the newer build's to send.
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 0);
    assert_eq!(rig.json(FILE)["send_at"], "2026-12-28T04:00:00Z");
}

#[test]
fn a_fact_that_is_not_kept_leaves_the_time_the_newer_one_drew() {
    let (rig, newer) = after_a_newer_build();
    rig.edit(FILE, |kept| {
        kept["waiting"] = json!(newer);
        kept["send_at"] = json!("2026-12-28T04:00:00Z");
    });
    let device = rig.device();
    // The first as purlis comes back, the second while it is awake: both after the first answer
    // was told.
    for now in ["2026-12-28T09:00:00Z", "2026-12-28T09:05:00Z"] {
        assert!(!device.record(ANSWERED, at(now)).unwrap());
        assert_eq!(rig.json(FILE)["send_at"], "2026-12-28T04:00:00Z", "{now}");
    }
}

#[test]
fn a_time_that_came_due_with_nothing_to_send_is_not_the_next_facts() {
    let (rig, newer) = after_a_newer_build();
    rig.edit(FILE, |kept| {
        kept["waiting"] = json!(newer);
        kept["send_at"] = json!("2026-12-28T04:00:00Z");
    });
    rig.forget_what_was_told();
    let device = rig.device();
    device
        .send_due(&*rig.recording, at("2026-12-28T08:55:00Z"))
        .unwrap();
    assert!(device.record(ANSWERED, at("2026-12-28T09:00:00Z")).unwrap());
    let due = rig.json(FILE)["send_at"].as_str().unwrap().to_owned();
    assert!(due.as_str() >= "2026-12-28T09:00:00Z", "{due}");
}

#[test]
fn a_time_that_came_due_in_sleep_with_nothing_to_send_is_not_the_waking_facts() {
    let (rig, newer) = after_a_newer_build();
    rig.edit(FILE, |kept| {
        kept["waiting"] = json!(newer);
        kept["send_at"] = json!("2026-12-28T04:00:00Z");
    });
    rig.forget_what_was_told();
    // Every wait drawn is five and a half hours, which is 30 minutes in the hour after a sleep.
    let mut host = rig.host();
    host.random = Box::new(|| Ok(5 * 3600 + 1800));
    let device = UsageData::at(rig.dir(), host);
    assert!(device.record(ANSWERED, at("2026-12-28T09:00:00Z")).unwrap());
    assert_eq!(rig.json(FILE)["send_at"], "2026-12-28T14:30:00Z");
}

/// What a build that knows more milestones, steps or reasons than this one has waiting.
#[test]
fn a_milestone_a_step_or_a_reason_it_does_not_know_waits_for_the_newer_build() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(NO_GIT, at(DAY_ONE)).unwrap();
    let mut newer = Vec::new();
    rig.edit(FILE, |kept| {
        let mut plain = kept["waiting"][0].clone();
        for field in ["event", "step", "reason"] {
            plain.as_object_mut().unwrap().remove(field);
        }
        for own in [
            json!({"event": "milestone", "milestone": "first_skill_run"}),
            json!({"event": "setup_blocked", "step": "runner", "reason": "not_installed"}),
            json!({"event": "setup_blocked", "step": "agent", "reason": "too_old"}),
            // Another step's reason, here.
            json!({"event": "setup_blocked", "step": "git", "reason": "unreachable"}),
        ] {
            let mut event = plain.clone();
            event
                .as_object_mut()
                .unwrap()
                .extend(own.as_object().unwrap().clone());
            newer.push(event);
        }
        kept["waiting"]
            .as_array_mut()
            .unwrap()
            .extend(newer.clone());
    });
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 1);
    let sent = &rig.recording.received()[0].body;
    assert_eq!(sent.matches("event_id").count(), 1, "{sent}");
    assert_eq!(rig.json(FILE)["waiting"], json!(newer));
}

/// A stable and a dev build in turn: what the other one told is not told again by this one, and
/// a word this one does not know stays.
#[test]
fn a_step_another_build_told_is_not_told_again() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    rig.edit(FILE, |kept| {
        kept["once"] = json!(["setup_blocked_git", "setup_blocked_runner"]);
    });
    assert!(!device.record(NO_GIT, at(DAY_ONE)).unwrap());
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(
        rig.json(FILE)["once"],
        json!([
            "first_chat_answered",
            "setup_blocked_git",
            "setup_blocked_runner"
        ])
    );
}
