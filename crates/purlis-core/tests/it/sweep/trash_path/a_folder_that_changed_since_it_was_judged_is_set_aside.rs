// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-511, through `moved`: a folder that changed since it was judged is not removed** (design
//! §3.4 steps 10 and 11), in a fixed order of steps on a real tree:
//!
//! - a write between M0 and the rename: M1 differs, and the folder goes back with it;
//! - a write after the rename and before M1: the same;
//! - a write inside `target/`, a build's output beside its `Cargo.toml`: no effect, removed;
//! - a `git gc` in the clone between M0 and M1: the folder is back whole, and it is no failure.
//!
//! - a write in the trash entry after `removed` and before the deleting child's walk (A4.1,
//!   R-511's later part, B-16): set aside as `ChangedAfterRemoval`, and nothing is deleted.

use std::path::{Path, PathBuf};

use purlis_core::sweep::{Kept, Memory, StepKind, Swept};

use super::super::super::support::{self, Fixture};
use super::{Bench, Scripted, every_path, kinds_of, removed_by_you};

/// A plane whose clone ignores `target/` and holds a `Cargo.toml`, and its folder `done`.
fn plane_with_a_build() -> (Fixture, PathBuf) {
    let f = support::plane_with_clone("api");
    std::fs::write(f.clone.join(".gitignore"), "target/\n").unwrap();
    std::fs::write(f.clone.join("Cargo.toml"), "[package]\n").unwrap();
    support::git(&f.clone, &["add", ".gitignore", "Cargo.toml"]);
    support::git(&f.clone, &["commit", "-q", "-m", "a build"]);
    let done = super::super::cut(&f.plane, &f.ws, &f.repo, "done");
    std::fs::create_dir_all(done.join("target/debug")).unwrap();
    std::fs::write(done.join("target/debug/app"), "built\n").unwrap();
    (f, done)
}

/// Whether `swept` kept `done` for having changed while it was removed.
fn kept_as_changed(swept: &Swept) -> bool {
    swept.kept.iter().any(|(_, kept)| {
        matches!(kept, Kept::Not(not) if not.why().contains("it changed while purlis was removing it"))
    })
}

/// A write of `late.md` into the folder at `at`.
fn write_late(at: &Path) {
    std::fs::write(at.join("late.md"), "new work\n").unwrap();
}

#[test]
fn a_folder_that_changed_since_it_was_judged_is_set_aside() {
    purlis_core::unsteered!();

    // Before the rename, and after it: put back, with the write.
    for (when, rename) in [
        ("before the rename", Scripted::default().before(write_late)),
        ("after the rename", Scripted::default().after(write_late)),
    ] {
        let (f, done) = plane_with_a_build();
        let bench = Bench::new(&f, rename);
        let records = Memory::new().unwrap();
        let (swept, spoken) = removed_by_you(&f, "done", &records, &bench);
        let seen = format!("{when}: {spoken:?}\n{swept:?}");
        assert!(swept.removed.is_empty(), "{seen}");
        assert!(swept.failed.is_empty(), "{seen}");
        assert!(kept_as_changed(&swept), "{seen}");
        assert_eq!(bench.rename.tried(), (1, 1), "{seen}");
        assert_eq!(
            std::fs::read_to_string(done.join("late.md")).unwrap(),
            "new work\n",
            "{seen}"
        );
        assert_eq!(
            kinds_of(&records, "done"),
            [StepKind::Marked, StepKind::Released],
            "{seen}"
        );
    }

    // Inside `target/`: no effect.
    let (f, done) = plane_with_a_build();
    let bench = Bench::new(
        &f,
        Scripted::default().after(|at| {
            std::fs::write(at.join("target/debug/app"), "built again\n").unwrap();
            std::fs::write(at.join("target/debug/more"), "built\n").unwrap();
        }),
    );
    let records = Memory::new().unwrap();
    let (swept, spoken) = removed_by_you(&f, "done", &records, &bench);
    assert_eq!(swept.removed.len(), 1, "{spoken:?}\n{swept:?}");
    assert!(!done.exists());
    assert!(kinds_of(&records, "done").contains(&StepKind::Deleted));

    // A gc in the clone between M0 and M1: whole, wherever it is, and no failure.
    let (f, done) = plane_with_a_build();
    let paths = every_path(&done);
    let clone = f.clone.clone();
    let bench = Bench::new(
        &f,
        Scripted::default().after(move |_| {
            support::git(&clone, &["gc", "-q", "--prune=now"]);
        }),
    );
    let records = Memory::new().unwrap();
    let (swept, spoken) = removed_by_you(&f, "done", &records, &bench);
    let seen = format!("{spoken:?}\n{swept:?}");
    assert!(swept.failed.is_empty(), "a gc is no failure: {seen}");
    assert!(swept.removed.is_empty(), "back, not removed: {seen}");
    assert!(kept_as_changed(&swept), "{seen}");
    assert_eq!(every_path(&done), paths, "back whole: {seen}");

    // After `removed`, before the child's walk: set aside, nothing deleted.
    let bench = super::super::deleting::Bench::new(&["done"]);
    let (swept, mark) = bench.remove("done");
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    let entry = bench.entry(mark, "done");
    write_late(&entry);
    let paths = every_path(&entry);
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(purlis_core::sweep::Ended::SetAside(
            purlis_core::sweep::SetAsideWhy::ChangedAfterRemoval
        )),
        "{out:?}"
    );
    assert_eq!(every_path(&entry), paths, "nothing deleted");
    assert!(!bench.kinds(mark).contains(&StepKind::Deleting));
}
