// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tasks of a project that wait for disk** (#8208): its queue
//! ([`purlis_core::diskwait::Queue`]), kept beside the slots of the chats that are starting.
//!
//! A task that waits **holds its slot** ([`Chats::reserve`]) for as long as it does, so it counts
//! against its asking chat's limits, a second dispatch of its name is refused, and its number is
//! its own. It is written in the record of what was open as it joins and as it leaves, so an app
//! that ends at any moment neither loses it nor starts it twice.

use std::sync::MutexGuard;

use purlis_core::diskwait::Waiting;
use purlis_core::reopen::Record;

use super::{Chats, Reserved, lock};

impl Chats {
    /// The lock held from reading a disk to what the reading decides: whether a new task waits
    /// behind the others, and which one a reading starts.
    pub(crate) fn deciding_on_disk(&self) -> MutexGuard<'_, ()> {
        lock(&self.deciding_on_disk)
    }

    /// Whether `task` may wait with the others ([`purlis_core::diskwait::Queue::has_room_for`]).
    pub(crate) fn has_room_to_wait(&self, task: &Waiting) -> bool {
        lock(&self.for_disk).has_room_for(task)
    }

    /// **`task` waits for disk from now on**, behind the others, in `slot`, which it keeps.
    pub(crate) fn waits_for_disk(&self, task: Waiting, slot: Reserved<'_>) {
        lock(&self.for_disk).join(task);
        // Its slot is the queue's now: let go of as its start ends or it is cancelled.
        std::mem::forget(slot);
        self.write_it_down();
    }

    /// Every task that waits for disk, oldest first.
    pub(crate) fn waiting_for_disk(&self) -> Vec<Waiting> {
        lock(&self.for_disk).tasks().cloned().collect()
    }

    /// The waiting tasks a reading may start, oldest first
    /// ([`purlis_core::diskwait::Queue::start_by_themselves`]).
    pub(crate) fn start_by_themselves(&self) -> Vec<Waiting> {
        lock(&self.for_disk)
            .start_by_themselves()
            .cloned()
            .collect()
    }

    /// What marks this project's tasks in the order kept across projects (`crate::diskwait`).
    pub(crate) fn in_line(&self) -> &std::sync::Arc<()> {
        &self.in_line
    }

    /// **Takes task `number` out of the queue, to be cut now**, or `None` where it does not wait:
    /// of two that ask at once, one is given it. It stays recorded until its dispatch's record is
    /// written ([`Self::waits_for_disk_no_more`]), and in its slot ([`Self::slot_of`]).
    pub(crate) fn take_waiting_for_disk(&self, number: u32) -> Option<Waiting> {
        lock(&self.for_disk).take(number)
    }

    /// Task `number`, taken, could not begin its start: it waits again, where it was.
    pub(crate) fn waits_for_disk_again(&self, number: u32) {
        lock(&self.for_disk).untake(number);
    }

    /// **Task `number`, taken, is kept as one that waits no more**: its dispatch has a record, or
    /// its start ended. Nothing for any other number.
    pub(crate) fn waits_for_disk_no_more(&self, number: u32) {
        if lock(&self.for_disk).recorded(number) {
            self.write_it_down();
        }
    }

    /// The chat's grant each of `tasks` was let through on was taken back
    /// ([`purlis_core::diskwait::Queue::chat_grant_taken_back`]).
    pub(crate) fn chat_grants_taken_back(&self, tasks: &[u32]) {
        if tasks.is_empty() {
            return;
        }
        {
            let mut queue = lock(&self.for_disk);
            for number in tasks {
                queue.chat_grant_taken_back(*number);
            }
        }
        self.write_it_down();
    }

    /// Takes task `number` out of the queue, never to start, and lets go of its slot.
    pub(crate) fn cancel_waiting_for_disk(&self, number: u32) -> Option<Waiting> {
        let gone = lock(&self.for_disk).cancel(number)?;
        drop(self.slot_of(number));
        self.write_it_down();
        Some(gone)
    }

    /// The slot task `number` has held while it waited, to be let go of as its start ends.
    pub(crate) fn slot_of(&self, number: u32) -> Reserved<'_> {
        Reserved {
            chats: self,
            number,
        }
    }

    /// How many times a task of this project began to wait for disk since it was opened.
    #[cfg(test)]
    pub(crate) fn admission_waits(&self) -> u64 {
        lock(&self.for_disk).admission_waits()
    }

    /// Whether task `number`'s run is queued, held for its disk, and nothing else.
    #[cfg(test)]
    pub(crate) fn held_for_disk(&self, number: u32) -> bool {
        use purlis_core::state::run::{Hold, RunState};
        lock(&self.for_disk).run_of(number).is_some_and(|run| {
            run.state() == RunState::Queued && run.holds().collect::<Vec<_>>() == [Hold::Disk]
        })
    }

    /// Puts back the tasks `record` holds waiting, each in its slot, but for one whose number a
    /// chat of the record has: that one started.
    pub(super) fn put_back_waiting_for_disk(&self, record: &Record) {
        let waiting: Vec<Waiting> = record
            .waiting_for_disk
            .iter()
            .filter(|task| {
                record
                    .chats
                    .iter()
                    .all(|chat| chat.number != Some(task.number()))
            })
            .cloned()
            .collect();
        for task in &waiting {
            std::mem::forget(self.reserve(task.number(), task.chat.clone()));
        }
        lock(&self.for_disk).put_back(waiting);
    }

    /// Each task that waits names who asked for it as its slot does, which follows a chat started
    /// again in its place ([`Chats::followed`]). Whether any moved.
    pub(super) fn waiting_tasks_follow_their_slots(&self) -> bool {
        let reserved = lock(&self.reserved);
        let mut moved = false;
        for task in lock(&self.for_disk).kept_mut() {
            if let Some(slot) = reserved.get(&task.number())
                && slot.from != task.chat.from
            {
                task.chat.from.clone_from(&slot.from);
                moved = true;
            }
        }
        moved
    }
}
