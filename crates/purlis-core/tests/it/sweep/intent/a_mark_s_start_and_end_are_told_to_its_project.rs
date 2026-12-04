// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A mark's start and end are told to whoever holds its project** (#8803, R-033): each
//! `marked`, `released`, `removed`, `deleted` and `set_aside` line written through records that
//! know their project's root tells that root's holder the workspace's open marks as they now
//! stand, so the Repos view's Removing row needs no poll. The lines between say nothing new,
//! and tell nothing.

use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::reposmodel::Marked;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{Folder, Records, Step};

use super::{WS, mark, marked, state};

type Heard = Arc<Mutex<Vec<(String, Vec<(Folder, Marked)>)>>>;

fn hearing(root: &std::path::Path) -> (Heard, purlis_core::marksmoved::Telling) {
    let heard: Heard = Arc::default();
    let into = Arc::clone(&heard);
    let telling = purlis_core::marksmoved::tell_when_marks_move(
        root,
        Arc::new(move |ws: &str, marks: &[(Folder, Marked)]| {
            into.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((ws.to_owned(), marks.to_vec()));
        }),
    );
    (heard, telling)
}

fn taken(heard: &Heard) -> Vec<(String, Vec<(Folder, Marked)>)> {
    std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner))
}

#[test]
fn a_mark_s_start_and_its_release_are_told_to_its_project() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let root = s.state.with_file_name("plane");
    let records = StateRecords::at(&s.state)
        .with_project(&s.project)
        .with_plane(&root);
    let (heard, _telling) = hearing(&root);
    let m = mark("fix-told", 1);

    records.step(&m, marked(&m, 1)).unwrap();
    let removing = Marked {
        by_you: true,
        set_aside: None,
        path_gone: false,
    };
    assert_eq!(
        taken(&heard),
        [(WS.to_owned(), vec![(m.folder.clone(), removing)])],
        "its start"
    );

    records
        .step(
            &m,
            Step::GitRemoving {
                ts: "2026-11-29T09:12:04Z".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(taken(&heard), [], "a line between tells nothing");

    records
        .step(
            &m,
            Step::Released {
                ts: "2026-11-29T09:12:05Z".to_owned(),
                why: "a chat opened in it".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(
        taken(&heard),
        [(WS.to_owned(), vec![])],
        "its end: no mark is open"
    );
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

    assert_eq!(taken(&heard), []);
}
