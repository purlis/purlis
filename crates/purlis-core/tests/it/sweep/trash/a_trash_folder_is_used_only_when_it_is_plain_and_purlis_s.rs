// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-139: a trash folder is used only when it is a plain folder of purlis's own.** purlis makes
//! each trash folder itself, `0700`; a trash folder that is a link, or not a folder, and a link on
//! the way to one are refused, and nothing is moved; a folder outside the workspace, or reached
//! through a link, is refused before any trash is touched; on macOS `.metadata_never_index` is
//! written in a trash folder at its first use, so Spotlight stays out.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use purlis_core::sweep::trash::{self, Landed, Refused};

use super::{Exdev, Laid, WS, laid, mark, names};

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

/// What a move of a fresh folder `piece` answers, `exdev` renames answering `EXDEV`, and whether
/// the folder is still where it was.
fn moved(l: &Laid, piece: &str, exdev: usize) -> (Result<Landed, Refused>, bool) {
    let folder = l.folder("api", piece);
    let rename = Exdev::times(exdev);
    let answer = trash::move_in(&l.places(), WS, &folder, mark(7), &rename);
    (answer, folder.join("notes.md").is_file())
}

/// A fresh plane and the trash folder `at` names in it, not yet made.
fn laid_trash(at: impl Fn(&Laid) -> std::path::PathBuf) -> (Laid, std::path::PathBuf) {
    let l = laid();
    let trash = at(&l);
    (l, trash)
}

#[test]
fn a_trash_folder_is_used_only_when_it_is_plain_and_purlis_s() {
    purlis_core::unsteered!();

    // Made by purlis, 0700, and marked for Spotlight on macOS at its first use.
    let l = laid();
    let (answer, there) = moved(&l, "fix-a", 0);
    assert!(matches!(answer, Ok(Landed::Trash { .. })), "{answer:?}");
    assert!(!there);
    let in_state = l.state.join("trash");
    assert_eq!(mode(&in_state), 0o700);
    assert_eq!(mode(&in_state.join(mark(7).to_string())), 0o700);
    assert_eq!(
        in_state.join(trash::NEVER_INDEX).is_file(),
        cfg!(target_os = "macos"),
        "{:?}",
        names(&in_state)
    );
    let l = laid();
    let (answer, _) = moved(&l, "fix-a", 1);
    assert!(matches!(answer, Ok(Landed::Trash { .. })), "{answer:?}");
    let in_project = l.project_state.join("trash");
    assert_eq!(mode(&in_project), 0o700);
    assert_eq!(
        in_project.join(trash::NEVER_INDEX).is_file(),
        cfg!(target_os = "macos")
    );

    // `<state>/trash` a link to a folder elsewhere: refused, and nothing lands there.
    let l = laid();
    let elsewhere = l.plane.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, l.state.join("trash")).unwrap();
    let (answer, there) = moved(&l, "fix-b", 0);
    assert!(matches!(answer, Err(Refused::Trash { .. })), "{answer:?}");
    assert!(there, "the folder stays where it is");
    assert!(names(&elsewhere).is_empty());

    // `<state>/trash` already there, this user's, but others may reach it: refused, and left as
    // it was, since purlis made no such folder.
    for (exdev, trash) in [
        (0, laid_trash(|l| l.state.join("trash"))),
        (1, laid_trash(|l| l.project_state.join("trash"))),
    ] {
        let (l, trash) = trash;
        std::fs::create_dir(&trash).unwrap();
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (answer, there) = moved(&l, "fix-l", exdev);
        assert!(matches!(answer, Err(Refused::Trash { .. })), "{answer:?}");
        assert!(there);
        assert_eq!(mode(&trash), 0o755, "{trash:?} was changed");
    }

    // On macOS, a `.metadata_never_index` that is no regular file is no mark of purlis's own.
    #[cfg(target_os = "macos")]
    for planted in ["dir", "link"] {
        let l = laid();
        let (answer, _) = moved(&l, "fix-n", 0);
        assert!(matches!(answer, Ok(Landed::Trash { .. })), "{answer:?}");
        let mark_file = l.state.join("trash").join(trash::NEVER_INDEX);
        std::fs::remove_file(&mark_file).unwrap();
        match planted {
            "dir" => std::fs::create_dir(&mark_file).unwrap(),
            _ => std::os::unix::fs::symlink("/etc/hosts", &mark_file).unwrap(),
        }
        // A mark of its own, so only the planted name can refuse it.
        let folder = l.folder("api", "fix-o");
        let answer = trash::move_in(&l.places(), WS, &folder, mark(11), &Exdev::times(0));
        let Err(Refused::Trash { why, .. }) = &answer else {
            panic!("{planted}: {answer:?}");
        };
        assert!(
            why.to_string().contains("not a regular file"),
            "{planted}: {why}"
        );
        assert!(folder.join("notes.md").is_file(), "{planted}");
    }

    // `<state>/trash` a file: refused.
    let l = laid();
    std::fs::write(l.state.join("trash"), "").unwrap();
    let (answer, there) = moved(&l, "fix-c", 0);
    assert!(matches!(answer, Err(Refused::Trash { .. })), "{answer:?}");
    assert!(there);

    // `<project>/.purlis/trash` a link: refused when the move gets there.
    let l = laid();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, l.project_state.join("trash")).unwrap();
    let (answer, there) = moved(&l, "fix-d", 1);
    assert!(matches!(answer, Err(Refused::Trash { .. })), "{answer:?}");
    assert!(there);
    assert!(names(&elsewhere).is_empty());

    // A link on the way: the project's state folder itself is one.
    let l = laid();
    let away = l.plane.parent().unwrap().join("away");
    std::fs::create_dir_all(&away).unwrap();
    std::fs::remove_dir(&l.project_state).unwrap();
    std::os::unix::fs::symlink(&away, &l.project_state).unwrap();
    let (answer, there) = moved(&l, "fix-e", 1);
    assert!(matches!(answer, Err(Refused::Trash { .. })), "{answer:?}");
    assert!(there);
    assert!(names(&away).is_empty(), "nothing made through the link");

    // A source outside the workspace: refused before any trash is made.
    let l = laid();
    let other = l.plane.join("workspaces/other/.worktrees/api/fix-f");
    std::fs::create_dir_all(&other).unwrap();
    let answer = trash::move_in(&l.places(), WS, &other, mark(8), &Exdev::times(0));
    assert!(matches!(answer, Err(Refused::Outside(_))), "{answer:?}");
    assert!(other.is_dir());
    assert!(
        !l.state.join("trash").exists(),
        "no trash made for a refusal"
    );

    // …and one reached through a link inside the workspace.
    let l = laid();
    let real = l.plane.join("workspaces/other/.worktrees/api");
    std::fs::create_dir_all(real.join("fix-g")).unwrap();
    let worktrees = l.plane.join("workspaces").join(WS).join(".worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    std::os::unix::fs::symlink(&real, worktrees.join("api")).unwrap();
    let answer = trash::move_in(
        &l.places(),
        WS,
        &worktrees.join("api/fix-g"),
        mark(9),
        &Exdev::times(0),
    );
    assert!(matches!(answer, Err(Refused::Outside(_))), "{answer:?}");
    assert!(real.join("fix-g").is_dir());

    // A folder that is itself a link is no folder to move.
    let l = laid();
    let target = l.folder("api", "real");
    let link = target.parent().unwrap().join("fix-h");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let answer = trash::move_in(&l.places(), WS, &link, mark(10), &Exdev::times(0));
    assert!(answer.is_err(), "{answer:?}");
    assert!(target.join("notes.md").is_file());
}
