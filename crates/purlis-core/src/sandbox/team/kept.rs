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
//! Each is read in-process, through gitoxide opened
//! [isolated](gix::open::Options::isolated) with replacement objects off (as git is asked,
//! `--no-replace-objects`), or as a plain file, never by starting git. **The read asks for
//! what was stamped**: the commit and upstream it names by their ids, never `HEAD` or the
//! upstream as they stand by then (`super::History`), so what it reads is what those ids give.
//! **It is stamped again once read**, and kept only where both stamps are the same: a change
//! made while it read (to the `shallow` file, which no id names, or anything else) keeps
//! nothing, so its answer never comes back under the stamp it was not read from. It is checked
//! on every read: no event is trusted to say the answer moved. **Unsure is a full read**: where
//! any of it cannot be read, or git did not answer every ask of the read
//! ([`super::History::answered`]), nothing is kept. Objects are named by their content, so an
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
    shallow: Option<Vec<u8>>,
}

/// An arrival as it was read (none where no commit turns the sandbox off), and what from.
type Kept = (Stamp, Option<Arrival>);

/// Each project's kept arrival, by its folder.
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Default::default);

/// What the arrival of the off in the project at `root` would be read from now, or none where
/// purlis cannot say: no repository gitoxide opens there, no commit at `HEAD`, or a file it
/// cannot read.
pub(super) fn stamp(root: &Path) -> Option<Stamp> {
    let repo = gix::discover_opts(
        root,
        gix::discover::upwards::Options::default(),
        gix::open::Options::isolated().config_overrides(["core.useReplaceRefs=false"]),
    )
    .ok()?;
    let commit = repo.head_commit().ok()?;
    let manifest = crate::names::manifest(root);
    let top = std::fs::canonicalize(repo.workdir()?).ok()?;
    let at = std::fs::canonicalize(manifest.parent()?)
        .ok()?
        .strip_prefix(&top)
        .ok()?
        .join(manifest.file_name()?);
    let manifest = commit
        .tree()
        .ok()?
        .lookup_entry_by_path(&at)
        .ok()?
        .map(|entry| entry.object_id());
    // Where git reads it: `shallow` in the common directory.
    let shallow = match std::fs::read(repo.common_dir().join("shallow")) {
        Ok(bytes) => {
            use sha2::Digest as _;
            Some(sha2::Sha256::digest(&bytes).to_vec())
        }
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    Some(Stamp {
        head: commit.id,
        at,
        manifest,
        upstream: super::super::local::fetched_upstream(root),
        grafts: repo.common_dir().join("info/grafts").try_exists().ok()?,
        shallow,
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
pub(super) fn forget(root: &Path) {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(root);
}
