// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Tasks waiting for disk** (D5, #8208, design §5.5, ADR 0076 §3's `disk` wait): a task a chat
//! dispatches gets no folder of its own while the disk that folder would be cut on is below its
//! floor ([`DiskLimits::floor`]). It waits, and is never refused.
//!
//! - **It waits** where that disk is below its floor, and where a task waits on that disk already
//!   ([`holds`]): a later task never passes an earlier one, whatever the free space.
//! - **It resumes** once the disk has the floor and a step free ([`resumes`]), one task per
//!   reading, in the order they began to wait.
//! - **Free space that cannot be read holds no task and resumes none**: it is neither a full disk
//!   nor one with room. A task already waiting waits on, and Start anyway still starts it.
//! - **It is kept** in the record of what was open ([`crate::reopen::Record::waiting_for_disk`]),
//!   whole enough to be cut and started by the next launch.
//!
//! **Taken once** ([`Queue::take`]): the one way out of the queue, under its owner's one lock, so
//! a resume and Start anyway never both start it.
//!
//! Plain Rust that reads no disk and no clock: the app hands it each reading. Every number is
//! [`Limits::on_disk`]'s.
//!
//! [`DiskLimits::floor`]: crate::sweep::DiskLimits::floor

use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::dispatchplace::{Repo, piece_name};
use crate::reopen::Chat;
use crate::reposmodel::WaitingTask;
use crate::reposmodel::words::gb_said;
use crate::state::run::{Cause, Facts, Hold, Level, Run};
use crate::sweep::Limits;

mod kept;
pub use kept::{from_json, to_json};

/// **What a dispatch's command answers for a task that waits**, and what a list says it is doing.
pub const WAITING_FOR_DISK: &str = "waiting for disk";

/// **One reading of a disk**: its device, its free bytes and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub device: u64,
    pub free: u64,
    pub size: u64,
}

/// **A task that waits for disk**, with everything its cut and its start need: it was decided,
/// against the limits and the grants, before it began to wait, and is not decided again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// The chat it is about to be, as the record of open chats spells one: its number, its name,
    /// its profile, its persona, who asked for it, and where it was asked to run.
    pub chat: Chat,
    /// Its dispatch's id, which its folder and its record are named by.
    pub id: String,
    /// The brief, as the asking chat wrote it.
    pub brief: String,
    /// Its first message: purlis's stamp, then the brief.
    pub message: String,
    /// The clone its folder is cut from.
    pub repo: Repo,
    /// Its start token, where its command sent one.
    pub start: Option<String>,
    /// The chat whose answer passed it a start without the sandbox. **Never written**: a launch
    /// passes on no such answer, so a task that waited across one starts sandboxed.
    pub passed: Option<u32>,
    /// When it began to wait.
    pub since: Timestamp,
}

impl Waiting {
    /// The number it was dealt, which its asking chat knows it by.
    pub fn number(&self) -> u32 {
        self.chat.number.unwrap_or_default()
    }

    /// The task's name.
    pub fn name(&self) -> &str {
        self.chat.label.as_deref().unwrap_or(&self.chat.name)
    }

    /// The chat that asked for it, by its number.
    pub fn asker(&self) -> Option<u32> {
        self.chat.from.as_ref().map(|from| from.chat)
    }

    /// **Where to read its disk**, in the project at `root`: the folder it is to be given, or the
    /// nearest folder above it that is there. `None` where its names make no folder.
    pub fn reads_at(&self, root: &Path) -> Option<PathBuf> {
        reads_at(root, &self.repo, self.name(), &self.id)
    }

    /// The window's view of it.
    pub fn shown(&self) -> WaitingTask {
        WaitingTask {
            number: u64::from(self.number()),
            title: self.name().to_owned(),
        }
    }
}

/// **Where to read the disk a task's folder would be cut on**: the folder `task` of dispatch `id`
/// would be given off `repo`, or the nearest folder above it that is there.
pub fn reads_at(root: &Path, repo: &Repo, task: &str, id: &str) -> Option<PathBuf> {
    let folder =
        crate::worktree::path_for(root, &repo.workspace, &repo.repo, &piece_name(task, id)).ok()?;
    folder
        .ancestors()
        .find(|above| above.is_dir())
        .map(Path::to_path_buf)
}

/// **Whether a new task waits**, on the disk `room` was read of: it is below its floor, or
/// `others_wait` there already. `None` is a disk that could not be read, which holds nothing.
pub fn holds(room: Option<Room>, others_wait: bool, limits: &Limits) -> bool {
    room.filter(|room| room.size > 0)
        .is_some_and(|room| others_wait || room.free < limits.on_disk(room.size).floor)
}

/// **Whether one waiting task resumes** on this reading: the disk has the floor and a step free.
pub fn resumes(room: Room, limits: &Limits) -> bool {
    room.size > 0 && room.free >= limits.on_disk(room.size).resume()
}

/// `bytes` as a size, never rounded up: a disk just short of what a task needs is not said to
/// have it.
fn said(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000 * MB;
    let unit = match bytes {
        b if b >= 10 * GB => GB,
        b if b >= GB => GB / 10,
        _ => MB,
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "a disk's bytes, exact below 2^53"
    )]
    let whole = (bytes / unit * unit) as f64;
    gb_said(whole)
}

/// **What the asking chat's `wait` and `list` say of it** (R-264): what the task needs, what the
/// disk has, and where the person can start it. Where the view is not mounted yet, that is the
/// Chats list ([`crate::sweep::view_is_mounted`]).
pub fn needs_said(room: Option<Room>, limits: &Limits) -> String {
    let from = if crate::sweep::view_is_mounted() {
        "Repos"
    } else {
        "the Chats list"
    };
    let person = format!("The person can start it from {from}.");
    match room.filter(|room| room.size > 0) {
        Some(room) => format!(
            "needs {} free; {} now. {person}",
            said(limits.on_disk(room.size).resume()),
            said(room.free)
        ),
        None => format!("its disk could not be read. {person}"),
    }
}

/// **The waiting row's words** (R-265): "Waiting for disk · 12 GB free, starts at 20 GB."
pub fn row_said(room: Room, limits: &Limits) -> String {
    format!(
        "Waiting for disk · {} free, starts at {}.",
        said(room.free),
        said(limits.on_disk(room.size).resume())
    )
}

/// What is known of a run no harness has been started for.
const NOT_STARTED: Facts = Facts {
    level: Level::One,
    reports_start: false,
    resumes_natively: false,
};

/// One waiting task, and its run: queued, held for the disk.
#[derive(Debug)]
struct Entry {
    task: Waiting,
    run: Run,
    /// It was taken to be cut, and its dispatch's record is not written yet: it waits no more, and
    /// stays in the record of what was open so an app that ends now does not lose it.
    taken: bool,
}

/// **The tasks waiting for disk**, oldest first, whatever disk each waits on.
#[derive(Debug, Default)]
pub struct Queue {
    waiting: Vec<Entry>,
    admission_waits: u64,
}

impl Queue {
    /// **Puts back what a launch's record held.** They waited before it, so none is counted again.
    pub fn put_back(&mut self, tasks: Vec<Waiting>) {
        for task in tasks {
            self.push(task);
        }
    }

    /// **`task` begins to wait**, behind every task that waits already.
    pub fn join(&mut self, task: Waiting) {
        self.admission_waits = self.admission_waits.saturating_add(1);
        self.push(task);
    }

    fn push(&mut self, task: Waiting) {
        if self.kept().any(|one| one.number() == task.number()) {
            return;
        }
        self.waiting.push(Entry {
            task,
            run: Run::requested(NOT_STARTED, &[Hold::Disk]),
            taken: false,
        });
    }

    fn waiting_entry(&mut self, number: u32) -> Option<&mut Entry> {
        self.waiting
            .iter_mut()
            .find(|entry| !entry.taken && entry.task.number() == number)
    }

    /// **Takes task `number` out, to be cut now**: its run is let go of the disk and admitted.
    /// `None` where it does not wait, so of two that ask for it one starts it. It is still kept
    /// ([`Self::kept`]) until [`Self::recorded`].
    pub fn take(&mut self, number: u32) -> Option<Waiting> {
        let entry = self.waiting_entry(number)?;
        entry.run.release(Hold::Disk);
        if let Err(why) = entry.run.apply(Cause::Admitted) {
            tracing::warn!(?why, number, "a task let go of its disk was not admitted");
        }
        entry.taken = true;
        Some(entry.task.clone())
    }

    /// **Task `number`, taken, could not begin its start**: it waits again, in its old place.
    pub fn untake(&mut self, number: u32) {
        if let Some(entry) = self
            .waiting
            .iter_mut()
            .find(|entry| entry.taken && entry.task.number() == number)
        {
            entry.taken = false;
            entry.run = Run::requested(NOT_STARTED, &[Hold::Disk]);
        }
    }

    /// **Task `number`, taken, is its dispatch's record's from now**: it is kept here no more.
    /// Whether it was.
    pub fn recorded(&mut self, number: u32) -> bool {
        let before = self.waiting.len();
        self.waiting
            .retain(|entry| !(entry.taken && entry.task.number() == number));
        self.waiting.len() != before
    }

    /// Takes task `number` out, never to start: it was cancelled.
    pub fn cancel(&mut self, number: u32) -> Option<Waiting> {
        let at = self
            .waiting
            .iter()
            .position(|entry| !entry.taken && entry.task.number() == number)?;
        Some(self.waiting.remove(at).task)
    }

    /// Whether task `number` waits.
    pub fn waits(&self, number: u32) -> bool {
        self.tasks().any(|task| task.number() == number)
    }

    /// The run of task `number`, while it is kept here.
    pub fn run_of(&self, number: u32) -> Option<&Run> {
        self.waiting
            .iter()
            .find(|entry| entry.task.number() == number)
            .map(|entry| &entry.run)
    }

    /// Every waiting task, oldest first.
    pub fn tasks(&self) -> impl Iterator<Item = &Waiting> {
        self.waiting
            .iter()
            .filter(|entry| !entry.taken)
            .map(|entry| &entry.task)
    }

    /// **Every task the record of what was open keeps**, oldest first: the ones that wait, and the
    /// ones taken whose dispatch's record is not written yet.
    pub fn kept(&self) -> impl Iterator<Item = &Waiting> {
        self.waiting.iter().map(|entry| &entry.task)
    }

    /// Every task kept, to follow a rename or a restart of the chat that asked.
    pub fn kept_mut(&mut self) -> impl Iterator<Item = &mut Waiting> {
        self.waiting.iter_mut().map(|entry| &mut entry.task)
    }

    /// Lets go of every one: the project is.
    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    /// **How many times a task began to wait**, since the project opened (R-500's
    /// `admission_waits`).
    pub fn admission_waits(&self) -> u64 {
        self.admission_waits
    }
}

#[cfg(test)]
pub(crate) mod tests;
