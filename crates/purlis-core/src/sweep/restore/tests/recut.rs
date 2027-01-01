// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **New folder** (R-315): a branch's folder that is gone, checked out again.

use super::*;
use crate::sweep::restore::{folder_recut, recut_arguments};

fn recut(fx: &Fx, branch: &str) -> Result<Restored, RestoreStop> {
    folder_recut(&fx.with(&Standing::Sweeps), WS, REPO, branch)
}

/// `piece`, cut and then deleted from the disk by hand: git still lists it.
fn gone(fx: &Fx, piece: &str) {
    fx.cut(piece);
    std::fs::remove_dir_all(fx.place(piece)).unwrap();
}

#[test]
fn new_folder_s_arguments_are_checked_before_any_git_runs() {
    // R-315, step 1's checks: no git process starts for any of them.
    let fx = a_plane();
    gone(&fx, "fix-a");
    let outside = tempfile::tempdir().unwrap();
    let with = Standing::Sweeps;
    for (ws, repo, branch, what) in [
        ("../alpha", REPO, "fix-a", "the workspace"),
        (WS, "../api", "fix-a", "the repo"),
        (WS, "a/b", "fix-a", "the repo"),
        (WS, REPO, "../../fix-a", "the branch"),
        (WS, REPO, "-rf", "the branch"),
        (WS, REPO, "", "the branch"),
    ] {
        let before = fx.spawned("fix-a");
        assert_eq!(
            folder_recut(&fx.with(&with), ws, repo, branch),
            Err(RestoreStop::BadArgument {
                what: what.to_owned()
            }),
            "{ws} {repo} {branch}"
        );
        assert_eq!(fx.spawned("fix-a"), before, "{ws} {repo} {branch}: no git");
    }

    // A place that a link takes outside the workspace.
    let folders = fx.plane.join("workspaces/alpha/.worktrees");
    std::fs::remove_dir_all(&folders).unwrap();
    std::os::unix::fs::symlink(outside.path(), &folders).unwrap();
    let before = fx.spawned("fix-a");
    assert_eq!(
        recut(&fx, "fix-a"),
        Err(RestoreStop::BadArgument {
            what: "the folder's place".to_owned()
        })
    );
    assert_eq!(fx.spawned("fix-a"), before, "no git");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn new_folder_re_cuts_a_gone_folder_and_clears_its_registration_alone() {
    // R-315.
    let fx = a_plane();
    gone(&fx, "fix-a");
    gone(&fx, "other");
    let tip = fx.commit_of("fix-a").unwrap();

    let made = recut(&fx, "fix-a").expect("re-cut");

    assert_eq!(made.row_id, "branch 3:api/fix-a");
    assert!(fx.place("fix-a").join("fix-a.txt").exists());
    let head = testgit::run(&fx.place("fix-a"), &["rev-parse", "HEAD"]);
    assert_eq!(head.out.trim(), tip, "on its branch's tip");
    let mut listed = fx.listed();
    listed.sort();
    assert_eq!(
        listed,
        [
            ("fix-a".to_owned(), Some("fix-a".to_owned())),
            ("other".to_owned(), Some("other".to_owned()))
        ],
        "the other gone folder is still listed"
    );
    assert!(!fx.place("other").exists());
    let read = Removed::at(&fx.state)
        .read(WS, at(), fx.limits.keep_for)
        .unwrap();
    assert!(read.entries.is_empty(), "no Removed line");
}

#[test]
fn new_folder_keeps_a_gone_folder_s_own_name_where_its_branch_is_called_otherwise() {
    let fx = a_plane();
    gone(&fx, "fix-a");
    assert!(testgit::run(&fx.clone, &["branch", "feat/long-name", "fix-a"]).ok());
    let shown = fx.place("its-own").display().to_string();
    assert!(
        testgit::run(
            &fx.clone,
            &["worktree", "add", "-q", &shown, "feat/long-name"]
        )
        .ok()
    );
    std::fs::remove_dir_all(fx.place("its-own")).unwrap();

    recut(&fx, "feat/long-name").expect("re-cut");

    assert!(fx.place("its-own").join("fix-a.txt").exists());
}

#[test]
fn new_folder_cuts_a_branch_with_no_folder_under_a_name_of_its_own() {
    let fx = a_plane();
    assert!(testgit::run(&fx.clone, &["branch", "feat/two", "main"]).ok());
    recut(&fx, "feat/two").expect("cut");
    assert_eq!(
        fx.listed(),
        [("feat-two".to_owned(), Some("feat/two".to_owned()))]
    );
}

#[test]
fn new_folder_stops_where_the_branch_has_a_folder_or_is_not_there() {
    let fx = a_plane();
    fx.cut("fix-a");
    assert_eq!(
        recut(&fx, "fix-a"),
        Err(RestoreStop::FolderThere {
            name: "fix-a".to_owned()
        })
    );
    assert!(matches!(
        recut(&fx, "main"),
        Err(RestoreStop::OpenElsewhere { .. })
    ));
    let said = recut(&fx, "never-was");
    assert!(matches!(said, Err(RestoreStop::Refused { .. })), "{said:?}");
    assert_eq!(fx.listed().len(), 1, "nothing was cut");
}

#[test]
fn only_the_app_that_sweeps_makes_a_new_folder() {
    let fx = a_plane();
    gone(&fx, "fix-a");
    let standing = Standing::AnotherWindow;
    assert_eq!(
        folder_recut(&fx.with(&standing), WS, REPO, "fix-a"),
        Err(RestoreStop::AnotherWindow)
    );
    assert!(!fx.place("fix-a").exists());
}

#[test]
fn a_branch_gives_its_folder_a_name_where_git_lists_none() {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(plane.join("workspaces/alpha")).unwrap();
    assert_eq!(
        recut_arguments(&plane, WS, REPO, "fix-a"),
        Ok(Some("fix-a".to_owned()))
    );
    assert_eq!(
        recut_arguments(&plane, WS, REPO, "feat/Two"),
        Ok(Some("feat-two".to_owned()))
    );
}
