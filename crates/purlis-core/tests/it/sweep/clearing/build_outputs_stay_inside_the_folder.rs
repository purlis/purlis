// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-543** (design §12's five cases): a parent component swapped for a link between listing and
//! rename; an output another folder links into; an output a build is still writing;
//! `.claude/.cc-writes` never cleared; a chat writing during the clearing's delete is not
//! refused. And a path outside the folder is refused, however it is spelled.

use std::path::{Path, PathBuf};

use purlis_core::sweep::clearing::{InUse, NotCleared};
use purlis_core::sweep::{Cleared, Ended, Records as _};

use super::{Ask, Bench, MountedAt};

/// `path` stays, for `why`, and nothing went.
fn stays(cleared: &Cleared, path: &Path, why: NotCleared) {
    assert_eq!(cleared.entries, Vec::<PathBuf>::new(), "{cleared:?}");
    assert_eq!(cleared.refused, [(path.to_path_buf(), why)]);
}

#[test]
fn a_path_outside_the_folder_is_refused() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one", "two"]);
    let ours = bench.build("one", "target");
    let theirs = bench.build("two", "target");
    let one = bench.at("one");
    for path in [
        theirs.clone(),
        one.join("../two/target"),
        one.clone(),
        PathBuf::from("target"),
    ] {
        let cleared = bench.clear(&Ask::default(), std::slice::from_ref(&path), bench.later());
        stays(&cleared, &path, NotCleared::Outside);
    }
    assert!(theirs.join("made.txt").is_file());
    assert!(ours.join("made.txt").is_file());
}

#[test]
fn a_parent_swapped_for_a_link_between_listing_and_rename_is_refused() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one", "two"]);
    let ours = bench.build("one", "app/target");
    let theirs = bench.build("two", "app/target");
    let now = bench.since_changed(&theirs, 120);
    let (app, away) = (bench.at("one").join("app"), bench.at("one").join("away"));
    let other = bench.at("two").join("app");
    let cleared = bench.clear(
        &Ask {
            midway: Some(Box::new(move || {
                std::fs::rename(&app, &away).unwrap();
                std::os::unix::fs::symlink(&other, &app).unwrap();
            })),
            ..Ask::default()
        },
        std::slice::from_ref(&ours),
        now,
    );
    stays(&cleared, &ours, NotCleared::Link);
    assert!(theirs.join("made.txt").is_file());
    assert!(bench.at("one").join("away/target/made.txt").is_file());
}

#[test]
fn an_output_another_folder_links_into_stays() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["node_modules"]);
    let one = bench.at("one");
    let modules = one.join("node_modules");
    let keeping = |keep: PathBuf| {
        bench.clear(
            &Ask {
                keep: vec![keep],
                ..Ask::default()
            },
            std::slice::from_ref(&modules),
            bench.later(),
        )
    };
    // Linked whole, linked into, and in a folder linked whole.
    for keep in [modules.clone(), modules.join("debug"), one.clone()] {
        stays(&keeping(keep), &modules, NotCleared::LinkedInto);
    }
    // A neighbour whose name only begins alike keeps nothing.
    let cleared = keeping(one.join("node_modules-kept"));
    assert_eq!(cleared.entries, [modules], "{cleared:?}");
}

/// A folder mounted in an output may be on the same disk (a bind mount), so its device says
/// nothing: only the mount table does. Asked before the rename, and by the child again.
#[test]
fn an_output_with_a_mount_in_it_is_never_entered() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let target = bench.at("one").join("target");
    let now = bench.later();
    let mounted = Ask {
        mounted: MountedAt(Some(target.join("debug"))),
        ..Ask::default()
    };
    let cleared = bench.clear(&mounted, std::slice::from_ref(&target), now);
    stays(&cleared, &target, NotCleared::OnAnotherDevice);
    assert!(target.join("made.txt").is_file());

    // Mounted after it was judged: it goes to the trash with its output, and nothing is emptied.
    let cleared = bench.clear(&Ask::default(), std::slice::from_ref(&target), now);
    assert_eq!(cleared.entries, [target], "{cleared:?}");
    let mark = bench.handed()[0];
    let entry = bench.state.join("trash").join(mark.to_string());
    let output = entry.join("0-target");
    let out = bench.child_among(mark, now, &MountedAt(Some(output.join("debug"))));
    assert!(matches!(out.ended, Some(Ended::Later(_))), "{out:?}");
    assert!(output.join("made.txt").is_file());
    // Unmounted, it goes.
    assert_eq!(bench.child(mark, now).ended, Some(Ended::Deleted(4)));
    assert!(!entry.exists());
}

#[test]
fn an_output_a_build_is_still_writing_stays() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let target = bench.at("one").join("target");
    let now = bench.later();
    // The build writes as the host answers: its times are read after that.
    let written = target.join("new.rlib");
    let cleared = bench.clear(
        &Ask {
            midway: Some(Box::new(move || {
                let file = std::fs::File::create(&written).unwrap();
                file.set_modified(now.into()).unwrap();
            })),
            ..Ask::default()
        },
        std::slice::from_ref(&target),
        now,
    );
    stays(&cleared, &target, NotCleared::InUse(InUse::Changed));
    assert!(target.join("new.rlib").is_file());
}

#[test]
fn the_harness_s_own_folder_is_never_cleared() {
    purlis_core::unsteered!();
    let bench = Bench::built(&[".claude/.cc-writes"]);
    let harness = bench.at("one").join(".claude/.cc-writes");
    let cleared = bench.clear(
        &Ask::default(),
        std::slice::from_ref(&harness),
        bench.since_changed(&harness, 120),
    );
    stays(&cleared, &harness, NotCleared::Harness);
    assert!(harness.join("made.txt").is_file());
}

#[test]
fn a_chat_writing_during_the_clearing_s_delete_is_not_refused() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let target = bench.at("one").join("target");
    let now = bench.later();
    let cleared = bench.clear(&Ask::default(), std::slice::from_ref(&target), now);
    assert_eq!(cleared.entries, [target], "{cleared:?}");
    let handed = bench.handed();
    let [mark] = handed[..] else {
        panic!("one mark handed on: {handed:?}")
    };

    // Moved and not deleted yet: the folder is not one being removed, a chat takes it for its
    // commit, and it builds again.
    assert!(!bench.records.being_removed(&bench.folder("one")).unwrap());
    bench.claimed(now);
    let again = bench.build("one", "target");
    let out = bench.child(mark, now);
    assert_eq!(out.ended, Some(Ended::Deleted(4)), "{out:?}");
    assert!(again.join("made.txt").is_file(), "the new build stays");
}
