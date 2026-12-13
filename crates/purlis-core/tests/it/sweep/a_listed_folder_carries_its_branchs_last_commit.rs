// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A listed folder carries its branch's last commit** (#8995): the run's listing tells each
//! folder on a branch with the commit the branch is at in the repo's clone, its subject and its
//! committer's time, read from the clone's files ([`purlis_core::glrefresh::last_commit_of`]),
//! so the Repos view's row shows it. A folder on no branch carries the commit its `HEAD` names
//! (#9112); one gone has no row, so none. A clone that borrows its objects reads none and says
//! so (#9112, D41).

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Heard, ListedFolder, Mode};

use super::super::support;
use super::{ahead, cut, every, heard_with};

/// The folders the run listed, by piece.
fn listed(heard: &[Heard]) -> Vec<ListedFolder> {
    heard
        .iter()
        .filter_map(|one| match one {
            Heard::Listed { folders, .. } => Some(folders.clone()),
            Heard::Read { .. } | Heard::Marks { .. } => None,
        })
        .flatten()
        .collect()
}

/// What git says of `folder`'s `HEAD` in `format`.
fn shown(folder: &std::path::Path, format: &str) -> String {
    let out = support::git(folder, &["log", "-1", &format!("--format={format}")]);
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_listed_folder_carries_its_branchs_last_commit() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let lane = ahead(&f.plane, "alpha", "api", "lane");
    let detached = cut(&f.plane, "alpha", "api", "loose");
    support::git(&detached, &["checkout", "-q", "--detach"]);
    // A folder gone: its directory removed, git lists it prunable, its branch still in the clone.
    let gone = ahead(&f.plane, "alpha", "api", "gone");
    std::fs::remove_dir_all(&gone).unwrap();

    let (_, heard) = heard_with(
        &f.plane,
        every(&["alpha"]),
        Mode::Propose,
        &OpenChats::nobody,
    );

    let folders = listed(&heard);
    let of = |piece: &str| {
        folders
            .iter()
            .find(|listed| listed.folder.piece == piece)
            .unwrap_or_else(|| panic!("{piece} is listed: {folders:?}"))
    };
    let commit = of("lane")
        .last_commit
        .clone()
        .expect("a folder on a branch carries its last commit");
    assert_eq!(commit.sha, shown(&lane, "%H"));
    assert_eq!(commit.subject, "lane");
    assert_eq!(
        commit.at.as_second().to_string(),
        shown(&lane, "%ct"),
        "the committer's time"
    );
    assert_eq!(of("loose").branch, None);
    let head = of("loose")
        .last_commit
        .clone()
        .expect("a folder on no branch carries the commit its HEAD names");
    assert_eq!(head.sha, shown(&detached, "%H"));
    assert_eq!(head.subject, shown(&detached, "%s"));
    assert!(!of("loose").borrows_objects && !of("lane").borrows_objects);
    assert!(of("gone").gone, "the control: git lists it gone");
    assert_eq!(of("gone").last_commit, None, "a folder gone is not read");

    // The clone's commit, not the one the folder's own `.git` points at (#8855): a folder
    // whose `.git` names another git directory, with the branch at another commit there, does
    // not move it.
    let fake = f.plane.join("fake-gitdir");
    std::fs::create_dir_all(fake.join("refs/heads")).unwrap();
    std::fs::write(fake.join("HEAD"), "ref: refs/heads/lane\n").unwrap();
    std::fs::write(fake.join("commondir"), ".\n").unwrap();
    std::fs::write(
        fake.join("refs/heads/lane"),
        "1111111111111111111111111111111111111111\n",
    )
    .unwrap();
    std::fs::write(lane.join(".git"), format!("gitdir: {}\n", fake.display())).unwrap();
    let (_, heard) = heard_with(
        &f.plane,
        every(&["alpha"]),
        Mode::Propose,
        &OpenChats::nobody,
    );
    let again = listed(&heard);
    let lane_again = again
        .iter()
        .find(|listed| listed.folder.piece == "lane")
        .expect("lane is listed");
    assert_eq!(
        lane_again
            .last_commit
            .as_ref()
            .map(|commit| commit.sha.as_str()),
        Some(commit.sha.as_str()),
        "the clone's commit, not the one the folder's .git points at"
    );

    // A clone that borrows its objects (#9112, D41): once the commits are packed, none is read
    // from it, a folder's or a detached one's, and each row says so; a folder gone has no row.
    let clone = purlis_core::worktree::clone_folder(&f.plane, "alpha", "api").unwrap();
    support::git(&clone, &["repack", "-a", "-d", "-q"]);
    support::git(&clone, &["prune-packed"]);
    std::fs::write(
        clone.join(".git/objects/info/alternates"),
        format!("{}\n", f.plane.join("elsewhere").display()),
    )
    .unwrap();
    let (_, heard) = heard_with(
        &f.plane,
        every(&["alpha"]),
        Mode::Propose,
        &OpenChats::nobody,
    );
    let folders = listed(&heard);
    for piece in ["lane", "loose"] {
        let one = folders
            .iter()
            .find(|listed| listed.folder.piece == piece)
            .unwrap_or_else(|| panic!("{piece} is listed"));
        assert_eq!(
            one.last_commit, None,
            "{piece}: borrowed objects are not read"
        );
        assert!(one.borrows_objects, "{piece}: the row says why");
    }
    let gone = folders.iter().find(|listed| listed.folder.piece == "gone");
    assert!(
        gone.is_some_and(|one| !one.borrows_objects),
        "a folder gone says nothing"
    );
}
