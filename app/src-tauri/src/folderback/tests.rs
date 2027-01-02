// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Restore folder and New folder, from the window's command to the disk** (R2.2, #8153): what
//! each refuses at its door, and that the project's own sweeper carries it out. How a folder is
//! brought back is the core's, tested there.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};

use purlis_core::forklock::counting;
use purlis_core::worktree;

use super::{Ask, CameTo, NO_SWEEPER, handed};
use crate::foldersapply::Accepted;
use crate::planes::{PlaneId, Planes};
use crate::reposmodel::tests as model;

fn recut(ws: &str, repo: &str, branch: &str) -> Ask {
    Ask::Recut {
        ws: ws.to_owned(),
        repo: repo.to_owned(),
        branch: branch.to_owned(),
    }
}

/// `ask`, handed over as the window hands it: its answer, and where what it came to is told.
fn asked(
    planes: &Planes,
    plane: &PlaneId,
    ask: Ask,
) -> (Result<Accepted, String>, mpsc::Receiver<CameTo>) {
    let (told, tells) = mpsc::channel();
    let hand = handed(planes, plane, ask, move |_, came_to| {
        let _ = told.send(came_to);
    })
    .expect("the project is open");
    (hand(), tells)
}

/// The project at `root`, its sweeper on a clock of its own and its state followed.
fn sweeping(root: &Path) -> (Planes, PlaneId) {
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_telling(
            model::a_clock() as _,
            model::a_scope(),
            purlis_core::appstate::made(root).expect("its app state"),
            Some(Arc::new(model::Nobody)),
            Arc::new(|_, _, _| {}),
        ));
    let plane = planes.open(root);
    let held = planes.held(&plane).expect("held");
    held.arrival_followed().store(true, Ordering::SeqCst);
    (planes, plane)
}

/// Every folder git lists of `api`, with whether it is gone.
fn listed(root: &Path) -> Vec<(String, bool)> {
    let mut each: Vec<(String, bool)> = worktree::list(root, "alpha", "api")
        .expect("listed")
        .into_iter()
        .map(|found| (found.piece, found.prunable.is_some()))
        .collect();
    each.sort();
    each
}

#[test]
fn folder_recut_refuses_a_line_that_fails_restore_s_first_checks() {
    // R-315: step 1's checks at the door, with no process started; then a gone folder is cut
    // again, and no other's record is touched.
    let project = model::a_project_of(&[("api", &["gone", "other"])]);
    let place = |piece: &str| {
        project
            .root
            .join("workspaces/alpha/.worktrees/api")
            .join(piece)
    };
    for piece in ["gone", "other"] {
        std::fs::remove_dir_all(place(piece)).unwrap();
    }
    assert_eq!(
        listed(&project.root),
        [("gone".to_owned(), true), ("other".to_owned(), true)]
    );
    let (planes, plane) = sweeping(&project.root);
    for (ws, repo, branch, what) in [
        ("alpha", "api", "../../gone", "the branch"),
        ("alpha", "api/../web", "gone", "the repo"),
        ("../alpha", "api", "gone", "the workspace"),
    ] {
        let ((said, _), tally) =
            counting::counted(|| asked(&planes, &plane, recut(ws, repo, branch)));
        assert_eq!(
            said.map(|taken| taken.id),
            Err(format!(
                "Cannot make a new folder: {what} it was asked for is not one purlis accepts, so \
                 nothing was changed."
            ))
        );
        assert_eq!(tally.started, 0, "{what}: no git ran");
    }

    let (taken, tells) = asked(&planes, &plane, recut("alpha", "api", "gone"));
    taken.expect("taken up");
    assert_eq!(tells.recv().expect("told"), Ok(Vec::new()));
    assert!(place("gone").join("README.md").exists(), "its folder");
    assert_eq!(
        listed(&project.root),
        [("gone".to_owned(), false), ("other".to_owned(), true)],
        "the other gone folder is still listed"
    );
    let state = purlis_core::appstate::dir(&project.root).expect("its app state");
    let removed = state.join("removed-folders").join("alpha");
    assert!(!removed.exists(), "no Removed line");
    drop(planes);
}

#[test]
fn folder_recut_refuses_a_place_outside_the_workspace() {
    let project = model::a_project_of(&[("api", &["gone"])]);
    let folders = project.root.join("workspaces/alpha/.worktrees");
    std::fs::remove_dir_all(&folders).unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), &folders).unwrap();
    let (planes, plane) = sweeping(&project.root);
    let ((said, _), tally) =
        counting::counted(|| asked(&planes, &plane, recut("alpha", "api", "gone")));
    let why = said.map(|taken| taken.id).expect_err("refused");
    assert!(why.contains("the folder's place"), "{why}");
    assert_eq!(tally.started, 0, "no git ran");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    drop(planes);
}

#[test]
fn folder_restore_refuses_an_id_that_is_none_and_says_a_removal_it_does_not_know() {
    let project = model::a_project_of(&[("api", &[])]);
    let (planes, plane) = sweeping(&project.root);
    let restore = |ws: &str, id: &str| Ask::Restore {
        ws: ws.to_owned(),
        removed_id: id.to_owned(),
    };
    for (ws, id) in [
        ("alpha", "not-an-id"),
        ("../alpha", "01JDQ8Z2X5M3N4P6Q7R8S9T0VW"),
    ] {
        let (said, _) = asked(&planes, &plane, restore(ws, id));
        let why = said.map(|taken| taken.id).expect_err("refused");
        assert!(why.starts_with("Cannot restore: the "), "{why}");
    }
    let (taken, tells) = asked(
        &planes,
        &plane,
        restore("alpha", "01JDQ8Z2X5M3N4P6Q7R8S9T0VW"),
    );
    taken.expect("taken up");
    assert_eq!(
        tells.recv().expect("told"),
        Err("Cannot restore: purlis has no record of removing this folder.".to_owned())
    );
    drop(planes);
}

#[test]
fn with_no_sweeper_neither_is_taken_up() {
    let project = model::a_project_of(&[]);
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
    let plane = planes.open(&project.root);
    let (said, _) = asked(&planes, &plane, recut("alpha", "api", "gone"));
    assert_eq!(said, Err(NO_SWEEPER.to_owned()));
}
