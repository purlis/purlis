// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-136: each `EXDEV` moves the entry to the next trash place.** A move into
//! `<state>/trash/` that answers `EXDEV` goes to `<project>/<state folder>/trash/`; one that
//! answers it there too is on another disk, and nothing is moved. An entry is
//! `<trash>/<mark>/<piece>`, the mark folder holding the renamed folder and nothing else, and a
//! place left for the next keeps no mark folder behind.

use purlis_core::sweep::trash::{self, Landed};
use purlis_core::sweep::{Place, PlaceRoot};

use super::{Exdev, WS, laid, mark, marks_in, names};

#[test]
fn each_exdev_moves_the_entry_to_the_next_trash_place() {
    purlis_core::unsteered!();

    // No EXDEV: the app state's trash.
    let l = laid();
    let folder = l.folder("api", "fix-a");
    let (dev, ino) = {
        use std::os::unix::fs::MetadataExt as _;
        let meta = std::fs::metadata(&folder).unwrap();
        (meta.dev(), meta.ino())
    };
    let id = mark(1);
    let rename = Exdev::times(0);
    let landed = trash::move_in(&l.places(), WS, &folder, id, &rename).unwrap();
    assert_eq!(
        landed,
        Landed::Trash {
            place: Place {
                at: PlaceRoot::State,
                path: format!("trash/{id}/fix-a"),
            },
            dev,
            ino,
        }
    );
    assert!(!folder.exists(), "the folder left its place");
    let entry = l.state.join("trash").join(id.to_string());
    assert_eq!(
        names(&entry),
        ["fix-a"],
        "the mark folder holds the folder alone"
    );
    assert_eq!(
        std::fs::read_to_string(entry.join("fix-a/notes.md")).unwrap(),
        "fix-a\n"
    );
    assert!(marks_in(&l.project_state.join("trash")).is_empty());

    // One EXDEV: the project's trash, and nothing left in the app state's.
    let l = laid();
    let folder = l.folder("api", "fix-b");
    let id = mark(2);
    let rename = Exdev::times(1);
    let landed = trash::move_in(&l.places(), WS, &folder, id, &rename).unwrap();
    let Landed::Trash { place, .. } = landed else {
        panic!("not moved: {landed:?}");
    };
    assert_eq!(
        place,
        Place {
            at: PlaceRoot::Project,
            path: format!("trash/{id}/fix-b"),
        }
    );
    assert_eq!(
        rename.asked(),
        [
            l.state.join("trash").join(id.to_string()).join("fix-b"),
            l.project_state
                .join("trash")
                .join(id.to_string())
                .join("fix-b"),
        ]
    );
    assert!(!folder.exists());
    assert_eq!(
        names(&l.project_state.join("trash").join(id.to_string())),
        ["fix-b"]
    );
    assert!(
        marks_in(&l.state.join("trash")).is_empty(),
        "no mark folder left in the place that answered EXDEV"
    );

    // Two: another disk. Nothing moved, no mark folder left in either place.
    let l = laid();
    let folder = l.folder("api", "fix-c");
    let rename = Exdev::times(2);
    let landed = trash::move_in(&l.places(), WS, &folder, mark(3), &rename).unwrap();
    assert_eq!(landed, Landed::OtherDisk);
    assert_eq!(rename.asked().len(), 2, "no third place is tried");
    assert_eq!(
        std::fs::read_to_string(folder.join("notes.md")).unwrap(),
        "fix-c\n"
    );
    assert!(marks_in(&l.state.join("trash")).is_empty());
    assert!(marks_in(&l.project_state.join("trash")).is_empty());
}
