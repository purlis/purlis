// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8004: a read of the links between a workspace's branch folders that fails keeps the folder.
//! [`links`] reads twice, the workspace's folders and each folder's `git status`; each read is
//! made to fail here, and what [`links`] answers is an `Err` whose reason says what could not
//! be read. Every caller keeps a folder on that `Err` (fail closed, ADR 0110 amended
//! 2026-11-28).

use std::path::{Path, PathBuf};

use super::{Folder, Listed, links_read, unread_links};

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
fn a_failed_git_status_read_keeps_the_folder() {
    crate::unsteered!();
    let (_dir, plane, listed) = plane_with(&["task", "lane"]);
    let lane = crate::worktree::path_for(&plane, "alpha", "api", "lane").unwrap();
    let lane = std::fs::canonicalize(lane).unwrap();
    // Read, neither folder links into the other.
    assert_eq!(
        links_read(&plane, "alpha", Ok(listed.clone()), no_links),
        Ok(Vec::new())
    );

    // `git status` in `lane` fails: it may hold a link into `task` nobody saw.
    let read = links_read(&plane, "alpha", Ok(listed), |at: &Path| {
        (at != lane).then(Vec::new)
    });

    let unread = read.expect_err("a folder whose status was not read keeps the others");
    assert_eq!(unread, ["api · lane"]);
    assert!(
        unread_links(&unread).contains("purlis could not read `api · lane`"),
        "{}",
        unread_links(&unread)
    );
}
