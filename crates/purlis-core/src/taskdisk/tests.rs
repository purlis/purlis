// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const TASK: u32 = 7;
const GB: u64 = 1_000_000_000;
/// A 1 TB disk: its floor is 15 GB, and a step is 5 GB (`docs/disk.md`, D-DISK-7).
const SIZE: u64 = 1_000 * GB;

fn free(gb: u64) -> io::Result<(u64, u64)> {
    Ok((gb * GB, SIZE))
}

#[test]
fn a_disk_that_falls_under_the_floor_is_told_once() {
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, free(16)), Found::Nothing);
    assert_eq!(watch.look(TASK, free(14)), Found::Fell { free: 14 * GB });
    assert_eq!(watch.look(TASK, free(14)), Found::Nothing);
    assert_eq!(watch.look(TASK, free(1)), Found::Nothing);
}

#[test]
fn it_is_told_again_only_after_the_disk_recovered_a_step_past_the_floor() {
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, free(14)), Found::Fell { free: 14 * GB });
    // Over the floor and not a step past it: free space moving about the floor is one fall.
    assert_eq!(watch.look(TASK, free(19)), Found::Nothing);
    assert_eq!(watch.look(TASK, free(14)), Found::Nothing);
    assert_eq!(watch.look(TASK, free(20)), Found::Recovered);
    assert_eq!(watch.look(TASK, free(20)), Found::Nothing);
    assert_eq!(watch.look(TASK, free(2)), Found::Fell { free: 2 * GB });
}

#[test]
fn a_small_disk_is_told_of_by_its_own_floor_and_step() {
    // A 20 GB disk: its floor is 2 GB, and a step is 1 GB.
    let small = |gb: u64| Ok((gb * GB, 20 * GB));
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, small(14)), Found::Nothing);
    assert_eq!(watch.look(TASK, small(2)), Found::Nothing);
    assert_eq!(watch.look(TASK, small(1)), Found::Fell { free: GB });
    // Over the floor and not a step past it.
    assert_eq!(watch.look(TASK, small(2)), Found::Nothing);
    assert_eq!(watch.look(TASK, small(1)), Found::Nothing);
    assert_eq!(watch.look(TASK, small(3)), Found::Recovered);
    assert_eq!(watch.look(TASK, small(1)), Found::Fell { free: GB });
}

#[test]
fn a_disk_that_cannot_be_read_is_neither_full_nor_recovered() {
    let unread = || Err(io::Error::other("no such folder"));
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, unread()), Found::Nothing);
    // A filesystem of no size answered no figure (a stale mount).
    assert_eq!(watch.look(TASK, Ok((0, 0))), Found::Nothing);
    assert_eq!(watch.look(TASK, free(3)), Found::Fell { free: 3 * GB });
    assert_eq!(watch.look(TASK, unread()), Found::Nothing);
    assert_eq!(watch.look(TASK, Ok((0, 0))), Found::Nothing);
    assert_eq!(watch.look(TASK, free(3)), Found::Nothing);
}

#[test]
fn each_task_is_told_of_for_itself_and_a_closed_one_is_forgotten() {
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, free(3)), Found::Fell { free: 3 * GB });
    assert_eq!(watch.look(8, free(3)), Found::Fell { free: 3 * GB });
    watch.forget(TASK);
    assert_eq!(watch.look(TASK, free(3)), Found::Fell { free: 3 * GB });
    assert_eq!(watch.look(8, free(3)), Found::Nothing);
}

#[test]
fn a_task_that_runs_on_under_another_number_is_not_told_of_again() {
    let mut watch = Watch::default();
    assert_eq!(watch.look(TASK, free(3)), Found::Fell { free: 3 * GB });
    watch.followed(TASK, 12);
    assert_eq!(watch.look(12, free(3)), Found::Nothing);
    assert_eq!(watch.look(12, free(30)), Found::Recovered);
}

#[test]
fn free_space_is_said_in_whole_units_and_never_rounded_up() {
    for (bytes, said) in [
        (14_999_999_999, "14 GB"),
        (GB, "1 GB"),
        (999_999_999, "999 MB"),
        (1_000_000, "1 MB"),
        (999_999, "less than 1 MB"),
        (0, "less than 1 MB"),
    ] {
        assert_eq!(free_said(bytes), said);
    }
}

#[test]
fn the_window_says_the_disk_its_free_space_and_what_may_fail() {
    assert_eq!(
        in_window(GB),
        "The disk this task works on is almost full: 1 GB free. Its commands may fail."
    );
}
