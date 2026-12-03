// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-104: a mark's entry resolves after the data home moves** (design §3.4): a `moved` line
//! names its trash entry by its place (`State` or `Project`) and a path relative to it, never an
//! absolute one, so once the data home holding the app state is moved, the mark read from its
//! new place still finds its entry there. A path that is absolute or climbs out is never read.

use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{Digests, Mark, Moved, Place, PlaceRoot, Records, Step};

use super::super::removal::marked_by_another;
use super::super::trash::laid;

#[test]
fn a_mark_s_entry_resolves_after_the_data_home_moves() {
    purlis_core::unsteered!();
    let l = laid();
    let data = l.state.parent().unwrap().parent().unwrap().to_path_buf();
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_764_000_000_000, 3),
        folder: purlis_core::sweep::Folder {
            ws: "alpha".into(),
            repo: "api".into(),
            piece: "fix-a".into(),
        },
    };
    let path = format!("trash/{}/fix-a", mark.id);
    std::fs::create_dir_all(l.state.join(&path)).unwrap();
    std::fs::write(l.state.join(&path).join("notes.md"), "kept\n").unwrap();
    let records = StateRecords::at(&l.state);
    records.step(&mark, marked_by_another(&mark)).unwrap();
    let moved = Moved {
        ts: "2026-11-29T09:12:04Z".into(),
        trash: Place {
            at: PlaceRoot::State,
            path: path.clone(),
        },
        dev: 1,
        ino: 2,
        manifest: Digests {
            tree: "sha256:0".into(),
            record: "sha256:0".into(),
        },
        entries: 1,
    };
    records.step(&mark, Step::Moved(Box::new(moved))).unwrap();
    // What is on disk names no absolute path.
    let written = std::fs::read_to_string(records.file_of(mark.id)).unwrap();
    assert!(!written.contains(&*data.to_string_lossy()), "{written}");

    // The data home moves.
    let moved_to = data.with_file_name("data-moved");
    std::fs::rename(&data, &moved_to).unwrap();
    let state = moved_to.join(l.state.strip_prefix(&data).unwrap());
    let read = StateRecords::at(&state).steps_of(mark.id).unwrap().unwrap();
    let Some(Step::Moved(moved)) = read.last() else {
        panic!("{read:?}");
    };
    let entry = moved
        .trash
        .resolve_in(&state, &l.project_state)
        .expect("it resolves");
    assert!(entry.join("notes.md").is_file(), "{}", entry.display());

    // Only a plain relative path is ever resolved.
    for path in ["/etc", "../x", "trash/../../x", ""] {
        let place = Place {
            at: PlaceRoot::Project,
            path: path.into(),
        };
        assert_eq!(place.resolve_in(&state, &l.project_state), None, "{path:?}");
    }
}
