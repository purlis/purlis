// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A successor runner is seeded from its predecessor** (#9358, D13 of the code-to-runners
//! effort): one repository of a project, from one runner's home to another's on the same host.
//!
//! Only `refs/heads/*` cross, by the hardened fetch ([`FETCHES_WITH`]): no snapshot, no config,
//! no hook, no work tree file, no other store. Both ends resolve through [`repo_in`] and
//! [`new_repo_in`], so no folder from the project down to the repository is a link. The seed is
//! made **by this module, in a folder of its own beside its place** ([`staged_beside`]), locked
//! while it is made and published by one rename, so a repository that is at its place is one a
//! seed or a take made whole, and a seed killed half way leaves only a staged folder the next
//! seed clears. A repository that is there already, or a seed another is making, is left alone.
//!
//! **The source is read only where it is wholly its own** ([`a_repository_of_its_own`]): a
//! repository git takes by what `git_takes` requires and that borrows nothing from another
//! folder, so what is fetched is what the folder holds and nothing it points at.
//!
//! **Who calls it** (F1b): the caller makes the seed inside the host's per-repo turn (D13, one
//! writer per repository), with the predecessor's chats stopped, so no ref moves under the fetch
//! and nothing else writes at the successor's place. The lock here only keeps two seeds apart; it
//! is no stand-in for that turn.

use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::worktree::git::git_takes;

use super::{
    FETCHES_WITH, Ref, Refused, UNBORN, git, git_failed, git_missing, held_refs, new_repo_in,
    not_allowed, repo_in, run,
};

/// What [`seed`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seeded {
    /// The repository is made on the successor, holding these branches.
    Branches(Vec<Ref>),
    /// Something is at the repository's place on the successor already, or another seed is
    /// making it, and it is left as it is.
    LeftAlone,
}

/// Seeds `repo` of the project at `into` from the same repository of the project at `from`.
///
/// Refused where `repo` is the project's own (it goes over the link alone), where a folder from
/// either project down to the repository is a link, and where `from` holds no repository of its
/// own there. A seed that fails leaves nothing at the successor's place, nor beside it.
pub fn seed(from: &Path, into: &Path, repo: &str) -> Result<Seeded, Refused> {
    let source = repo_in(from, repo)?;
    if repo.is_empty() || !a_repository_of_its_own(&source) {
        return Err(not_allowed(format!(
            "`{repo}` is not a repository of its own on the runner to seed from, so nothing was seeded"
        )));
    }
    // Where it is, wherever it is: any of a workspace's two places, or a folder a take is making.
    if exists(&repo_in(into, repo)?) {
        return Ok(Seeded::LeftAlone);
    }
    let at = new_repo_in(into, repo)?;
    if exists(&at) {
        return Ok(Seeded::LeftAlone);
    }
    let parent = at
        .parent()
        .ok_or_else(|| not_allowed(format!("`{repo}` has no folder to be made in")))?;
    std::fs::create_dir_all(parent)
        .map_err(|why| Refused::Git(format!("the repository's folder could not be made: {why}")))?;
    let staged = staged_beside(&at);
    match std::fs::create_dir(&staged) {
        Ok(()) => {}
        Err(why) if why.kind() == ErrorKind::AlreadyExists => {}
        Err(why) => {
            return Err(Refused::Git(format!(
                "the seed's folder could not be made: {why}"
            )));
        }
    }
    let held = match File::open(&staged) {
        Ok(held) => held,
        // Another seed lost to a third and cleared its folder in the meantime.
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Seeded::LeftAlone),
        Err(why) => {
            return Err(Refused::Git(format!(
                "the seed's folder could not be opened: {why}"
            )));
        }
    };
    match held.try_lock() {
        Ok(()) => {}
        // Another is making it now.
        Err(TryLockError::WouldBlock) => return Ok(Seeded::LeftAlone),
        Err(TryLockError::Error(why)) => {
            return Err(Refused::Git(format!("the seed could not be locked: {why}")));
        }
    }
    // The lock is on a folder; another seed may have published it while this waited on its
    // lock, so what is locked must still be what is beside the place, and the place still empty.
    let same = std::fs::symlink_metadata(&staged)
        .ok()
        .zip(held.metadata().ok())
        .is_some_and(|(there, held)| there.ino() == held.ino() && there.dev() == held.dev());
    if !same {
        return Ok(Seeded::LeftAlone);
    }
    if exists(&at) {
        // This seed lost: the folder it made is its own to remove, and `remove_dir` removes
        // nothing that holds anything.
        let _ = std::fs::remove_dir(&staged);
        return Ok(Seeded::LeftAlone);
    }
    if let Err(why) = make_in(&staged, &source) {
        // Nothing half made stays, beside the place or in it.
        let _ = std::fs::remove_dir_all(&staged);
        return Err(why);
    }
    if let Err(why) = std::fs::rename(&staged, &at) {
        let _ = std::fs::remove_dir_all(&staged);
        // Something that holds files was put at the place since it was looked at: it stays.
        if matches!(
            why.kind(),
            ErrorKind::DirectoryNotEmpty | ErrorKind::AlreadyExists
        ) {
            return Ok(Seeded::LeftAlone);
        }
        return Err(Refused::Git(format!(
            "the seed could not be put in its place: {why}"
        )));
    }
    drop(held);
    held_refs(&at).map(Seeded::Branches)
}

/// Where a seed of the repository at `at` is made before it is put there.
pub(crate) fn staged_beside(at: &Path) -> PathBuf {
    let name = at
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    at.with_file_name(format!(".purlis-seed-{name}"))
}

/// Whether anything, a link included, is at `path`.
fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether `dir` holds a `.git` folder wholly its own: one git takes (`git_takes`: a real folder,
/// no `commondir`, `HEAD` a plain file, `objects` and `refs` real folders) that also borrows no
/// object store (`objects/info/alternates`), links nowhere for what a fetch reads (not
/// `packed-refs`, `shallow`, `config` or `config.worktree`) and holds **no link anywhere under its `objects`, `refs`, `reftable` or `info`**
/// ([`holds_no_link`]): a link deeper down, a fan-out folder, a pack file or a loose ref, is read
/// by the fetch as if it were the repository's own.
fn a_repository_of_its_own(dir: &Path) -> bool {
    let git = dir.join(".git");
    let a_link_is_read = ["packed-refs", "shallow", "config", "config.worktree"]
        .iter()
        .any(|name| {
            std::fs::symlink_metadata(git.join(name))
                .is_ok_and(|meta| meta.file_type().is_symlink())
        });
    git_takes(&git)
        && !exists(&git.join("objects/info/alternates"))
        && !a_link_is_read
        && ["objects", "refs", "reftable", "info"]
            .iter()
            .all(|name| holds_no_link(&git.join(name)))
}

/// Whether `root` and every entry at any depth under it is no link, or `root` is not there. Each
/// entry is judged by what its folder lists it as, so nothing is followed and no link is entered.
/// The walk stops at the first link, and at a folder or entry it cannot read (an answer of no).
/// It has no cap: the predecessor's repository is the one thing it reads, and a link ends it.
fn holds_no_link(root: &Path) -> bool {
    match std::fs::symlink_metadata(root) {
        Ok(meta) if meta.file_type().is_symlink() => return false,
        Ok(_) => {}
        Err(why) => return why.kind() == ErrorKind::NotFound,
    }
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                return false;
            };
            let Ok(kind) = entry.file_type() else {
                return false;
            };
            if kind.is_symlink() {
                return false;
            }
            if kind.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    true
}

/// A repository in `staged`, made empty and filled with `source`'s branches.
fn make_in(staged: &Path, source: &Path) -> Result<(), Refused> {
    let unreadable =
        |why: std::io::Error| Refused::Git(format!("the seed's folder could not be read: {why}"));
    // What a killed seed left is cleared: only this lock's holder is here.
    for entry in std::fs::read_dir(staged).map_err(unreadable)? {
        let path = entry.map_err(unreadable)?.path();
        let is_dir = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir());
        let cleared = if is_dir {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        cleared.map_err(|why| {
            Refused::Git(format!(
                "what an earlier seed left could not be cleared: {why}"
            ))
        })?;
    }
    let initial = format!("--initial-branch={UNBORN}");
    let ran = run(staged, &["init", "--quiet", "--template=", &initial])?;
    if !ran.ok() {
        return Err(git_failed("make the repository", &ran));
    }
    let source = source
        .to_str()
        .ok_or_else(|| Refused::Git("the repository's path is not text".into()))?;
    // The source's own git answers the fetch, so what it would run is switched off there too.
    // The pack-objects hook is not among them: git reads that key only from the system, the
    // global and the command line's config, never a repository's, so a predecessor's own config
    // cannot name one, and the person's own global config is theirs to trust.
    let upload_pack = "git -c core.hooksPath=/dev/null upload-pack";
    let mut args: Vec<String> = FETCHES_WITH.iter().map(|one| (*one).to_owned()).collect();
    args.extend(
        [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--upload-pack",
            upload_pack,
            source,
            "+refs/heads/*:refs/heads/*",
            // The successor's HEAD is on this branch, unborn: git refuses to fetch into it.
            "^refs/heads/purlis/held",
        ]
        .map(str::to_owned),
    );
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = git::run_network(staged, None, &args).map_err(git_missing)?;
    if !ran.ok() {
        // Git's own words are never carried: they can quote the source repository.
        let code = ran
            .code
            .map_or_else(|| "none".to_owned(), |code| code.to_string());
        return Err(Refused::Git(format!(
            "the predecessor's repository could not be read, so nothing was seeded (git exit code {code})"
        )));
    }
    Ok(())
}
