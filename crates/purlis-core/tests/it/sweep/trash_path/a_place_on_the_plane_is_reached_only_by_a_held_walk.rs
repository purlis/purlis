// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A place on the plane is reached only by a held walk** (A3b.2, `PlaceRoot::Plane`; the
//! `repos` ruling of 2026-12-03 on instruction 269): a place below the project's root is a plain
//! relative path, opened part by part through held descriptors, `O_NOFOLLOW`. A forged `..`, an
//! absolute path, an empty one, or a link anywhere on the way is refused, never followed. An
//! `in_place` removal whose way to its folder came to hold a link sets the folder aside as
//! `Unexpected` and deletes nothing, though the link leads to the very folder judged.

use std::path::Path;

use purlis_core::sweep::{Memory, Place, PlaceRoot, SetAsideWhy, Step, StepKind, Trigger};

use super::super::manifest::plane_and_folder;
use super::three_failed_roll_forwards_set_the_entry_aside::run;
use super::{Bench, Scripted, kinds_of, removed_by_you, steps_of};

/// A place below the plane.
fn on_the_plane(path: &str) -> Place {
    Place {
        at: PlaceRoot::Plane,
        path: path.to_owned(),
    }
}

/// `.worktrees/<repo>` of `done`'s folder moved aside and a link left in its place, to it.
fn linked_on_the_way(done: &Path) -> std::path::PathBuf {
    let repo_dir = done.parent().unwrap();
    let real = repo_dir.with_file_name("api-real");
    std::fs::rename(repo_dir, &real).unwrap();
    std::os::unix::fs::symlink(&real, repo_dir).unwrap();
    real
}

#[test]
fn a_place_on_the_plane_is_reached_only_by_a_held_walk() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let plane = f.plane.canonicalize().unwrap();
    let below = done
        .canonicalize()
        .unwrap()
        .strip_prefix(&plane)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();

    // The control: the plain place opens, as the folder it names.
    let held = on_the_plane(&below).open_held(&plane).expect("its folder");
    assert_eq!(held.identity().unwrap(), {
        use std::os::unix::fs::MetadataExt as _;
        let found = done.symlink_metadata().unwrap();
        (found.dev(), found.ino())
    });

    // A forged `..`, an absolute path and an empty one are refused.
    for forged in [
        format!("{below}/../done"),
        "../outside".to_owned(),
        done.display().to_string(),
        String::new(),
    ] {
        assert!(
            on_the_plane(&forged).open_held(&plane).is_err(),
            "{forged:?} was opened"
        );
    }

    // A link on the way is refused, though the path leads to the folder.
    linked_on_the_way(&done);
    assert!(
        done.join("README.md").is_file(),
        "the path still leads there"
    );
    assert!(on_the_plane(&below).open_held(&plane).is_err());
}

#[test]
fn an_in_place_removal_through_a_link_sets_the_folder_aside() {
    purlis_core::unsteered!();
    // A run that dies straight after its `in_place` line.
    let mut found = None;
    for n in 1..=24 {
        let (f, done) = plane_and_folder("done");
        let bench = Bench::new(&f, Scripted::default().exdev(2));
        let records = Memory::failing_write_at(n).unwrap();
        removed_by_you(&f, "done", &records, &bench);
        if kinds_of(&records, "done").last() == Some(&StepKind::InPlace) {
            found = Some((f, done, bench, records));
            break;
        }
    }
    let (f, done, bench, records) = found.expect("a run that died after in_place");

    let real = linked_on_the_way(&done);
    let asked_before = bench.deleter.calls();
    records.heal();
    run(&f, &records, &bench, Trigger::ProjectOpened);

    let steps = steps_of(&records, "done");
    assert!(
        matches!(
            steps.last(),
            Some(Step::SetAside {
                why: SetAsideWhy::Unexpected,
                ..
            })
        ),
        "{:?}",
        kinds_of(&records, "done")
    );
    assert!(!kinds_of(&records, "done").contains(&StepKind::Deleting));
    assert_eq!(
        bench.deleter.calls(),
        asked_before,
        "nothing more was asked deleted"
    );
    assert!(real.join("done/README.md").is_file(), "nothing deleted");
}
