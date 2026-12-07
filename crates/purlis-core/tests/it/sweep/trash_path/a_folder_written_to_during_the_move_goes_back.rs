// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-116: a folder written to during the move goes back** (design §3.4 step 11): a write
//! between M0 and M1, in the folder once it is in the trash, makes M1 differ. The folder is
//! renamed back to its place with what was written, git's registration is unlocked, and the
//! mark ends `released` with "it changed while purlis was removing it". Nothing is `moved`.

use purlis_core::sweep::{Kept, Step, StepKind};

use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::{Bench, Scripted, kinds_of, removed_by_you, steps_of};

#[test]
fn a_folder_written_to_during_the_move_goes_back() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let rename = Scripted::default().after(|entry| {
        std::fs::write(entry.join("late.md"), "written while it moved\n").unwrap();
    });
    let bench = Bench::new(&f, rename);
    let records = purlis_core::sweep::Memory::new().unwrap();

    let (swept, said) = removed_by_you(&f, "done", &records, &bench);

    let said = format!("{said:?}\n{swept:?}");
    assert!(swept.removed.is_empty(), "{said}");
    assert!(swept.failed.is_empty(), "a change is no failure: {said}");
    assert!(
        swept.kept.iter().any(|(_, kept)| matches!(
            kept,
            Kept::Not(not) if not.why().contains("it changed while purlis was removing it")
        )),
        "kept, saying why: {said}"
    );
    assert_eq!(bench.rename.tried(), (1, 1), "moved once, and back: {said}");
    assert_eq!(
        std::fs::read_to_string(done.join("late.md")).unwrap(),
        "written while it moved\n",
        "the folder is back at its place with what was written"
    );
    assert!(done.join("README.md").is_file(), "{said}");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{said}"
    );
    let steps = steps_of(&records, "done");
    let Some(Step::Released { why, .. }) = steps.last() else {
        unreachable!()
    };
    assert_eq!(why, "it changed while purlis was removing it");
    assert!(
        !locked_by_purlis(&f, "done"),
        "git's registration is unlocked: {said}"
    );
    assert!(
        records.manifests().is_empty(),
        "a released mark keeps no manifest"
    );
    assert!(
        !bench
            .state
            .join("trash")
            .read_dir()
            .is_ok_and(|mut d| d.any(|e| e.unwrap().file_type().unwrap().is_dir())),
        "no mark folder is left in the trash"
    );
}

/// **R-157: the person's prune says it in design §3.6's words**, "Kept {x}: it changed while
/// purlis was removing it.", with its full stop and no size.
#[test]
fn a_prune_says_a_folder_written_to_during_the_move_in_the_design_s_words() {
    use purlis_core::sweep::{Mode, Trigger};

    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let rename = Scripted::default().after(|entry| {
        std::fs::write(entry.join("late.md"), "written while it moved\n").unwrap();
    });
    let bench = Bench::new(&f, rename);
    let records = purlis_core::sweep::Memory::new().unwrap();
    let prune = Mode::Prune {
        dry_run: false,
        keep_branches: true,
        repo: None,
    };

    let (swept, said) = super::removed_through(&f, "done", prune, Trigger::You, &records, &bench);

    let seen = format!("{said:?}\n{swept:?}");
    assert!(done.join("late.md").is_file(), "back at its place: {seen}");
    assert!(
        said.iter()
            .any(|line| line == "Kept api · done: it changed while purlis was removing it."),
        "{seen}"
    );
}
