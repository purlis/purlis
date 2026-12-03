// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-518: a folder on another disk is removed only by the person, where it stands** (design
//! §3.5 *Where* 3; D14.1): both trash places answer `EXDEV`. The person's Remove appends
//! `in_place` (the root's device and inode, and M0), and the `Deleter` deletes the folder where
//! it stands: `deleting` before its first unlink, `emptied` when it is gone, then steps 12 to 15
//! and `deleted`. A run that dies after `in_place`, after `deleting` or after `emptied` is
//! rolled forward by the next run to the same end. A folder that changed after `in_place` is set
//! aside where it stands, its place under the plane, and nothing of it is deleted. One at
//! neither place rolls forward to `deleted` (design §3.4's recovery row), its bytes not known
//! (0), and what it went to is not touched.

use purlis_core::sweep::{Memory, PlaceRoot, SetAsideWhy, Step, StepKind, Trigger};

use super::super::manifest::plane_and_folder;
use super::three_failed_roll_forwards_set_the_entry_aside::run;
use super::{Bench, Scripted, kinds_of, removed_by_you, steps_of};

/// What a whole removal on another disk writes, in order.
const WHOLE: [StepKind; 7] = [
    StepKind::Marked,
    StepKind::InPlace,
    StepKind::Deleting,
    StepKind::Emptied,
    StepKind::Branch,
    StepKind::Removed,
    StepKind::Deleted,
];

/// The crash points a roll-forward picks up from.
const CRASHED_AFTER: [StepKind; 3] = [StepKind::InPlace, StepKind::Deleting, StepKind::Emptied];

#[test]
fn a_folder_on_another_disk_is_left_for_the_person() {
    purlis_core::unsteered!();

    // The whole removal, in one run.
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().exdev(2));
    let records = Memory::new().unwrap();
    let (swept, spoken) = removed_by_you(&f, "done", &records, &bench);
    let seen = format!("{spoken:?}\n{swept:?}");
    assert_eq!(swept.removed.len(), 1, "{seen}");
    assert_eq!(kinds_of(&records, "done"), WHOLE, "{seen}");
    assert!(!done.exists(), "deleted where it stood");
    assert_eq!(bench.rename.tried(), (2, 0), "nothing was renamed: {seen}");
    let steps = steps_of(&records, "done");
    let Some(Step::InPlace(in_place)) = steps.get(1) else {
        unreachable!()
    };
    assert_eq!(
        in_place.manifest.tree,
        purlis_core::sweep::manifest::digest(&records.manifests()[0].1),
        "M0's tree"
    );
    assert!(in_place.entries > 0);
    assert!(in_place.ino > 0);

    // A run that dies after each forward write, rolled forward by the next.
    let mut crashed = Vec::new();
    let mut dies_after_in_place = None;
    for n in 1..=24 {
        if crashed.len() == CRASHED_AFTER.len() {
            break;
        }
        let (f, done) = plane_and_folder("done");
        let bench = Bench::new(&f, Scripted::default().exdev(2));
        let records = Memory::failing_write_at(n).unwrap();
        removed_by_you(&f, "done", &records, &bench);
        let before = kinds_of(&records, "done");
        let Some(last) = before.last().copied() else {
            continue;
        };
        if !CRASHED_AFTER.contains(&last) || crashed.contains(&last) {
            continue;
        }
        crashed.push(last);
        if last == StepKind::InPlace {
            dies_after_in_place = Some(n);
        }
        records.heal();
        run(&f, &records, &bench, Trigger::ProjectOpened);
        let after = kinds_of(&records, "done");
        assert_eq!(
            after.last(),
            Some(&StepKind::Deleted),
            "crashed after {last:?}: {after:?}"
        );
        for kind in WHOLE {
            assert_eq!(
                after.iter().filter(|k| **k == kind).count(),
                1,
                "crashed after {last:?}: {kind:?} once in {after:?}"
            );
        }
        assert!(!after.contains(&StepKind::Released), "{after:?}");
        assert!(!done.exists(), "crashed after {last:?}: deleted");
    }
    crashed.sort_by_key(|k| CRASHED_AFTER.iter().position(|c| c == k));
    assert_eq!(crashed, CRASHED_AFTER, "every crash point was reached");

    // A change after `in_place` sets it aside where it stands.
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().exdev(2));
    let records = Memory::failing_write_at(dies_after_in_place.expect("found above")).unwrap();
    removed_by_you(&f, "done", &records, &bench);
    assert_eq!(
        kinds_of(&records, "done").last(),
        Some(&StepKind::InPlace),
        "the run died after in_place"
    );
    std::fs::write(done.join("late.md"), "new work\n").unwrap();
    records.heal();
    run(&f, &records, &bench, Trigger::ProjectOpened);
    let steps = steps_of(&records, "done");
    let Some(Step::SetAside { at, why, .. }) = steps.last() else {
        panic!("not set aside: {:?}", kinds_of(&records, "done"));
    };
    assert_eq!(*why, SetAsideWhy::ChangedAfterRemoval);
    assert_eq!(at.at, PlaceRoot::Plane);
    assert_eq!(
        f.plane.canonicalize().unwrap().join(&at.path),
        done.canonicalize().unwrap()
    );
    assert!(!kinds_of(&records, "done").contains(&StepKind::Deleting));
    assert_eq!(
        std::fs::read_to_string(done.join("late.md")).unwrap(),
        "new work\n",
        "nothing of it was deleted"
    );
    // An `in_place` mark whose folder is at neither place: rolled forward, nothing touched.
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().exdev(2));
    let records = Memory::failing_write_at(dies_after_in_place.expect("found above")).unwrap();
    removed_by_you(&f, "done", &records, &bench);
    let elsewhere = f.plane.join("moved-away");
    std::fs::rename(&done, &elsewhere).unwrap();
    records.heal();
    run(&f, &records, &bench, Trigger::ProjectOpened);
    let after = kinds_of(&records, "done");
    assert_eq!(after.last(), Some(&StepKind::Deleted), "{after:?}");
    assert!(!after.contains(&StepKind::SetAside), "{after:?}");
    assert!(
        steps_of(&records, "done")
            .iter()
            .any(|step| matches!(step, Step::Emptied { bytes: 0, .. })),
        "its bytes are not known: {after:?}"
    );
    assert!(
        elsewhere.join("README.md").is_file(),
        "nothing deleted where it went"
    );
}
