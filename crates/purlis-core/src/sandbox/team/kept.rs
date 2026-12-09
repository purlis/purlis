// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A committed off read again, unchanged, starts no program** (#7901, FS-C1b).
//!
//! [`super::arrival`] reads the manifest's history with git (at least three program starts),
//! and every read of the sandbox's state and level asked it again. What it decides from is
//! fixed by content ids and two files of the repository, so its answer is kept with them, by
//! the project's folder, and used again while each still says what it said:
//!
//! - **`HEAD`'s commit id**, and **the manifest's path and blob id in that commit's tree**:
//!   what the history is read back from, and the file it reads;
//! - **the upstream commit purlis's own fetch kept** ([`super::super::local::fetched_upstream`]):
//!   what the off is verified against;
//! - **whether `info/grafts` exists**, which calls every off local, and **a hash of the
//!   `shallow` file**, which says where the history read back stops.
//!
//! Each is read in-process, never by starting git: `HEAD` and its tree through
//! [`crate::worktree::git::head`], which opens the repository git would read there, isolated
//! and with replacement objects off (as git is asked, `--no-replace-objects`), and the rest as
//! plain files. Where that read says nothing, nothing is stamped. **The read asks for
//! what was stamped**: the commit and upstream it names by their ids, never `HEAD` or the
//! upstream as they stand by then (`super::History`), so what it reads is what those ids give.
//! **It is stamped again once read**, and kept only where both stamps are the same: a change
//! made while it read (to the `shallow` file, which no id names, or anything else) keeps
//! nothing, so its answer never comes back under the stamp it was not read from. It is checked
//! on every read: no event is trusted to say the answer moved. **Unsure is a full read**: where
//! any of it cannot be read, or git did not answer every ask of the read
//! ([`super::History::answered`]), nothing is kept, with one exception: in a shallow repository
//! the arrival's first parent read missing is the clone's shape, not an unanswered ask, so the
//! `Local` read without it is kept, and a parent that arrives later without the `shallow` file,
//! `HEAD` or the upstream moving is read only once the stamp changes or the app restarts
//! (`super::written_parent`). It never names the upstream, so that is safe. Objects are named by their content, so an
//! answer kept for these ids is one a read of the same bytes gives again; a store whose bytes
//! are later changed under the same ids takes nothing back from what was verified of them.
//!
//! The map is never evicted: it holds one small entry per project folder this process reads,
//! replaced as the project changes, never added to.
//!
//! In memory and in this process only: nothing is written, so there is no store to give a tier
//! (ADR 0069).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use super::Arrival;

/// What the arrival of a project's off was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stamp {
    /// `HEAD`'s commit.
    pub(super) head: gix::ObjectId,
    /// The manifest's path from the top of the repository.
    at: PathBuf,
    /// The manifest's blob at `HEAD`, or none where `HEAD` holds no file there.
    pub(super) manifest: Option<gix::ObjectId>,
    /// The upstream commit purlis's own fetch kept, as it kept it.
    pub(super) upstream: Option<String>,
    /// Whether the repository has a grafts file.
    pub(super) grafts: bool,
    /// The SHA-256 of the `shallow` file, or none where the repository is not shallow.
    pub(super) shallow: Option<[u8; 32]>,
    /// The repository all of this was read from, its top and git directory, as
    /// [`crate::worktree::git::head::open_own`] opened and checked it: the project's own, and at
    /// an anchored root the `.git` purlis recorded. The history read is pinned to it (#9173), so
    /// git is not asked again to find what this read already found.
    pub(super) held: (PathBuf, PathBuf),
}

/// An arrival as it was read (none where no commit turns the sandbox off), and what from.
type Kept = (Stamp, Option<Arrival>);

/// Each project's kept arrival, by its folder.
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Default::default);

/// What the arrival of the off in the project at `root` would be read from now, or none where
/// purlis cannot say: no repository [`crate::worktree::git::head::open_own`] reads there (the
/// project's own, and at an anchored root only the `.git` purlis recorded, #8761, #8978), no
/// commit at `HEAD`, or a file it cannot read.
pub(super) fn stamp(root: &Path) -> Option<Stamp> {
    let head = crate::worktree::git::head::open_own(root)?;
    let at = head.path_of(&crate::names::manifest(root))?;
    let manifest = head.entry(&at)?.map(|entry| entry.object_id());
    let repo = head.repo();
    // Where git reads it: `shallow` in the common directory.
    let shallow = match std::fs::read(repo.common_dir().join("shallow")) {
        Ok(bytes) => {
            use sha2::Digest as _;
            Some(sha2::Sha256::digest(&bytes).into())
        }
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    Some(Stamp {
        head: head.commit(),
        at,
        manifest,
        upstream: super::super::local::fetched_upstream(root),
        grafts: repo.common_dir().join("info/grafts").try_exists().ok()?,
        shallow,
        held: head.held(),
    })
}

/// The arrival kept for `root` where it was read from what `stamp` says.
pub(super) fn kept(root: &Path, stamp: &Stamp) -> Option<Option<Arrival>> {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(root)
        .filter(|(was, _)| was == stamp)
        .map(|(_, arrival)| arrival.clone())
}

/// Keeps `arrival` for `root`, read from what `stamp` says.
pub(super) fn keep(root: &Path, stamp: Stamp, arrival: Option<Arrival>) {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(root.to_path_buf(), (stamp, arrival));
}

/// Lets go of what is kept for `root`.
#[cfg(test)]
pub(super) fn forget(root: &Path) {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(root);
}
