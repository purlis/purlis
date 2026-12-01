// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fake [`Records`]** (R-053's later part, design §12): it holds every step and Removed
//! line in memory, so the removal path's tests read back what a run wrote. It is the two seams
//! the A lane's tests run on:
//!
//! - **the crash seam**: [`Memory::failing_step_at`] fails the *n*th `step` and every one after
//!   it, as a process that died there would, and holds every step before it;
//! - **the liveness seam**: `lock_mark` takes a real `flock` of a file of its own for the mark,
//!   so a lock already held (by the test, or by an earlier call whose [`Held`] lives) answers
//!   held (`None`) until it is dropped.
//!
//! Behind `test-support`: no release build has it.

use std::io;
use std::sync::Mutex;

use super::{Mark, Records, RemovedLine, Step, StepKind, UnreadableMark, Unrecorded};
use crate::filelock::Held;

/// What the fake holds.
#[derive(Debug, Default)]
struct Kept {
    steps: Vec<(Mark, Step)>,
    lines: Vec<RemovedLine>,
    step_calls: usize,
}

/// **A [`Records`] in memory** (see the module).
#[derive(Debug)]
pub struct Memory {
    held: Mutex<Kept>,
    /// The `step` call, counted from 1, from which every `step` fails.
    fail_from: Option<usize>,
    /// The folder of the marks' lock files.
    locks: tempfile::TempDir,
}

impl Memory {
    /// A fake that writes every call.
    pub fn new() -> io::Result<Self> {
        Self::failing_from(None)
    }

    /// A fake whose `n`th `step` fails, and every one after it; `n` counts from 1.
    pub fn failing_step_at(n: usize) -> io::Result<Self> {
        Self::failing_from(Some(n))
    }

    fn failing_from(fail_from: Option<usize>) -> io::Result<Self> {
        Ok(Self {
            held: Mutex::default(),
            fail_from,
            locks: tempfile::tempdir()?,
        })
    }

    /// Every step held, in the order written.
    pub fn steps(&self) -> Vec<(Mark, Step)> {
        self.kept().steps.clone()
    }

    /// Every Removed line held, in the order written.
    pub fn lines(&self) -> Vec<RemovedLine> {
        self.kept().lines.clone()
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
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
        kept.steps.push((mark.clone(), step));
        Ok(())
    }

    fn removed(&self, line: &RemovedLine) -> io::Result<()> {
        self.kept().lines.push(line.clone());
        Ok(())
    }

    /// The marks of `ws` with a step held whose last step is not `Released`, in the order first
    /// marked.
    fn open_marks(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let kept = self.kept();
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

    fn unreadable_marks(&self, _: &str) -> io::Result<Vec<UnreadableMark>> {
        Ok(Vec::new())
    }

    fn unrecorded(&self) -> Option<Unrecorded> {
        None
    }
}
