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

/// A folder `piece` on no branch, at a commit only its own HEAD reaches, then deleted from the
/// disk by hand: that commit.
fn gone_on_no_branch(fx: &Fx, piece: &str) -> String {
    let folder = fx.place(piece);
    let shown = folder.display().to_string();
    let add = ["worktree", "add", "-q", "--detach", &shown, "main"];
    assert!(testgit::run(&fx.clone, &add).ok());
    std::fs::write(folder.join("theirs.txt"), "theirs\n").unwrap();
    assert!(testgit::run(&folder, &["add", "."]).ok());
    assert!(testgit::run(&folder, &["commit", "-q", "-m", "theirs"]).ok());
    let tip = testgit::run(&folder, &["rev-parse", "HEAD"]);
    assert!(tip.ok());
    std::fs::remove_dir_all(&folder).unwrap();
    tip.out.trim().to_owned()
}

/// `piece`, on the branch `branch`, made here at `main`, then deleted from the disk by hand.
fn gone_on(fx: &Fx, piece: &str, branch: &str) {
    assert!(testgit::run(&fx.clone, &["branch", branch, "main"]).ok());
    let shown = fx.place(piece).display().to_string();
    assert!(testgit::run(&fx.clone, &["worktree", "add", "-q", &shown, branch]).ok());
    std::fs::remove_dir_all(fx.place(piece)).unwrap();
}

/// Where git's record of the folder `piece` is at.
fn record_at(fx: &Fx, piece: &str) -> Option<String> {
    worktree::list(&fx.plane, WS, REPO)
        .unwrap()
        .into_iter()
        .find(|p| p.piece == piece)?
        .head
}

/// What both commands say of a gone folder whose commit `tip` nothing else keeps.
fn another_s_commits(piece: &str, tip: &str) -> String {
    format!(
        "git still lists a folder named `{piece}` that is gone, and it may hold commits nothing \
         else keeps, so nothing was changed. Make a branch at its commit `{tip}`, then try again."
    )
}

#[test]
fn a_gone_folder_s_own_commits_stop_both_commands_and_stay() {
    // New folder: `feat/two` has no folder, and gives the name of a gone one.
    let fx = a_plane();
    assert!(testgit::run(&fx.clone, &["branch", "feat/two", "main"]).ok());
    let tip = gone_on_no_branch(&fx, "feat-two");
    let stop = recut(&fx, "feat/two").expect_err("another folder's commits");
    assert_eq!(
        crate::sweep::restore::new_folder_said(&stop),
        format!(
            "Cannot make a new folder: {}",
            another_s_commits("feat-two", &tip)
        )
    );
    assert_eq!(
        record_at(&fx, "feat-two").as_ref(),
        Some(&tip),
        "its record"
    );
    assert!(testgit::run(&fx.clone, &["cat-file", "-e", &tip]).ok());
    assert!(!fx.place("feat-two").exists());

    // Restore, at the place its own folder had.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let tip = gone_on_no_branch(&fx, "fix-a");
    let stop = fx.restore(id).expect_err("another folder's commits");
    assert_eq!(
        stop.in_window(),
        format!("Cannot restore: {}", another_s_commits("fix-a", &tip))
    );
    assert_eq!(record_at(&fx, "fix-a").as_ref(), Some(&tip), "its record");
    assert!(testgit::run(&fx.clone, &["cat-file", "-e", &tip]).ok());
    assert!(!fx.place("fix-a").exists());
    assert_eq!(fx.branches(), ["main"], "the branch it made is taken back");
    assert!(matches!(
        fx.restore_steps(id).last(),
        Some(RestoreStep::Stopped { .. })
    ));
}

#[test]
fn a_gone_folder_whose_branch_is_gone_too_stops_a_new_folder() {
    // What can't be told counts as no: nothing says where its commits are.
    let fx = a_plane();
    assert!(testgit::run(&fx.clone, &["branch", "feat/two", "main"]).ok());
    gone_on(&fx, "feat-two", "was");
    assert!(testgit::run(&fx.clone, &["update-ref", "-d", "refs/heads/was"]).ok());

    let said = recut(&fx, "feat/two");

    assert!(matches!(said, Err(RestoreStop::Refused { .. })), "{said:?}");
    assert_eq!(
        fx.listed(),
        [("feat-two".to_owned(), Some("was".to_owned()))]
    );
}

#[test]
fn a_gone_folder_whose_commits_are_kept_stops_neither_command() {
    let hidden = hidden_ref(ulid::Ulid::from_parts(1, 7));
    for keeps in ["refs/heads/keeps", "refs/remotes/origin/keeps", &hidden] {
        let fx = a_plane();
        assert!(testgit::run(&fx.clone, &["branch", "feat/two", "main"]).ok());
        let tip = gone_on_no_branch(&fx, "feat-two");
        assert!(testgit::run(&fx.clone, &["update-ref", keeps, &tip]).ok());
        assert_eq!(recut(&fx, "feat/two").err(), None, "{keeps}");
        assert!(fx.place("feat-two").exists(), "{keeps}");

        let fx = a_plane();
        let (id, _) = fx.removed("fix-a", How::Deleted, 1);
        let tip = gone_on_no_branch(&fx, "fix-a");
        assert!(testgit::run(&fx.clone, &["update-ref", keeps, &tip]).ok());
        assert_eq!(fx.restore(id).err(), None, "{keeps}");
        assert!(fx.place("fix-a").join("fix-a.txt").exists(), "{keeps}");
    }

    // On another branch, which is there and keeps them.
    let fx = a_plane();
    assert!(testgit::run(&fx.clone, &["branch", "feat/two", "main"]).ok());
    gone_on(&fx, "feat-two", "theirs");
    recut(&fx, "feat/two").expect("cut");
    assert_eq!(
        fx.listed(),
        [("feat-two".to_owned(), Some("feat/two".to_owned()))]
    );
}
