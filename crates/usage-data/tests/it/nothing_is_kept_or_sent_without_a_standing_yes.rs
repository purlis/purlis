// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Without a yes that stands, for these terms and with no `DO_NOT_TRACK`, nothing is kept and
//! nothing leaves.

use std::sync::Arc;

use purlis_usage_data::recording::Recording;
use purlis_usage_data::{FILE, Fact, NotKept, Sends, Terms, UsageData, WATCH_FILE};

use crate::support::{ANSWERED, Rig, TERMS, at, days};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

/// Records every fact and looks for three days: nothing is kept, nothing leaves. What was watched
/// is watched no more, which is all that changes (#10957).
fn keeps_and_sends_nothing(rig: &Rig, device: &UsageData, why: Sends) {
    let watch = rig.dir().join(WATCH_FILE);
    let watched = std::fs::read_to_string(&watch).unwrap_or_default();
    let before = rig.on_disk().replace(&watched, "");
    assert_eq!(device.standing(at(DAY_ONE)).unwrap().sends, why);
    for fact in Fact::ALL {
        assert!(!device.record(*fact, at(DAY_ONE)).unwrap(), "{fact:?}");
    }
    assert_eq!(rig.run(device, at(DAY_ONE), days(3)), 0);
    assert!(!watch.exists(), "it says that nothing went unrecorded");
    assert_eq!(rig.on_disk(), before, "something was kept");
}

#[test]
fn a_device_nobody_answered_on_keeps_no_file_at_all() {
    let rig = Rig::new();
    keeps_and_sends_nothing(&rig, &rig.device(), Sends::NotAnswered);
    assert_eq!(std::fs::read_dir(rig.dir()).unwrap().count(), 0);
}

#[test]
fn a_no_keeps_the_answer_alone() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_no(at(DAY_ONE)).unwrap();
    keeps_and_sends_nothing(&rig, &device, Sends::SaidNo);
    let standing = device.standing(at(DAY_ONE)).unwrap();
    assert!(!standing.answer.unwrap().yes);
    assert_eq!(standing.id, None);
}

#[test]
fn an_answer_that_cannot_be_read_is_no() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let whole = std::fs::read_to_string(rig.dir().join(FILE)).unwrap();
    for spoiled in [
        String::new(),
        whole[..whole.len() / 2].to_owned(),
        whole.replace("\"version\": 1", "\"version\": 2"),
        whole.replace("\"yes\": true", "\"yes\": \"true\""),
        format!("{whole}{}", " ".repeat(5 * 1024 * 1024)),
    ] {
        assert_ne!(spoiled, whole);
        std::fs::write(rig.dir().join(FILE), spoiled).unwrap();
        keeps_and_sends_nothing(&rig, &device, Sends::NotAnswered);
    }
}

#[cfg(unix)]
#[test]
fn an_answer_behind_a_link_is_no() {
    let (elsewhere, rig) = (Rig::new(), Rig::new());
    elsewhere.device().say_yes(&[], at(DAY_ONE)).unwrap();
    std::os::unix::fs::symlink(elsewhere.dir().join(FILE), rig.dir().join(FILE)).unwrap();
    keeps_and_sends_nothing(&rig, &rig.device(), Sends::NotAnswered);
}

#[test]
fn do_not_track_wins_over_a_yes_and_over_what_already_waits() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let mut host = rig.host();
    host.do_not_track = true;
    keeps_and_sends_nothing(&rig, &UsageData::at(rig.dir(), host), Sends::DoNotTrack);

    // Something waited before it was set: it does not leave either.
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    let mut host = rig.host();
    host.do_not_track = true;
    let device = UsageData::at(rig.dir(), host);
    assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 0);
}

#[test]
fn a_yes_under_do_not_track_keeps_the_answer_and_makes_no_id() {
    let rig = Rig::new();
    let mut host = rig.host();
    host.do_not_track = true;
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let standing = device.standing(at(DAY_ONE)).unwrap();
    assert!(standing.answer.unwrap().yes);
    assert_eq!(standing.id, None);
}

#[test]
fn a_yes_to_another_company_recipient_or_notice_sends_nothing_until_it_is_given_again() {
    for terms in [
        Terms {
            company: "Another Company",
            ..TERMS
        },
        Terms {
            recipient: "another recipient",
            ..TERMS
        },
        Terms { notice: 2, ..TERMS },
    ] {
        let mut rig = Rig::new();
        rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
        rig.device().record(ANSWERED, at(DAY_ONE)).unwrap();
        let first = rig.device().standing(at(DAY_ONE)).unwrap().id.unwrap();

        // The build that comes next has other terms.
        rig.recording = Arc::new(Recording::new(terms));
        let device = rig.device();
        keeps_and_sends_nothing(&rig, &device, Sends::OtherTerms);

        // What waited was recorded for the old terms, so a new yes does not send it.
        device.say_yes(&[], at(DAY_ONE)).unwrap();
        let standing = device.standing(at(DAY_ONE)).unwrap();
        assert_eq!(standing.sends, Sends::Yes);
        assert_eq!(standing.waiting, None);
        assert_ne!(standing.id, Some(first), "a new yes has an ID of its own");
        assert!(
            standing.previous_ids.is_empty(),
            "nothing was sent under it"
        );
    }
}

#[test]
fn a_build_with_no_recipient_takes_a_no_and_no_yes() {
    let rig = Rig::new();
    let mut host = rig.host();
    host.build = None;
    let device = UsageData::at(rig.dir(), host);
    assert!(matches!(
        device.say_yes(&[], at(DAY_ONE)),
        Err(NotKept::NoRecipient)
    ));
    keeps_and_sends_nothing(&rig, &device, Sends::NoRecipient);
    device.say_no(at(DAY_ONE)).unwrap();
    assert!(!device.standing(at(DAY_ONE)).unwrap().answer.unwrap().yes);
}

#[test]
fn the_answer_records_its_day_and_what_it_was_an_answer_to() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let answer = device.standing(at(DAY_ONE)).unwrap().answer.unwrap();
    assert_eq!(answer.day.to_string(), "2026-12-27");
    let terms = answer.terms.unwrap();
    assert_eq!(
        (
            terms.company.as_str(),
            terms.recipient.as_str(),
            terms.notice
        ),
        ("Example Company", "a recording", 1)
    );
}

#[cfg(unix)]
#[test]
fn every_file_is_the_persons_alone() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    rig.run(&device, at(DAY_ONE), days(2));
    let mut seen = 0;
    for entry in std::fs::read_dir(rig.dir()).unwrap() {
        let mode = entry.unwrap().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        seen += 1;
    }
    assert_eq!(seen, 4);
}
