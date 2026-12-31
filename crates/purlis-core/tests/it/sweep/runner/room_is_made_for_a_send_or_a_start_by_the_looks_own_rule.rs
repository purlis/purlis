// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Room for one send of code or one start (#10752, D-DISK-8) is made by the look's own rule: what
//! may go, in its order, and no more than is needed. On a disk of 20 GB the floor is 2, low is
//! under 5 and a step is 1.

use std::sync::atomic::Ordering;

use super::{Bench, CHAT, has_its_target};
use crate::support::git;

#[test]
fn a_send_that_does_not_fit_takes_build_outputs_until_it_does_and_no_more() {
    purlis_core::unsteered!();
    let bench = Bench::new(8, 20);
    let ended = bench.built("ended", 4);
    let older = bench.built("older", 4);
    let newer = bench.built("newer", 3);
    bench.knows("a", &ended, true);
    assert_eq!(bench.short(9), Some((8, false)));

    // An hour has not passed for the ended chat's, so the others may not go at all.
    bench.makes_room(9, 5);

    assert!(!has_its_target(&ended), "nothing waits an hour for a send");
    assert!(has_its_target(&older) && has_its_target(&newer));
    assert_eq!(bench.short(9), None);

    // 12 free, and 15 are asked for with room to spare: the older goes, then the newer.
    assert_eq!(bench.short(15), Some((12, false)));
    bench.makes_room(15, 120);
    assert!(!has_its_target(&older) && !has_its_target(&newer));
    assert_eq!(bench.short(15), None);
    let whys: Vec<_> = bench
        .logged()
        .into_iter()
        .map(|(piece, why, _)| (piece, why))
        .collect();
    let said = |piece: &str, why: &str| (piece.to_owned(), why.to_owned());
    assert_eq!(
        whys,
        [
            said("ended", "chat_ended"),
            said("older", "pressure"),
            said("newer", "pressure"),
        ],
        "each is in the event log as a look's are"
    );
}

#[test]
fn room_for_a_small_send_leaves_the_outputs_it_does_not_need() {
    purlis_core::unsteered!();
    // 6 free: 7 asked for, and it stops at 7 with low and a step to spare, 13.
    let bench = Bench::new(6, 20);
    let folders = ["one", "two", "three"].map(|piece| bench.built(piece, 4));
    bench.makes_room(7, 120);
    assert_eq!(
        folders.each_ref().map(|at| has_its_target(at)),
        [false, false, true]
    );
}

#[test]
fn a_start_below_the_floor_takes_what_an_ended_chat_built() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let ended = bench.built("ended", 6);
    bench.knows("a", &ended, true);
    assert_eq!(bench.short(0), Some((1, true)));
    bench.makes_room(0, 5);
    assert!(!has_its_target(&ended));
    assert_eq!(bench.short(0), None);
}

#[test]
fn a_folder_built_in_again_since_it_was_cleared_makes_room_again() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 40);
    let ended = bench.built("ended", 1);
    bench.knows("a", &ended, true);
    bench.makes_room(0, 5);
    assert!(!has_its_target(&ended));
    assert_eq!(bench.short(0), Some((2, true)));
    bench.output(&ended.join("target"), 6);
    bench.makes_room(0, 5);
    assert!(!has_its_target(&ended), "a look would leave it for an hour");
}

#[test]
fn work_and_a_running_chats_outputs_stay_however_short_the_disk_is() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let ended = bench.built("ended", 1);
    std::fs::write(ended.join("notes.md"), "nobody committed it").unwrap();
    git(
        &ended,
        &["commit", "-q", "--allow-empty", "-m", "not pushed"],
    );
    let head = git(&ended, &["rev-parse", "HEAD"]).stdout;
    bench.knows("a", &ended, true);
    let building = bench.built("building", 5);
    let mut open = bench.open_in(&building);
    open.builds = true;
    bench.knows(CHAT, &building, false);
    bench.host.open.borrow_mut().push(open);

    bench.makes_room(10, 100_000);

    assert!(!has_its_target(&ended));
    assert!(has_its_target(&building), "a build in progress is kept");
    assert_eq!(
        std::fs::read_to_string(ended.join("notes.md")).unwrap(),
        "nobody committed it"
    );
    assert_eq!(git(&ended, &["rev-parse", "HEAD"]).stdout, head);
    assert_eq!(
        bench.short(10),
        Some((2, false)),
        "still short, and said so"
    );
}

#[test]
fn nothing_goes_where_there_is_room_or_none_could_be_made_or_none_can_be_read() {
    purlis_core::unsteered!();
    let bench = Bench::new(8, 20);
    let ended = bench.built("ended", 4);
    bench.knows("a", &ended, true);

    assert_eq!(bench.short(7), None);
    bench.makes_room(7, 5);
    assert!(has_its_target(&ended), "it fits as it is");

    assert_eq!(bench.short(21), Some((8, false)));
    bench.makes_room(21, 5);
    assert!(has_its_target(&ended), "the whole disk would not hold it");

    bench.disk.unreadable.store(true, Ordering::Relaxed);
    assert_eq!(bench.short(9), None, "not known is not short");
    bench.makes_room(9, 5);
    assert!(has_its_target(&ended));
}

#[test]
fn a_disk_that_says_it_has_no_size_is_not_short() {
    purlis_core::unsteered!();
    let bench = Bench::new(0, 0);
    assert_eq!(bench.short(9), None);
}

#[test]
fn a_look_after_room_was_made_goes_by_the_disks_own_free_space() {
    purlis_core::unsteered!();
    // 5 free of 20 is not low: only the send made it so. Once low, it would stay so until 6.
    let bench = Bench::new(5, 20);
    let one = bench.built("one", 1);
    let two = bench.built("two", 1);
    bench.makes_room(6, 5);
    assert!(
        has_its_target(&one) && has_its_target(&two),
        "used just now"
    );
    bench.look(120);
    assert!(has_its_target(&one) && has_its_target(&two));
}
