// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A gone set-aside path is reported, and nothing is written** (F1.2, R-032; J-7): the Repos
//! view reads each open removal mark of a workspace from the intent record. A mark set aside
//! before `removed` reads set aside, not Removing, and where its entry's path was removed by
//! hand, the next read reports the path as gone and still answers set aside. The read appends
//! nothing: settling such a mark is recovery's (A4.2's R-629).

use purlis_core::reposmodel::{
    self, Facts, FolderState, Marked, Reading, ReasonKind, SetAsideNote,
};
use purlis_core::sweep::{FailWhy, Place, PlaceRoot, Records, Removal, SetAsideWhy, Step};

use super::{TS, WS, mark, marked, state};

fn set_aside(path: &str) -> Step {
    Step::SetAside {
        ts: TS.to_owned(),
        at: Place {
            at: PlaceRoot::Project,
            path: path.to_owned(),
        },
        why: SetAsideWhy::CouldNotDelete(FailWhy::InUse),
    }
}

#[test]
fn a_gone_set_aside_path_is_reported_and_nothing_is_written() {
    purlis_core::unsteered!();
    let (s, volume) = state();
    let entry = s.project.join("trash/aside");
    std::fs::create_dir_all(&entry).unwrap();

    // One mark set aside, one still removing, one released, one removed: only the first two
    // are open removals of the workspace.
    let aside = mark("fix-aside", 1);
    s.records.step(&aside, marked(&aside, 1)).unwrap();
    s.records.step(&aside, set_aside("trash/aside")).unwrap();
    let removing = mark("fix-removing", 2);
    s.records.step(&removing, marked(&removing, 1)).unwrap();
    let released = mark("fix-released", 3);
    s.records.step(&released, marked(&released, 1)).unwrap();
    s.records
        .step(
            &released,
            Step::Released {
                ts: TS.to_owned(),
                why: "a chat started in it".to_owned(),
            },
        )
        .unwrap();
    let removed = mark("fix-removed", 4);
    s.records.step(&removed, marked(&removed, 1)).unwrap();
    s.records
        .step(&removed, Step::Removed { ts: TS.to_owned() })
        .unwrap();

    let note = SetAsideNote {
        why: SetAsideWhy::CouldNotDelete(FailWhy::InUse),
        path: entry.display().to_string(),
    };
    let open = s.records.view_marks(WS).unwrap();
    assert_eq!(
        open,
        [
            (
                aside.folder.clone(),
                Marked {
                    by_you: true,
                    set_aside: Some(note.clone()),
                    path_gone: false,
                }
            ),
            (
                removing.folder.clone(),
                Marked {
                    by_you: true,
                    set_aside: None,
                    path_gone: false,
                }
            ),
        ]
    );
    assert!(s.records.view_marks("another").unwrap().is_empty());

    // The entry is removed by hand.
    std::fs::remove_dir_all(&entry).unwrap();
    let file = s.records.file_of(aside.id);
    let (lines, syncs) = (std::fs::read(&file).unwrap(), volume.syncs());

    let open = s.records.view_marks(WS).unwrap();

    let (_, mark) = open
        .iter()
        .find(|(folder, _)| *folder == aside.folder)
        .expect("a set-aside mark whose path is gone is still read");
    assert_eq!(
        *mark,
        Marked {
            by_you: true,
            set_aside: Some(note.clone()),
            path_gone: true,
        },
        "its path is reported as gone"
    );
    let facts = Facts {
        reading: Some(Reading::default()),
        mark: Some(mark.clone()),
        ..Facts::default()
    };
    assert_eq!(
        reposmodel::state(&facts),
        FolderState::Finished(Removal::SetAside {
            why: note.why.clone(),
            path: note.path.clone(),
        })
    );
    assert_eq!(
        reposmodel::reasons(&facts),
        [ReasonKind::SetAside, ReasonKind::Gone]
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        lines,
        "the read appends no line"
    );
    assert_eq!(volume.syncs(), syncs, "and the records write nothing");
}
