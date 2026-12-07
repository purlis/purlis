// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-144, R-145 for a folder deleted in place** (the #8881 review): a folder on another disk
//! is deleted where it stands, in the project, where anything may write while it goes.
//!
//! - A file written in it after the walk compared it, while it is deleted, is never deleted:
//!   each unlink is checked against its kept line first, and one added since stops the delete,
//!   which sets what is left aside.
//! - The project's folder that holds it is never made writable: where that folder refuses the
//!   last `rmdir`, its mode is as it was, and the empty folder is kept and set aside, with why.
//! - A delete that stops puts back the mode of every folder of it that it made writable and
//!   that still stands, the folder itself and one below it, as the person had them: also where
//!   the last `rmdir` is refused, and where the emptied folder is no longer the one removed.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::{Ended, Scope, StepKind, TrashPath, Trigger};

use super::super::trash_path::Scripted;
use super::super::{How, swept_as};
use super::Bench;

/// A bench whose clone holds two committed files, with its folder `done`, which neither trash
/// place's disk holds, and the folder's path.
fn in_place() -> (Bench, PathBuf) {
    in_place_with(&[("a.txt", "a\n"), ("z.txt", "z\n")])
}

/// [`in_place`], the clone holding `files`.
fn in_place_with(files: &[(&str, &str)]) -> (Bench, PathBuf) {
    let at = std::sync::Mutex::new(None);
    let mut bench = Bench::with(&["done"], files, |done| {
        *at.lock().unwrap() = Some(done.to_path_buf());
    });
    bench.rename = Scripted::default().exdev(2);
    let done = at.into_inner().unwrap().unwrap();
    (bench, done)
}

/// The person's Remove of `done`, deleting through `deleter`: whether it ran to its end.
fn removed(bench: &Bench, deleter: &HeldWalk<'_>) -> bool {
    let path = TrashPath {
        places: bench.places(),
        rename: &bench.rename,
        deleter,
        time: &bench.clock,
        queue: Some(&bench.handed),
    };
    let how = How {
        trigger: Trigger::You,
        mounts: None,
        trash: Some(&path),
    };
    let records = bench.records();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        swept_as(
            &bench.f.plane,
            Scope::Folders(vec![bench.folder("done")]),
            super::super::removal::you(),
            &records,
            &OpenChats::nobody,
            &how,
        )
    }))
    .is_ok()
}

/// The one mark of the bench's state.
fn the_mark(bench: &Bench) -> ulid::Ulid {
    std::fs::read_dir(bench.state.join("removing"))
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_suffix(".jsonl")
                .filter(|id| !id.contains('.'))
                .map(|id| ulid::Ulid::from_string(id).unwrap())
        })
        .next()
        .expect("its mark")
}

fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn an_in_place_folder_is_deleted_only_as_it_was_judged() {
    purlis_core::unsteered!();

    // A file written while it goes: never deleted.
    let (bench, done) = in_place();
    let late = done.join("b-late.md");
    let write = {
        let late = late.clone();
        move || std::fs::write(&late, "the person's new work\n").unwrap()
    };
    assert!(removed(&bench, &HeldWalk::new().midway(write)));
    let mark = the_mark(&bench);
    assert_eq!(
        std::fs::read_to_string(&late).unwrap(),
        "the person's new work\n",
        "a file written while it went is never deleted"
    );
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Emptied), "{kinds:?}");
    assert!(!kinds.contains(&StepKind::Deleted), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&StepKind::SetAside), "{kinds:?}");

    // The project's folder around it read-only: never made writable, the empty folder kept.
    let (bench, done) = in_place();
    assert!(!removed(
        &bench,
        &HeldWalk::new().midway(|| panic!("the app dies here"))
    ));
    let mark = the_mark(&bench);
    assert_eq!(bench.kinds(mark).last(), Some(&StepKind::InPlace));
    let parent = done.parent().unwrap().to_path_buf();
    let was = mode_of(&parent);
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = bench.child(mark);
    let after = mode_of(&parent);
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(was)).unwrap();
    assert_eq!(
        after, 0o555,
        "the project's folder is never made writable: {out:?}"
    );
    assert!(
        matches!(out.ended, Some(Ended::SetAside(_))),
        "kept, and why said: {out:?}"
    );
    assert!(done.is_dir(), "the empty folder stays");
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Emptied), "{kinds:?}");

    // Read-only folders, made writable to unlink in, then a file written in one: the delete
    // stops, and both modes are put back.
    let (bench, done) = in_place_with(&[("a.txt", "a\n"), ("c/f.txt", "f\n")]);
    let c = done.join("c");
    for dir in [&c, &done] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    }
    let write = {
        let c = c.clone();
        move || {
            std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(c.join("g-late.md"), "the person's new work\n").unwrap();
            std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o555)).unwrap();
        }
    };
    assert!(removed(&bench, &HeldWalk::new().midway(write)));
    let modes = (mode_of(&done), mode_of(&c));
    for dir in [&done, &c] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(modes, (0o555, 0o555), "the modes the person had");
    assert!(c.join("g-late.md").is_file());
    let kinds = bench.kinds(the_mark(&bench));
    assert_eq!(kinds.last(), Some(&StepKind::SetAside), "{kinds:?}");

    // A read-only folder in a read-only project folder: emptied, its `rmdir` refused, and its
    // mode put back.
    let (bench, done) = in_place();
    let parent = done.parent().unwrap().to_path_buf();
    let mark = stopped_before_deleting(&bench);
    let was = mode_of(&parent);
    std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = bench.child(mark);
    let after = mode_of(&done);
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(was)).unwrap();
    std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(after, 0o555, "the mode the person had: {out:?}");
    assert!(
        matches!(out.ended, Some(Ended::SetAside(_))),
        "kept, and why said: {out:?}"
    );

    // A read-only folder, emptied, then swapped for another before its `rmdir`: the delete
    // stops, and the emptied folder's mode is put back.
    let (bench, done) = in_place();
    let mark = stopped_before_deleting(&bench);
    std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o555)).unwrap();
    let moved = done.with_file_name("done-was");
    let swap = {
        let (done, moved) = (done.clone(), moved.clone());
        move || {
            std::fs::rename(&done, &moved).unwrap();
            std::fs::create_dir(&done).unwrap();
        }
    };
    let out = bench.child_with(mark, &HeldWalk::new().emptied(swap));
    let after = mode_of(&moved);
    std::fs::set_permissions(&moved, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(after, 0o555, "the mode the person had: {out:?}");
    assert!(done.is_dir(), "the folder in its place stays");
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Deleted), "{kinds:?}");
}

/// The person's Remove of `done`, its app gone before the child deletes: its mark.
fn stopped_before_deleting(bench: &Bench) -> ulid::Ulid {
    assert!(!removed(
        bench,
        &HeldWalk::new().midway(|| panic!("the app dies here"))
    ));
    let mark = the_mark(bench);
    assert_eq!(bench.kinds(mark).last(), Some(&StepKind::InPlace));
    mark
}
