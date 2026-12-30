// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const GB: u64 = 1_000_000_000;

fn now() -> Timestamp {
    Timestamp::from_second(1_764_000_000).unwrap()
}

/// The folder `piece`, unused for `minutes`, its outputs `gb` large.
fn one(piece: &str, minutes: i64, gb: u64) -> Candidate {
    Candidate {
        folder: Folder {
            ws: "work".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
        reached_base: false,
        ended: false,
        unused_since: now()
            .checked_sub(jiff::SignedDuration::from_mins(minutes))
            .unwrap(),
        bytes: gb * GB,
    }
}

fn ended(piece: &str, minutes: i64, gb: u64) -> Candidate {
    Candidate {
        ended: true,
        ..one(piece, minutes, gb)
    }
}

fn reached(piece: &str, minutes: i64, gb: u64) -> Candidate {
    Candidate {
        reached_base: true,
        ..one(piece, minutes, gb)
    }
}

const LOW: Pressure = Pressure::On {
    threshold: 50_000_000_000.0,
};

fn names(candidates: &[Candidate], pressure: &Pressure) -> Vec<String> {
    order(candidates, pressure, &Limits::default(), now())
        .into_iter()
        .map(|due| due.folder.piece)
        .collect()
}

#[test]
fn with_room_on_the_disk_only_an_ended_chats_outputs_go_and_only_after_the_hour() {
    let each = [
        one("open", 9000, 40),
        reached("merged", 9000, 40),
        ended("lately", 59, 40),
        ended("ended", 60, 1),
    ];
    assert_eq!(names(&each, &Pressure::Off), ["ended"]);
    let due = &order(&each, &Pressure::Off, &Limits::default(), now())[0];
    assert_eq!(due.because, ClearedBecause::ChatEnded);
    assert!(!due.only_while_short());
}

#[test]
fn on_a_low_disk_merged_work_goes_first_then_ended_chats_then_idle_ones() {
    let each = [
        one("idle", 9000, 40),
        ended("ended", 500, 40),
        reached("merged", 61, 1),
        one("busy", 59, 90),
        ended("lately", 59, 90),
        reached("merged-lately", 59, 90),
    ];
    assert_eq!(names(&each, &LOW), ["merged", "ended", "idle"]);
}

#[test]
fn the_longest_unused_goes_first_and_then_the_largest() {
    let each = [
        one("b-small", 100, 1),
        one("a-newer", 90, 80),
        one("c-large", 100, 9),
        one("d-oldest", 200, 1),
    ];
    assert_eq!(
        names(&each, &LOW),
        ["d-oldest", "c-large", "b-small", "a-newer"]
    );
}

#[test]
fn at_the_floor_only_an_ended_chats_outputs_do_not_wait_the_hour() {
    let each = [
        ended("ended", 1, 1),
        one("open", 59, 1),
        reached("merged", 59, 1),
    ];
    let due = order(&each, &Pressure::Floor, &Limits::default(), now());
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(due[0].folder.piece, "ended");
    assert_eq!(due[0].because, ClearedBecause::ChatEnded);
    assert!(due[0].early && due[0].only_while_short());
}

#[test]
fn outputs_used_after_now_are_not_unused() {
    let each = [ended("ahead", -5, 1), one("open-ahead", -5, 1)];
    assert!(names(&each, &LOW).is_empty());
}

#[test]
fn clearing_stops_one_step_past_the_threshold_on_a_small_disk_and_a_large_one() {
    let limits = Limits::default();
    let short = |free: u64, coming: u64, size: u64| {
        Room {
            free: free * GB,
            coming: coming * GB,
            size: size * GB,
        }
        .is_short(&limits)
    };
    // 20 GB: low 5, step 1.
    assert!(short(5, 0, 20));
    assert!(!short(6, 0, 20));
    assert!(!short(1, 5, 20), "what is being deleted counts");
    // 500 GB: low 50, step 5.
    assert!(short(54, 0, 500));
    assert!(!short(55, 0, 500));
}

/// #8207 took it from a person's computer with room on the disk, once they had said yes.
#[test]
fn merged_work_no_chat_ended_in_stays_while_the_disk_has_room() {
    let merged = [reached("merged", 9000, 40)];
    assert!(names(&merged, &Pressure::Off).is_empty());
    assert_eq!(names(&merged, &LOW), ["merged"]);
    // One a chat ended in goes for that, merged or not.
    let ended = [Candidate {
        ended: true,
        ..reached("merged", 60, 40)
    }];
    let due = order(&ended, &Pressure::Off, &Limits::default(), now());
    assert_eq!(due[0].because, ClearedBecause::ChatEnded);
}

#[test]
fn once_the_disk_has_room_again_only_an_ended_chats_unused_outputs_still_go() {
    let each = [
        reached("merged", 90, 1),
        ended("ended", 80, 1),
        ended("lately", 1, 1),
        one("open", 70, 1),
    ];
    let reasons = |short: bool| -> Vec<_> {
        order(&each, &Pressure::Floor, &Limits::default(), now())
            .iter()
            .map(|due| (due.folder.piece.clone(), due.reason(|| short)))
            .collect()
    };
    let (low, its) = (ClearedBecause::Pressure, ClearedBecause::ChatEnded);
    let of = |each: [(&str, Option<ClearedBecause>); 4]| {
        each.map(|(piece, why)| (piece.to_owned(), why)).to_vec()
    };
    assert_eq!(
        reasons(true),
        of([
            ("merged", Some(low)),
            ("ended", Some(its)),
            ("lately", Some(its)),
            ("open", Some(low)),
        ])
    );
    assert_eq!(
        reasons(false),
        of([
            ("merged", None),
            ("ended", Some(its)),
            ("lately", None),
            ("open", None),
        ])
    );
}

/// Until #10749 a computer whose person had not said yes stopped where a waiting task resumes.
#[test]
fn every_disk_stops_one_step_past_its_threshold_and_none_needs_a_yes() {
    let limits = Limits::default();
    // 20 GB: low 5, step 1. 1 TB: 100 and 5.
    for (size, stop) in [(20, 6), (1_000, 105)] {
        let short = |free: u64| {
            Room {
                free: free * GB,
                coming: 0,
                size: size * GB,
            }
            .is_short(&limits)
        };
        assert!(short(stop - 1), "{size} GB");
        assert!(!short(stop), "{size} GB");
    }
}
