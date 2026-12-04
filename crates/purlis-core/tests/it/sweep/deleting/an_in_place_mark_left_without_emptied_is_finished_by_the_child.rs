// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Ruling D28.34, as narrowed: the child takes an `in_place` mark only in recovery.** The
//! person's Remove of a folder on another disk deletes it where it stands, in-process under the
//! core's lock, and hands nothing on. An app that died after `in_place`, before `emptied`, leaves
//! the mark for the child: given its id, the child deletes the folder by identity where it
//! stands and writes `emptied`, and runs no git, so `removed` stays the app's.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::{Ended, Scope, StepKind, TrashPath, Trigger};

use super::super::trash_path::Scripted;
use super::super::{How, swept_as};
use super::Bench;

#[test]
fn an_in_place_mark_left_without_emptied_is_finished_by_the_child() {
    purlis_core::unsteered!();
    let at = std::sync::Mutex::new(None);
    let mut bench = Bench::with(&["done"], &[], |done| {
        *at.lock().unwrap() = Some(done.to_path_buf());
    });
    let done = at.into_inner().unwrap().unwrap();
    // Neither trash place is on its disk.
    bench.rename = Scripted::default().exdev(2);

    // The app dies after `in_place`, in its walk, before `deleting`.
    let dies = HeldWalk::new().midway(|| panic!("the app dies here"));
    let path = TrashPath {
        places: bench.places(),
        rename: &bench.rename,
        deleter: &dies,
        time: &bench.clock,
        queue: Some(&bench.handed),
    };
    let how = How {
        trigger: Trigger::You,
        mounts: None,
        trash: Some(&path),
    };
    let records = bench.records();
    let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        swept_as(
            &bench.f.plane,
            Scope::Folders(vec![bench.folder("done")]),
            super::super::removal::you(),
            &records,
            &OpenChats::nobody,
            &how,
        )
    }));
    assert!(died.is_err(), "the app died");
    assert!(
        bench.handed.marks().is_empty(),
        "an in_place mark is never handed on"
    );
    assert!(done.join("README.md").is_file());
    let mark = std::fs::read_dir(bench.state.join("removing"))
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_suffix(".jsonl")
                .filter(|id| !id.contains('.'))
                .map(|id| ulid::Ulid::from_string(id).unwrap())
        })
        .next()
        .expect("its mark");
    let kinds = bench.kinds(mark);
    assert_eq!(kinds.last(), Some(&StepKind::InPlace), "{kinds:?}");

    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!done.exists(), "deleted where it stood");
    let after = bench.kinds(mark);
    assert_eq!(after.last(), Some(&StepKind::Emptied), "{after:?}");
    assert!(
        !after.contains(&StepKind::Removed),
        "git is the app's: {after:?}"
    );

    // Once emptied, the rest is the app's: the child does nothing more.
    let again = bench.child(mark);
    assert!(matches!(again.ended, Some(Ended::Nothing(_))), "{again:?}");
    assert_eq!(bench.kinds(mark), after);
}
