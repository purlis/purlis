// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8004: a read of the links between a workspace's branch folders that fails keeps the folder.
//! [`links`] reads twice, the workspace's folders and each folder's links; each read is
//! made to fail here, and what [`links`] answers is an `Err` whose reason says what could not
//! be read. Every caller keeps a folder on that `Err` (fail closed, ADR 0110 amended
//! 2026-11-28).

use std::path::{Path, PathBuf};

use super::{Folder, Listed, link_targets, link_targets_within, links_read, unread_links};

/// A plane whose workspace `alpha` has a folder of repo `api` for each of `pieces`, each on
/// disk, as git would list them.
fn plane_with(pieces: &[&str]) -> (tempfile::TempDir, PathBuf, Listed) {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    let mut listed = Listed {
        repos: vec!["api".to_owned()],
        ..Listed::default()
    };
    for piece in pieces {
        let at = crate::worktree::path_for(&plane, "alpha", "api", piece).unwrap();
        std::fs::create_dir_all(at).unwrap();
        listed.folders.push((
            Folder {
                repo: "api".to_owned(),
                piece: (*piece).to_owned(),
            },
            false,
        ));
    }
    (dir, plane, listed)
}

/// Where the links of every folder point: nowhere, as a folder with no link reads.
fn no_links(_: &Path) -> Option<Vec<PathBuf>> {
    Some(Vec::new())
}

#[test]
fn a_failed_folders_read_keeps_the_folder() {
    crate::unsteered!();
    let (_dir, plane, listed) = plane_with(&["task"]);
    // Read, the workspace's one folder has nothing linking into it.
    assert_eq!(
        links_read(&plane, "alpha", Ok(listed), no_links),
        Ok(Vec::new())
    );

    let read = links_read(
        &plane,
        "alpha",
        Err("its folder could not be read".to_owned()),
        no_links,
    );

    let unread = read.expect_err("a workspace whose folders were not listed keeps the folder");
    assert_eq!(unread, ["the workspace (its folder could not be read)"]);
    assert!(
        unread_links(&unread)
            .contains("purlis could not read `the workspace (its folder could not be read)`"),
        "{}",
        unread_links(&unread)
    );
}

#[test]
fn a_failed_links_read_keeps_the_folder() {
    crate::unsteered!();
    let (_dir, plane, listed) = plane_with(&["task", "lane"]);
    let lane = crate::worktree::path_for(&plane, "alpha", "api", "lane").unwrap();
    let lane = std::fs::canonicalize(lane).unwrap();
    // Read, neither folder links into the other.
    assert_eq!(
        links_read(&plane, "alpha", Ok(listed.clone()), no_links),
        Ok(Vec::new())
    );

    // The links of `lane` are not read: it may hold a link into `task` nobody saw.
    let read = links_read(&plane, "alpha", Ok(listed), |at: &Path| {
        (at != lane).then(Vec::new)
    });

    let unread = read.expect_err("a folder whose links were not read keeps the others");
    assert_eq!(unread, ["api · lane"]);
    assert!(
        unread_links(&unread).contains("purlis could not read `api · lane`"),
        "{}",
        unread_links(&unread)
    );
}

/// git in `at`, with no config but the folder's own.
#[cfg(unix)]
fn git(at: &Path, args: &[&str]) {
    let mut command = std::process::Command::new("git");
    command
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(at)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    let out = crate::forklock::output(&mut command).expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A new repository in a temp dir, its `.gitignore` holding `ignored`, committed with a
/// tracked file `tracked/file`.
#[cfg(unix)]
fn repository(ignored: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let at = std::fs::canonicalize(dir.path()).unwrap();
    git(&at, &["init", "-q"]);
    std::fs::write(at.join(".gitignore"), ignored).unwrap();
    std::fs::create_dir(at.join("tracked")).unwrap();
    std::fs::write(at.join("tracked/file"), "one\n").unwrap();
    git(&at, &["add", "."]);
    git(&at, &["commit", "-qm", "one"]);
    (dir, at)
}

/// Makes `git status` fail in the repository at `at`, the same way on every machine, whoever
/// runs the tests: a required filter that fails stands in for a tracked file git cannot read.
#[cfg(unix)]
fn make_status_fail(at: &Path) {
    git(at, &["config", "filter.broken.clean", "false"]);
    git(at, &["config", "filter.broken.required", "true"]);
    std::fs::write(at.join(".git/info/attributes"), "tracked/* filter=broken\n").unwrap();
    // The same size and another time, so that only reading the file says whether it changed.
    std::fs::write(at.join("tracked/file"), "two\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(at.join("tracked/file"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
        .unwrap();
}

/// #8373. `git status` fails on a tracked file it cannot read through; the links are read all
/// the same.
#[cfg(unix)]
#[test]
fn links_are_read_where_git_cannot_read_a_tracked_file() {
    crate::unsteered!();
    let (_dir, at) = repository("");
    let there = tempfile::tempdir().unwrap();
    let target = std::fs::canonicalize(there.path()).unwrap();
    std::os::unix::fs::symlink(&target, at.join("link")).unwrap();
    make_status_fail(&at);

    assert_eq!(link_targets(&at), Some(vec![target]));
}

/// Every untracked and ignored link is read, wherever it lies; one inside a folder that is
/// itself ignored is not.
#[cfg(unix)]
#[test]
fn untracked_and_ignored_links_are_read_and_an_ignored_folder_is_not() {
    crate::unsteered!();
    let (_dir, at) = repository("node_modules/\n*.ln\n");
    let there = tempfile::tempdir().unwrap();
    let outside = std::fs::canonicalize(there.path()).unwrap();
    let mut expected = Vec::new();
    for (name, read) in [
        ("untracked", true),
        ("tracked/ignored.ln", true),
        ("only-ignored/one.ln", true),
        ("only-ignored/deeper/two.ln", true),
        ("node_modules/.bin/tool", false),
    ] {
        let target = outside.join(name.replace('/', "-"));
        std::fs::write(&target, "").unwrap();
        let link = at.join(name);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, link).unwrap();
        if read {
            expected.push(target);
        }
    }

    expected.sort();
    let read = || {
        let mut read = link_targets(&at).expect("the links are read");
        read.sort();
        read
    };
    assert_eq!(read(), expected, "read from `git status`");
    make_status_fail(&at);
    assert_eq!(read(), expected, "read where `git status` fails");
}

/// Where git can say nothing of the folder, the answer is that it could not be read.
#[cfg(unix)]
#[test]
fn a_folder_that_is_no_repository_has_no_answer() {
    crate::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git"), "gitdir: /nonexistent\n").unwrap();
    assert_eq!(link_targets(dir.path()), None);
}

/// Only a `git status` that finished and failed is read again: one whose time ran out leaves the
/// folder unread, at one time limit and not three.
#[cfg(unix)]
#[test]
fn a_git_status_that_ran_out_of_time_is_not_read_again() {
    use std::os::unix::fs::PermissionsExt;

    crate::unsteered!();
    let (_dir, at) = repository("");
    let bin = tempfile::tempdir().unwrap();
    // A git whose `status` does `status`, and whose every other command says nothing.
    let read_with = |name: &str, status: &str| {
        let git = bin.path().join(name);
        let script = format!("#!/bin/sh\ncase \" $* \" in *\" status \"*) {status};; esac\n");
        std::fs::write(&git, script).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::worktree::git::with_stand_in(&git, || {
            link_targets_within(&at, std::time::Duration::from_secs(2))
        })
    };

    assert_eq!(read_with("fails", "exit 128"), Some(Vec::new()));
    assert_eq!(read_with("hangs", "exec sleep 30"), None);
}
