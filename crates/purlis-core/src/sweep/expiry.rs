// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis keeps of its removals expires** (R1.2, #8161, design §3.6).

use std::path::{Path, PathBuf};

use super::Limits;
use super::intent::StateRecords;
use crate::worktree::git;

/// What a pass expires with.
pub struct Expires<'a> {
    /// The project's root.
    pub plane: &'a Path,
    /// Its records, which know the project's state folder and its root.
    pub records: &'a StateRecords,
    pub limits: &'a Limits,
    pub isolation: &'a git::Isolated,
    /// Asked between two things to expire: the pass ends where it says so.
    pub stopped: &'a dyn Fn() -> bool,
}

/// What a pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expired {
    /// The hidden refs dropped, by their whole names.
    pub refs: Vec<String>,
    /// Removed's month files deleted.
    pub months: Vec<PathBuf>,
    /// The marks whose files went.
    pub marks: Vec<ulid::Ulid>,
    /// The locks with no mark that went.
    pub locks: Vec<ulid::Ulid>,
    /// The entries of `folders-seen.json` dropped.
    pub seen: Vec<String>,
    /// What could not be judged or dropped, each with why: kept until a later pass.
    pub kept: Vec<String>,
}

/// One pass, every age read at `at`.
pub fn run(with: &Expires<'_>, at: jiff::Timestamp) -> Expired {
    let _ = (with, at);
    Expired::default()
}
