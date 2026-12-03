// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-118: every step keeps its direction** (design §3.4, *Every step has a direction*; C4):
//! the person's Remove through the trash, its records failing at each step *n* in turn, as a
//! process that died there would. Before step 10 the folder is where it was; between 10 and 11
//! it is put back (or set aside); from `moved` on only forward steps are written, and never
//! `released`. The same holds where a forward step fails alone and the records stay writable: a
//! Removed line refused, a delete that fails. What recovery then makes of each crash point is
//! A4.2's table test.

use std::io;

use purlis_core::sweep::{Memory, StepKind};

use super::super::manifest::plane_and_folder;
use super::{Bench, Scripted, kinds_of, removed_by_you};

/// The steps a whole removal through the trash writes, in order.
const WHOLE: [StepKind; 6] = [
    StepKind::Marked,
    StepKind::Moved,
    StepKind::Branch,
    StepKind::Removed,
    StepKind::Deleting,
    StepKind::Deleted,
];

#[test]
fn every_step_keeps_its_direction() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for n in 1..=WHOLE.len() + 1 {
        let (f, done) = plane_and_folder("done");
        let bench = Bench::new(&f, Scripted::default());
        let records = Memory::failing_step_at(n).unwrap();
        let (swept, said) = removed_by_you(&f, "done", &records, &bench);
        let kinds = kinds_of(&records, "done");
        let seen = format!("n = {n}: {kinds:?}, {said:?}, {swept:?}");

        let moved = kinds.contains(&StepKind::Moved);
        if moved {
            if kinds
                .iter()
                .skip_while(|k| **k != StepKind::Moved)
                .any(|k| *k == StepKind::Released)
            {
                wrong.push(format!("released after moved: {seen}"));
            }
            if done.exists() {
                wrong.push(format!("moved, yet at its place: {seen}"));
            }
            if kinds != WHOLE[..kinds.len()] {
                wrong.push(format!("not the forward steps in order: {seen}"));
            }
        } else if !done.join("README.md").is_file() {
            wrong.push(format!("never moved, yet not at its place: {seen}"));
        }
        if kinds.contains(&StepKind::Released) && !done.join("README.md").is_file() {
            wrong.push(format!("released, yet not at its place: {seen}"));
        }
        // Each step fails in turn: the one at n is never written.
        if n <= WHOLE.len() && kinds.len() >= n {
            wrong.push(format!("step {n} was written all the same: {seen}"));
        }
        if n > WHOLE.len() && kinds != WHOLE {
            wrong.push(format!("the whole removal is not as listed: {seen}"));
        }
    }

    // A forward step that fails alone, the records writable after it: still no `released`.
    for refused in ["removed", "delete"] {
        let (f, done) = plane_and_folder("done");
        let bench = Bench::new(&f, Scripted::default());
        let records = Memory::new().unwrap();
        match refused {
            "removed" => records.removed_fails(Some(io::ErrorKind::PermissionDenied)),
            _ => bench.deleter.failing(Some(io::ErrorKind::PermissionDenied)),
        }
        let (swept, said) = removed_by_you(&f, "done", &records, &bench);
        let kinds = kinds_of(&records, "done");
        let seen = format!("{refused} refused: {kinds:?}, {said:?}, {swept:?}");
        if !kinds.contains(&StepKind::Moved) {
            wrong.push(format!("never moved: {seen}"));
        }
        if kinds.contains(&StepKind::Released) {
            wrong.push(format!("released after moved: {seen}"));
        }
        if done.exists() {
            wrong.push(format!("moved, yet at its place: {seen}"));
        }
    }

    // A `moved` line that reached the records and then answered an error: the folder is in the
    // trash, so it is never put back and no `released` follows; the next run rolls it forward.
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = Memory::kept_then_failing_at(2).unwrap();
    let (swept, said) = removed_by_you(&f, "done", &records, &bench);
    let kinds = kinds_of(&records, "done");
    let seen = format!("moved kept, then refused: {kinds:?}, {said:?}, {swept:?}");
    if kinds.contains(&StepKind::Released) {
        wrong.push(format!("released after moved: {seen}"));
    }
    if done.exists() || bench.rename.tried().1 > 0 {
        wrong.push(format!("put back after moved: {seen}"));
    }
    super::three_failed_roll_forwards_set_the_entry_aside::run(
        &f,
        &records,
        &bench,
        purlis_core::sweep::Trigger::ProjectOpened,
    );
    let kinds = kinds_of(&records, "done");
    if kinds.last() != Some(&StepKind::Deleted) || kinds.contains(&StepKind::Released) {
        wrong.push(format!("not rolled forward to deleted: {kinds:?}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
