// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-116, and R-547's later part: a failed rename back sets the entry aside with its
//! manifest** (design §3.4 step 11): a write between M0 and M1, then a rename back that fails.
//! The entry is set aside where it is, as `CouldNotPutBack(why)`, with a `set_aside` line naming
//! its place; nothing writes `released` while the folder is in the trash. M0's tree manifest is
//! kept, as `<mark>.manifest`, so **Delete it…** lists what changed (M4), and git's registration
//! stays locked for **Put it back**.

use purlis_core::sweep::{FailWhy, Place, PlaceRoot, Removal, SetAsideWhy, Step, StepKind, said};

use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::{Bench, Scripted, kinds_of, mark_of, removed_by_you, steps_of};

#[test]
fn a_failed_rename_back_sets_the_entry_aside_with_its_manifest() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let rename = Scripted::default()
        .after(|entry| std::fs::write(entry.join("late.md"), "new work\n").unwrap())
        .back_fails();
    let bench = Bench::new(&f, rename);
    let records = purlis_core::sweep::Memory::new().unwrap();

    let (swept, said_) = removed_by_you(&f, "done", &records, &bench);
    let said_ = format!("{said_:?}\n{swept:?}");

    let mark = mark_of(&records, "done");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::SetAside],
        "set aside, never released: {said_}"
    );
    let place = Place {
        at: PlaceRoot::State,
        path: format!("trash/{}/done", mark.id),
    };
    let steps = steps_of(&records, "done");
    let Some(Step::SetAside { at, why, .. }) = steps.last() else {
        unreachable!()
    };
    assert_eq!(*at, place, "{said_}");
    let SetAsideWhy::CouldNotPutBack(FailWhy::NoPermission(_)) = why else {
        panic!("not CouldNotPutBack(NoPermission): {why:?}");
    };

    let entry = bench.entry(mark.id, "done");
    assert!(!done.exists(), "the folder is not at its place");
    assert_eq!(
        std::fs::read_to_string(entry.join("late.md")).unwrap(),
        "new work\n",
        "the entry stands in the trash, new work and all"
    );

    // M0's tree is kept: what the folder held before the write, so the write is listed.
    let kept = records.manifests();
    assert_eq!(kept.len(), 1, "{said_}");
    assert_eq!(kept[0].0, mark.id);
    let lines = String::from_utf8(kept[0].1.clone()).unwrap();
    assert!(lines.contains("\"README.md\""), "{lines}");
    assert!(!lines.contains("late.md"), "M0's, not M1's: {lines}");

    assert!(
        locked_by_purlis(&f, "done"),
        "git's registration stays locked while the entry is set aside"
    );
    let path = entry.display().to_string();
    assert!(
        swept.proposed.iter().any(|(_, removal)| *removal
            == Removal::SetAside {
                why: why.clone(),
                path: path.clone(),
            }),
        "{said_}"
    );
    assert!(
        said::set_aside(why, &path).starts_with(
            "purlis moved this folder aside and could not finish: purlis may not change it:"
        ),
        "{}",
        said::set_aside(why, &path)
    );
}
