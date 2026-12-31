// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a runner's branch folder may go because its desktop has fetched its work** (#10328,
//! ADR 0078 as amended 2026-12-30): what [`super::Mode::Fetched`] judges by, both as a run reads
//! the folder and again inside its mark, before anything moves.
//!
//! **The desktop names one commit, and the folder goes only where its branch is at exactly that
//! one.** That its commits are on their base, or in a merged request, does not stand for it:
//! nobody asked about those here. Beside it, everything else in the folder that goes with it
//! keeps it: what every cleanup keeps a folder for ([`finished::own_read`]: uncommitted changes,
//! ignored files that are not a build's, git state of its own), and what only a removal nobody
//! watches must look for:
//!
//! - a merge, a rebase or another operation of git's stopped part-way, and any lock of git's;
//! - a stash of its branch. The clone keeps one list of stashes for all its folders, so one whose
//!   branch is not named keeps every folder;
//! - commits only its `HEAD`'s history reaches: made there, then left by a reset or a checkout;
//! - a file marked in its index as unchanged or skipped: `git status` never says it changed;
//! - a submodule checked out in it, whose own commits and changes purlis's git never reads;
//! - a build that holds Cargo's lock, and any program working in it, whoever left it there.
//!
//! **Whatever cannot be read keeps the folder.** A folder kept for nothing costs disk.

use std::io;
use std::path::Path;

use crate::finished::{self, Commits, NotFinished};
use crate::gitstate::Operation;
use crate::worktree::{self, git, standing};

use super::Folder;

mod working;

/// What one reading found: how its commits stand or why it stays, and the paths git ignores in
/// it, where they were read.
pub(super) struct Read {
    pub(super) judged: Result<Commits, NotFinished>,
    pub(super) ignored: Option<Vec<String>>,
}

/// **Whether `folder` may go, its desktop holding `commit`**, read inside its checked folder.
pub(super) fn read(
    plane: &Path,
    folder: &Folder,
    listed: Result<&[worktree::Piece], &str>,
    commit: &str,
    forge: finished::Forge<'_>,
) -> Read {
    let Folder { ws, repo, piece } = folder;
    let mut own = finished::own_read(plane, ws, repo, piece, listed, forge);
    let ignored = own.ignored.take();
    let mut keeps = own.others;
    keeps.clear();
    // How its commits stand against their base says nothing here, but that git could not say does.
    if let Err(why @ NotFinished::Unread(_)) = own.commits {
        keeps.push(why);
    }
    let branch = listed.ok().and_then(|pieces| {
        pieces
            .iter()
            .find(|one| one.piece == *piece)
            .and_then(|one| one.branch.clone())
    });
    match branch {
        None => keeps.push(said("it is on no branch")),
        Some(branch) => {
            match standing::tip(plane, ws, repo, &branch) {
                Some(tip)
                    if !tip.is_empty()
                        && (tip == commit
                            || worktree::clone_dir(plane, ws, repo).is_ok_and(|clone| {
                                git::run(&clone, &["cat-file", "-e", commit], git::READ)
                                    .is_ok_and(|ran| ran.ok())
                            })) => {}
                Some(_) => keeps.push(said(NOT_AT_IT)),
                None => keeps.push(said("the commit its branch is at could not be read")),
            }
            keeps.extend(stashed(plane, folder, &branch).err());
        }
    }
    keeps.extend(of_its_own(plane, folder).err());
    keeps.extend(building(plane, folder, ignored.as_deref()).err());
    let judged = match keeps.len() {
        0 => Ok(Commits::Fetched),
        1 => Err(keeps.remove(0)),
        _ => Err(NotFinished::Several(keeps)),
    };
    Read { judged, ignored }
}

/// What keeps a folder whose branch moved past, or never was at, the commit the desktop named.
pub(crate) const NOT_AT_IT: &str = "its branch holds commits your computer has not fetched";

fn said(why: &str) -> NotFinished {
    NotFinished::Unread(why.to_owned())
}

/// `Err` where a stash may be of `branch`: one that says so, and one that names no branch.
fn stashed(plane: &Path, folder: &Folder, branch: &str) -> Result<(), NotFinished> {
    let unread = || said("git would not say whether something is stashed from it");
    let clone = worktree::clone_dir(plane, &folder.ws, &folder.repo).map_err(|_| unread())?;
    let ask = |args: &[&str]| {
        git::run(&clone, args, git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.out)
            .ok_or_else(unread)
    };
    if ask(&["for-each-ref", "--format=%(refname)", "refs/stash"])?
        .trim()
        .is_empty()
    {
        return Ok(());
    }
    let each = ask(&["log", "--walk-reflogs", "--format=%gs", "refs/stash", "--"])?;
    // A stash with no line of its own says nothing of where it is from.
    if each.trim().is_empty() {
        return Err(unread());
    }
    for line in each.lines() {
        match stashed_on(line) {
            Some(on) if on == branch => {
                return Err(said("changes made on its branch are stashed"));
            }
            Some(_) => {}
            None => {
                return Err(said(
                    "its repository holds a stash that does not say which branch it is from",
                ));
            }
        }
    }
    Ok(())
}

/// The branch a stash's line says it was made on: `WIP on <branch>: …`, or `On <branch>: …` where
/// it was given a message. `None` for one made on no branch, or by hand. A branch's name holds no
/// colon, so the first ends it.
fn stashed_on(line: &str) -> Option<&str> {
    let rest = line
        .strip_prefix("WIP on ")
        .or_else(|| line.strip_prefix("On "))?;
    let (branch, _) = rest.split_once(": ")?;
    (branch != "(no branch)").then_some(branch)
}

/// `Err` where git holds something for this folder alone: a lock, an operation stopped part-way,
/// commits only its `HEAD`'s history reaches, or a submodule checked out in it.
fn of_its_own(plane: &Path, folder: &Folder) -> Result<(), NotFinished> {
    let Folder { ws, repo, piece } = folder;
    let unread = |_| said("git's own record of it could not be read");
    let path = worktree::path_for(plane, ws, repo, piece)
        .map_err(|why| NotFinished::Unread(why.to_string()))?;
    let path = worktree::confine::within_workspace(plane, ws, &path)
        .map_err(|why| NotFinished::Unread(why.to_string()))?;
    let clone =
        worktree::clone_dir(plane, ws, repo).map_err(|why| NotFinished::Unread(why.to_string()))?;
    let record = worktree::pointer::verified(&clone.join(".git"), &path, piece)
        .map_err(|_| said("git's own record of it could not be confirmed"))?;
    let entries = std::fs::read_dir(&record)
        .and_then(Iterator::collect::<io::Result<Vec<_>>>)
        .map_err(unread)?;
    if entries
        .iter()
        .any(|entry| entry.file_name().to_string_lossy().ends_with(".lock"))
    {
        return Err(said("git is working in it, or left a lock there"));
    }
    if let Some(stopped) = Operation::in_progress(&record) {
        return Err(NotFinished::Unread(format!(
            "a {} is stopped part-way in it",
            stopped.word()
        )));
    }
    let own = standing::only_here(&path)
        .ok_or_else(|| said("git would not say which commits only it holds"))?;
    if !own.reflog_only.is_empty() {
        return Err(said("commits were made in it that no branch holds"));
    }
    let _ = hidden(&path);
    submodule(&path, &record)?;
    // git writes this file as it cuts the folder, and never again. Read last: what is found here
    // may write to all that was read before.
    let cut = record
        .join("commondir")
        .metadata()
        .and_then(|meta| meta.modified());
    working::nobody_works_in(&path, cut.ok())
}

/// `Err` where git was told not to look at a file that is in the folder at `path`
/// (`--assume-unchanged`, `--skip-worktree`), so no status says whether it changed. One a sparse
/// checkout left out is marked so too, and is not there to lose.
fn hidden(path: &Path) -> Result<(), NotFinished> {
    let unread = || said("git would not say which files it was told not to look at");
    let listed = git::run(path, &["ls-files", "-v", "-z"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .ok_or_else(unread)?;
    for entry in listed.out.split('\0').filter(|one| !one.is_empty()) {
        let (mark, file) = entry.split_once(' ').ok_or_else(unread)?;
        if mark != "S" && !mark.starts_with(|mark: char| mark.is_ascii_lowercase()) {
            continue;
        }
        match path.join(file).symlink_metadata() {
            // A name that is not text was not read whole, so what is not found is another.
            Err(why) if why.kind() == io::ErrorKind::NotFound && !file.contains('\u{fffd}') => {}
            _ => {
                return Err(NotFinished::Unread(format!(
                    "git was told not to look for changes to `{file}` in it"
                )));
            }
        }
    }
    Ok(())
}

/// `Err` where a submodule is checked out in the folder at `path`, or was.
fn submodule(path: &Path, record: &Path) -> Result<(), NotFinished> {
    let unread = || said("git would not say whether it holds a submodule");
    let holds = || said("a submodule is checked out in it, whose own work purlis does not read");
    match record.join("modules").symlink_metadata() {
        Ok(_) => return Err(holds()),
        Err(why) if why.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(unread()),
    }
    let staged = git::run(path, &["ls-files", "--stage", "-z"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .ok_or_else(unread)?;
    for entry in staged
        .out
        .split('\0')
        .filter(|one| one.starts_with("160000 "))
    {
        let (_, below) = entry.split_once('\t').ok_or_else(unread)?;
        match std::fs::read_dir(path.join(below)) {
            Ok(mut within) => {
                if within.next().is_some() {
                    return Err(holds());
                }
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(unread()),
        }
    }
    Ok(())
}

/// `Err` where a build holds Cargo's lock in one of the folder's build outputs. git's paths not
/// read is already a reason to keep it ([`finished::own_read`]).
#[cfg(unix)]
fn building(plane: &Path, folder: &Folder, ignored: Option<&[String]>) -> Result<(), NotFinished> {
    let Some(ignored) = ignored else {
        return Ok(());
    };
    let path = worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
        .map_err(|why| NotFinished::Unread(why.to_string()))?;
    for (output, kind) in crate::measure::build_outputs_in(&path, ignored) {
        super::clearing::nobody_builds(plane, folder, &path, (&output, kind))
            .map_err(|why| NotFinished::Unread(why.to_string()))?;
    }
    Ok(())
}

/// Off unix no host keeps a desktop's projects, so nothing is ever asked of it.
#[cfg(not(unix))]
fn building(_: &Path, _: &Folder, _: Option<&[String]>) -> Result<(), NotFinished> {
    Err(said("purlis cannot tell here whether a build runs in it"))
}

#[cfg(test)]
mod tests {
    use super::stashed_on;

    #[test]
    fn a_stash_says_its_branch_or_says_nothing() {
        crate::unsteered!();
        assert_eq!(
            stashed_on("WIP on fix/a-1: 0a1b2c3 it builds"),
            Some("fix/a-1")
        );
        assert_eq!(stashed_on("On main: before: the change"), Some("main"));
        assert_eq!(stashed_on("WIP on (no branch): 0a1b2c3 it builds"), None);
        assert_eq!(stashed_on("kept by hand"), None);
        assert_eq!(stashed_on(""), None);
    }
}
