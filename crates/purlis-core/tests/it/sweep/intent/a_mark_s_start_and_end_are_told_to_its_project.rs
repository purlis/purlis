// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A mark's start and end are told to whoever holds its project** (#8803, R-033): each line
//! that changes what the Repos view reads of a workspace's open marks (`marked`, `released`,
//! `removed`, `deleted` and `set_aside`), written through records that know their project's
//! root, tells that root's holder the workspace's name, and nothing more: the holder reads the
//! marks itself, in order. The lines between tell nothing. The telling scans nothing on the
//! writer's thread, so a mark taken under the workspace's claims lock holds it over one small
//! read and one append, as before (R-113).

use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::forklock::counting;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    BranchOutcome, FailWhy, Folder, Place, PlaceRoot, Records, SetAsideWhy, Step,
};

use super::super::super::support;
use super::{WS, mark, marked, state};

type Heard = Arc<Mutex<Vec<String>>>;

fn hearing(root: &std::path::Path) -> (Heard, purlis_core::marksmoved::Telling) {
    let heard: Heard = Arc::default();
    let into = Arc::clone(&heard);
    let telling = purlis_core::marksmoved::tell_when_marks_move(
        root,
        Arc::new(move |ws: &str| {
            into.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(ws.to_owned());
        }),
    );
    (heard, telling)
}

fn taken(heard: &Heard) -> Vec<String> {
    std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner))
}

const TS: &str = "2026-11-29T09:12:04Z";

#[test]
fn each_line_that_starts_ends_or_sets_aside_a_mark_tells_its_workspace_and_no_other_does() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let root = s.state.with_file_name("plane");
    let (heard, _telling) = hearing(&root);
    // Built once someone holds the project, as every removal path's are.
    let records = StateRecords::at(&s.state)
        .with_project(&s.project)
        .with_plane(&root);
    let m = mark("fix-told", 1);
    let n = mark("fix-told-too", 2);
    let lines: Vec<(&str, &purlis_core::sweep::Mark, Step, bool)> = vec![
        ("marked", &m, marked(&m, 1), true),
        (
            "git_removing",
            &m,
            Step::GitRemoving { ts: TS.to_owned() },
            false,
        ),
        (
            "branch",
            &m,
            Step::Branch {
                fate: BranchOutcome::Kept,
                why: None,
            },
            false,
        ),
        ("removed", &m, Step::Removed { ts: TS.to_owned() }, true),
        (
            "deleted",
            &m,
            Step::Deleted {
                ts: TS.to_owned(),
                bytes: 1,
            },
            true,
        ),
        ("marked again", &n, marked(&n, 1), true),
        (
            "set_aside",
            &n,
            Step::SetAside {
                ts: TS.to_owned(),
                at: Place {
                    at: PlaceRoot::Project,
                    path: "trash/aside".to_owned(),
                },
                why: SetAsideWhy::CouldNotDelete(FailWhy::InUse),
            },
            true,
        ),
        (
            "released",
            &n,
            Step::Released {
                ts: TS.to_owned(),
                why: "a chat opened in it".to_owned(),
            },
            true,
        ),
    ];
    for (name, of, line, tells) in lines {
        records.step(of, line).unwrap();
        let expected: Vec<String> = if tells {
            vec![WS.to_owned()]
        } else {
            Vec::new()
        };
        assert_eq!(taken(&heard), expected, "{name}");
    }
}

#[test]
fn another_project_s_marks_and_records_with_no_root_tell_no_one() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let ours = s.state.with_file_name("plane");
    let (heard, _telling) = hearing(&ours);

    let theirs = StateRecords::at(&s.state).with_plane(&s.state.with_file_name("another"));
    let m = mark("fix-theirs", 1);
    theirs.step(&m, marked(&m, 1)).unwrap();
    let rootless = StateRecords::at(&s.state);
    let n = mark("fix-rootless", 2);
    rootless.step(&n, marked(&n, 1)).unwrap();

    assert_eq!(taken(&heard), Vec::<String>::new());
}

#[test]
fn a_mark_taken_under_the_claims_lock_is_told_with_no_scan_of_the_marks() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    super::super::cut(&f.plane, "alpha", "api", "one");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    let (heard, _telling) = hearing(&f.plane);

    let (marking, tally) = counting::counted(|| {
        purlis_core::prune::mark_removal(
            &f.plane,
            &Folder {
                ws: "alpha".to_owned(),
                repo: "api".to_owned(),
                piece: "one".to_owned(),
            },
            false,
            false,
            &purlis_core::pieces::Who::here(None, None, None),
            now,
        )
    });
    let marking = marking.unwrap().expect("recorded");

    assert_eq!(taken(&heard), ["alpha"], "its start is told");
    assert!(tally.claims_windows > 0, "the positive control: {tally:?}");
    assert_eq!(
        (tally.mark_scans_under_claims, tally.mark_scans),
        (0, 0),
        "the writer's thread scans no mark, under the claims lock or after it"
    );
    marking.ended(&f.plane, false, now).unwrap();
    assert_eq!(taken(&heard), ["alpha"], "its end is told");
}
