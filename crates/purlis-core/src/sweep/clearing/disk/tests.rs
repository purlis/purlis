// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pass over one filesystem, on a disk the test keeps** (D4.2, #8207): each clearing puts the
//! folder's bytes in its trash or frees them, and every read is written down. The figures are
//! `docs/disk.md`'s: 1 TB has low 100, floor 15 and step 5 GB; 100 GB has 25, 10 and 5; 20 GB has
//! 5, 2 and 1.

use std::cell::RefCell;
use std::io;

use jiff::Timestamp;

use super::{Candidate, ClearedBecause, Limits, Passed, Pressure, Room, pass};
use crate::sweep::Folder;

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

    /// The last folder's chat ended.
    fn ended(mut self) -> Self {
        self.each.last_mut().unwrap().0.ended = true;
        self
    }

    fn into_the_trash(mut self) -> Self {
        self.goes = Goes::Trash;
        self
    }

    /// The folders a pass cleared, in order, each with `!` where it was for low disk space.
    fn pass(&mut self) -> Vec<String> {
        self.passed(&Pressure::Off).unwrap();
        self.did
            .iter()
            .filter(|did| *did != "read")
            .cloned()
            .collect()
    }

    fn passed(&mut self, was: &Pressure) -> io::Result<Passed> {
        let each = self.each.clone();
        let candidates: Vec<_> = each.iter().map(|(one, _)| one.clone()).collect();
        let disk = RefCell::new(self);
        pass(
            &candidates,
            was,
            &Limits::default(),
            at(),
            &mut || {
                let mut disk = disk.borrow_mut();
                disk.did.push("read".to_owned());
                Ok(disk.room)
            },
            &mut |due, because, _| {
                let mut disk = disk.borrow_mut();
                let gb = each
                    .iter()
                    .find(|(one, _)| one.folder == due.folder)
                    .map(|(_, gb)| gb * GB)
                    .unwrap();
                let low = if because == ClearedBecause::Pressure {
                    "!"
                } else {
                    ""
                };
                disk.did.push(format!("{}{low}", due.folder.piece));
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
    assert_eq!(on(1_000, 90).pass(), order);
    assert_eq!(on(1_000, 99).pass(), order);
    assert_eq!(on(20, 1).pass(), order[..4]);
    // What waits in the trash counts as much as what is free.
    assert_eq!(on(20, 1).into_the_trash().pass(), order[..4]);
    let mut waits = on(1_000, 90);
    waits.room.coming = 15 * GB;
    assert_eq!(waits.pass(), [""; 0]);
}

/// **R-614, as D-DISK-5 changes it**: a clearing that began at the floor stops one step past the
/// threshold. Until #10749 it stopped at 20 GB before the person's yes.
#[test]
fn the_floor_clearing_stops_one_step_past_the_threshold_with_no_yes_asked() {
    crate::unsteered!();
    let folders = |mut disk: Kept| {
        for n in 1..=99 {
            disk = disk.with(&format!("{n:02}"), false, n, 1);
        }
        disk
    };
    // 14 to 105 GB of 1 TB, 9 to 30 of 100 GB, 1 to 6 of 20 GB.
    for (size, free, went) in [(1_000, 14, 91), (100, 9, 21), (20, 1, 5)] {
        for goes in [Goes::Free, Goes::Trash] {
            let mut disk = folders(Kept::of(size, free));
            disk.goes = goes;
            assert_eq!(disk.pass().len(), went, "{size} GB");
        }
    }
    // Above the floor a low disk clears too.
    assert_eq!(folders(Kept::of(1_000, 16)).pass().len(), 89);
    assert_eq!(folders(Kept::of(20, 2)).pass().len(), 4);
}

/// **R-613**: a batch is one folder, and free space is read after each.
#[test]
fn a_clearing_batch_is_one_folder_and_free_space_is_re_read_after_each() {
    crate::unsteered!();
    let mut disk = Kept::of(1_000, 99)
        .with("a", false, 1, 3)
        .with("b", false, 2, 3)
        .with("c", false, 3, 3);
    let passed = disk.passed(&Pressure::Off).unwrap();
    assert_eq!(disk.did, ["read", "a!", "read", "b!", "read"]);
    assert_eq!((passed.folders, passed.bytes), (2, 6 * GB));
    assert_eq!((passed.room.free, passed.threshold), (105 * GB, 100 * GB));
}

/// **R-234's when, as #10749 has it**: a folder whose commits reached its base goes first, and only
/// while its disk is low. #8207 took it with room on the disk too, once the person had said yes.
#[test]
fn a_reached_base_folder_goes_first_and_only_while_its_disk_is_low() {
    crate::unsteered!();
    let at = |size, free| {
        Kept::of(size, free)
            .with("reached", true, 1, 1)
            .with("ahead", false, 1, 1)
            .pass()
    };
    assert_eq!(at(1_000, 200), [""; 0]);
    for (size, free) in [(1_000, 16), (1_000, 14), (20, 1), (20, 2)] {
        assert_eq!(at(size, free), ["reached!", "ahead!"], "{free} of {size}");
    }
}

/// **R-235's when**: a folder ahead of its base goes only while its disk is low, at the floor or
/// above it, and no yes is asked. Until #10749 a low disk above its floor waited for one.
#[test]
fn a_folder_ahead_of_its_base_goes_only_while_its_disk_is_low() {
    crate::unsteered!();
    let at = |size, free| Kept::of(size, free).with("ahead", false, 1, 1).pass();
    assert_eq!(at(1_000, 40), ["ahead!"]);
    assert_eq!(at(1_000, 14), ["ahead!"]);
    assert_eq!(at(1_000, 100), [""; 0]);
    assert_eq!(at(100, 24), ["ahead!"]);
    assert_eq!(at(100, 25), [""; 0]);
    // Pressure that was on lasts to its end, 105 GB, as the notice does.
    let mut lasting = Kept::of(1_000, 102).with("ahead", false, 1, 1);
    lasting.passed(&Pressure::On { threshold: 1e11 }).unwrap();
    assert_eq!(lasting.did, ["read", "ahead!", "read"]);
}

/// **D-DISK-4**: an ended chat's outputs go with room on the disk once unused for the hour. Used
/// lately, they go only at the floor, and only until the disk has room again.
#[test]
fn an_ended_chats_outputs_go_after_the_hour_or_at_once_at_the_floor() {
    crate::unsteered!();
    let of = |free, hours| {
        Kept::of(1_000, free)
            .with("ended", false, hours, 1)
            .ended()
            .pass()
    };
    assert_eq!(of(500, 999), ["ended"], "an hour ago, with room");
    // Used as the pass runs.
    assert_eq!(of(500, 1_000), [""; 0], "with room");
    assert_eq!(of(40, 1_000), [""; 0], "low, above the floor");
    assert_eq!(of(14, 1_000), ["ended"], "at the floor");
    let mut two = Kept::of(1_000, 14)
        .with("first", false, 1_000, 95)
        .ended()
        .with("second", false, 1_000, 1)
        .ended();
    assert_eq!(two.pass(), ["first"], "then the disk has room");
}

/// A disk that cannot be read clears nothing more, and one with no size is not a full one.
#[test]
fn a_disk_that_cannot_be_read_clears_nothing_more() {
    crate::unsteered!();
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
                &Pressure::Off,
                &Limits::default(),
                at(),
                &mut || {
                    reads += 1;
                    if reads > good { bad() } else { Ok(disk.room) }
                },
                &mut |_, _, _| {
                    cleared += 1;
                    Some(1)
                },
            );
            assert_eq!(cleared, good, "{good} good reads");
            assert_eq!(passed.is_err(), good == 0);
        }
    }
}
