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
//! - **Free space that cannot be read holds no task by itself and resumes none**: it is neither a
//!   full disk nor one with room. Where tasks wait on that disk already, a new one still joins them,
//!   a task already waiting waits on, and Start anyway still starts it.
//! - **One a chat on a pool's runner asked for waits for the person after a launch**
//!   ([`Waiting::pool`]): no reading starts it, and no other task waits behind it.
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

/// **What let a waiting task's dispatch through** (#8208), for whether it still may start: the wait
/// has no end of its own, and the person may take a grant back meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetBy {
    /// A grant that stands, the person's on this machine or the project's, or nothing, where none
    /// is needed: it has to stand still.
    Standing,
    /// A grant made for the asking chat. It ends as that chat closes, and as the app does, which
    /// takes nothing back: put back by a launch, the task is [`Self::Once`]. While the chat is
    /// open it has to stand, and one the person takes back makes the task [`Self::Standing`]
    /// ([`Queue::chat_grant_taken_back`]), so a launch does not forget that.
    Chat,
    /// The person's Allow of this one dispatch, or a policy that asked for no grant. Nothing of it
    /// stands to be read again.
    Once,
}

/// **A task that waits for disk**, with everything its cut and its start need: it was decided,
/// against the limits and the grants, before it began to wait. What the person or a policy may have
/// taken back since is read again as it starts.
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
    /// The persona the asking chat ran as when it asked: whose grant let it through.
    pub asking_as: Option<String>,
    pub let_by: LetBy,
    /// The pool whose runner the asking chat ran on, where it did: nothing starts a task it asked
    /// for at a launch without the person (ADR 0078).
    pub pool: Option<String>,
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
    if crate::diskwait::broken("a_waiting_task_s_disk_is_read_at_the_nearest_folder_that_is_there")
    {
        return Some(folder);
    }
    folder
        .ancestors()
        .find(|above| above.is_dir())
        .map(Path::to_path_buf)
}

/// MUTATION: whether this process runs `test`, and so its break is on.
pub fn broken(test: &str) -> bool {
    std::env::args().any(|arg| arg == test || arg.ends_with(&format!("::{test}")))
}

/// **Whether a new task waits**, on the disk `room` was read of: `others_wait` there already,
/// whatever its free space, or it is below its floor. `None` is a disk whose free space could not
/// be read, which holds nothing by itself.
pub fn holds(room: Option<Room>, others_wait: bool, limits: &Limits) -> bool {
    if crate::diskwait::broken(
        "a_task_waits_below_the_floor_of_its_own_disk_and_behind_a_task_that_waits",
    ) || crate::diskwait::broken("pressure_holds_tasks_and_never_the_person")
    {
        return others_wait
            || room.is_some_and(|room| room.free <= limits.on_disk(room.size).floor);
    }
    if crate::diskwait::broken(
        "free_space_that_cannot_be_read_holds_no_task_but_behind_one_that_waits",
    ) || crate::diskwait::broken(
        "a_new_task_joins_the_tasks_that_wait_though_the_disk_cannot_be_read",
    ) {
        return others_wait && room.is_some();
    }
    if crate::diskwait::broken("a_disk_that_cannot_be_read_holds_no_task") {
        return true;
    }
    if crate::diskwait::broken("below_the_floor_a_task_waits_and_new_branch_cuts_with_the_notice") {
        return false;
    }
    if crate::diskwait::broken("a_new_task_joins_the_tail_while_tasks_wait") {
        return room.is_some_and(|room| room.free < limits.on_disk(room.size).floor);
    }
    others_wait
        || room
            .filter(|room| room.size > 0)
            .is_some_and(|room| room.free < limits.on_disk(room.size).floor)
}

/// **Whether one waiting task resumes** on this reading: the disk has the floor and a step free.
pub fn resumes(room: Room, limits: &Limits) -> bool {
    if crate::diskwait::broken("a_task_resumes_a_step_past_the_floor_of_its_own_disk") {
        return room.size > 0 && room.free >= limits.on_disk(room.size).floor;
    }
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
    let from = if crate::sweep::view_is_mounted()
        || crate::diskwait::broken(
            "the_wait_sentence_names_the_chats_list_until_the_view_is_mounted",
        ) {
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

/// What the asking chat's `wait` and `list` say of a task that waits for the person since a launch,
/// where the chat that asked ran on `pool` ([`Waiting::pool`]).
pub fn person_starts_it_said(pool: &str) -> String {
    let from = if crate::sweep::view_is_mounted() {
        "Repos"
    } else {
        "the Chats list"
    };
    format!(
        "the chat that asked for it ran on pool {pool}'s runner, so since the app was started again \
         only the person starts it, from {from}."
    )
}

/// **The waiting row's words** (R-265): "Waiting for disk · 12 GB free, starts at 20 GB."
pub fn row_said(room: Room, limits: &Limits) -> String {
    format!(
        "Waiting for disk · {} free, starts at {}.",
        said(room.free),
        said(
            if crate::diskwait::broken("the_waiting_row_says_what_is_free_and_where_it_starts") {
                limits.on_disk(room.size).floor
            } else {
                limits.on_disk(room.size).resume()
            }
        )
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
    /// Only the person starts it ([`Waiting::pool`], after a launch).
    for_the_person: bool,
}

/// **The tasks waiting for disk**, oldest first, whatever disk each waits on.
#[derive(Debug, Default)]
pub struct Queue {
    waiting: Vec<Entry>,
    admission_waits: u64,
}

impl Queue {
    /// **Puts back what a launch's record held.** They waited before it, so none is counted again.
    /// One whose asking chat ran on a pool's runner is the person's to start from now.
    pub fn put_back(&mut self, tasks: Vec<Waiting>) {
        for mut task in tasks {
            let for_the_person = task.pool.is_some()
                && !(crate::diskwait::broken(
                    "a_task_a_pool_s_chat_asked_for_is_the_person_s_to_start_after_a_launch",
                ) || crate::diskwait::broken(
                    "a_pool_chat_s_waiting_task_starts_by_the_person_alone_after_a_launch",
                ));
            if task.let_by == LetBy::Chat
                && !(crate::diskwait::broken(
                    "a_chat_s_grant_ends_with_the_app_unless_the_person_took_it_back",
                ) || crate::diskwait::broken(
                    "a_task_a_chat_s_grant_let_through_starts_after_a_launch",
                ))
            {
                task.let_by = LetBy::Once;
            }
            self.push(task, for_the_person);
        }
    }

    /// **`task` begins to wait**, behind every task that waits already.
    pub fn join(&mut self, task: Waiting) {
        if !crate::diskwait::broken(
            "a_waiting_task_moves_admission_waits_and_its_read_joins_the_hidden_counts",
        ) {
            self.admission_waits = self.admission_waits.saturating_add(1);
        }
        self.push(task, false);
    }

    /// **The person took back the chat's grant task `number` was let through on**: a grant has to
    /// stand for it from now, and across a launch.
    pub fn chat_grant_taken_back(&mut self, number: u32) {
        if let Some(entry) = self.waiting_entry(number)
            && entry.task.let_by == LetBy::Chat
            && !crate::diskwait::broken(
                "a_chat_s_grant_taken_back_while_its_task_waits_is_still_taken_back_after_a_launch",
            )
        {
            entry.task.let_by = LetBy::Standing;
        }
    }

    /// Last, and never since an earlier moment than the one before it, whatever the clock did: the
    /// queues of two projects on one disk are put in one order by [`Waiting::since`].
    fn push(&mut self, mut task: Waiting, for_the_person: bool) {
        if self.kept().any(|one| one.number() == task.number()) {
            return;
        }
        if let Some(last) = self.waiting.last()
            && !crate::diskwait::broken("a_later_task_has_never_waited_since_an_earlier_moment")
        {
            task.since = task.since.max(last.task.since);
        }
        self.waiting.push(Entry {
            task,
            run: if crate::diskwait::broken(
                "task_start_anyway_is_a_model_command_on_the_person_only_list",
            ) {
                Run::requested(NOT_STARTED, &[])
            } else {
                Run::requested(NOT_STARTED, &[Hold::Disk])
            },
            taken: false,
            for_the_person,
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
        entry.taken =
            !(crate::diskwait::broken(
                "a_waiting_task_is_taken_once_and_its_run_is_held_for_the_disk_until_then",
            ) || crate::diskwait::broken("start_anyway_racing_a_resume_starts_the_task_once"));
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

    /// **The waiting tasks a reading may start**, oldest first: every one but those that are the
    /// person's to start.
    pub fn start_by_themselves(&self) -> impl Iterator<Item = &Waiting> {
        self.waiting
            .iter()
            .filter(|entry| !entry.taken && !entry.for_the_person)
            .map(|entry| &entry.task)
    }

    /// **Every task the record of what was open keeps**, oldest first: the ones that wait, and the
    /// ones taken whose dispatch's record is not written yet.
    pub fn kept(&self) -> impl Iterator<Item = &Waiting> {
        let lost = crate::diskwait::broken(
            "a_task_taken_is_kept_in_the_record_until_its_dispatch_has_one",
        );
        self.waiting
            .iter()
            .filter(move |entry| !(lost && entry.taken))
            .map(|entry| &entry.task)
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
