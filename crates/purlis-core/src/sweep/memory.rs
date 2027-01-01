// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fake [`Records`]** (R-053's later part, design §12): it holds every step, Removed line
//! and open marker in memory, so the removal path's tests read back what a run wrote. It is the
//! two seams the A lane's tests run on:
//!
//! - **the crash seam**: [`Memory::failing_step_at`] fails the *n*th `step` and every one after
//!   it, as a process that died there would, and holds every step before it.
//!   [`Memory::failing_write_at`] counts every write instead (a step, a Removed line, a marker
//!   made or removed, a `branch_for`), so each sub-write of steps 14 and 15 can be the one that
//!   fails (R-117); [`Memory::heal`] lets the next run write again. A step whose marker change
//!   fails is held, as the real store's line is: only its marker is left as it was.
//!   [`Memory::full_disk_at`] fails them as a full disk does (`StorageFull`).
//! - **the unreadable seam**: [`Memory::unreadable`] fails every read of a mark from then on.
//! - **the liveness seam**: `lock_mark` takes a real `flock` of a file of its own for the mark,
//!   so a lock already held (by the test, or by an earlier call whose [`Held`] lives) answers
//!   held (`None`) until it is dropped.
//!
//! The open marker is made with a mark's `marked` where no other mark's stands, and removed with
//! its `removed`, `released` or `deleted`, as the real store makes it (R-106).
//!
//! Behind `test-support`: no release build has it.

use std::collections::BTreeMap;
use std::io;
use std::sync::Mutex;

use super::{
    BranchFate, Folder, Mark, Records, RemovedLine, Step, StepKind, UnreadableMark, Unrecorded,
};
use crate::filelock::Held;

/// What the fake holds.
#[derive(Debug, Default)]
struct Kept {
    steps: Vec<(Mark, Step)>,
    lines: Vec<RemovedLine>,
    /// Each folder's open marker, by the mark that holds it.
    markers: BTreeMap<Folder, ulid::Ulid>,
    /// Each `branch_for`, in order.
    corrected: Vec<(ulid::Ulid, BranchFate)>,
    /// The `freed_for` lines, each mark's id and its bytes (A4.1).
    freed: Vec<(ulid::Ulid, u64)>,
    /// The marks a Restore has begun on.
    restoring: Vec<ulid::Ulid>,
    /// Whether every read of a mark fails, as a record that cannot be read does.
    unreadable: bool,
    /// The marks whose own file cannot be read, by their workspace: listed apart, never among
    /// the marks.
    garbled: Vec<(String, UnreadableMark)>,
    /// Each kept tree manifest, by its mark, in order.
    manifests: Vec<(ulid::Ulid, Vec<u8>)>,
    /// Whether keeping a manifest fails, as an unwritable trash does.
    manifest_unwritable: bool,
    /// Each kept walk of a set-aside folder, by its mark.
    walks: BTreeMap<ulid::Ulid, super::KeptWalk>,
    /// Whether reading a kept manifest back fails, as one damaged on the disk does.
    manifest_unreadable: bool,
    /// The error every Removed line is refused with, where one is set: a roll-forward that
    /// fails at step 14 while the intent record still takes its lines (R-119).
    removed_fails: Option<io::ErrorKind>,
    step_calls: usize,
    writes: usize,
    healed: bool,
}

/// **A [`Records`] in memory** (see the module).
#[derive(Debug)]
pub struct Memory {
    held: Mutex<Kept>,
    /// The `step` call, counted from 1, from which every `step` fails.
    fail_from: Option<usize>,
    /// The write, counted from 1, from which every write fails.
    fail_writes_from: Option<usize>,
    /// Whether a failed write is a full disk's.
    full: bool,
    /// The `step` call, counted from 1, that is kept and then answers an error, as a line that
    /// reached the disk before its sync failed.
    kept_then_fails: Option<usize>,
    /// The folder of the marks' lock files.
    locks: tempfile::TempDir,
}

impl Memory {
    /// A fake that writes every call.
    pub fn new() -> io::Result<Self> {
        Self::failing_from(None, None)
    }

    /// A fake whose `n`th `step` fails, and every one after it; `n` counts from 1.
    pub fn failing_step_at(n: usize) -> io::Result<Self> {
        Self::failing_from(Some(n), None)
    }

    /// A fake whose `n`th write of any kind fails, and every one after it, until
    /// [`Memory::heal`]; `n` counts from 1.
    pub fn failing_write_at(n: usize) -> io::Result<Self> {
        Self::failing_from(None, Some(n))
    }

    /// [`Memory::failing_write_at`], each failed write a full disk's (`StorageFull`).
    pub fn full_disk_at(n: usize) -> io::Result<Self> {
        Ok(Self {
            full: true,
            ..Self::failing_from(None, Some(n))?
        })
    }

    fn failing_from(fail_from: Option<usize>, fail_writes_from: Option<usize>) -> io::Result<Self> {
        Ok(Self {
            held: Mutex::default(),
            fail_from,
            fail_writes_from,
            full: false,
            kept_then_fails: None,
            locks: tempfile::tempdir()?,
        })
    }

    /// A fake whose `n`th `step` is kept and then answers an error, as a line that reached the
    /// disk before its sync failed; every other step is written. `n` counts from 1.
    pub fn kept_then_failing_at(n: usize) -> io::Result<Self> {
        Ok(Self {
            kept_then_fails: Some(n),
            ..Self::failing_from(None, None)?
        })
    }

    /// From now on a tree manifest cannot be kept, as where its place cannot be written (R-110).
    pub fn manifest_unwritable(&self) {
        self.kept().manifest_unwritable = true;
    }

    /// From now on a kept tree manifest cannot be read back, or, with `false`, is read again:
    /// a delete that waits for the next run while every line is still written (R-119).
    pub fn manifest_unreadable(&self, unreadable: bool) {
        self.kept().manifest_unreadable = unreadable;
    }

    /// From now on every Removed line is refused with `kind`, or, with `None`, taken again: the
    /// cause of a failing roll-forward, and its fix (R-119, R-123).
    pub fn removed_fails(&self, kind: Option<io::ErrorKind>) {
        self.kept().removed_fails = kind;
    }

    /// The tree manifests kept, each by its mark, in order.
    pub fn manifests(&self) -> Vec<(ulid::Ulid, Vec<u8>)> {
        self.kept().manifests.clone()
    }

    /// From now on every write is held: the process that died has come back.
    pub fn heal(&self) {
        self.kept().healed = true;
    }

    /// A Restore of `mark` has begun: its restore record holds `restoring` (design §3.7).
    pub fn begin_restore(&self, mark: ulid::Ulid) {
        self.kept().restoring.push(mark);
    }

    /// From now on every read of a mark, its marker, its Removed line or its restore record
    /// fails, as a record that cannot be read does (fail closed).
    pub fn unreadable(&self) {
        self.kept().unreadable = true;
    }

    /// A mark of workspace `ws` whose own file cannot be read, as a torn or foreign line leaves
    /// it: [`Records::unreadable_marks`] lists it, and no other read sees it.
    pub fn garbled(&self, ws: &str, mark: UnreadableMark) {
        self.kept().garbled.push((ws.to_owned(), mark));
    }

    /// Fails where [`Memory::unreadable`] was called.
    fn read(&self) -> io::Result<std::sync::MutexGuard<'_, Kept>> {
        let kept = self.kept();
        if kept.unreadable {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the fake's records cannot be read",
            ));
        }
        Ok(kept)
    }

    /// Every step held, in the order written.
    pub fn steps(&self) -> Vec<(Mark, Step)> {
        self.kept().steps.clone()
    }

    /// Every Removed line held, in the order written.
    pub fn lines(&self) -> Vec<RemovedLine> {
        self.kept().lines.clone()
    }

    /// Every `branch_for` held, in the order written.
    pub fn corrected(&self) -> Vec<(ulid::Ulid, BranchFate)> {
        self.kept().corrected.clone()
    }

    /// The `freed_for` lines written, each mark's id and the bytes it freed (A4.1).
    pub fn freed_lines(&self) -> Vec<(ulid::Ulid, u64)> {
        self.kept().freed.clone()
    }

    /// The open markers standing, by folder.
    pub fn markers(&self) -> BTreeMap<Folder, ulid::Ulid> {
        self.kept().markers.clone()
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Counts one write, and answers whether it may be held.
    fn write(&self, kept: &mut Kept) -> io::Result<()> {
        kept.writes += 1;
        if !kept.healed && self.fail_writes_from.is_some_and(|n| kept.writes >= n) {
            let why = format!("the fake fails from write {}", kept.writes);
            return Err(if self.full {
                io::Error::new(io::ErrorKind::StorageFull, why)
            } else {
                io::Error::other(why)
            });
        }
        Ok(())
    }

    /// The marker `mark`'s steps call for: made with `marked`, gone with its end.
    fn wants_marker(kept: &Kept, mark: &Mark) -> bool {
        let steps: Vec<StepKind> = kept
            .steps
            .iter()
            .filter(|(m, _)| m.id == mark.id)
            .map(|(_, step)| step.kind())
            .collect();
        steps.first() == Some(&StepKind::Marked)
            && !steps.iter().any(|kind| {
                matches!(
                    kind,
                    StepKind::Removed | StepKind::Released | StepKind::Deleted
                )
            })
    }

    /// Makes or removes `mark`'s marker as its steps say, as one counted write where it changes.
    fn settle(&self, kept: &mut Kept, mark: &Mark) -> io::Result<()> {
        let wants = Self::wants_marker(kept, mark);
        let holds = kept.markers.get(&mark.folder).copied();
        match (wants, holds) {
            // Another mark's marker is never taken over.
            (true, None) => {
                self.write(kept)?;
                kept.markers.insert(mark.folder.clone(), mark.id);
            }
            (false, Some(id)) if id == mark.id => {
                self.write(kept)?;
                kept.markers.remove(&mark.folder);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Records for Memory {
    fn step(&self, mark: &Mark, step: Step) -> io::Result<()> {
        let mut kept = self.kept();
        kept.step_calls += 1;
        if self.fail_from.is_some_and(|n| kept.step_calls >= n) {
            return Err(io::Error::other(format!(
                "the fake fails from step {}",
                kept.step_calls
            )));
        }
        self.write(&mut kept)?;
        if matches!(step.kind(), StepKind::SetAside | StepKind::DeleteAsked) {
            kept.walks.remove(&mark.id);
        }
        kept.steps.push((mark.clone(), step));
        self.settle(&mut kept, mark)?;
        if self.kept_then_fails == Some(kept.step_calls) {
            return Err(io::Error::other(format!(
                "the fake kept step {} and then failed its sync",
                kept.step_calls
            )));
        }
        Ok(())
    }

    fn removed(&self, line: &RemovedLine) -> io::Result<()> {
        let mut kept = self.kept();
        if let Some(kind) = kept.removed_fails {
            return Err(io::Error::new(kind, "the fake's Removed cannot be written"));
        }
        self.write(&mut kept)?;
        kept.lines.push(line.clone());
        Ok(())
    }

    /// The marks of `ws` with a step held whose last step is not `Released`, in the order first
    /// marked.
    fn open_marks(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let kept = self.read()?;
        let mut open: Vec<Mark> = Vec::new();
        for (mark, _) in kept.steps.iter().filter(|(m, _)| m.folder.ws == ws) {
            if open.contains(mark) {
                continue;
            }
            let last = kept
                .steps
                .iter()
                .rev()
                .find(|(m, _)| m == mark)
                .map(|(_, step)| step.kind());
            if last != Some(StepKind::Released) {
                open.push(mark.clone());
            }
        }
        Ok(open)
    }

    fn every_mark(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let kept = self.read()?;
        let mut every: Vec<Mark> = Vec::new();
        for (mark, _) in kept.steps.iter().filter(|(m, _)| m.folder.ws == ws) {
            if !every.contains(mark) {
                every.push(mark.clone());
            }
        }
        Ok(every)
    }

    fn lock_mark(&self, mark: &Mark) -> io::Result<Option<Held>> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.locks.path().join(format!("{}.lock", mark.id)))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Held::locked(file))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(why)) => Err(why),
        }
    }

    fn newer_version(&self) -> io::Result<bool> {
        Ok(false)
    }

    fn unreadable_marks(&self, ws: &str) -> io::Result<Vec<UnreadableMark>> {
        Ok(self
            .read()?
            .garbled
            .iter()
            .filter(|(of, _)| of == ws)
            .map(|(_, mark)| mark.clone())
            .collect())
    }

    fn unrecorded(&self) -> Option<Unrecorded> {
        None
    }

    fn being_removed(&self, folder: &Folder) -> io::Result<bool> {
        Ok(self.read()?.markers.contains_key(folder))
    }

    fn steps_of(&self, id: ulid::Ulid) -> io::Result<Option<Vec<Step>>> {
        let steps: Vec<Step> = self
            .read()?
            .steps
            .iter()
            .filter(|(m, _)| m.id == id)
            .map(|(_, step)| step.clone())
            .collect();
        Ok((!steps.is_empty()).then_some(steps))
    }

    fn has_removed(&self, mark: &Mark) -> io::Result<bool> {
        Ok(self.read()?.lines.iter().any(|line| line.id == mark.id))
    }

    fn settle_marker(&self, mark: &Mark) -> io::Result<()> {
        let mut kept = self.kept();
        self.settle(&mut kept, mark)
    }

    fn branch_for(&self, mark: &Mark, fate: BranchFate, _: jiff::Timestamp) -> io::Result<()> {
        let mut kept = self.kept();
        self.write(&mut kept)?;
        kept.corrected.push((mark.id, fate));
        Ok(())
    }

    fn freed(&self, mark: &Mark, bytes: u64, _: jiff::Timestamp) -> io::Result<()> {
        let mut kept = self.kept();
        self.write(&mut kept)?;
        kept.freed.push((mark.id, bytes));
        Ok(())
    }

    fn restoring(&self, mark: &Mark) -> io::Result<bool> {
        Ok(self.read()?.restoring.contains(&mark.id))
    }

    /// Kept in memory, apart from the writes [`Memory::failing_write_at`] counts, so a test of
    /// those keeps its count; [`Memory::manifest_unwritable`] fails it.
    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> io::Result<()> {
        let mut kept = self.kept();
        if kept.manifest_unwritable {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the manifest's place cannot be written",
            ));
        }
        kept.manifests.push((mark.id, lines.to_vec()));
        Ok(())
    }

    fn forget_manifest(&self, mark: &Mark) -> io::Result<()> {
        let mut kept = self.kept();
        kept.manifests.retain(|(id, _)| *id != mark.id);
        kept.walks.remove(&mark.id);
        Ok(())
    }

    fn unnamed_manifest(&self, mark: &Mark) -> io::Result<Vec<u8>> {
        self.read()?
            .manifests
            .iter()
            .rev()
            .find(|(id, _)| *id == mark.id)
            .map(|(_, lines)| lines.clone())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn keep_walk(&self, mark: &Mark, walk: &super::KeptWalk) -> io::Result<()> {
        self.kept().walks.insert(mark.id, walk.clone());
        Ok(())
    }

    fn kept_walk(&self, mark: &Mark) -> io::Result<Option<super::KeptWalk>> {
        Ok(self.read()?.walks.get(&mark.id).cloned())
    }

    fn forget_walk(&self, mark: &Mark) -> io::Result<()> {
        self.kept().walks.remove(&mark.id);
        Ok(())
    }

    fn kept_manifest(&self, mark: &Mark, tree: &str) -> io::Result<Vec<u8>> {
        let kept = self.read()?;
        if kept.manifest_unreadable {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the fake's kept manifest cannot be read",
            ));
        }
        let lines = kept
            .manifests
            .iter()
            .rev()
            .find(|(id, _)| *id == mark.id)
            .map(|(_, lines)| lines.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no manifest is kept"))?;
        #[cfg(unix)]
        if super::manifest::digest(&lines) != tree {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the kept manifest does not match its digest",
            ));
        }
        Ok(lines)
    }
}
