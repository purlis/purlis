// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! While a yes stands and nothing went unrecorded, a milestone is told on whatever day it first
//! happens. After a time purlis was not recording, what may have happened in it is judged again, and
//! where that cannot be told it is taken as passed (#10957).

use std::collections::BTreeSet;
use std::sync::Arc;

use purlis_usage_data::recording::Recording;
use purlis_usage_data::{
    Blocked, FILE, Fact, GitReason, Host, LOCK_FILE, Marks, Milestone, SENT_FILE, Terms, UsageData,
    WATCH_FILE,
};
use serde_json::json;

use crate::support::{ANSWERED, Rig, TERMS, at, days, hours};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

const NO_GIT: Fact = Fact::SetupBlocked(Blocked::Git(GitReason::NotInstalled));

fn marks(there: &[u64], ours: &[u64]) -> Marks {
    Marks {
        there: there.iter().copied().collect(),
        ours: ours.iter().copied().collect(),
    }
}

/// What a device days old answers when it is asked what may have happened: all of it.
fn everything() -> Vec<Milestone> {
    Milestone::ALL.to_vec()
}

/// purlis opens on `device`, which is days old, and finds no mark but those it knows.
fn opens(device: &UsageData) {
    let now = at(DAY_ONE) + days(3);
    device
        .keep_watch(Some(&Marks::default()), everything, now)
        .unwrap();
}

/// Whether `fact` is told on the fourth day.
fn told(rig: &Rig, fact: Fact) -> bool {
    rig.device().record(fact, at(DAY_ONE) + days(3)).unwrap()
}

/// A device that said yes on day one with nothing passed, and has recorded since.
fn said_yes() -> Rig {
    let rig = Rig::new();
    rig.device().say_yes(&[], at(DAY_ONE)).unwrap();
    rig
}

fn under_do_not_track(rig: &Rig) -> UsageData {
    let do_not_track = true;
    UsageData::at(
        rig.dir(),
        Host {
            do_not_track,
            ..rig.host()
        },
    )
}

fn with_no_recipient(rig: &Rig) -> UsageData {
    let build = None;
    UsageData::at(
        rig.dir(),
        Host {
            build,
            ..rig.host()
        },
    )
}

#[test]
fn every_milestone_is_told_on_a_later_day() {
    for milestone in Milestone::ALL {
        let rig = said_yes();
        opens(&rig.device());
        assert!(told(&rig, Fact::milestone(milestone)), "{milestone:?}");
        opens(&rig.device());
        assert!(!told(&rig, Fact::milestone(milestone)), "once");
    }
}

#[test]
fn someone_still_stuck_on_a_later_day_is_told_as_blocked() {
    let rig = said_yes();
    opens(&rig.device());
    assert!(told(&rig, NO_GIT));
}

#[test]
fn nothing_is_judged_where_nothing_went_unrecorded() {
    let rig = said_yes();
    let asked = || -> Vec<Milestone> { panic!("it asked what may have happened") };
    let now = at(DAY_ONE) + days(3);
    rig.device()
        .keep_watch(Some(&Marks::default()), asked, now)
        .unwrap();
}

#[test]
fn what_was_passed_at_the_yes_stays_passed() {
    let rig = Rig::new();
    let passed = [Milestone::FirstChatStarted];
    rig.device().say_yes(&passed, at(DAY_ONE)).unwrap();
    opens(&rig.device());
    assert!(!told(&rig, Fact::milestone(Milestone::FirstChatStarted)));
    assert!(told(&rig, ANSWERED));
}

/// Each purlis that runs and does not record, by what it does as it starts.
#[test]
fn after_a_purlis_that_did_not_record_what_may_have_happened_is_passed() {
    let other_terms = |rig: &Rig| {
        let recording = Arc::new(Recording::new(Terms { notice: 2, ..TERMS }));
        let mut host = rig.host();
        host.build.as_mut().unwrap().recipient = recording;
        UsageData::at(rig.dir(), host)
    };
    type Runs = fn(&Rig) -> UsageData;
    let each: [(&str, Runs); 3] = [
        ("DO_NOT_TRACK", under_do_not_track),
        ("no recipient", with_no_recipient),
        ("other terms", other_terms),
    ];
    for (why, runs) in each {
        // It only starts, or a milestone happens in it: either is enough.
        for happens in [false, true] {
            let rig = said_yes();
            if happens {
                assert!(!runs(&rig).record(ANSWERED, at(DAY_ONE)).unwrap());
            } else {
                opens(&runs(&rig));
            }
            opens(&rig.device());
            for milestone in Milestone::ALL {
                assert!(!told(&rig, Fact::milestone(milestone)), "{why}");
            }
            assert!(!told(&rig, NO_GIT), "{why}: they may be long set up");
        }
    }
}

/// What it can tell has not happened is still told, on that day and on any later one.
#[test]
fn after_a_gap_what_cannot_have_happened_is_still_told() {
    let rig = said_yes();
    opens(&under_do_not_track(&rig));
    let now = at(DAY_ONE) + hours(1);
    let passed = || vec![Milestone::FirstProjectOpened];
    rig.device()
        .keep_watch(Some(&Marks::default()), passed, now)
        .unwrap();
    opens(&rig.device());
    assert!(!told(&rig, Fact::milestone(Milestone::FirstProjectOpened)));
    assert!(told(&rig, ANSWERED));
}

#[test]
fn a_no_and_a_new_yes_are_judged_by_the_new_yes() {
    let rig = said_yes();
    rig.device().say_no(at(DAY_ONE)).unwrap();
    assert!(!rig.dir().join(WATCH_FILE).exists());
    let passed = [Milestone::FirstChatAnswered];
    let again = at(DAY_ONE) + days(1);
    rig.device().say_yes(&passed, again).unwrap();
    opens(&rig.device());
    assert!(!told(&rig, ANSWERED));
    assert!(told(&rig, Fact::milestone(Milestone::PhonePaired)));
}

#[test]
fn a_yes_under_do_not_track_watches_nothing() {
    let rig = Rig::new();
    under_do_not_track(&rig).say_yes(&[], at(DAY_ONE)).unwrap();
    opens(&rig.device());
    assert!(!told(&rig, ANSWERED));
}

/// The state is of a version this build does not know, and then the build that wrote it runs again:
/// the older one could write nothing into it.
#[test]
fn after_a_purlis_that_could_not_read_the_state_what_may_have_happened_is_passed() {
    for happens in [false, true] {
        let rig = said_yes();
        let whole = std::fs::read_to_string(rig.dir().join(FILE)).unwrap();
        let unread = whole.replace("\"version\": 1", "\"version\": 2");
        std::fs::write(rig.dir().join(FILE), &unread).unwrap();
        if happens {
            assert!(!rig.device().record(ANSWERED, at(DAY_ONE)).unwrap());
        } else {
            opens(&rig.device());
        }
        let left = std::fs::read_to_string(rig.dir().join(FILE)).unwrap();
        assert_eq!(left, unread, "what it cannot read it does not write");
        std::fs::write(rig.dir().join(FILE), &whole).unwrap();
        opens(&rig.device());
        assert!(!told(&rig, ANSWERED));
    }
}

#[cfg(unix)]
#[test]
fn after_a_purlis_the_disk_refused_the_state_what_may_have_happened_is_passed() {
    use std::os::unix::fs::PermissionsExt;
    let rig = said_yes();
    let mode = |mode| {
        let path = rig.dir().join(FILE);
        std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
    };
    mode(0o000);
    if std::fs::read(rig.dir().join(FILE)).is_ok() {
        return; // Run as root, who is refused nothing.
    }
    let recorded = rig.device().record(ANSWERED, at(DAY_ONE));
    mode(0o600);
    assert!(recorded.is_err());
    opens(&rig.device());
    assert!(!told(&rig, ANSWERED));
}

/// The folder lets nothing be made, replaced or deleted in it, and is mended later.
#[cfg(unix)]
#[test]
fn a_watch_that_can_be_neither_written_nor_deleted_passes_what_may_have_happened() {
    use std::os::unix::fs::PermissionsExt;
    type Runs = fn(&Rig);
    let each: [(&str, Runs); 4] = [
        ("it does not record", |rig| {
            under_do_not_track(rig).stop_watching().unwrap();
        }),
        ("a milestone happens as it does not record", |rig| {
            let paused = under_do_not_track(rig);
            assert!(!paused.record(ANSWERED, at(DAY_ONE)).unwrap());
        }),
        ("a milestone is not kept", |rig| {
            assert!(rig.device().record(ANSWERED, at(DAY_ONE)).is_err());
        }),
        ("another purlis's mark is found", |rig| {
            let theirs = marks(&[30], &[]);
            let now = at(DAY_ONE) + days(3);
            let _ = rig.device().keep_watch(Some(&theirs), everything, now);
        }),
    ];
    for (why, runs) in each {
        let rig = said_yes();
        let mode = |mode| {
            std::fs::set_permissions(rig.dir(), PermissionsExt::from_mode(mode)).unwrap();
        };
        mode(0o500);
        let refused = std::fs::write(rig.dir().join("made"), "").is_err();
        runs(&rig);
        mode(0o700);
        if !refused {
            return; // Run as root, who is refused nothing.
        }
        opens(&rig.device());
        assert!(!told(&rig, ANSWERED), "{why}");
    }
}

/// Neither the words nor the times it holds are in what leaves, nor in what the person is shown of
/// it.
#[test]
fn nothing_of_the_watch_leaves_or_is_listed_as_sent() {
    let rig = Rig::new();
    let time = 1_798_123_456;
    rig.device()
        .say_yes_after(&[], &BTreeSet::from([time]), at(DAY_ONE))
        .unwrap();
    let device = rig.device();
    let now = at(DAY_ONE) + days(1);
    device
        .keep_watch(Some(&marks(&[time], &[])), everything, now)
        .unwrap();
    assert!(device.record(ANSWERED, now).unwrap());
    assert!(device.record(Fact::PersonActed, now).unwrap());
    let waiting = device.standing(now).unwrap().waiting.unwrap();
    assert!(rig.run(&device, now, days(3)) >= 1);

    let said = |text: &str| text.contains(&time.to_string()) || text.contains("seen");
    assert!(said(&rig.json(WATCH_FILE).to_string()), "it is kept");
    assert!(!said(&waiting), "{waiting}");
    for request in rig.recording.received() {
        assert!(!said(&request.body), "{}", request.body);
        assert!(
            !request.body.contains("first_task_dispatched"),
            "it only waits"
        );
    }
    for sent in device.standing(now + days(3)).unwrap().sent {
        assert!(!said(&sent.bytes), "{}", sent.bytes);
    }
    let kept = std::fs::read_to_string(rig.dir().join(SENT_FILE)).unwrap();
    assert!(!said(&kept), "{kept}");
}

/// A file main wrote before there was a watch.
#[test]
fn a_state_with_no_watch_is_judged_by_the_cautious_rule() {
    for spoiled in [None, Some("cut sho"), Some("{\"version\":2}")] {
        let rig = said_yes();
        let watch = rig.dir().join(WATCH_FILE);
        match spoiled {
            None => std::fs::remove_file(watch).unwrap(),
            Some(text) => std::fs::write(watch, text).unwrap(),
        }
        opens(&rig.device());
        assert!(!told(&rig, ANSWERED), "{spoiled:?}");
    }
}

/// Before it was judged, whoever asks: nothing is told as a first time that may be none.
#[test]
fn a_milestone_that_is_not_watched_is_noted_as_passed_as_it_happens() {
    let rig = said_yes();
    std::fs::remove_file(rig.dir().join(WATCH_FILE)).unwrap();
    assert!(!told(&rig, NO_GIT));
    assert!(!told(&rig, ANSWERED));
    // Known from now on, though nothing says it may have happened.
    let now = at(DAY_ONE) + days(3);
    rig.device()
        .keep_watch(Some(&Marks::default()), Vec::new, now)
        .unwrap();
    assert!(!told(&rig, ANSWERED));
}

#[test]
fn after_a_build_that_does_not_know_a_milestone_that_one_alone_is_judged() {
    let rig = said_yes();
    // As an older build that records leaves it: the words it knows, and no other.
    rig.edit(WATCH_FILE, |watch| {
        let words = watch["milestones"].as_array_mut().unwrap();
        words.retain(|word| word != "phone_paired");
        assert_eq!(words.len(), Milestone::ALL.len() - 1);
    });
    opens(&rig.device());
    assert!(!told(&rig, Fact::milestone(Milestone::PhonePaired)));
    assert!(told(&rig, ANSWERED));
}

#[test]
fn a_build_that_records_leaves_a_newer_ones_milestone_unwatched() {
    let rig = said_yes();
    rig.edit(WATCH_FILE, |watch| {
        let words = watch["milestones"].as_array_mut().unwrap();
        words.push(json!("first_skill_run"));
    });
    opens(&rig.device());
    let watched = rig.json(WATCH_FILE)["milestones"].clone();
    assert_eq!(watched.as_array().unwrap().len(), Milestone::ALL.len());
    assert!(!watched.to_string().contains("first_skill_run"));
}

/// A purlis from before the watch ran, and could not say so: a mark of it is there.
#[test]
fn after_a_mark_no_recording_purlis_made_what_may_have_happened_is_passed() {
    let now = at(DAY_ONE) + days(3);
    let rig = Rig::new();
    rig.device()
        .say_yes_after(&[], &BTreeSet::from([10]), at(DAY_ONE))
        .unwrap();
    // Seen at the yes, and made by this process: no gap. Nor is one that went.
    for marks in [
        marks(&[10], &[]),
        marks(&[10, 20], &[20]),
        marks(&[20], &[]),
    ] {
        rig.device()
            .keep_watch(Some(&marks), everything, now)
            .unwrap();
    }
    assert!(told(&rig, ANSWERED));

    // Another's. It is also one where the clock was set back meanwhile.
    for theirs in [30, 5] {
        let rig = said_yes();
        rig.device()
            .keep_watch(Some(&marks(&[10], &[10])), everything, now)
            .unwrap();
        rig.device()
            .keep_watch(Some(&marks(&[10, theirs], &[])), everything, now)
            .unwrap();
        assert!(!told(&rig, ANSWERED), "{theirs}");
    }

    // And marks that cannot be read may hide one.
    let rig = said_yes();
    rig.device().keep_watch(None, everything, now).unwrap();
    assert!(!told(&rig, ANSWERED));
}

/// A stable and a dev build at once, one of them under `DO_NOT_TRACK`.
#[test]
fn a_purlis_that_does_not_record_beside_one_that_does_is_noticed() {
    let rig = said_yes();
    let recording = rig.device();
    opens(&recording);
    assert!(
        !under_do_not_track(&rig)
            .record(ANSWERED, at(DAY_ONE))
            .unwrap()
    );
    assert!(!told(&rig, ANSWERED), "before the next look");
}

/// A first answer in a purlis that does not record, just after this one asked whether there was any.
#[test]
fn a_watch_ended_while_another_purlis_judges_is_judged_again() {
    // What is judged: one milestone, or all of them.
    for all in [false, true] {
        let rig = said_yes();
        rig.edit(WATCH_FILE, |watch| {
            let words = watch["milestones"].as_array_mut().unwrap();
            words.retain(|word| !all && word != "phone_paired");
        });
        let paused = under_do_not_track(&rig);
        let passed = || {
            assert!(!paused.record(ANSWERED, at(DAY_ONE)).unwrap());
            Vec::new()
        };
        let now = at(DAY_ONE) + days(3);
        rig.device()
            .keep_watch(Some(&Marks::default()), passed, now)
            .unwrap();
        opens(&rig.device());
        assert!(!told(&rig, ANSWERED), "all: {all}");
    }
}

#[test]
fn a_device_nobody_answered_on_gets_no_file_by_any_of_it() {
    let rig = Rig::new();
    for device in [
        rig.device(),
        under_do_not_track(&rig),
        with_no_recipient(&rig),
    ] {
        opens(&device);
        device.stop_watching().unwrap();
        device.record(ANSWERED, at(DAY_ONE)).unwrap();
    }
    assert_eq!(std::fs::read_dir(rig.dir()).unwrap().count(), 0);
}

/// What is kept of the watch says no more than this, and a no takes it.
#[test]
fn the_watch_holds_words_and_marks_and_goes_with_a_no() {
    let rig = Rig::new();
    let there = BTreeSet::from([7, 9]);
    rig.device()
        .say_yes_after(&[], &there, at(DAY_ONE))
        .unwrap();
    assert_eq!(
        rig.json(WATCH_FILE),
        json!({
            "version": 1,
            "milestones": [
                "first_chat_answered",
                "first_chat_started",
                "first_project_opened",
                "first_task_dispatched",
                "phone_paired",
            ],
            "seen": [7, 9],
        })
    );
    rig.device().say_no(at(DAY_ONE)).unwrap();
    let left = std::fs::read_dir(rig.dir()).unwrap();
    let mut left: Vec<_> = left.map(|one| one.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, [FILE, LOCK_FILE]);
}
