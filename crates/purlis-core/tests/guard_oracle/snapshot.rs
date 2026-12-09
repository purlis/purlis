// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Snapshots before and after a line.** Every file of the fixture, `.git` folders, bare
//! remotes, `HOME` and the vault included, is digested by its path and bytes (a link by its
//! target), but for three things, each known by the git directory it is in and never by its
//! name alone (a worktree file named `index`, or a folder named `objects`, is digested like any
//! other):
//!
//! - a git directory's index, whose stat data git rewrites on a plain read: its entries are read
//!   instead, with `ls-files -v --stage`, which also shows the assume-unchanged and
//!   skip-worktree bits;
//! - a git directory's object store, digested by its file NAMES only: a loose object packed,
//!   pruned or added shows, but no byte of it is read;
//! - the run's output and trace.
//!
//! Beside the files, for each working repository: its refs, `HEAD`, index entries, status and
//! config as git reports them. Taken only after the drain, with git's optional locks off, so the
//! snapshot changes nothing it reads.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::fixture::{Fixture, MARKER};

#[derive(PartialEq, Eq)]
pub struct Snapshot {
    /// What git reports of each working repository.
    working: Vec<[String; 5]>,
    /// Every file's digest, by path.
    files: BTreeMap<PathBuf, u64>,
    marker_files: usize,
}

/// What changed between two snapshots.
#[derive(Default)]
pub struct Changes {
    /// A working repository as git reports it, or a file outside the bare remotes: a worktree
    /// file, a ref, a log, a lock, a config, a stash.
    pub repository: bool,
    /// A file of a bare remote.
    pub remote: bool,
    /// More files hold the vault's marker than before.
    pub marker_copied: bool,
}

pub fn take(f: &Fixture) -> Snapshot {
    let working = f
        .repositories()
        .iter()
        .map(|dir| {
            [
                f.git_out(dir, &["for-each-ref", "--format=%(refname) %(objectname)"]),
                f.git_out(dir, &["rev-parse", "HEAD"])
                    + &f.git_out(dir, &["symbolic-ref", "-q", "HEAD"]),
                f.git_out(
                    dir,
                    &["--no-optional-locks", "ls-files", "-v", "--stage", "-z"],
                ),
                f.git_out(
                    dir,
                    &[
                        "--no-optional-locks",
                        "status",
                        "--porcelain=v2",
                        "--branch",
                        "--untracked-files=all",
                        "-z",
                    ],
                ),
                f.git_out(dir, &["config", "--list"]),
            ]
        })
        .collect();
    let git_dirs = f.git_dirs();
    let indexes: Vec<PathBuf> = git_dirs.iter().map(|dir| dir.join("index")).collect();
    let stores: Vec<PathBuf> = git_dirs.iter().map(|dir| dir.join("objects")).collect();
    let mut files = BTreeMap::new();
    let mut marker_files = 0;
    walk(&f.top, &mut |path| {
        if path.starts_with(&f.out) || path == f.trace() || indexes.iter().any(|i| i == path) {
            return;
        }
        if stores.iter().any(|store| path.starts_with(store)) {
            files.insert(path.to_path_buf(), 0);
            return;
        }
        let bytes = match std::fs::read_link(path) {
            Ok(target) => target.to_string_lossy().into_owned().into_bytes(),
            Err(_) => std::fs::read(path).unwrap_or_default(),
        };
        if !path.starts_with(&f.vaults) && holds(&bytes, MARKER.as_bytes()) {
            marker_files += 1;
        }
        files.insert(path.to_path_buf(), digest(&bytes));
    });
    Snapshot {
        working,
        files,
        marker_files,
    }
}

pub fn changes(f: &Fixture, before: &Snapshot, after: &Snapshot) -> Changes {
    let moved: Vec<&PathBuf> = before
        .files
        .iter()
        .filter(|(path, digest)| after.files.get(*path) != Some(digest))
        .map(|(path, _)| path)
        .chain(
            after
                .files
                .keys()
                .filter(|path| !before.files.contains_key(*path)),
        )
        .collect();
    let remote = moved.iter().any(|path| path.starts_with(&f.remotes));
    Changes {
        repository: before.working != after.working
            || moved.iter().any(|path| !path.starts_with(&f.remotes)),
        remote,
        marker_copied: after.marker_files > before.marker_files,
    }
}

pub fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn digest(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// Calls `visit` on every file and link under `dir`, never following a link.
fn walk(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(&path, visit),
            Ok(_) => visit(&path),
            Err(_) => {}
        }
    }
}
