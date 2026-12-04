// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch folder is confined before anything writes into it** (M2, `guest::wire`'s
//! contract): `worktree::confined` answers the folder's own path for a plain folder inside the
//! workspace, and refuses a folder reached through a link, under a linked parent, or on a plane
//! whose worktrees were moved elsewhere.

use purlis_core::worktree::{self, Refusal};

use crate::support;

fn cut(f: &support::Fixture, piece: &str) -> std::path::PathBuf {
    worktree::add(&f.plane, &f.ws, &f.repo, piece, None)
        .unwrap()
        .path
}

#[test]
fn a_plain_folder_is_answered_as_the_path_that_was_checked() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");

    let confined = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").expect("confined");

    assert_eq!(confined, folder);
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_a_link_out_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let outside = tempfile::tempdir().unwrap();
    std::fs::rename(&folder, outside.path().join("piece")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("piece"), &folder).unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

#[cfg(unix)]
#[test]
fn a_folder_whose_parent_is_a_link_out_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let parent = folder.parent().unwrap().to_path_buf();
    let outside = tempfile::tempdir().unwrap();
    let moved = outside.path().join("thing");
    std::fs::rename(&parent, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &parent).unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

#[test]
fn a_plane_whose_worktrees_were_moved_is_refused_by_name() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");
    std::fs::write(
        f.plane.join("charter.toml"),
        "schema = 1\n[plane]\nworktrees = \"../charter.worktrees\"\n",
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Relocated(_)), "{refused:?}");
}

/// **A folder whose `.git` names a git directory outside the clone is refused** (M2): the
/// project's exclude lines are written where `.git` points, so a `.git` file whose `gitdir`
/// leaves the workspace clone's own `.git` is never followed.
#[test]
fn a_folder_whose_git_file_points_outside_the_clone_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let outside = tempfile::tempdir().unwrap();
    let elsewhere = outside.path().join("gitdir");
    std::fs::create_dir_all(elsewhere.join("info")).unwrap();
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}\n", elsewhere.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// The same, where the `.git` file's `gitdir` is inside the clone but its `commondir` leads out.
#[test]
fn a_folder_whose_commondir_points_outside_the_clone_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let gitdir = std::fs::read_to_string(folder.join(".git")).unwrap();
    let gitdir = std::path::PathBuf::from(gitdir.trim().trim_start_matches("gitdir: "));
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        gitdir.join("commondir"),
        format!("{}\n", outside.path().display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}
