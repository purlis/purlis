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

use super::{Mark, Records, RemovedLine, Step};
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
        let _ = Kept::default();
        todo!()
    }

    /// A fake whose `n`th `step` fails, and every one after it; `n` counts from 1.
    pub fn failing_step_at(n: usize) -> io::Result<Self> {
        let _ = n;
        todo!()
    }

    /// Every step held, in the order written.
    pub fn steps(&self) -> Vec<(Mark, Step)> {
        todo!()
    }

    /// Every Removed line held, in the order written.
    pub fn lines(&self) -> Vec<RemovedLine> {
        todo!()
    }
}

impl Records for Memory {
    fn step(&self, mark: &Mark, step: Step) -> io::Result<()> {
        let _ = (mark, step, &self.held, self.fail_from, &self.locks);
        todo!()
    }

    fn removed(&self, line: &RemovedLine) -> io::Result<()> {
        let _ = line;
        todo!()
    }

    fn open_marks(&self, ws: &str) -> io::Result<Vec<Mark>> {
        let _ = ws;
        todo!()
    }

    fn lock_mark(&self, mark: &Mark) -> io::Result<Option<Held>> {
        let _ = mark;
        todo!()
    }

    fn newer_version(&self) -> io::Result<bool> {
        Ok(false)
    }
}
