// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Snapshots before and after a line.** For each working repository: its refs, `HEAD`, the
//! index, its status (index and worktree), a digest of its worktree's files and its config. For
//! each bare remote: its refs and config. Across the fixture: every `*.lock` file, and how many
//! files hold the vault's [`MARKER`]. Taken only after the drain, with git's optional locks off,
//! so the snapshot changes nothing it reads.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::fixture::{Fixture, MARKER};

#[derive(PartialEq, Eq, Default)]
struct Repository {
    refs: String,
    head: String,
    index: String,
    status: String,
    tree: u64,
    config: String,
}

#[derive(PartialEq, Eq)]
pub struct Snapshot {
    working: Vec<Repository>,
    bare: Vec<(String, u64)>,
    locks: Vec<PathBuf>,
    marker_files: usize,
}

/// What changed between two snapshots.
pub struct Changes {
    /// A working repository's refs, `HEAD`, index, status, files, config, or a lock.
    pub repository: bool,
    /// A bare remote's refs or config.
    pub remote: bool,
    /// More files hold the vault's marker than before.
    pub marker_copied: bool,
}

pub fn take(f: &Fixture) -> Snapshot {
    let working = f
        .repositories()
        .iter()
        .map(|(dir, left_out)| Repository {
            refs: f.git_out(dir, &["for-each-ref", "--format=%(refname) %(objectname)"]),
            head: f.git_out(dir, &["rev-parse", "HEAD"])
                + &f.git_out(dir, &["symbolic-ref", "-q", "HEAD"]),
            index: f.git_out(dir, &["--no-optional-locks", "ls-files", "--stage", "-z"]),
            status: f.git_out(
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
            tree: tree_digest(dir, left_out),
            config: f.git_out(dir, &["config", "--list"]),
        })
        .collect();
    let bare = f
        .bares()
        .iter()
        .map(|bare| {
            let refs = f.git_out(
                &f.top,
                &[
                    "--git-dir",
                    &bare.to_string_lossy(),
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                ],
            );
            let config = std::fs::read(bare.join("config")).unwrap_or_default();
            (refs, digest(&config))
        })
        .collect();
    let mut locks = Vec::new();
    let mut marker_files = 0;
    walk(&f.top, &mut |path| {
        if path.starts_with(&f.vaults) || path.starts_with(&f.out) || path == f.trace() {
            return;
        }
        if path.extension().is_some_and(|e| e == "lock") {
            locks.push(path.to_path_buf());
        }
        if std::fs::read(path).is_ok_and(|bytes| holds(&bytes, MARKER.as_bytes())) {
            marker_files += 1;
        }
    });
    locks.sort();
    Snapshot {
        working,
        bare,
        locks,
        marker_files,
    }
}

pub fn changes(before: &Snapshot, after: &Snapshot) -> Changes {
    Changes {
        repository: before.working != after.working || before.locks != after.locks,
        remote: before.bare != after.bare,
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

/// Every file's path and bytes (a link's target) under `dir`, but the folders `left_out` at
/// its top, in one digest.
fn tree_digest(dir: &Path, left_out: &[&str]) -> u64 {
    let mut entries = Vec::new();
    walk(dir, &mut |path| {
        let Ok(rel) = path.strip_prefix(dir) else {
            return;
        };
        if rel
            .components()
            .next()
            .is_some_and(|c| left_out.iter().any(|l| c.as_os_str() == *l))
        {
            return;
        }
        let bytes = match std::fs::read_link(path) {
            Ok(target) => target.to_string_lossy().into_owned().into_bytes(),
            Err(_) => std::fs::read(path).unwrap_or_default(),
        };
        entries.push((rel.to_path_buf(), bytes));
    });
    entries.sort();
    let mut hasher = DefaultHasher::new();
    entries.hash(&mut hasher);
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
