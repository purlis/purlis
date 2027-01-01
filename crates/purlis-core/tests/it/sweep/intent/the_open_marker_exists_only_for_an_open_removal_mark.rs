// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The open marker exists only for an open removal mark** (R-106): each mark shape, written
//! line by line through the real records, leaves a marker holding its id, or none, as R-106
//! lists; a marker another mark holds is never taken away by this one's end.

use purlis_core::sweep::{
    BranchOutcome, FailWhy, Mark, Place, PlaceRoot, Records, SetAsideWhy, Step,
};

use super::{TS, folder, mark, marked, marker, state};

fn set_aside(path: &str) -> Step {
    Step::SetAside {
        ts: TS.to_owned(),
        at: Place {
            at: PlaceRoot::Project,
            path: path.to_owned(),
        },
        why: SetAsideWhy::ChangedAfterRemoval,
    }
}

#[test]
fn the_open_marker_exists_only_for_an_open_removal_mark() {
    purlis_core::unsteered!();
    let ts = || TS.to_owned();
    let cases: Vec<(&str, Vec<Step>, bool)> = vec![
        ("open", vec![], true),
        (
            "moved, branch",
            vec![
                super::example().moved.step,
                Step::Branch {
                    fate: BranchOutcome::Deleted,
                    why: None,
                },
            ],
            true,
        ),
        (
            "a roll-forward that failed",
            vec![Step::ForwardFailed {
                ts: ts(),
                why: FailWhy::GitBusy,
            }],
            true,
        ),
        (
            "released",
            vec![Step::Released {
                ts: ts(),
                why: "a chat started in it".to_owned(),
            }],
            false,
        ),
        ("deleted", vec![Step::Deleted { ts: ts(), bytes: 1 }], false),
        ("removed", vec![Step::Removed { ts: ts() }], false),
        (
            "set aside, where it stands",
            vec![set_aside("trash/kept")],
            true,
        ),
        ("set aside, gone", vec![set_aside("trash/gone")], false),
        (
            "set aside at a place that climbs out of its root: never read as gone",
            vec![set_aside("../not-there")],
            true,
        ),
        (
            "set aside after removed",
            vec![Step::Removed { ts: ts() }, set_aside("trash/kept")],
            false,
        ),
    ];
    for (n, (shape, after, marks)) in cases.into_iter().enumerate() {
        let (s, _) = state();
        std::fs::create_dir_all(s.project.join("trash/kept")).unwrap();
        let m = mark(&format!("fix-{n}"), 1);
        s.records.step(&m, marked(&m, 1)).unwrap();
        assert_eq!(
            std::fs::read_to_string(marker(&s.state, &m.folder)).unwrap(),
            m.id.to_string(),
            "{shape}: marked makes the marker, holding the id"
        );
        for step in after {
            s.records.step(&m, step).unwrap();
        }
        assert_eq!(
            marker(&s.state, &m.folder).exists(),
            marks,
            "{shape}: a marker {}",
            if marks { "stays" } else { "is gone" }
        );
    }

    // A clearing's mark makes none.
    let (s, _) = state();
    let c = mark("fix-cleared", 3);
    s.records
        .step(
            &c,
            Step::Clearing {
                ts: ts(),
                ws: c.folder.ws.clone(),
                repo: c.folder.repo.clone(),
                piece: c.folder.piece.clone(),
                line: None,
            },
        )
        .unwrap();
    assert!(!marker(&s.state, &c.folder).exists(), "a clearing's mark");

    // Two open marks of one folder: the second never takes over the first's marker, and the
    // first's end takes away only its own; recovery then gives the second its marker.
    let older = Mark {
        id: ulid::Ulid::from_parts(1_795_943_000_000, 1),
        folder: folder("fix-twice"),
    };
    let newer = mark("fix-twice", 2);
    let read = || std::fs::read_to_string(marker(&s.state, &newer.folder)).unwrap();
    s.records.step(&older, marked(&older, 1)).unwrap();
    s.records.step(&newer, marked(&newer, 1)).unwrap();
    assert_eq!(read(), older.id.to_string(), "not taken over");
    s.records
        .step(
            &older,
            Step::Released {
                ts: ts(),
                why: "stale".to_owned(),
            },
        )
        .unwrap();
    assert!(!marker(&s.state, &newer.folder).exists());
    let held = s.records.lock_mark(&newer).unwrap().expect("free");
    purlis_core::sweep::intent::recover(&s.records, TS).unwrap();
    assert!(
        !marker(&s.state, &newer.folder).exists(),
        "held elsewhere: left"
    );
    drop(held);
    // Its lock free, recovery settles it, since it never moved: released, and no marker.
    let recovered = purlis_core::sweep::intent::recover(&s.records, TS).unwrap();
    assert_eq!(recovered.settled, [newer.id.to_string()]);
    assert!(!marker(&s.state, &newer.folder).exists());
}
