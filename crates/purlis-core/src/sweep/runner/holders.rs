// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What holds a runner's disk, by kind and size** (#10752, D-DISK-13): the one reading of it.
//!
//! - **A walk with `du` for each kind**, on a thread of its own, one at a time, and **kept for
//!   [`Limits::measure_closed_every`]**: a walk of a full disk takes minutes, and who asks is told
//!   at once that it is not known yet.
//! - **A kind whose size could not be read is left out**, never said to be 0, and so is one that
//!   is a mount of its own: it is not this disk's. A kind with no folder here holds nothing, and
//!   says so.
//! - **Build outputs are said beside the branch folders they are in** (#10756), where they are asked
//!   for: which they are is git's to say, folder by folder. A send that waits for room does not
//!   wait for that: while a walk goes, it is told what was measured last. Before the first walk has
//!   ended there is nothing to tell it.
//! - Kinds and sizes only: no path, folder, branch or project is named.
//! - What a clearing took is not said to be there: a measurement it overtook is thrown away.
//!
//! [`Limits::measure_closed_every`]: crate::sweep::Limits::measure_closed_every

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_session_protocol::session::{Holder, HolderKind};

use super::clearing;
use crate::finished;
use crate::forge::budget::Time;
use crate::measure::{Measure, Volume};
use crate::sweep::Folder;
use crate::worktree::git;

/// What holds the disk, as it was measured last.
#[derive(Default)]
pub(super) struct Holders(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    last: Option<Found>,
    measuring: bool,
    /// Moves with each clearing, so a measurement begun before one is known for old.
    clearings: u64,
}

/// One measurement.
struct Found {
    /// When, on the clock that never goes back.
    at: u64,
    /// Whether the build outputs were asked for.
    outputs: bool,
    holders: Vec<Holder>,
}

fn locked(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a measurement reads through.
pub(super) struct Through {
    pub(super) time: Arc<dyn Time>,
    pub(super) volume: Arc<dyn Volume>,
    pub(super) measure: Arc<dyn Measure>,
}

impl Holders {
    /// **What holds the disk of `projects`**, measured at most `keep` ago, its build outputs too
    /// where `outputs` asks for them; else `None`, and it is being measured. While that goes, who
    /// does not ask for the outputs is answered with the last measurement, however long ago.
    pub(super) fn of(
        &self,
        projects: &Path,
        keep: Duration,
        outputs: bool,
        through: impl FnOnce() -> Through,
    ) -> Option<Vec<Holder>> {
        let through = through();
        let keep = u64::try_from(keep.as_millis()).unwrap_or(u64::MAX);
        let mut known = locked(&self.0);
        if let Some(last) = &known.last
            && (last.outputs || !outputs)
            && through.time.monotonic().saturating_sub(last.at) < keep
        {
            return Some(last.holders.clone());
        }
        if known.measuring {
            let last = known.last.as_ref().filter(|_| !outputs)?;
            return Some(last.holders.clone());
        }
        known.measuring = true;
        let begun_after = known.clearings;
        drop(known);
        let measuring = Measuring(Arc::clone(&self.0));
        let projects = projects.to_owned();
        let started = std::thread::Builder::new()
            .name("purlis-holders".to_owned())
            .spawn(move || {
                let measuring = measuring;
                let found = measured(&projects, outputs, &through);
                let mut known = locked(&measuring.0);
                if known.clearings == begun_after {
                    known.last = Some(Found {
                        at: through.time.monotonic(),
                        outputs,
                        holders: found,
                    });
                }
            });
        if let Err(why) = started {
            tracing::warn!("purlis: what holds this runner's disk is not measured: {why}");
        }
        None
    }

    /// What was measured last, its build outputs among it, however long ago: this measures nothing.
    pub(super) fn last(&self) -> Option<Vec<Holder>> {
        let known = locked(&self.0);
        let last = known.last.as_ref().filter(|last| last.outputs)?;
        Some(last.holders.clone())
    }

    /// Something was cleared: what was measured before it is not so any more.
    pub(super) fn forget(&self) {
        let mut known = locked(&self.0);
        known.last = None;
        known.clearings = known.clearings.wrapping_add(1);
    }
}

/// Held while a measurement goes, so one that panics is not waited for for good.
struct Measuring(Arc<Mutex<Known>>);

impl Drop for Measuring {
    fn drop(&mut self) {
        locked(&self.0).measuring = false;
    }
}

/// Each kind that could be measured, in bytes.
fn measured(projects: &Path, outputs: bool, through: &Through) -> Vec<Holder> {
    let device = |at: &Path| through.volume.mount(at).ok().map(|mount| mount.device);
    let disk = device(projects);
    let on_this_disk = |at: &Path| disk.is_some() && at.is_dir() && device(at) == disk;
    let bytes = |kb: Option<u64>| kb.map(|kb| kb.saturating_mul(1024));

    let mut found = Vec::new();
    let mut says = |kind: HolderKind, bytes: Option<u64>| {
        found.extend(bytes.map(|bytes| Holder { kind, bytes }));
    };
    if let Some(folders) = branch_folders(projects) {
        let outputs = outputs.then(|| build_outputs(projects)).flatten();
        let many = folders.len();
        let asked: Vec<PathBuf> = [projects.to_owned()]
            .into_iter()
            .chain(folders)
            .chain(outputs.clone().unwrap_or_default())
            .collect();
        let mut sizes = through.measure.kb(&asked).into_iter().map(bytes);
        let all = sizes.next().flatten();
        // One that is not known would make the others' sum too small, and what is left too large.
        let theirs: Option<u64> = sizes.by_ref().take(many).sum();
        says(HolderKind::BranchFolders, theirs);
        if outputs.is_some() {
            says(HolderKind::BuildOutputs, sizes.sum());
        }
        says(
            HolderKind::Repositories,
            all.zip(theirs)
                .map(|(all, theirs)| all.saturating_sub(theirs)),
        );
    }
    let Some(data) = projects.parent() else {
        return found;
    };
    // A kind kept in several folders is said only where each of them was measured.
    for (kind, dirs) in [
        (HolderKind::Caches, &["cache-homes"][..]),
        (HolderKind::Profiles, &["profiles", "codex-homes"]),
    ] {
        let kept: Vec<PathBuf> = dirs.iter().map(|dir| data.join(dir)).collect();
        if kept.iter().all(|dir| is_absent(dir)) {
            says(kind, Some(0));
            continue;
        }
        let there: Vec<PathBuf> = kept.into_iter().filter(|dir| on_this_disk(dir)).collect();
        if !there.is_empty() {
            let sum = there
                .iter()
                .map(|dir| {
                    let size = through.measure.kb(std::slice::from_ref(dir));
                    bytes(size.first().copied().flatten())
                })
                .sum();
            says(kind, sum);
        }
    }
    found
}

/// Where each workspace of each project copy in `projects` keeps its branch folders; `None` where
/// one could not be listed.
fn branch_folders(projects: &Path) -> Option<Vec<PathBuf>> {
    let mut found = Vec::new();
    for plane in super::project_copies(projects) {
        let workspaces = match std::fs::read_dir(plane.join("workspaces")) {
            Ok(workspaces) => workspaces,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        for workspace in workspaces {
            let workspace = workspace.ok()?;
            if workspace.file_type().ok()?.is_dir() {
                let folders = workspace.path().join(".worktrees");
                match folders.symlink_metadata() {
                    Ok(meta) if meta.is_dir() => found.push(folders),
                    Ok(_) => {}
                    Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return None,
                }
            }
        }
    }
    Some(found)
}

/// Whether nothing is at `at`: one that cannot be looked at may be.
fn is_absent(at: &Path) -> bool {
    matches!(at.symlink_metadata(), Err(why) if why.kind() == std::io::ErrorKind::NotFound)
}

/// **Every build output in the branch folders of `projects`** a clearing could take; `None` where one
/// folder's could not be read, for what is known would be said to be all of it.
fn build_outputs(projects: &Path) -> Option<Vec<PathBuf>> {
    let isolation = git::Isolated::default();
    let mut found = Vec::new();
    for plane in super::project_copies(projects) {
        for ws in super::workspaces_of(&plane) {
            for (folder, gone) in finished::folders(&plane, &ws).ok()?.folders {
                if gone {
                    continue;
                }
                let folder = Folder {
                    ws: ws.clone(),
                    repo: folder.repo,
                    piece: folder.piece,
                };
                let listed = clearing::listed(&plane, &folder, &isolation).ok()?;
                found.extend(
                    listed
                        .into_iter()
                        .filter(|(_, kind)| kind.clears())
                        .map(|(path, _)| path),
                );
            }
        }
    }
    Some(found)
}
