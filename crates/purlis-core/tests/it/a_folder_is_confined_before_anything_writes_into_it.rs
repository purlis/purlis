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

    assert_eq!(confined.folder, folder);
    assert_eq!(
        confined.exclude,
        f.clone.join(".git").join("info").join("exclude"),
        "the clone's own exclude, as written"
    );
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

/// The path the folder's `.git` file names as its git directory.
fn gitdir_of(folder: &std::path::Path) -> std::path::PathBuf {
    let text = std::fs::read_to_string(folder.join(".git")).unwrap();
    std::path::PathBuf::from(text.trim().trim_start_matches("gitdir:").trim())
}

/// **A `commondir` that reaches the clone's `.git` through a link is refused** (M2): the common
/// directory is compared as written, never resolved, so a link that leads there today and
/// elsewhere at write time is not taken.
#[cfg(unix)]
#[test]
fn a_commondir_through_a_link_to_the_clone_s_git_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let link = f.clone.parent().unwrap().join("linked-git");
    std::os::unix::fs::symlink(f.clone.join(".git"), &link).unwrap();
    std::fs::write(
        gitdir_of(&folder).join("commondir"),
        format!("{}\n", link.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **A clone whose `.git/info` is a link out is refused** (M2): the exclude file is checked down
/// to itself, the `info` directory included.
#[cfg(unix)]
#[test]
fn a_clone_whose_info_dir_is_a_link_out_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    cut(&f, "piece");
    let info = f.clone.join(".git").join("info");
    let outside = tempfile::tempdir().unwrap();
    if info.exists() {
        std::fs::rename(&info, outside.path().join("info")).unwrap();
    } else {
        std::fs::create_dir_all(outside.path().join("info")).unwrap();
    }
    std::os::unix::fs::symlink(outside.path().join("info"), &info).unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **A git directory outside the workspace is refused even when it leads back** (M2): a `.git`
/// file naming a `gitdir` elsewhere, whose `commondir` names the clone's own `.git`.
#[test]
fn a_gitdir_outside_whose_commondir_leads_back_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let outside = tempfile::tempdir().unwrap();
    let gitdir = outside.path().join("gitdir");
    std::fs::create_dir_all(&gitdir).unwrap();
    std::fs::write(
        gitdir.join("commondir"),
        format!("{}\n", f.clone.join(".git").display()),
    )
    .unwrap();
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **The wire writes its exclude block only to the file it was handed** (M2): `guest::wire_to`
/// never looks the file up from the folder's `.git` again, so the file `confined` checked is
/// the one written, and the one git would find is left as it was.
#[test]
fn the_wire_writes_only_the_exclude_file_it_was_handed() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    std::fs::create_dir_all(f.plane.join(".claude")).unwrap();
    std::fs::write(
        f.plane.join(".claude").join("settings.json"),
        r#"{"permissions":{"deny":["Bash(rm -rf /)"]}}"#,
    )
    .unwrap();
    let folder = cut(&f, "piece");
    let found = f.clone.join(".git").join("info").join("exclude");
    let before = std::fs::read_to_string(&found).unwrap_or_default();
    let handed = f.clone.join(".git").join("info").join("handed-exclude");

    purlis_core::guest::wire_to(&f.plane, &folder, &handed);

    let written = std::fs::read_to_string(&handed).expect("the handed file is written");
    assert!(
        written.contains(purlis_core::guest::EXCLUDE_BEGIN),
        "{written}"
    );
    assert_eq!(
        std::fs::read_to_string(&found).unwrap_or_default(),
        before,
        "the file a lookup would find is untouched"
    );
}

/// The relative path from directory `from` to `to`, both resolved, through their common
/// ancestor: as git writes a relative pointer.
fn relative(from: &std::path::Path, to: &std::path::Path) -> std::path::PathBuf {
    let from = from.canonicalize().unwrap();
    let to = to.canonicalize().unwrap();
    let shared = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = std::path::PathBuf::new();
    for _ in shared..from.components().count() {
        out.push("..");
    }
    for part in to.components().skip(shared) {
        out.push(part);
    }
    out
}

/// **A gitdir with a link before a `..` is refused** (M2): lexically it folds into the folder,
/// but git and the kernel follow the link and then climb from where it leads.
#[cfg(unix)]
#[test]
fn a_gitdir_with_a_link_before_a_dot_dot_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let sub = folder.join("sub");
    let folded = sub.join("g");
    std::fs::create_dir_all(&folded).unwrap();
    std::fs::write(
        folded.join("commondir"),
        format!("{}\n", f.clone.join(".git").display()),
    )
    .unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("x")).unwrap();
    std::fs::create_dir_all(outside.path().join("g")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("x"), sub.join("lnk")).unwrap();
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}/lnk/../g\n", sub.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **A commondir with a link before a `..` is refused** (M2): it folds to the clone's `.git`,
/// but on disk it climbs from where the link leads.
#[cfg(unix)]
#[test]
fn a_commondir_with_a_link_before_a_dot_dot_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let gitdir = folder.join("sub").join("g");
    std::fs::create_dir_all(&gitdir).unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("deep").join("x")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("deep").join("x"), gitdir.join("lnk2")).unwrap();
    let climb = relative(&gitdir, &f.clone.join(".git"));
    std::fs::write(
        gitdir.join("commondir"),
        format!("lnk2/../{}\n", climb.display()),
    )
    .unwrap();
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **git's own relative pointers pass** (M2): a `.git` file naming its gitdir relatively, as
/// `worktree.useRelativePaths` writes it, with the `../..` commondir git always writes.
#[test]
fn git_s_own_relative_pointers_pass() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let text = std::fs::read_to_string(folder.join(".git")).unwrap();
    let gitdir = std::path::PathBuf::from(text.trim().trim_start_matches("gitdir:").trim());
    assert_eq!(
        std::fs::read_to_string(gitdir.join("commondir"))
            .unwrap()
            .trim(),
        "../..",
        "git writes its commondir relatively"
    );
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}\n", relative(&folder, &gitdir).display()),
    )
    .unwrap();

    let confined = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").expect("confined");

    assert_eq!(confined.folder, folder);
}

/// The folder's git directory, as its `.git` file names it today.
fn its_gitdir(folder: &std::path::Path) -> std::path::PathBuf {
    let text = std::fs::read_to_string(folder.join(".git")).unwrap();
    std::path::PathBuf::from(text.strip_prefix("gitdir: ").unwrap().trim_end())
}

/// **A `.git` pointer is read as git reads it** (M2): git keeps a trailing space as part of the
/// path, so a pointer ending in one names another directory than a trimmed reading would, and
/// is refused.
#[test]
fn a_git_file_whose_pointer_ends_in_a_space_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let gitdir = its_gitdir(&folder);
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {} \n", gitdir.display()),
    )
    .unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **A commondir is read as git reads it**: a trailing space is part of its path to git.
#[test]
fn a_commondir_ending_in_a_space_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    std::fs::write(its_gitdir(&folder).join("commondir"), "../.. \n").unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// The same for a leading space.
#[test]
fn a_commondir_with_a_leading_space_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    std::fs::write(its_gitdir(&folder).join("commondir"), " ../..\n").unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}

/// **A commondir that is not text is refused**, never taken as none: a `.git` naming the
/// clone's own `.git` directly would then pass as its own common directory, while git reads the
/// commondir there and goes where it points.
#[test]
fn a_commondir_that_is_not_utf8_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("thing");
    let folder = cut(&f, "piece");
    let own = f.clone.join(".git");
    std::fs::write(folder.join(".git"), format!("gitdir: {}\n", own.display())).unwrap();
    std::fs::write(own.join("commondir"), b"../..\xff\n").unwrap();

    let refused = worktree::confined(&f.plane, &f.ws, &f.repo, "piece").unwrap_err();

    assert!(matches!(refused, Refusal::Outside(_)), "{refused:?}");
}
