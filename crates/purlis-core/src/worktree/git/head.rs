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
//! anywhere else [`open`] says nothing and the caller asks git, which answers, or refuses, as it
//! always has:
//!
//! - **the folder's `.git` link is one purlis follows** ([`crate::worktree::link::of`]), and
//!   gitoxide found the same work tree and git directory: a clone's `.git` folder, or the git
//!   directory a checked `.git` file names;
//! - **every path git would weigh for ownership is this user's own**: the `.git` file, the git
//!   directory, its common directory and the work tree (`TrustPolicy::Required(Full)`), and no
//!   `SUDO_UID` is set, which gitoxide counts as an owner and git only for root. git honours
//!   `safe.directory` as well; a repository it would read only through that is git's to read;
//! - **no isolation holds this thread** ([`super::isolation`]), which gives git a ceiling and a
//!   pinned git directory this read does not take;
//! - **a work tree, and a commit at `HEAD`**: a bare repository, which git refuses unless named
//!   ([`super::BARE_ONLY_WHEN_NAMED`]), and an unborn `HEAD` are git's to answer.
//!
//! What it reads is named by content: an entry of `HEAD`'s tree, and that entry's blob.
//! Anything but a blob there (a tree, a submodule's commit), or an object it cannot read, is
//! again git's to answer.

use std::path::{Path, PathBuf};

use crate::worktree::link::{self, Check, Link};

/// A project's repository as it stands at `HEAD`, opened in this process ([`open`]).
pub(crate) struct Head {
    repo: gix::Repository,
    /// `HEAD`'s commit.
    commit: gix::ObjectId,
    /// The work tree's top, canonical.
    top: PathBuf,
}

/// The repository the folder `dir` belongs to, at `HEAD`, where it is the one [`super::run`]'s
/// git reads there and would read without refusing; none anywhere else (the [module](self)'s
/// list).
pub(crate) fn open(dir: &Path) -> Option<Head> {
    if super::isolation().is_some() || std::env::var_os("SUDO_UID").is_some() {
        return None;
    }
    let link = link::of(dir, Check::Whole).ok()?;
    let mut upwards = gix::discover::upwards::Options::default();
    upwards.trust = gix::discover::upwards::TrustPolicy::Required(gix::sec::Trust::Full);
    let repo = gix::discover_opts(
        dir,
        upwards,
        gix::open::Options::isolated().config_overrides(["core.useReplaceRefs=false"]),
    )
    .ok()?;
    let top = std::fs::canonicalize(repo.workdir()?).ok()?;
    let git_dir = std::fs::canonicalize(repo.git_dir()).ok()?;
    let as_git_reads = match link {
        Link::Clone { top: clone } => {
            std::fs::canonicalize(&clone).ok()? == top
                && std::fs::canonicalize(clone.join(".git")).ok()? == git_dir
        }
        Link::Linked {
            top: linked,
            git_dir: checked,
        } => std::fs::canonicalize(&linked).ok()? == top && checked == git_dir,
        Link::None => false,
    };
    if !as_git_reads {
        return None;
    }
    let commit = repo.head_id().ok()?.detach();
    Some(Head { repo, commit, top })
}

impl Head {
    /// `HEAD`'s commit.
    pub(crate) fn commit(&self) -> gix::ObjectId {
        self.commit
    }

    /// The repository, opened as [`open`] opens it.
    pub(crate) fn repo(&self) -> &gix::Repository {
        &self.repo
    }

    /// `file`'s path from the top of the work tree, as git names `./<file>` asked in the folder
    /// `file` is in: that folder as the kernel names it, below the top. None where it is not
    /// below the top.
    pub(crate) fn path_of(&self, file: &Path) -> Option<PathBuf> {
        let folder = std::fs::canonicalize(file.parent()?).ok()?;
        Some(folder.strip_prefix(&self.top).ok()?.join(file.file_name()?))
    }

    /// The entry at `at` in `HEAD`'s tree: `Some(None)` where the tree has no such path, and
    /// none where a tree on the way cannot be read.
    pub(crate) fn entry(&self, at: &Path) -> Option<Option<gix::object::tree::Entry<'_>>> {
        let tree = self.repo.find_commit(self.commit).ok()?.tree().ok()?;
        tree.lookup_entry_by_path(at).ok()
    }

    /// The bytes of the file at `at` in `HEAD`'s tree, as `git show HEAD:<at>` prints them:
    /// `Some(None)` where the tree has no such path, and none where what is there is not a blob
    /// or cannot be read.
    pub(crate) fn file(&self, at: &Path) -> Option<Option<Vec<u8>>> {
        let Some(entry) = self.entry(at)? else {
            return Some(None);
        };
        if !entry.mode().is_blob_or_symlink() {
            return None;
        }
        let blob = self.repo.find_blob(entry.object_id()).ok()?;
        Some(Some(blob.detach().data))
    }
}
