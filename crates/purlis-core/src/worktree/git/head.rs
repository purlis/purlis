// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's `HEAD`, read in this process** (#8068, FS-C1c): the commit and a file's blob
//! that `git rev-parse HEAD` and `git show HEAD:./<file>`, run by [`super::run`] in the same
//! folder, would read, with no program started.
//!
//! The repository is found by gitoxide from the folder upwards, as git finds it, opened
//! [isolated](gix::open::Options::isolated) with replacement objects off
//! (`core.useReplaceRefs=false`, as [`super::NO_PROGRAMS`] holds git). **It is read only where
//! it is the repository [`super::run`]'s git would read, and would read without refusing**;
//! anywhere else [`open_own`] says nothing and the caller asks git, which answers, or refuses, as
//! it always has:
//!
//! - **the folder's `.git` link is the plane's own** ([`crate::worktree::link::of_own`]), read
//!   once, and gitoxide found the same work tree and git directory: a clone's `.git` folder, or
//!   the git directory a checked `.git` file names;
//! - **every path git would weigh for ownership is this user's own**: the `.git` file, the git
//!   directory, its common directory and the work tree (`TrustPolicy::Required(Full)`), and no
//!   `SUDO_UID` is set, which gitoxide counts as an owner and git only for root. git honours
//!   `safe.directory` as well; a repository it would read only through that is git's to read;
//! - **no isolation holds this thread** ([`super::isolation`]), which gives git a ceiling and a
//!   pinned git directory this read does not take;
//! - **a work tree, and a commit at `HEAD`**: a bare repository, which git refuses unless named
//!   ([`super::BARE_ONLY_WHEN_NAMED`]), and an unborn `HEAD` are git's to answer;
//! - **a repository configuration git reads without dying**: it is read strictly
//!   ([`gix::open::Options::strict_config`]), so a value gitoxide cannot take (`core.bare=maybe`)
//!   is git's to answer, and it sets no `extensions.*` key but those [`KNOWN_EXTENSIONS`] names,
//!   so a repository git refuses to open for an extension it does not know is git's to refuse;
//! - **a folder git names as gitoxide does**: below the top, its path is plain ASCII, and it is
//!   not at or below the git directory. git on macOS precomposes a decomposed name
//!   (`core.precomposeUnicode`), so the tree holds `café` where the disk spells `cafe\u{301}`, and
//!   git refuses `./<file>` inside the git directory, where no tree entry is.
//!
//! **What this does not hold**: git also dies on a bad value in the global, system or an
//! included configuration, which a repository opened isolated never reads. There git refuses,
//! which is read as `strict`, where this read answers with what `HEAD` holds.
//!
//! What it reads is named by content: an entry of `HEAD`'s tree, and that entry's blob.
//! Anything but a blob there (a tree, a submodule's commit), or an object it cannot read, is
//! again git's to answer.

use std::path::{Path, PathBuf};

use crate::worktree::link::{self, Check, Link};

/// The `extensions.*` keys, lowercase, a repository opened here may set, each with the one
/// value it may have (none for any value): those gitoxide reads as git does, and that change
/// nothing about how `HEAD` and its tree are read. Any other is git's to answer, and two are
/// left to git on purpose: `worktreeconfig`, whose `config.worktree` git reads and dies on
/// where a strict open here would not, and `refstorage`, which a git older than 2.45 (the
/// `/usr/bin/git` purlis may pick) refuses whatever its value.
const KNOWN_EXTENSIONS: [(&str, Option<&str>); 4] = [
    ("partialclone", None),
    ("noop", None),
    ("preciousobjects", None),
    ("objectformat", Some("sha1")),
];

/// A project's repository as it stands at `HEAD`, opened in this process ([`open_own`]).
pub(crate) struct Head {
    repo: gix::Repository,
    /// `HEAD`'s commit.
    commit: gix::ObjectId,
    /// The work tree's top, canonical.
    top: PathBuf,
    /// The git directory and the common directory, canonical.
    git_dirs: [PathBuf; 2],
}

/// The repository the folder `dir` belongs to, at `HEAD`, where it is the one [`super::run`]'s
/// git reads there and would read without refusing; none anywhere else (the [module](self)'s
/// list). It reads the folder's link as [`link::of`] does, which follows a `.git` link to a git
/// directory kept elsewhere, as git does; nothing outside the tests reads that way since #9230,
/// and the tests of what is left to git go through it.
#[cfg(test)]
fn open(dir: &Path) -> Option<Head> {
    open_as(dir, sudo(), lenient)
}

/// Whether `SUDO_UID` is set.
fn sudo() -> bool {
    std::env::var_os("SUDO_UID").is_some()
}

/// The link [`open`] reads: [`link::of`]'s, which follows a `.git` link as git does.
#[cfg(test)]
fn lenient(dir: &Path) -> Option<Link> {
    link::of(dir, Check::Whole).ok()
}

/// **The plane root `root`'s own repository, at `HEAD`, opened and then checked** (#8635,
/// #8761): the [module](self)'s read, only where [`crate::worktree::link::of_own`] reads the folder's link as the
/// plane's own, and only where the repository gitoxide opened is one the plane's record holds
/// ([`crate::secrets::answers::opened_as_recorded`]), which is asked of the repository opened,
/// after the open: a `.git` that was not there at the check and is at the open is never read.
/// What decides a plane's committed policy in this process opens it here, and nowhere else.
///
/// **The folder is walked once** (#9230): what gitoxide finds is compared with the link
/// [`link::of_own`] read, never with a second, lenient walk's. After gitoxide has found the
/// repository, its work tree and git directory must resolve to that link's, and the `.git`
/// at the link's top must still be what `of_own` takes there, looked at without following
/// it: a folder for a clone, a file for a linked worktree. So a `.git` swapped after the walk
/// for a symlink, or for a file `of_own` refuses, is not read as the plane's. These are
/// checks of paths made after the open, not of what gitoxide holds open.
pub(crate) fn open_own(root: &Path) -> Option<Head> {
    let head = open_as(root, sudo(), |root| link::of_own(root).ok())?;
    crate::secrets::answers::opened_as_recorded(root, &head.top).ok()?;
    Some(head)
}

/// The [module](self)'s read, where `sudo` says whether `SUDO_UID` is set and `walk` reads the
/// folder's link, the one walk whose answer what gitoxide finds must match.
fn open_as(dir: &Path, sudo: bool, walk: impl FnOnce(&Path) -> Option<Link>) -> Option<Head> {
    if super::isolation().is_some() || sudo {
        return None;
    }
    let link = walk(dir)?;
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("discover");
    let mut upwards = gix::discover::upwards::Options::default();
    upwards.trust = gix::discover::upwards::TrustPolicy::Required(gix::sec::Trust::Full);
    let repo = gix::discover_opts(
        dir,
        upwards,
        gix::open::Options::isolated()
            .strict_config(true)
            .config_overrides(["core.useReplaceRefs=false"]),
    )
    .ok()?;
    if !only_known_extensions(&repo) || sets_gitoxide_keys(&repo) {
        return None;
    }
    let top = std::fs::canonicalize(repo.workdir()?).ok()?;
    let git_dir = std::fs::canonicalize(repo.git_dir()).ok()?;
    let common_dir = std::fs::canonicalize(repo.common_dir()).ok()?;
    // What stands at `.git` now, not followed: `of_own` takes a folder for a clone and a file
    // for a linked worktree, never a symlink, so neither may have become one since.
    let standing = |top: &Path| std::fs::symlink_metadata(top.join(".git")).ok();
    let as_git_reads = match link {
        Link::Clone { top: clone } => {
            std::fs::canonicalize(&clone).ok()? == top
                && std::fs::canonicalize(clone.join(".git")).ok()? == git_dir
                && standing(&clone)?.is_dir()
        }
        Link::Linked {
            top: linked,
            git_dir: checked,
        } => {
            std::fs::canonicalize(&linked).ok()? == top
                && checked == git_dir
                && standing(&linked)?.is_file()
        }
        Link::None => false,
    };
    if !as_git_reads {
        return None;
    }
    // Peeled to the commit, as `HEAD` names one through a tag.
    let commit = repo.head_commit().ok()?.id;
    Some(Head {
        repo,
        commit,
        top,
        git_dirs: [git_dir, common_dir],
    })
}

/// Whether `repo`'s configuration has any `gitoxide` section: keys only gitoxide reads (such as
/// `gitoxide.core.refsNamespace`, which moves every ref, `HEAD` included, under a namespace git
/// ignores), so gitoxide and git could read different commits. Such a repository is git's to read.
fn sets_gitoxide_keys(repo: &gix::Repository) -> bool {
    repo.config_snapshot()
        .plumbing()
        .sections_by_name("gitoxide")
        .is_some_and(|mut sections| sections.next().is_some())
}

/// **A clone's repository, opened in this process to read its refs** (#8631): the git
/// directory a call [`super::run`] makes in `clone` uses, where it is one this process reads as
/// git does; none anywhere else, and the caller asks git.
///
/// Unlike [`open_own`], it is read **under an isolation too** ([`super::isolated`]), as the sweep
/// runs: there git is held to the directory a pin names, so this opens that very directory,
/// and nothing where the pins no longer hold ([`super::Isolated::holds`]) or `clone` is below a
/// pinned tree rather than its top. Unpinned, it is the clone's own `.git` folder, as
/// [`crate::worktree::link`] reads it. Neither is found by discovery, so a ceiling changes
/// nothing. As for [`open_own`], every path git weighs for ownership is this user's own and no
/// `SUDO_UID` is set, the configuration is read strictly and sets only [`KNOWN_EXTENSIONS`],
/// and a git directory that is a linked worktree's (`commondir`) or keeps its refs in a
/// reftable, or whose configuration has a `gitoxide` section ([`sets_gitoxide_keys`]), is git's
/// to read.
pub(crate) fn clone_refs(clone: &Path) -> Option<gix::Repository> {
    if std::env::var_os("SUDO_UID").is_some() {
        return None;
    }
    let top = std::fs::canonicalize(clone).ok()?;
    let own = || match link::of(&top, Check::Whole).ok()? {
        Link::Clone { top: found } if std::fs::canonicalize(&found).ok()? == top => {
            Some(top.join(".git"))
        }
        _ => None,
    };
    let git_dir = match super::isolation() {
        Some(held) => match held.pin_in(&top) {
            Some((tree, pinned)) if tree == top && held.holds() => pinned.to_path_buf(),
            Some(_) => return None,
            None => own()?,
        },
        None => own()?,
    };
    let git_dir = std::fs::canonicalize(git_dir).ok()?;
    for path in [&top, &git_dir] {
        if gix::sec::Trust::from_path_ownership(path).ok()? != gix::sec::Trust::Full {
            return None;
        }
    }
    if git_dir.join("commondir").exists() || git_dir.join("reftable").exists() {
        return None;
    }
    let repo = gix::open_opts(
        &git_dir,
        gix::open::Options::isolated()
            .strict_config(true)
            .config_overrides(["core.useReplaceRefs=false"]),
    )
    .ok()?;
    (only_known_extensions(&repo) && !sets_gitoxide_keys(&repo)).then_some(repo)
}

/// Whether `repo`'s configuration sets no `extensions.*` key but [`KNOWN_EXTENSIONS`], each
/// with its value.
fn only_known_extensions(repo: &gix::Repository) -> bool {
    known_extensions_only(repo.config_snapshot().plumbing())
}

/// Whether the configuration `config` sets no `extensions.*` key but [`KNOWN_EXTENSIONS`], each
/// with its value: one git reads the repository's refs and objects in as gitoxide does.
pub(crate) fn known_extensions_only(config: &gix::config::File) -> bool {
    let Some(sections) = config.sections_by_name("extensions") else {
        return true;
    };
    for section in sections {
        let body = section.body();
        for key in body.value_names() {
            let key = key.to_ascii_lowercase();
            let Some((_, wanted)) = KNOWN_EXTENSIONS.iter().find(|(known, _)| *known == key) else {
                return false;
            };
            if let Some(wanted) = wanted {
                let all = body.values(key.as_str());
                if all.is_empty() || all.iter().any(|value| value != wanted) {
                    return false;
                }
            }
        }
    }
    true
}

impl Head {
    /// `HEAD`'s commit.
    pub(crate) fn commit(&self) -> gix::ObjectId {
        self.commit
    }

    /// The repository, opened as [`open_own`] opens it.
    pub(crate) fn repo(&self) -> &gix::Repository {
        &self.repo
    }

    /// The work tree's top and the git directory, canonical: what a git call is pinned to so
    /// that it reads this repository and discovers no other (`--work-tree`, `--git-dir`).
    pub(crate) fn held(&self) -> (PathBuf, PathBuf) {
        (self.top.clone(), self.git_dirs[0].clone())
    }

    /// `file`'s path from the top of the work tree, as git names `./<file>` asked in the folder
    /// `file` is in: that folder as the kernel names it, below the top. None where it is not
    /// below the top, where it is at or below the git directory, which git refuses, and where
    /// the path below the top is not plain ASCII, which git may spell otherwise than the disk
    /// does (the [module](self)'s list).
    pub(crate) fn path_of(&self, file: &Path) -> Option<PathBuf> {
        let folder = std::fs::canonicalize(file.parent()?).ok()?;
        if self
            .git_dirs
            .iter()
            .any(|git_dir| folder.starts_with(git_dir))
        {
            return None;
        }
        let at = folder.strip_prefix(&self.top).ok()?.join(file.file_name()?);
        at.to_str().is_some_and(|at| at.is_ascii()).then_some(at)
    }

    /// The entry at `at` in `HEAD`'s tree: `Some(None)` where the tree has no such path, and
    /// none where a tree on the way cannot be read.
    pub(crate) fn entry(&self, at: &Path) -> Option<Option<gix::object::tree::Entry<'_>>> {
        let tree = self.repo.find_commit(self.commit).ok()?.tree().ok()?;
        tree.lookup_entry_by_path(at).ok()
    }
}

#[cfg(test)]
mod tests;
