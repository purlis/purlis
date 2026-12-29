// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pass over one filesystem, on a disk the test keeps** (D4.2, #8207): each clearing puts the
//! folder's bytes in its trash or frees them, and every read is written down. The figures are
//! `docs/disk.md`'s: 1 TB has low 100, floor 15 and step 5 GB; 100 GB has 25, 10 and 5; 20 GB has
//! 5, 2 and 1.

use std::cell::RefCell;
use std::io;

use jiff::Timestamp;

use super::{Candidate, ClearedBecause, Consent, Folder, Limits, Passed, Pressure, Room, pass};

const GB: u64 = 1_000_000_000;

/// When a pass runs: long after every folder was last used.
fn at() -> Timestamp {
    Timestamp::from_second(1_000 * 3_600).unwrap()
}

/// Where a cleared folder's bytes go.
#[derive(Clone, Copy)]
enum Goes {
    /// Deleted at once: free space grows.
    Free,
    /// They wait in the disk's trash.
    Trash,
}

/// The disk, and what a pass did with it, in order.
struct Kept {
    room: Room,
    goes: Goes,
    each: Vec<(Candidate, u64)>,
    did: Vec<String>,
}

impl Kept {
    fn of(size: u64, free: u64) -> Self {
        Self {
            room: Room {
                free: free * GB,
                size: size * GB,
                coming: 0,
            },
            goes: Goes::Free,
            each: Vec::new(),
            did: Vec::new(),
        }
    }

    /// With the folder `piece`, its outputs `gb`, last used `hours` after the epoch.
    fn with(mut self, piece: &str, reached_base: bool, hours: i64, gb: u64) -> Self {
        let folder = Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        };
        let candidate = Candidate {
            folder,
            reached_base,
            ended: false,
            unused_since: Timestamp::from_second(hours * 3_600).unwrap(),
            bytes: gb * GB,
        };
        self.each.push((candidate, gb));
        self
    }

    fn into_the_trash(mut self) -> Self {
        self.goes = Goes::Trash;
        self
    }

    /// The folders a pass cleared, in order, each with `!` where it was for low disk space.
    fn pass(&mut self, consent: bool) -> Vec<String> {
        self.passed(consent, &Pressure::Off).unwrap();
        self.did
            .iter()
            .filter(|did| *did != "read")
            .cloned()
            .collect()
    }

    fn passed(&mut self, consent: bool, was: &Pressure) -> io::Result<Passed> {
        let each = self.each.clone();
        let candidates: Vec<_> = each.iter().map(|(one, _)| one.clone()).collect();
        let yes = Consent::of_a_test();
        let disk = RefCell::new(self);
        pass(
            &candidates,
            consent.then_some(&yes),
            was,
            &Limits::default(),
            at(),
            &mut || {
                let mut disk = disk.borrow_mut();
                disk.did.push("read".to_owned());
                Ok(disk.room)
            },
            &mut |folder, because| {
                let mut disk = disk.borrow_mut();
                let gb = each
                    .iter()
                    .find(|(one, _)| one.folder == *folder)
                    .map(|(_, gb)| gb * GB)
                    .unwrap();
                let low = if because == ClearedBecause::Pressure {
                    "!"
                } else {
                    ""
                };
                disk.did.push(format!("{}{low}", folder.piece));
                match disk.goes {
                    Goes::Free => disk.room.free += gb,
                    Goes::Trash => disk.room.coming += gb,
                }
                Some(gb)
            },
        )
    }
}

/// **R-238, R-613's and R-614's stops**: reached base, then the longest unused, then the largest.
#[test]
fn clearing_goes_reached_base_then_longest_unused_then_largest_and_stops_at_its_threshold() {
    crate::unsteered!();
    let on = |size, free| {
        Kept::of(size, free)
            .with("ahead-new", false, 9, 1)
            .with("ahead-old-small", false, 1, 1)
            .with("reached-new", true, 8, 1)
            .with("ahead-old-large", false, 1, 2)
            .with("reached-old", true, 2, 1)
    };
    let order = [
        "reached-old!",
        "reached-new!",
        "ahead-old-large!",
        "ahead-old-small!",
        "ahead-new!",
    ];
    // 1 TB stops at 105 GB, 20 GB at 6 GB.
    assert_eq!(on(1_000, 90).pass(true), order);
    assert_eq!(on(1_000, 99).pass(true), order);
    assert_eq!(on(20, 1).pass(true), order[..4]);
    // What waits in the trash counts as much as what is free.
    assert_eq!(on(20, 1).into_the_trash().pass(true), order[..4]);
    let mut waits = on(1_000, 90);
    waits.room.coming = 15 * GB;
    assert_eq!(waits.pass(true), ["reached-old", "reached-new"]);
}

/// **R-614**: before the yes the stop is the resume point, with it the threshold and a step.
#[test]
fn before_the_yes_the_floor_clearing_stops_at_twenty_gb() {
    crate::unsteered!();
    let folders = |mut disk: Kept| {
        for n in 1..=99 {
            disk = disk.with(&format!("{n:02}"), false, n, 1);
        }
        disk
    };
    for (size, free, before, after) in [
        // 1 TB: 14 to 20 GB before the yes, to 105 GB with it.
        (1_000, 14, 6, 91),
        // 100 GB: 9 to 15 GB, and to 30 GB.
        (100, 9, 6, 21),
        // 20 GB: 1 to 3 GB, and to 6 GB.
        (20, 1, 2, 5),
    ] {
        for goes in [Goes::Free, Goes::Trash] {
            let mut disk = folders(Kept::of(size, free));
            disk.goes = goes;
            assert_eq!(disk.pass(false).len(), before, "{size} GB, before the yes");
            let mut disk = folders(Kept::of(size, free));
            disk.goes = goes;
            assert_eq!(disk.pass(true).len(), after, "{size} GB, with the yes");
        }
    }
    // Past the floor nothing begins before the yes, though the stop is further on.
    assert_eq!(folders(Kept::of(1_000, 16)).pass(false), [""; 0]);
    assert_eq!(folders(Kept::of(20, 2)).pass(false), [""; 0]);
}

/// **R-613**: a batch is one folder, and free space is read after each.
#[test]
fn a_clearing_batch_is_one_folder_and_free_space_is_re_read_after_each() {
    crate::unsteered!();
    let mut disk = Kept::of(1_000, 14)
        .with("a", false, 1, 3)
        .with("b", false, 2, 3)
        .with("c", false, 3, 3);
    let passed = disk.passed(false, &Pressure::Off).unwrap();
    assert_eq!(disk.did, ["read", "a!", "read", "b!", "read"]);
    assert_eq!((passed.folders, passed.bytes), (2, 6 * GB));
    assert_eq!((passed.room.free, passed.threshold), (20 * GB, 100 * GB));
}

/// **R-234's when**: a folder whose commits reached its base at any free space with the yes, only
/// under the floor before it.
#[test]
fn a_reached_base_folder_goes_at_any_free_space_after_the_yes_and_only_at_the_floor_before_it() {
    crate::unsteered!();
    let at = |size, free, yes| {
        Kept::of(size, free)
            .with("reached", true, 1, 1)
            .with("ahead", false, 1, 1)
            .pass(yes)
    };
    assert_eq!(at(1_000, 200, true), ["reached"]);
    assert_eq!(at(1_000, 200, false), [""; 0]);
    assert_eq!(at(1_000, 16, false), [""; 0]);
    assert_eq!(at(1_000, 14, false), ["reached!", "ahead!"]);
    assert_eq!(at(20, 1, false), ["reached!", "ahead!"]);
    assert_eq!(at(20, 2, false), [""; 0]);
}

/// **R-235's when**: a folder ahead of its base only under pressure, before the yes only at the
/// floor.
#[test]
fn a_folder_ahead_of_its_base_goes_under_pressure_after_the_yes_or_at_the_floor() {
    crate::unsteered!();
    let at = |size, free, yes| Kept::of(size, free).with("ahead", false, 1, 1).pass(yes);
    assert_eq!(at(1_000, 40, true), ["ahead!"]);
    assert_eq!(at(1_000, 40, false), [""; 0]);
    assert_eq!(at(1_000, 14, false), ["ahead!"]);
    assert_eq!(at(1_000, 100, true), [""; 0]);
    assert_eq!(at(100, 24, true), ["ahead!"]);
    assert_eq!(at(100, 25, true), [""; 0]);
    // Pressure that was on lasts to its end, 105 GB, as the notice does.
    let mut lasting = Kept::of(1_000, 102).with("ahead", false, 1, 1);
    lasting
        .passed(true, &Pressure::On { threshold: 1e11 })
        .unwrap();
    assert_eq!(lasting.did, ["read", "ahead!", "read"]);
}

/// A disk that cannot be read clears nothing more, and one with no size is not a full one.
#[test]
fn a_disk_that_cannot_be_read_clears_nothing_more() {
    crate::unsteered!();
    let yes = Consent::of_a_test();
    for good in [0, 1] {
        for bad in [
            || Err(io::Error::other("stale")),
            || {
                Ok(Room {
                    free: 0,
                    size: 0,
                    coming: 0,
                })
            },
        ] {
            let disk = Kept::of(1_000, 1)
                .with("a", true, 1, 1)
                .with("b", true, 2, 1);
            let candidates: Vec<_> = disk.each.iter().map(|(one, _)| one.clone()).collect();
            let (mut reads, mut cleared) = (0, 0);
            let passed = pass(
                &candidates,
                Some(&yes),
                &Pressure::Off,
                &Limits::default(),
                at(),
                &mut || {
                    reads += 1;
                    if reads > good { bad() } else { Ok(disk.room) }
                },
                &mut |_, _| {
                    cleared += 1;
                    Some(1)
                },
            );
            assert_eq!(cleared, good, "{good} good reads");
            assert_eq!(passed.is_err(), good == 0);
        }
    }
}
