// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-138: a folder on another disk waits for the person** (design §3.5 *Where* 3; D14.1): both
//! trash places answer `EXDEV`, so the folder is on neither's disk. The automatic removal moves
//! nothing: it releases its mark with "It is on another disk, so purlis does not remove it by
//! itself.", unlocks git's registration, and proposes the folder as [`Removal::OtherDisk`] for
//! the person to remove. A prune, the brokered one included, is no act of the person's on this
//! folder: it leaves it the same way, and never deletes it where it stands.

use purlis_core::sweep::{Mode, Removal, Step, StepKind, Trigger, said};

use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::{Bench, Scripted, folder, kinds_of, removed_through, steps_of};

#[test]
fn a_folder_on_another_disk_waits_for_the_person() {
    purlis_core::unsteered!();
    for mode in [
        Mode::Auto,
        Mode::Prune {
            dry_run: false,
            keep_branches: true,
            repo: None,
        },
    ] {
        waits_for_the_person(mode);
    }
}

/// A run in `mode` over a folder on neither trash place's disk leaves it for the person.
fn waits_for_the_person(mode: Mode) {
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().exdev(2));
    let records = purlis_core::sweep::Memory::new().unwrap();

    let (swept, spoken) = removed_through(
        &f,
        "done",
        mode.clone(),
        Trigger::ProjectOpened,
        &records,
        &bench,
    );
    let seen = format!("{mode:?}: {spoken:?}\n{swept:?}");

    assert!(swept.removed.is_empty(), "{seen}");
    assert!(
        swept.failed.is_empty(),
        "another disk is no failure: {seen}"
    );
    assert_eq!(
        swept.proposed,
        [(folder(&f, "done"), Removal::OtherDisk)],
        "left for the person: {seen}"
    );
    assert_eq!(
        bench.rename.tried(),
        (2, 0),
        "each place tried once: {seen}"
    );
    assert!(
        done.join("README.md").is_file(),
        "the folder is where it was"
    );
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{seen}"
    );
    let steps = steps_of(&records, "done");
    let Some(Step::Released { why, .. }) = steps.last() else {
        unreachable!()
    };
    assert_eq!(why, said::OTHER_DISK);
    assert_eq!(
        said::OTHER_DISK,
        "It is on another disk, so purlis does not remove it by itself."
    );
    assert!(!locked_by_purlis(&f, "done"), "unlocked: {seen}");
    assert!(records.manifests().is_empty(), "no manifest is kept");
}
