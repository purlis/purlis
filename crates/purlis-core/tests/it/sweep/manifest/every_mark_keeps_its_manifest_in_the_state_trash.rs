// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-110: the tree manifest is kept at `<state>/trash/<mark>.manifest`** (design §3.4, D14.1,
//! D24.9): written and synced at step 8, before anything moves, whichever trash place the entry
//! then lands in (the app state's, the project's after one `EXDEV`, or none: on another disk it
//! is removed in place); bound by its digest, so a tampered one fails it; and where it cannot
//! be written, the mark ends `released` with the folder in place and nothing moved.

use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::trash::{self, Landed};
use purlis_core::sweep::{Scope, StepKind, manifest};

use super::super::super::support::Fixture;
use super::super::swept;
use super::super::trash::{Exdev, WS, laid, names};
use super::{folder, locked_by_purlis, plane_and_folder};

/// A mark of the trash tests' places.
fn mark(n: u128) -> ulid::Ulid {
    ulid::Ulid::from_parts(1_764_000_000_000, n)
}

#[test]
fn every_mark_keeps_its_manifest_in_the_state_trash() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    // No EXDEV: the app state's trash; one: the project's; two: another disk, in place.
    for (exdev, lands) in [(0, "State"), (1, "Project"), (2, "in place")] {
        let l = laid();
        let piece = format!("fix-{exdev}");
        let entry = l.folder("api", &piece);
        let id = mark(u128::from(exdev as u8));
        let lines = format!("{{\"p\":\"notes.md\",\"of\":\"{piece}\"}}\n");
        trash::keep_manifest(&l.state, id, lines.as_bytes()).expect("kept");
        let landed = trash::move_in(&l.places(), WS, &entry, id, &Exdev::times(exdev)).unwrap();
        match (&landed, lands) {
            (Landed::Trash { place, .. }, "State" | "Project")
                if format!("{:?}", place.at) == lands => {}
            (Landed::OtherDisk, "in place") => {}
            other => wrong.push(format!("{exdev} EXDEV: landed {other:?}")),
        }
        let kept = l.state.join("trash").join(trash::manifest_name(id));
        let tree = manifest::digest(lines.as_bytes());
        match trash::kept_manifest(&l.state, id, &tree) {
            Ok(read) if read == lines.as_bytes() && kept.is_file() => {}
            other => wrong.push(format!("{lands}: the kept manifest reads {other:?}")),
        }
        // Never beside the entry, in the place it landed in.
        for place in [&l.project_state, &l.state] {
            let beside = place.join("trash").join(id.to_string());
            if names(&beside)
                .iter()
                .any(|name| name.ends_with(".manifest"))
            {
                wrong.push(format!(
                    "{lands}: a manifest beside the entry in {}",
                    beside.display()
                ));
            }
        }
        if names(&l.project_state.join("trash"))
            .iter()
            .any(|name| name.ends_with(".manifest"))
        {
            wrong.push(format!("{lands}: a manifest in the project's trash"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_tampered_manifest_fails_its_digest() {
    purlis_core::unsteered!();
    let l = laid();
    let id = mark(4);
    let lines = b"{\"p\":\"notes.md\"}\n";
    trash::keep_manifest(&l.state, id, lines).unwrap();
    let tree = manifest::digest(lines);
    assert!(trash::kept_manifest(&l.state, id, &tree).is_ok());

    // One byte changed since step 8: the digest it is bound by refuses it.
    let kept = l.state.join("trash").join(trash::manifest_name(id));
    std::fs::write(&kept, b"{\"p\":\"notes.mD\"}\n").unwrap();
    let read = trash::kept_manifest(&l.state, id, &tree);
    assert_eq!(
        read.as_ref().map_err(std::io::Error::kind).err(),
        Some(std::io::ErrorKind::InvalidData),
        "{read:?}"
    );
    assert!(manifest::bound(b"{\"p\":\"notes.mD\"}\n", &tree).is_err());
    // A second keep of the same mark never replaces the first.
    assert!(trash::keep_manifest(&l.state, id, lines).is_err());
}

/// The project's app state, made as a prune makes it, and its records.
fn state_of(f: &Fixture) -> (std::path::PathBuf, StateRecords) {
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&f.plane, false, false, now).expect("the state is made");
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    let records = StateRecords::at(&state);
    (state, records)
}

#[test]
fn a_removal_keeps_its_manifest_in_the_state_trash() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let (state, records) = state_of(&f);
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept(&f.plane, scope, super::super::removal::you(), &records);
    assert!(!done.exists(), "{said:?}\n{swept:?}");
    let kept: Vec<String> = names(&state.join("trash"))
        .into_iter()
        .filter(|name| name.ends_with(".manifest"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let text = std::fs::read_to_string(state.join("trash").join(&kept[0])).unwrap();
    assert!(text.contains("\"p\":\"README.md\""), "{text}");
    assert!(text.starts_with("{\"root\":"), "{text}");
}

#[test]
fn an_unwritable_manifest_releases_the_mark_in_place() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let (state, records) = state_of(&f);
    // The trash's place is no folder: nothing can be kept there.
    std::fs::write(state.join("trash"), "not a folder\n").unwrap();
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept(&f.plane, scope, super::super::removal::you(), &records);
    let said = format!("{said:?}\n{swept:?}");

    assert!(done.join("README.md").is_file(), "{said}");
    assert!(swept.removed.is_empty(), "{said}");
    let ids = super::super::removal::marks_in(&records, "done");
    assert_eq!(ids.len(), 1, "{said}");
    assert_eq!(
        super::super::removal::kinds_in(&records, ids[0]),
        [StepKind::Marked, StepKind::Released],
        "{said}"
    );
    assert!(!locked_by_purlis(&f, "done"), "{said}");
    // Nothing moved: no trash entry anywhere.
    assert!(std::fs::read(state.join("trash")).is_ok_and(|b| b == b"not a folder\n"));
}

#[test]
fn a_mark_released_before_the_move_lets_its_manifest_go() {
    // Kept at step 8, then a fresh `index.lock` in its git record keeps the folder at step 9:
    // its mark is released with the folder in place, and its manifest goes with it, since
    // nothing moved for it to stand for.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let (state, records) = state_of(&f);
    std::fs::write(super::record_of(&f, "done").join("index.lock"), "").unwrap();
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept(&f.plane, scope, super::super::removal::you(), &records);
    let said = format!("{said:?}\n{swept:?}");
    assert!(done.join("README.md").is_file(), "{said}");
    let ids = super::super::removal::marks_in(&records, "done");
    assert_eq!(ids.len(), 1, "{said}");
    assert_eq!(
        super::super::removal::kinds_in(&records, ids[0]),
        [StepKind::Marked, StepKind::Released],
        "{said}"
    );
    // It was kept (the trash folder was made for it), and is gone.
    assert!(state.join("trash").is_dir(), "{said}");
    let left: Vec<String> = names(&state.join("trash"))
        .into_iter()
        .filter(|name| name.ends_with(".manifest"))
        .collect();
    assert!(left.is_empty(), "{left:?} {said}");
}
