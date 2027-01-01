// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Whatever would go with the folder and is not in the commit the desktop fetched keeps it, and
//! the answer says which kind of thing it is, never what a file holds.

use std::path::{Path, PathBuf};

use purlis_core::sweep::intent::StateRecords;
use purlis_session_protocol::session::FolderCameTo;

use super::super::has_its_target;
use super::{
    ask, clone_of, committed, fetched, gone_in_the_log, has_branch, kept, said, worked_in,
};
use crate::support::git;

/// What the files a test leaves hold: no answer says it.
const HELD: &str = "hunter2";

/// `leaves` does something in the folder at its fetched commit; it then stays, for `says`.
fn stays(says: &str, leaves: impl FnOnce(&Path)) {
    let (bench, one, commit) = worked_in();
    leaves(&one);

    let why = kept(&bench, &fetched("one", &commit));

    assert!(why.contains(says), "{why}");
    assert!(!why.contains(HELD), "{why}");
    assert!(one.join("work.txt").exists());
    assert!(has_branch(&bench, "one"));
    assert!(gone_in_the_log(&bench).is_empty());
    let marks = StateRecords::at(&bench.state).marks().unwrap();
    assert!(marks.is_empty(), "no removal of it began");
}

/// git's own record of the folder at `one`.
fn record_of(one: &Path) -> PathBuf {
    said(one, &["rev-parse", "--absolute-git-dir"]).into()
}

/// git ignores `pattern` in every folder of the clone, and no file of it says so.
fn ignoring(one: &Path, pattern: &str) {
    let common = said(
        one,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let info = Path::new(&common).join("info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), format!("{pattern}\n")).unwrap();
}

#[test]
fn an_uncommitted_change() {
    purlis_core::unsteered!();
    stays("it holds uncommitted changes", |one| {
        std::fs::write(one.join("work.txt"), HELD).unwrap();
    });
}

#[test]
fn a_file_git_does_not_track() {
    purlis_core::unsteered!();
    stays("it holds uncommitted changes", |one| {
        std::fs::write(one.join("notes.md"), HELD).unwrap();
    });
}

/// `git status` lists neither.
#[test]
fn a_change_git_was_told_not_to_look_for() {
    purlis_core::unsteered!();
    for told in ["--skip-worktree", "--assume-unchanged"] {
        stays("not to look for changes to `work.txt`", |one| {
            git(one, &["update-index", told, "work.txt"]);
            std::fs::write(one.join("work.txt"), HELD).unwrap();
        });
    }
}

#[test]
fn an_ignored_file_of_settings() {
    purlis_core::unsteered!();
    stays("files git ignores that are not a build's (`.env`)", |one| {
        ignoring(one, ".env");
        std::fs::write(one.join(".env"), HELD).unwrap();
    });
}

#[test]
fn an_ignored_folder_no_build_writes() {
    purlis_core::unsteered!();
    stays("files git ignores that are not a build's", |one| {
        std::fs::create_dir(one.join("results")).unwrap();
        std::fs::write(one.join("results/run.csv"), "1").unwrap();
    });
}

#[test]
fn a_stash_of_its_branch() {
    purlis_core::unsteered!();
    stays("changes made on its branch are stashed", |one| {
        std::fs::write(one.join("work.txt"), "not yet").unwrap();
        git(one, &["stash", "push", "-q", "-m", "for: later"]);
    });
}

#[test]
fn a_stash_that_does_not_say_its_branch() {
    purlis_core::unsteered!();
    stays("does not say which branch it is from", |one| {
        git(one, &["checkout", "-q", "--detach"]);
        std::fs::write(one.join("work.txt"), "not yet").unwrap();
        git(one, &["stash", "push", "-q"]);
        git(one, &["checkout", "-q", "one"]);
    });
}

#[test]
fn a_stash_of_another_branch_does_not_keep_it() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let other = bench.built("other", 1);
    std::fs::write(other.join("Cargo.toml"), "[workspace]\n# more\n").unwrap();
    git(&other, &["stash", "push", "-q"]);

    ask(&bench, &fetched("one", &commit));

    assert!(!one.exists());
    let left = said(&clone_of(&bench), &["stash", "list"]);
    assert!(left.contains("on other"), "the stash stays: {left}");
}

#[test]
fn a_folder_on_another_branch() {
    purlis_core::unsteered!();
    stays("no longer on the branch one", |one| {
        git(one, &["checkout", "-q", "-b", "elsewhere"]);
    });
}

#[test]
fn a_folder_on_no_branch() {
    purlis_core::unsteered!();
    stays("no longer on the branch one", |one| {
        git(one, &["checkout", "-q", "--detach"]);
    });
}

#[test]
fn a_merge_stopped_part_way() {
    purlis_core::unsteered!();
    // Its tree and its index are clean: only the marker says it.
    stays("a merge is stopped part-way", |one| {
        let head = said(one, &["rev-parse", "HEAD"]);
        std::fs::write(record_of(one).join("MERGE_HEAD"), format!("{head}\n")).unwrap();
    });
}

#[test]
fn a_rebase_stopped_part_way() {
    purlis_core::unsteered!();
    stays("a rebase is stopped part-way", |one| {
        std::fs::create_dir(record_of(one).join("rebase-merge")).unwrap();
    });
}

#[test]
fn a_lock_of_gits() {
    purlis_core::unsteered!();
    stays("git is working in it, or left a lock there", |one| {
        std::fs::write(record_of(one).join("HEAD.lock"), "").unwrap();
    });
}

#[test]
fn a_lock_on_its_registration() {
    purlis_core::unsteered!();
    stays("git's record of it is locked", |one| {
        let path = one.to_str().unwrap();
        git(one, &["worktree", "lock", "--reason", "mine", path]);
    });
}

#[test]
fn a_build_that_runs_on() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let lock = one.join("target/debug/.cargo-lock");
    std::fs::write(&lock, "").unwrap();
    let building = std::fs::File::open(&lock).unwrap();
    building.lock().unwrap();

    kept(&bench, &fetched("one", &commit));
    assert!(has_its_target(&one), "Cargo holds its lock");

    drop(building);
    ask(&bench, &fetched("one", &commit));
    assert!(!one.exists(), "the build ended");
}

#[test]
fn a_commit_no_branch_holds() {
    purlis_core::unsteered!();
    stays("commits were made in it that no branch holds", |one| {
        committed(one, "thrown-away.txt");
        git(one, &["reset", "-q", "--hard", "HEAD~1"]);
    });
}

#[test]
fn a_repository_of_its_own_in_it() {
    purlis_core::unsteered!();
    // git ignores it, and names only the folder.
    stays("files git ignores that are not a build's", |one| {
        ignoring(one, "vendor/");
        let vendor = one.join("vendor");
        std::fs::create_dir(&vendor).unwrap();
        git(&vendor, &["init", "-q", "-b", "main", "."]);
        committed(&vendor, "theirs.txt");
    });
}

#[test]
fn a_submodule_checked_out_in_it() {
    purlis_core::unsteered!();
    let (bench, one, _) = worked_in();
    // A gitlink, and a repository where it points.
    let lib = one.join("lib");
    std::fs::create_dir(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main", "."]);
    let at = committed(&lib, "lib.txt");
    let link = format!("160000,{at},lib");
    git(&one, &["update-index", "--add", "--cacheinfo", &link]);
    git(&one, &["commit", "-q", "-m", "a submodule"]);
    let commit = said(&one, &["rev-parse", "HEAD"]);

    let why = kept(&bench, &fetched("one", &commit));

    assert!(why.contains("a submodule is checked out in it"), "{why}");
    assert!(lib.join("lib.txt").exists());
}

#[test]
fn a_folder_another_folder_links_into() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let other = bench.built("other", 1);
    std::fs::remove_dir_all(other.join("target")).unwrap();
    std::os::unix::fs::symlink(one.join("target"), other.join("target")).unwrap();

    let why = kept(&bench, &fetched("one", &commit));

    assert!(why.contains("links into it"), "{why}");
    assert!(has_its_target(&one));
}

#[test]
fn a_folder_that_cannot_be_read() {
    purlis_core::unsteered!();
    stays("", |one| {
        std::fs::write(record_of(one).join("index"), "not an index").unwrap();
    });
}

#[test]
fn the_clone_itself_is_never_the_folder() {
    purlis_core::unsteered!();
    let (bench, _, _) = worked_in();
    let clone = clone_of(&bench);
    let mut asked = fetched("main", &said(&clone, &["rev-parse", "HEAD"]));
    asked.folder = None;
    assert_eq!(ask(&bench, &asked), FolderCameTo::NotThere {});
    assert!(clone.join("Cargo.toml").exists());
}

/// What an ended chat started and left is on no list of the host's, and may still write there.
#[test]
fn a_program_left_running_in_it() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let within = one.join("target/debug");
    let mut left = purlis_core::forklock::spawn(
        std::process::Command::new("cat")
            .current_dir(&within)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null()),
    )
    .unwrap();

    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("a program still runs in it"), "{why}");
    assert!(one.join("work.txt").exists());

    drop(left.stdin.take());
    left.wait().unwrap();
    ask(&bench, &fetched("one", &commit));
    assert!(!one.exists(), "the program ended");
}
