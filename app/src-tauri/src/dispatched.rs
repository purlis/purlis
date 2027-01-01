// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of what a chat may do with a task it dispatched (#1441): wait for its report,
//! list its tasks, cancel one, and be told when a report lands.
//!
//! The rules are `purlis_core::dispatched`'s, which is plain Rust with tests of its own. This
//! module feeds them the two things only the app has, and does what they answer:
//!
//! - **the app's own record of each chat** ([`crate::chats::Chats::handed_from`]), which is what
//!   says whose task a chat is. An ask names a chat by number, and nothing else it says is read;
//! - **what the app knows of a chat right now** ([`seen`]): its harness, whether that harness
//!   has reported at all, whether a turn is under way or has ended, and whether it has shown
//!   the person a prompt.
//!
//! # What is typed into a chat, and when (D-1441-13)
//!
//! Two lines, both purlis's own sentences and never a chat's words: the one that tells a chat
//! something was left for its next turn (`dispatched::nudge`), and the one that asks a
//! cancelled chat for a short report (`dispatched::CANCEL_PROMPT`). And one key: a cancel's
//! interrupt, which is the key the person would press to stop a turn.
//!
//! **Each goes to a pane only where purlis knows what the pane is showing.** All of:
//!
//! - the chat's harness is one purlis has measured its line in (Claude Code; Codex once
//!   purlis's hooks are trusted there, which is when it reports at all);
//! - the board has heard from the chat since it started. A chat nothing has reported for may
//!   be showing a start-up dialog, a login, anything, and an Enter of purlis's would answer it;
//! - it has shown the person no prompt this turn;
//! - no key of the person's has gone to its pane since its harness last said a turn began or
//!   ended ([`person_typed`]). A harness's own picker, opened by a local command, is reported
//!   by no hook, and the person's key is the only sign of it.
//!
//! A line further waits for the chat's turn to have ended, and the interrupt goes only into a
//! turn purlis heard begin. Anywhere else nothing is typed: a report or a message waits for the
//! chat's next turn, as it always did, and a cancel is recorded and takes effect when the
//! chat's turn or program ends, within the bound a stop has (`crate::stopping`, #1459). A chat
//! that is not ready is looked at again when it next moves ([`moved`]), which the hook channel
//! says.
//!
//! No write to a pane is made under `Chats::deciding()`: a program that has stopped reading
//! its terminal must not hold up every dispatch and report in the project.
//!
//! # Messages (#1442)
//!
//! A follow-up, a progress note, a question and an answer are `purlis_core::dispatchtalk`'s:
//! who may send to whom is the app's record of each chat, the text is held to a report's rule,
//! and each pair is limited to the project's messages a minute. A message is left in the
//! project for the chat it is for and handed to its next turn by its own hook, quoted as data.
//! Nothing a chat wrote is ever typed.
//!
//! **A task question goes to its asking chat first** (ADR 0107), and `dispatchtalk` holds it
//! until it is answered, across a restart too. An answer from the asking chat is refused unless
//! this module holds a question that task asked it: a harness's prompt with no adapter stays a
//! prompt in the task's own tab, which only the person's keys answer.
//!
//! **The person's words in a task's pane are remembered as one bit** ([`person_typed`]), which
//! its report carries as "the operator stepped in". Nothing they typed is kept.
//!
//! # A task ends at its report (#1485)
//!
//! Once a task's report is delivered, purlis ends its program ([`delivered`], [`end_look`]):
//! by the chat's own close, so everything a close settles is settled the one way. **The
//! report first, the end after**: a task becomes one to end only where its report was kept for
//! the chat that asked (`Ledger::reported`), and the end is made on a thread of its own, which
//! takes `Chats::deciding()` as any close does. So a report in flight and the end are ordered
//! by the lock that already orders a report against an exit, and the exit that follows finds
//! nothing owed and says nothing.
//!
//! **When** is the core's rule (`Ledger::end_step`): after the turn that reported has ended,
//! by the harness's `Stop`, and had a moment for the harness to finish writing its
//! conversation down; and after a bounded wait for a turn that does not end, or a harness
//! purlis hears nothing from. Never while a task of its own is at work, never while the person
//! is stopping it (the stop ends it), and never as the app quits.
//!
//! **And never a chat that is working again, mid-turn.** A key of the person's in its pane
//! after the report ([`person_typed`]), or a Smart close of it beginning ([`stand_down`]),
//! stands the end down for good, and its record says so for the next launch. A line purlis
//! types into it starts a turn that is waited for. While it is the chat in front, the end is
//! held until the person moves away ([`front_moved`]). A blocked task and one the person
//! started from a tab are never ones to end. A task that had reported when the app quit is
//! left out of the next launch's put-back and is a finished row
//! ([`crate::finished::put_back_without_the_finished`]).
//!
//! What is left is its dispatch record, which its finished row is read from
//! ([`crate::finished`]), and the ledger's memory of how it ended, which answers a wait.
//! # The person answers a task's question (#1496, V100-46)
//!
//! A question a task put to its asking chat may be answered by the person, in the window
//! ([`answer_task_question`], [`person_answers`]). It is taken under the hold the asking chat's
//! own answer is taken under, so the question is answered once and whoever comes second is
//! told who answered. The task is handed the answer as the person's; the asking chat is told
//! the person answered, with the question and the answer, and its own answer is refused from
//! then on.
//!
//! **Only the window can say the person answered.** [`answer_task_question`] is a command of
//! the window's and of nothing else: it is in no ask a chat's command or hook can send
//! ([`answer`] has no arm that reaches [`person_answers`]), and no link serves it
//! (`purlis_session_protocol::ui::WINDOW_ONLY`). What the person said is kept in this
//! module's memory and handed to each chat on the app's own channel, to the command of the
//! task's that waits or to the chat's next turn when its hook asks ([`What::FromThePerson`]):
//! it is left in no file, because the folder a chat's messages wait in is one a chat may be
//! able to write. Nothing of it is typed into a pane: each chat is typed purlis's one line,
//! where it may be typed one.
//!
//! # A wait holds a thread, never the listener (D-1441-14)
//!
//! [`wait`] runs on the thread the hook channel gives each connection, so the listener and
//! every other chat's lines are untouched by it. It holds the project only weakly and for a
//! bounded time (`dispatched::WAITS_AT_MOST`). One chat may have [`MOST_WAITS_A_CHAT`] waits
//! parked at once, and a wait whose command has hung up ends at its next look, so a process
//! inside a chat cannot spend the app's threads.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use purlis_core::active::Place;
use purlis_core::dispatched::{
    self, Answered, Asked, Ends, InPrompt, Landed, Ledger, Looked, Reply, Row, Seen, Waited, What,
};
use purlis_core::dispatchtalk::{self, Kind, Message};
use purlis_core::hookwire::{Answer, Report};
use purlis_core::reopen::{HandedFrom, Mode, Owed};
use purlis_core::state::{Event, State};
use purlis_core::waitingwords;

use crate::planes::{Held, NotTyped};
use crate::smartclose::NotEmpty;

/// What one project's app remembers of its dispatched tasks, and who is waiting on them.
#[derive(Debug, Default)]
pub struct Tasks {
    ledger: Mutex<Ledger>,
    /// Told whenever something a wait could end on has happened.
    moved: Condvar,
    /// By chat: how many waits of its are parked on a thread now.
    parked: Mutex<HashMap<u32, ParkedNow>>,
    /// By chat: its list being answered now, which a list it sends meanwhile shares.
    listing: Mutex<HashMap<u32, InFlight>>,
    /// The finished tasks being reopened, by their dispatch record's id ([`Tasks::reopen`]).
    reopening: Mutex<HashMap<String, Reopening>>,
    /// Why the last Reopen of a finished task did not hold, by its record's id, for its row.
    not_reopened: Mutex<HashMap<String, String>>,
    /// What is heard of each task, for its quiet notes (#1981).
    quiet: crate::silence::Quiet,
    /// The tasks whose disk is almost full, as told (#9010).
    disks: crate::taskdisk::Disks,
    /// The project's running dispatch records, read again only once the store has changed
    /// (#3932): what a turn's roster finds tasks orphaned by a restart in.
    running: Mutex<purlis_core::dispatchrecord::Running>,
    /// Held while the turn record is brought up to the asks that wait now, by one teller at a
    /// time (`crate::turnfeed::asks_waiting`).
    feeding_asks: Mutex<()>,
    /// Whether a reported task's end runs on the clock in a test ([`Tasks::on_the_clock`]).
    #[cfg(test)]
    clocked: std::sync::atomic::AtomicBool,
    /// **The tasks cancelled while their start was under way** (#8371), by number: cancelled
    /// as soon as their chat has started ([`started`]), for the chat its record then names as
    /// its asker, which a restart of the chat that cancelled it moves (#8564 round 2).
    cancel_once_started: Mutex<std::collections::HashSet<u32>>,
    /// The sleeping tasks a tell was left for, which wait for room under the task limits, and
    /// those let through and not woken yet (#10646). Never held while another lock is taken.
    for_room: Mutex<Vec<ForRoom>>,
    /// The chats that ended and whose waiting tasks are still to be looked at (#10649).
    ended: Mutex<Vec<crate::waitends::Ended>>,
    /// The waiting tasks, by id, whose records do not say who is above them, once the log says so
    /// (#10649).
    not_known: Mutex<std::collections::HashSet<String>>,
    /// The requests of the waiting tasks that ended with a chat, by its id, whichever look ended
    /// them, until that chat comes back: its one Update names them all (#10653).
    ended_with: Mutex<HashMap<String, crate::waitends::Requests>>,
    /// The dispatches whose wait a launch found ended and has not said yet, since the chats above
    /// them have not started (#10653).
    unsaid: Mutex<Vec<crate::waitback::Unsaid>>,
    /// The waits that ended in this app and are not written down as said (#10653).
    waits_over: Mutex<crate::waitback::WaitsOver>,
    /// The waiting tasks a launch brought back, by id: the request of each is asked of once,
    /// whatever its repo's list says (#10653).
    waited_before: Mutex<std::collections::HashSet<String>>,
    /// The requests the tasks of a chat that came back left open, by its number (#10653).
    left_open: Mutex<HashMap<u32, Vec<crate::waitback::RequestOpen>>>,
    /// The reports of earlier runs handed to a chat that came back (`crate::restored`), by their
    /// dispatch record's id: the chat, and the file each was left in for its next turn (#2226).
    handed_over: Mutex<HashMap<String, (u32, std::path::PathBuf)>>,
    /// How the requests ended of the waiting tasks a stop or a cancel had just then, by the task's
    /// id: what ends each says it (#10659).
    ended_in_a_stop: Mutex<HashMap<String, (String, purlis_core::requestended::How)>>,
    /// How long a report's read of its request has in a test ([`crate::waitstarts`]).
    #[cfg(test)]
    start_read_within: Mutex<Option<Duration>>,
}

/// One sleeping task told while it waits on its request, until it is awake (#10646).
#[derive(Debug, Clone)]
struct ForRoom {
    task: u32,
    /// Its key in the record of messages ([`key`]).
    key: String,
    /// The chats that told it.
    senders: Vec<u32>,
    /// The limit that left no room for it, where one did: then its senders were told that it
    /// waits, and are told when it goes out.
    why: Option<String>,
    /// Let through: it counts as running, and its wake is on its way.
    granted: bool,
}

/// How many waits of one chat's are parked now.
#[derive(Debug, Clone, Copy, Default)]
struct ParkedNow {
    all: usize,
    /// Those among them that wait for the answer to the chat's own question.
    for_an_answer: usize,
}

/// One finished task being reopened: the chat that was started for it, once one was, and when.
#[derive(Debug, Clone, Copy)]
struct Reopening {
    /// The new chat's number; none while it is being started.
    session: Option<u32>,
    started: Instant,
}

/// How long a reopened chat that purlis never heard from must have lived for its resume to
/// count as having worked. One that ends sooner is a harness that could not bring the
/// conversation back, and the task's row is put back.
pub const A_RESUME_HOLDS_AFTER: Duration = Duration::from_secs(15);

/// What a row says when the chat a Reopen started ended at once.
pub const NOT_RESUMED: &str = "It could not be reopened: its harness ended at once, without \
    bringing the conversation back (it may have been removed). Its report is still here.";

/// The most waits one chat may have parked at once, as it may hold that many live tickets
/// (`hookwire::MOST_LIVE_TICKETS_A_CHAT`): room for a wait on every task it can have running.
pub const MOST_WAITS_A_CHAT: usize = 16;

impl Tasks {
    /// `ended` are no longer open: kept until the tasks waiting below them are looked at.
    pub(crate) fn chats_ended(&self, ended: Vec<crate::waitends::Ended>) {
        self.ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(ended);
    }

    /// The chats kept by [`Self::chats_ended`], which are looked at now.
    pub(crate) fn take_ended(&self) -> Vec<crate::waitends::Ended> {
        std::mem::take(&mut *self.ended.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether this is the first time task `id` is found waiting on with nothing known above it.
    pub(crate) fn first_not_known(&self, id: &str) -> bool {
        self.not_known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned())
    }

    /// What [`Self::first_not_known`] keeps of task `id` goes, as it closed.
    fn known_no_more(&self, id: &str) {
        for ids in [&self.not_known, &self.waited_before] {
            ids.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
        }
    }

    /// The task that waited on `request` ended with the chat whose id is `ended`.
    pub(crate) fn ended_with(&self, ended: &str, request: (Option<String>, u64)) {
        let mut all = self
            .ended_with
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let requests = all.entry(ended.to_owned()).or_default();
        if !requests.contains(&request) {
            requests.push(request);
        }
    }

    /// The requests [`Self::ended_with`] keeps of the chat whose id is `ended`.
    pub(crate) fn all_ended_with(&self, ended: &str) -> crate::waitends::Requests {
        self.ended_with
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(ended)
            .cloned()
            .unwrap_or_default()
    }

    /// The chat whose id is `id` is back: what ended with it before is not its next end's.
    pub(crate) fn back_again(&self, id: &str) {
        self.ended_with
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }

    /// The waits that ended in this app and are not written down as said. Never held while another
    /// lock is taken.
    pub(crate) fn waits_over(&self) -> MutexGuard<'_, crate::waitback::WaitsOver> {
        self.waits_over
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The request, in the repo at `path`, of the waiting task whose id is `id` ended as `how` while
    /// a stop or a cancel had the task.
    pub(crate) fn request_ended_in_a_stop(
        &self,
        id: String,
        path: &str,
        how: purlis_core::requestended::How,
    ) {
        self.ended_in_a_stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, (path.to_owned(), how));
    }

    /// The request of the waiting task whose id is `id` is open: what was kept of an end of it
    /// before is not so any more (#11059).
    pub(crate) fn request_open_again(&self, id: &str) {
        self.ended_in_a_stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }

    /// What [`Self::request_ended_in_a_stop`] kept of the task whose id is `id`.
    pub(crate) fn ended_in_a_stop(
        &self,
        id: &str,
    ) -> Option<(String, purlis_core::requestended::How)> {
        self.ended_in_a_stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// How long a report's read of its request has, where a test said.
    #[cfg(test)]
    pub(crate) fn start_read_within(&self) -> Option<Duration> {
        *self
            .start_read_within
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// A report's read of its request has `within`.
    #[cfg(test)]
    pub(crate) fn start_read_has(&self, within: Duration) {
        *self
            .start_read_within
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(within);
    }

    /// The waits of `later` ended with nothing said of it, which is left for later.
    pub(crate) fn unsaid(&self, later: Vec<crate::waitback::Unsaid>) {
        self.unsaid
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(later);
    }

    /// What [`Self::unsaid`] kept, taken.
    pub(crate) fn take_unsaid(&self) -> Vec<crate::waitback::Unsaid> {
        std::mem::take(&mut *self.unsaid.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The waiting task with id `id` was brought back by a launch.
    pub(crate) fn waited_before(&self, id: &str) {
        self.waited_before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned());
    }

    /// Whether [`Self::waited_before`] was said of the task with id `id`.
    pub(crate) fn has_waited_before(&self, id: &str) -> bool {
        self.waited_before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(id)
    }

    /// Chat `chat` came back, and its tasks left `requests` open.
    pub(crate) fn left_open(&self, chat: u32, requests: Vec<crate::waitback::RequestOpen>) {
        let mut left = self
            .left_open
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if requests.is_empty() {
            left.remove(&chat);
        } else {
            left.insert(chat, requests);
        }
    }

    /// The requests [`Self::left_open`] kept of chat `chat`, where there is one.
    pub(crate) fn requests_open(&self, chat: u32) -> Option<Vec<crate::waitback::RequestOpen>> {
        self.left_open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&chat)
            .cloned()
    }

    /// Request `request` of clone `repo` merged or closed: no chat is said to have left it open.
    pub(crate) fn open_no_more(&self, repo: &str, request: u64) {
        let mut left = self
            .left_open
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        left.retain(|_, requests| {
            requests.retain(|one| {
                u64::from(one.request) != request || one.repo.as_deref() != Some(repo)
            });
            !requests.is_empty()
        });
    }

    fn for_room(&self) -> MutexGuard<'_, Vec<ForRoom>> {
        self.for_room.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Dispatch `id`'s report was left in `file` for chat `asker`, which came back.
    pub(crate) fn handed_over(&self, id: String, asker: u32, file: std::path::PathBuf) {
        self.handed_over
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, (asker, file));
    }

    /// The chat dispatch `id`'s report was handed to, and the file it still waits in: none where
    /// this run handed over none, or a turn has read it. Answered once.
    pub(crate) fn still_handed_over(&self, id: &str) -> Option<(u32, std::path::PathBuf)> {
        self.handed_over
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
            .filter(|(_, file)| file.is_file())
    }

    /// Chat `sender` told sleeping task `task`, `key` in the record of messages: it waits after
    /// every task told before it.
    fn waits_for_room(&self, task: u32, key: String, sender: u32) {
        let mut waiting = self.for_room();
        match waiting.iter_mut().find(|one| one.task == task) {
            Some(one) if one.senders.contains(&sender) => {}
            Some(one) => one.senders.push(sender),
            None => waiting.push(ForRoom {
                task,
                key,
                senders: vec![sender],
                why: None,
                granted: false,
            }),
        }
    }

    /// The limit that leaves no room to wake told task `task`, while it waits for room.
    fn waits_with(&self, task: u32) -> Option<String> {
        self.for_room()
            .iter()
            .find(|one| one.task == task && !one.granted)
            .and_then(|one| one.why.clone())
    }

    /// Chat `chat` closed: what waited for it, where it was told, and it is told of nothing more.
    fn room_forgets(&self, chat: u32) -> Option<ForRoom> {
        let mut waiting = self.for_room();
        for one in waiting.iter_mut() {
            one.senders.retain(|sender| *sender != chat);
        }
        let at = waiting.iter().position(|one| one.task == chat)?;
        Some(waiting.remove(at))
    }

    /// Chat `old` is now `new`: what waited for it, where it was told, and as a sender it is told
    /// under its new number.
    fn room_follows(&self, old: u32, new: u32) -> Option<ForRoom> {
        let mut waiting = self.for_room();
        for sender in waiting.iter_mut().flat_map(|one| &mut one.senders) {
            if *sender == old {
                *sender = new;
            }
        }
        let at = waiting.iter().position(|one| one.task == old)?;
        Some(waiting.remove(at))
    }

    /// The ledger, held. Each key the person types takes it on the main thread, so a wait for it
    /// there is named in the slow log with the line that asked ([`crate::mainwatch::lock`]).
    #[track_caller]
    pub fn ledger(&self) -> MutexGuard<'_, Ledger> {
        crate::mainwatch::lock(&self.ledger)
    }

    /// What one teller at a time brings the turn record up to the asks under.
    pub(crate) fn feeding_asks(&self) -> &Mutex<()> {
        &self.feeding_asks
    }

    fn changed(&self) {
        self.moved.notify_all();
    }

    /// What is heard of each task, for its quiet notes (#1981).
    pub(crate) fn quiet(&self) -> &crate::silence::Quiet {
        &self.quiet
    }

    /// The tasks whose disk is almost full, as told (#9010).
    pub(crate) fn disks(&self) -> &crate::taskdisk::Disks {
        &self.disks
    }

    /// What `each` makes of the running dispatch records of the project at `root` asked for by
    /// `asker` whose chat is nowhere `here` (#3900, #3932): read from this project's copy of its
    /// running records ([`purlis_core::dispatchrecord::Running`]), which reads the store again
    /// only once it has changed, and kept slim. Under a lock of its own, taken and let go here,
    /// and never while another is wanted.
    pub(crate) fn orphaned<T>(
        &self,
        root: &std::path::Path,
        asker: &purlis_core::dispatchrecord::ChatRef,
        here: impl Fn(&purlis_core::dispatchrecord::ChatRef) -> bool,
        each: impl Fn(&purlis_core::dispatchrecord::Record) -> T,
    ) -> Vec<T> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running
            .orphaned(root, asker, here)
            .into_iter()
            .map(each)
            .collect()
    }

    fn reopens(&self) -> MutexGuard<'_, HashMap<String, Reopening>> {
        self.reopening
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// **Takes the one Reopen of finished task `id`** (#1485): `false` where one is already
    /// under way, so two presses start one chat. Tested and taken under one lock. Let go by
    /// [`Self::reopen_failed`], or settled when the chat it started is heard from or ends.
    pub(crate) fn reopen_begins(&self, id: &str) -> bool {
        let mut reopening = self.reopens();
        if reopening.contains_key(id) {
            return false;
        }
        reopening.insert(
            id.to_owned(),
            Reopening {
                session: None,
                started: Instant::now(),
            },
        );
        self.not_reopened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        true
    }

    /// Whether any Reopen is under way: asked first, so a chat's move costs nothing more.
    fn any_reopening(&self) -> bool {
        !self.reopens().is_empty()
    }

    /// The Reopen of `id` started chat `session`.
    pub(crate) fn reopen_started(&self, id: &str, session: u32) {
        if let Some(entry) = self.reopens().get_mut(id) {
            entry.session = Some(session);
            entry.started = Instant::now();
        }
    }

    /// The Reopen of `id` started nothing: the row is as it was.
    pub(crate) fn reopen_failed(&self, id: &str) {
        self.reopens().remove(id);
    }

    /// Whether a Reopen of `id` is under way: its row is not drawn while one is.
    pub(crate) fn reopening(&self, id: &str) -> bool {
        self.reopens().contains_key(id)
    }

    /// Why the last Reopen of `id` did not hold, where it did not.
    pub(crate) fn not_reopened(&self, id: &str) -> Option<String> {
        self.not_reopened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// Chat `session` was heard from (`ended` false) or has gone (`ended` true): where a
    /// Reopen started it, how that Reopen came out. `Some((id, true))` where the resume
    /// worked, and the task's row is to be cleared; `Some((id, false))` where the chat ended
    /// at once unheard, and the row stays with the reason.
    fn reopen_settles(&self, session: u32, ended: bool) -> Option<(String, bool)> {
        let mut reopening = self.reopens();
        let (id, entry) = reopening
            .iter()
            .find(|(_, entry)| entry.session == Some(session))
            .map(|(id, entry)| (id.clone(), *entry))?;
        reopening.remove(&id);
        drop(reopening);
        let worked = !ended || entry.started.elapsed() >= A_RESUME_HOLDS_AFTER;
        if !worked {
            self.not_reopened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id.clone(), NOT_RESUMED.to_owned());
        }
        Some((id, worked))
    }

    /// In a test, a reported task's end waits on no clock unless the test says so here: the
    /// test looks for it ([`end_look`]) when it means the time to have passed. The hundreds of
    /// tests that go on using a task's chat after its report are then not in a race with a
    /// thread that would close it two seconds later.
    #[cfg(test)]
    pub(crate) fn on_the_clock(&self) {
        self.clocked
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// How many waits of chat `chat`'s are parked now, for a test that has to know.
    #[cfg(test)]
    pub(crate) fn parked_now(&self, chat: u32) -> usize {
        self.parked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&chat)
            .copied()
            .unwrap_or_default()
            .all
    }

    /// Whether a command of chat `chat`'s waits now for the answer to its question: it is
    /// given the text in the app's reply, wherever the chat runs.
    fn awaits_an_answer(&self, chat: u32) -> bool {
        self.parked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&chat)
            .is_some_and(|parked| parked.for_an_answer > 0)
    }

    /// Chat `chat`'s list under way, or a new one where none is.
    fn list_in_flight(&self, chat: u32) -> InFlight {
        let mut listing = self.listing.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(listing.entry(chat).or_default())
    }

    /// Chat `chat`'s list `answered` has its rows: a list it sends from now on reads afresh.
    fn list_landed(&self, chat: u32, answered: &InFlight) {
        let mut listing = self.listing.lock().unwrap_or_else(PoisonError::into_inner);
        if listing
            .get(&chat)
            .is_some_and(|under_way| Arc::ptr_eq(under_way, answered))
        {
            listing.remove(&chat);
        }
    }

    /// A place among chat `chat`'s parked waits, let go when what this answers is dropped; or
    /// the refusal where it has [`MOST_WAITS_A_CHAT`] already. `for_an_answer` is a wait for
    /// the answer to its own question.
    fn park(self: &Arc<Self>, chat: u32, for_an_answer: bool) -> Result<Parked, String> {
        let mut parked = self.parked.lock().unwrap_or_else(PoisonError::into_inner);
        let count = parked.entry(chat).or_default();
        if count.all >= MOST_WAITS_A_CHAT {
            return Err(format!(
                "chat {chat} has {MOST_WAITS_A_CHAT} waits under way already, and that is the \
                 most one chat may have. Let one end first; `purlis dispatch list` shows where \
                 each task stands without waiting."
            ));
        }
        count.all += 1;
        count.for_an_answer += usize::from(for_an_answer);
        Ok(Parked {
            tasks: Arc::clone(self),
            chat,
            for_an_answer,
        })
    }
}

/// One parked wait of a chat's.
struct Parked {
    tasks: Arc<Tasks>,
    chat: u32,
    for_an_answer: bool,
}

impl Drop for Parked {
    fn drop(&mut self) {
        let mut parked = self
            .tasks
            .parked
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = parked.get_mut(&self.chat) {
            count.all = count.all.saturating_sub(1);
            count.for_an_answer = count
                .for_an_answer
                .saturating_sub(usize::from(self.for_an_answer));
            if count.all == 0 {
                parked.remove(&self.chat);
            }
        }
    }
}

/// How often a wait looks again at what no notice tells it of: a chat that closed, a program
/// that ended, a command that hung up, a project that was let go.
const A_WAIT_LOOKS_EVERY: Duration = Duration::from_millis(500);

/// **What task `task` is said to be, where it is `state`**: [`dispatched::State::say`], but for
/// a task waiting on its own work that was noted as having no output (#8623), which is said to
/// have had none, and for how long ([`purlis_core::silence::no_output_said`]).
pub(crate) fn said_of(held: &Held, task: u32, state: dispatched::State) -> String {
    match held.tasks().quiet().no_output_for(task) {
        Some(minutes) if state == dispatched::State::WaitingOnItsOwnWork => {
            purlis_core::silence::no_output_said(minutes)
        }
        _ => state.say(),
    }
}

/// Chat `chat` as the app knows it now, for a module beside this one (#1981).
pub(crate) fn seen_now(held: &Held, chat: u32) -> Seen {
    seen(held, chat)
}

/// Chat `chat` as the app knows it now.
fn seen(held: &Held, chat: u32) -> Seen {
    let open = held
        .chats()
        .open_now()
        .iter()
        .any(|open| open.session == chat);
    let glance = held.board().glance(chat);
    // **A hibernated chat has not ended** (SC-4j, #7639; ADR 0076 as amended 2026-11-25): its
    // program rests and its conversation is kept, so no *ended without a report* is said of it,
    // a tell to it is not refused as finished, and a wake brings it back.
    let hibernated = held.hibernated().of(chat).is_some() || held.hibernated().in_flight(chat);
    Seen {
        ended: !hibernated && (!open || matches!(glance.state, State::Done | State::Failed)),
        heard: glance.state != State::Unknown,
        // A turn the board heard begin, which has shown the person no prompt: a prompt mid-turn
        // moves the board to waiting, with `asking` set until the turn ends.
        running: glance.state == State::Running,
        waiting: glance.state == State::Waiting,
        own_work: glance.own_work,
        asking: glance.asking,
        measured: dispatched::told_by_a_line(held.chats().harness(chat)),
        interrupts: dispatched::interrupted_by_escape(held.chats().harness(chat)),
        // A permission ask its hook holds open in the window's needs-you list (HP-6): a prompt
        // in front of the person whether or not the harness said it asked.
        ask_open: held.asks_open_for(chat),
    }
}

fn no(why: String) -> Answer {
    Answer::No { why }
}

fn task(answered: Answered) -> Answer {
    Answer::Task(Box::new(answered))
}

/// The app's record of task `of`, where the chat that asks dispatched it, and its name.
fn owned(held: &Held, asker: u32, of: u32) -> Result<(HandedFrom, String), String> {
    let record = held.chats().handed_from(of);
    let from = dispatched::owned(asker, of, record.as_ref())?.clone();
    let name = held
        .chats()
        .shown_name(of)
        .ok_or_else(|| dispatched::not_yours(of))?;
    Ok((from, name))
}

/// `why`, the refusal for a chat that is not the asker's own open task; or, where `of` is a
/// task of its own that has finished and whose program purlis ended (#1485), the sentence that
/// says so: `asked` is what it wanted of it. Only of its own: the memory asked is keyed by the
/// asking chat, so the refusal still says nothing of any other chat.
fn or_finished(held: &Held, asker: u32, of: u32, why: String, asked: &str) -> String {
    match held.tasks().ledger().gone(asker, of) {
        Some(gone) => dispatched::finished_already(&gone.name, of, gone.report.as_ref(), asked),
        None => why,
    }
}

/// Answers one ask after a dispatched task. `connection` is the listener's number for the
/// connection it came on, which a wait asks after.
///
/// **Nothing is typed into a pane before the answer goes back** (#5772): the asker waits on
/// it within a hook's budget, and typing waits on the chat's input lane and the session host,
/// which under load took longer than that budget and read to the asker as an app that did not
/// answer. Every chat this ask wakes is collected and woken on a thread of its own once it
/// returns ([`woken_after`]). A wait is answered in minutes and wakes as it goes, so it is not.
pub fn answer(held: &Held, asked: &Asked, connection: u64) -> Answer {
    if matches!(asked.what, What::Wait { .. } | What::AwaitAnswer { .. }) {
        return answer_now(held, asked, connection, &mut Timed::default());
    }
    let started = std::time::Instant::now();
    let mut timed = Timed::default();
    let answer = woken_after(held, || {
        let answer = answer_now(held, asked, connection, &mut timed);
        room_said(held, answer)
    });
    timed.said_if_slow(asked.chat, &asked.what, started.elapsed());
    answer
}

/// How long an ask's steps took, said in the log only where the whole ask was slow (#5772):
/// enough to name, next time an asker is told the app did not answer, which step it was.
#[derive(Default)]
struct Timed {
    /// Delivering what the asker queued while the app did not answer.
    queue: std::time::Duration,
    /// A list's steps, where the ask was a list.
    list: Option<ListSteps>,
    /// A close's steps, where the ask was a close.
    close: Option<CloseSteps>,
}

/// An ask that took longer than this has its steps said in the log.
const AN_ASK_IS_SLOW_PAST: std::time::Duration = std::time::Duration::from_secs(1);

impl Timed {
    fn said_if_slow(&self, chat: u32, what: &What, took: std::time::Duration) {
        if took < AN_ASK_IS_SLOW_PAST {
            return;
        }
        let rest = took.saturating_sub(self.queue);
        let close = self.close.map_or_else(String::new, |close| {
            format!(
                " ({} ms waiting for the lock a dispatch is decided under, {} ms closing under \
                 it, {} ms clearing its row)",
                close.waited.as_millis(),
                close.closing.as_millis(),
                close.row.as_millis()
            )
        });
        let steps = self.list.map_or_else(String::new, |list| {
            format!(
                " ({} ms open rows, {} ms finished, {} ms not started{})",
                list.rows.as_millis(),
                list.finished.as_millis(),
                list.unstarted.as_millis(),
                if list.shared {
                    ", shared with a list under way"
                } else {
                    ""
                }
            )
        });
        tracing::warn!(
            "purlis: chat {chat}'s dispatch ask ({}) took {} ms: {} ms delivering what it had \
             queued, {} ms answering{steps}{close}",
            what_named(what),
            took.as_millis(),
            self.queue.as_millis(),
            rest.as_millis()
        );
    }
}

/// An ask's kind, as the log names it: never what it carries.
fn what_named(what: &What) -> &'static str {
    match what {
        What::List => "list",
        What::Tell { .. } => "tell",
        What::TellAll { .. } => "tell all",
        What::Note { .. } => "note",
        What::Question { .. } => "question",
        What::Route { .. } => "route",
        What::Answer { .. } => "answer",
        What::Output { .. } => "output",
        What::Deliver { .. } => "deliver",
        What::Read { .. } => "read",
        What::Close { .. } => "close",
        What::Cancel { .. } => "cancel",
        What::CancelWaiting { .. } => "cancel waiting",
        What::Wait { .. } => "wait",
        What::AwaitAnswer { .. } => "await answer",
        _ => "other",
    }
}

fn answer_now(held: &Held, asked: &Asked, connection: u64, timed: &mut Timed) -> Answer {
    let asker = asked.chat;
    // What this chat queued while the app did not answer goes first (#3902): a message sent
    // now never overtakes one it sent before, and a list says where each stands.
    let queue_started = std::time::Instant::now();
    if matches!(
        asked.what,
        What::Tell { .. }
            | What::TellAll { .. }
            | What::Note { .. }
            | What::Question { .. }
            | What::Route { .. }
            | What::Answer { .. }
            | What::List
            | What::Output { .. }
    ) {
        deliver_queued(held, asker, None);
    }
    timed.queue = queue_started.elapsed();
    // **A chat that waits on another does not wait on that one's queue** (#3902): a wait
    // delivers what the task it waits on queued, and a task's wait for its answer what its
    // asking chat queued, each time it looks again ([`wait`], [`await_answer`]).

    // **Chat 0 is no chat** (#9842): a task waiting on its chat's question about the sandbox is
    // listed under no number, and a wait on 0 would read an older task's report instead.
    if let What::Wait {
        of: dispatched::NO_NUMBER_KNOWN,
        ..
    }
    | What::Cancel {
        of: dispatched::NO_NUMBER_KNOWN,
    } = &asked.what
    {
        return no(dispatched::no_chat_yet());
    }
    match &asked.what {
        What::Wait { .. } => wait(&held.weak(), asked, connection),
        What::AwaitAnswer { .. } => await_answer(&held.weak(), asked, connection),
        What::Read { of } => {
            // A closed task's report is read from the app's memory, and waits in no file.
            // And a task the person asked for from this chat's tab is refused as theirs.
            if let Err(why) = owned(held, asker, *of)
                && held.tasks().ledger().gone(asker, *of).is_none()
            {
                return no(why);
            }
            let files = held.tasks().ledger().read(*of);
            for file in files {
                purlis_core::handback::took(held.root(), &file);
            }
            task(Answered::Noted)
        }
        What::List => {
            let (rows, steps) = listed_once(held, asker);
            timed.list = Some(steps);
            task(Answered::Listed {
                rows,
                messages: records(held, asker),
            })
        }
        What::Cancel { of } => cancel(held, asker, *of).unwrap_or_else(no),
        // **Its own task waiting on a question about the sandbox, by its number there** (#9940).
        What::CancelWaiting { waiting } => crate::passon::cancel_by_its_chat(held, asker, *waiting)
            .map(|name| {
                task(Answered::CancelledWaiting {
                    waiting: *waiting,
                    name,
                })
            })
            .unwrap_or_else(no),
        What::Output { of } => output(held, asker, *of).unwrap_or_else(no),
        What::Close { of } => {
            let mut steps = CloseSteps::default();
            let answer = close(held, asker, *of, &mut steps).unwrap_or_else(no);
            timed.close = Some(steps);
            answer
        }
        What::Tell { to, text } => {
            tell(held, asker, *to, text, &held.chats().deciding()).unwrap_or_else(no)
        }
        What::TellAll { text } => {
            tell_all(held, asker, text, &held.chats().deciding()).unwrap_or_else(no)
        }
        What::Note { text, ack, waiting } => {
            note(held, asker, text, *ack, waiting.as_ref()).unwrap_or_else(no)
        }
        What::Deliver { id } => deliver_queued(held, asker, Some(id))
            .or_else(|| queued_on_an_older_runner(held, asker))
            .unwrap_or_else(|| what_became_of(held, asker, id)),
        What::Carried { id, message } => carried(held, asker, id, message),
        What::Question { text } => send_up(held, asker, Kind::Question, text).unwrap_or_else(no),
        What::Route { text } => route(held, asker, text),
        What::Answer { to, text } => answer_it(held, asker, *to, text).unwrap_or_else(no),
        What::PassOn { to, note } => pass_on(held, asker, *to, note.as_deref()).unwrap_or_else(no),
        What::GotAnswer => {
            let file = held.tasks().ledger().got_answer(asker);
            if let Some(file) = file {
                purlis_core::handback::took(held.root(), &file);
                // The list of the chat that sent it may say it might not be handed over.
                ledger(held).talk.has_messages(asker, &[name_of(&file)]);
            }
            task(Answered::Noted)
        }
        // What the person said to the chat that asks (#1496), and to no other: the chat is
        // the one whose token the line carried. Read, and kept until it says it has it.
        What::FromThePerson => task(Answered::FromThePerson {
            said: crate::turnfeed::read_from_person(held, asker),
        }),
        // Its turn has those: by the number of the question each is about, never by how
        // many, so what the person said since it read its list stays for the next turn.
        What::HasFromThePerson { numbers } => {
            held.tasks().ledger().handed_from_person(asker, numbers);
            task(Answered::Noted)
        }
        // What the operator changed where this chat works, and only this chat's own line.
        What::HumanEdits => task(Answered::HumanEdits {
            line: crate::humanedits::line_for(held, asker),
        }),
        // The reports this chat's turn read, in its own folder or its place's, and no other:
        // taken off disk here, where the folder is the app's to write (#3718's first slice).
        What::OwnHandbacks { folder, names }
        | What::LateHandbacks { folder, names }
        | What::TookHandbacks { folder, names } => {
            let take = matches!(asked.what, What::TookHandbacks { .. });
            let (id, place) = where_it_is(held, asker);
            let its_own = [
                purlis_core::handback::folder_of(purlis_core::handback::For::Chat(asker)),
                place.as_ref().and_then(|place| {
                    purlis_core::handback::folder_of(purlis_core::handback::For::Place(place))
                }),
            ];
            if !its_own.iter().flatten().any(|own| own == folder) {
                return no(purlis_core::handback::NOT_ITS_PLACE.to_owned());
            }
            let is_for_any = its_own[0].as_ref() != Some(folder);
            let waited: Vec<String>;
            let names: &[String] = if matches!(asked.what, What::LateHandbacks { .. }) {
                waited = waited_as_it_began(held, asker, names).unwrap_or_default();
                if is_for_any { &waited } else { &[] }
            } else {
                names
            };
            // Before it is told that it may read them.
            let whose = purlis_core::handback::whose_words(held.root(), folder, names);
            is_judged_by(held, asker, id.as_deref(), &whose, is_for_any);
            if !take {
                return task(Answered::Took {
                    taken: purlis_core::handback::own_waiting(held.root(), folder, names),
                });
            }
            let taken = purlis_core::handback::took_waiting(held.root(), folder, names);
            let own = purlis_core::handback::For::Chat(asker);
            ledger(held).handed_reports(asker, || {
                purlis_core::handback::waiting(held.root(), own).is_empty()
            });
            task(Answered::Took { taken })
        }
        // The reports themselves, for a hook that reads no folder (#10619): of this chat's own, or of
        // its place's, as the app's own record says where it is.
        What::WaitingReports {
            of_its_place,
            taken_to_be_at,
        } => {
            use purlis_core::handback::{
                For, HandedOver, folder_of, is_kept_for_a_place, waiting_in_one_answer,
            };
            let none = |kept_elsewhere: bool| {
                task(Answered::WaitingReports {
                    waiting: HandedOver {
                        kept_elsewhere,
                        ..HandedOver::default()
                    },
                })
            };
            if crate::hooks::heard_from_a_pool().is_some() {
                // Its disk has none of them, so its hook is handed none, as ever.
                return none(false);
            }
            let (id, place) = where_it_is(held, asker);
            let of_place = place.as_ref().map(For::Place);
            // What the hook takes for its place is no reason to hand it anything: only that some wait there
            // is said, and only where the chat is not there.
            let its_own = of_place.and_then(folder_of);
            let kept_elsewhere = *of_its_place
                && taken_to_be_at.as_ref().is_some_and(|folder| {
                    its_own.as_ref() != Some(folder) && is_kept_for_a_place(held.root(), folder)
                });
            let whose = if *of_its_place {
                of_place
            } else {
                Some(For::Chat(asker))
            };
            let Some(whose) = whose else {
                return none(kept_elsewhere);
            };
            // Of its place's, what waited as it began. None until it is listed as open, as nothing says
            // before whether it was resumed: its next turn asks again.
            let began = began_here_at(held, asker);
            let is_its = |name: &str| {
                !*of_its_place
                    || began.is_some_and(|began| purlis_core::handback::left_by(name, began))
            };
            let (mut waiting, whose) = waiting_in_one_answer(held.root(), whose, is_its);
            waiting.kept_elsewhere = kept_elsewhere;
            // Before their words leave, and of the very words that do.
            is_judged_by(held, asker, id.as_deref(), &whose, *of_its_place);
            task(Answered::WaitingReports { waiting })
        }
        // The messages waiting for this chat, and no other's (#9718): read, and kept until it
        // says it has them. What a chat on a pool's runner cannot read on its own disk.
        What::Messages => {
            if crate::hooks::heard_from_a_pool().is_some() {
                ledger(held).talk.asked_for_messages(asker);
            }
            task(Answered::Messages {
                waiting: dispatchtalk::waiting_in_one_answer(held.root(), asker),
            })
        }
        // The messages waiting for this chat that its turn read, and no other chat's.
        What::TookMessages { names } => {
            let taken = purlis_core::dispatchtalk::took(held.root(), asker, names);
            // A question among them has been seen by its asking chat: its time starts (#4556).
            {
                let mut ledger = ledger(held);
                ledger.talk.handed(&taken, now_secs(SystemTime::now()));
                ledger.talk.has_messages(asker, &taken);
                ledger.handed_messages(asker, || {
                    purlis_core::dispatchtalk::waiting(held.root(), asker).is_empty()
                });
            }
            written_trail(held);
            task(Answered::TookMessages { taken })
        }
    }
}

/// The lasting id of chat `chat` and the place it is at, as this app recorded both at its start: no place
/// for one that was started outside the project. Its harness may ask before the chat is listed as open.
fn where_it_is(held: &Held, chat: u32) -> (Option<String>, Option<purlis_core::active::Place>) {
    use purlis_core::active::{Place, inside_plane, workspace_of_tree};
    let chats = held.chats();
    let Some(at) = chats.chat_at_or_starting(chat) else {
        return (None, None);
    };
    let place = at.cwd.and_then(|cwd| {
        let workspace = chats
            .workspace_of(chat)
            .unwrap_or_else(|| workspace_of_tree(held.root(), &cwd));
        match workspace {
            Some(workspace) => Some(Place::Workspace(workspace)),
            None => inside_plane(held.root(), &cwd).then_some(Place::PlaneRoot),
        }
    });
    (at.id, place)
}

/// Chat `chat`, of id `id`, is about to be handed reports that hold the words of `whose`, kept for its
/// place where `is_for_any`. What waits for a chat alone was noted as it was left, so one of those that
/// the app wrote with no name in it changes nothing.
fn is_judged_by(
    held: &Held,
    chat: u32,
    id: Option<&str>,
    whose: &[purlis_core::handback::Whose],
    is_for_any: bool,
) {
    for whose in whose {
        if is_for_any || *whose != purlis_core::handback::Whose::NotNamed {
            held.chats().is_handed_a_kept_report(whose, chat, id);
        }
    }
}

/// When chat `chat` began here: none for a chat that was resumed, or that another run of this app
/// started.
fn began_here_at(held: &Held, chat: u32) -> Option<SystemTime> {
    if !held.chats().began_its_conversation_here(chat) {
        return None;
    }
    held.chats().clock_as_it_started_here(chat)
}

/// Of the reports named `names`, kept for the place of chat `chat`, those that waited there as it
/// [began here](began_here_at).
fn waited_as_it_began(held: &Held, chat: u32, names: &[String]) -> Option<Vec<String>> {
    let began = began_here_at(held, chat)?;
    let waited = names
        .iter()
        .filter(|name| purlis_core::handback::left_by(name, began));
    Some(waited.cloned().collect())
}

/// The name the person sees chat `chat` under, as a message says it is from.
fn shown(held: &Held, chat: u32) -> Result<String, String> {
    held.chats()
        .shown_name(chat)
        .map(|name| dispatchtalk::sender_of(&name))
        .ok_or_else(|| format!("chat {chat} is not one this app has open"))
}

/// **Who a message chat `chat` sends is from**: [`shown`], and where the chat runs on a pool's
/// runner, that pool after it ([`dispatchtalk::from_a_pool`]), so the chat it reaches knows the
/// words came from a runner. The pool is the link the line came over, else the router's record
/// of the chat (`crate::runnerdispatches::heard_from_a_pool`): `chat` is always the chat whose
/// line is being heard.
fn shown_from(held: &Held, chat: u32) -> Result<String, String> {
    let name = shown(held, chat)?;
    Ok(
        match crate::runnerdispatches::heard_from_a_pool(held, chat) {
            Some(pool) => dispatchtalk::from_a_pool(&name, &pool),
            None => name,
        },
    )
}

fn kept(why: std::io::Error) -> String {
    format!("the message could not be kept ({why})")
}

/// **The limits in force between asking chat `asker` and its task `task`** (#1439): the
/// project's files as they stand now, for the workspace the asking chat works in and the two
/// personas, under this machine's policy. The one place a message's limit is read.
pub(crate) fn limits_between(
    held: &Held,
    asker: u32,
    task: u32,
) -> purlis_core::dispatchlimits::Limits {
    let open = held.chats().open_now();
    let of = |chat: u32| open.iter().find(|open| open.session == chat);
    purlis_core::dispatchlimits::of(
        held.root(),
        of(asker).and_then(|open| open.workspace.as_deref()),
        of(asker).and_then(|open| open.persona.as_deref()),
        of(task).and_then(|open| open.persona.as_deref()),
    )
}

/// **How many tasks each asking chat of one list of rows may have running at once** (#1491,
/// V100-26): `running-per-chat`, as in force for the workspace the chat works in and the
/// persona it runs as, by the limits function a dispatch is decided by
/// (`purlis_core::dispatchlimits::of`). What a chat's row says it is at: `6 of 6 tasks`.
///
/// Asked only for a chat that has a task open, and the files are read once for each place and
/// persona in the list: a sidebar with no task reads nothing.
pub(crate) struct RunningLimits<'a> {
    held: &'a Held,
    /// The chats that have a task open.
    askers: std::collections::BTreeSet<u32>,
    read: std::collections::HashMap<(Option<String>, Option<String>), u32>,
}

impl<'a> RunningLimits<'a> {
    pub(crate) fn of(held: &'a Held, open: &[crate::chats::Open]) -> Self {
        Self {
            held,
            askers: open
                .iter()
                .filter_map(|one| one.from.as_ref())
                .filter(|from| from.mode == Mode::Task)
                .map(|from| from.chat)
                .collect(),
            read: std::collections::HashMap::new(),
        }
    }

    /// How many tasks `chat` has running against that limit, where it has a task open: the
    /// count a dispatch from it is decided over (`dispatchdecision::lineage_of`), a chat
    /// still starting included, so `6 of 6 tasks` is said exactly when a seventh is refused.
    pub(crate) fn running(&self, chat: &crate::chats::Open) -> Option<u32> {
        use purlis_core::dispatchdecision::{lineage_of, pair_of};
        if !self.askers.contains(&chat.session) {
            return None;
        }
        let held = self.held;
        let default = purlis_core::start::persona_for_a_new_chat(held.root());
        let session = chat.session;
        let at_work = at_work(held);
        Some(held.chats().deciding_over(|open, starting| {
            let pair = open
                .iter()
                .find(|(number, _)| *number == session)
                .map(|(_, chat)| pair_of(chat, None, default.as_deref()))
                .unwrap_or_default();
            lineage_of(
                session,
                open,
                default.as_deref(),
                &|n| starting(n) || at_work(n),
                &pair,
            )
            .running
        }))
    }

    /// The limit in force for `chat`, where it has a task open.
    pub(crate) fn of_chat(&mut self, chat: &crate::chats::Open) -> Option<u32> {
        if !self.askers.contains(&chat.session) {
            return None;
        }
        let held = self.held;
        let key = (chat.workspace.clone(), chat.persona.clone());
        Some(
            *self
                .read
                .entry(key)
                .or_insert_with_key(|(workspace, persona)| {
                    purlis_core::dispatchlimits::of(
                        held.root(),
                        workspace.as_deref(),
                        persona.as_deref(),
                        None,
                    )
                    .running
                }),
        )
    }
}

/// **Chat `chat`'s key in the record of messages** (#3902, #3904): its id, which it keeps across
/// a restart of the app. A chat with none is keyed for this run of the app alone, never by its
/// number alone: a later run reuses numbers, and an acknowledgement must never match an
/// instruction another chat was sent under the same number.
pub(crate) fn key(held: &Held, chat: u32) -> String {
    static RUN: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    crate::dispatches::chat_ref(held, chat)
        .and_then(|chat| chat.id)
        .unwrap_or_else(|| {
            let run = RUN.get_or_init(|| {
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |since| since.as_nanos())
            });
            format!("run-{run}-chat-{chat}")
        })
}

/// The ledger, with its record of messages read from where it is kept beside the queues
/// ([`purlis_core::dispatchqueue::records_for`]) the first time it is needed.
fn ledger(held: &Held) -> MutexGuard<'_, Ledger> {
    let mut ledger = held.tasks().ledger();
    if let Some(socket) = held.hooks().socket() {
        ledger
            .talk
            .keep_at(&purlis_core::dispatchqueue::records_for(socket));
    }
    ledger
}

/// Keeps the record of a message chat `sender` sent: of `kind`, instruction `instruction`, and
/// for each chat it was for, what became of it there.
fn kept_record(
    held: &Held,
    sender: u32,
    kind: Kind,
    instruction: Option<u32>,
    to: Vec<(u32, String, dispatchtalk::Delivered)>,
) {
    let to_all = to.len() > 1;
    let to = to
        .into_iter()
        .map(|(chat, name, state)| (chat, name, state, None))
        .collect();
    record_with(held, sender, kind, instruction, to_all, to);
}

/// The name of `file`, which a message waits in.
fn name_of(file: &std::path::Path) -> String {
    file.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A chat a message was for, its name, what became of the message there, and the file it waits in
/// for that chat's next turn: none where nothing waits, or a command of the chat's waited for it
/// as it was left, so its text goes in the app's reply to that command (#9718).
type SentOne = (u32, String, dispatchtalk::Delivered, Option<String>);

/// [`kept_record`], answering what it kept.
fn record_with(
    held: &Held,
    sender: u32,
    kind: Kind,
    instruction: Option<u32>,
    to_all: bool,
    to: Vec<SentOne>,
) -> Vec<dispatchtalk::Delivery> {
    let to: Vec<dispatchtalk::Delivery> = to
        .into_iter()
        .map(|(chat, name, state, waits_in)| {
            let not_handed = waits_in.as_ref().and_then(|_| why_not_handed(held, chat));
            dispatchtalk::Delivery {
                chat,
                key: if chat == 0 {
                    String::new()
                } else {
                    key(held, chat)
                },
                name,
                waits_in: waits_in.filter(|_| not_handed.is_some()),
                waits_for: None,
                not_handed,
                state,
            }
        })
        .collect();
    let recorded = to.clone();
    let sender = key(held, sender);
    ledger(held).talk.record(
        &sender,
        dispatchtalk::Record {
            id: None,
            kind,
            instruction,
            to_all,
            to,
            queued: false,
        },
    );
    recorded
}

/// A follow-up from chat `asker` to task `to`: refused unless `asker` dispatched it and it is
/// still working and not being cancelled, then left for its next turn. Checked, left and recorded
/// under one hold of `deciding`, which its request's end is taken under too (#11059): that end
/// finds all of it or none.
fn tell(
    held: &Held,
    asker: u32,
    to: u32,
    said: &str,
    deciding: &crate::handoff::Deciding<'_>,
) -> Result<Answer, String> {
    let Told {
        name,
        number,
        file,
        sleeps,
    } = tell_numbered(held, asker, to, said, None, deciding)?;
    // A hibernated task the tell could not wake: the parent is told why, not left to wait on
    // a task that sends nothing (SC-4j, #7639).
    let not_woken = held
        .hibernated()
        .of(to)
        .and_then(|_| held.hibernated().why_not_woken(to));
    let sent = record_with(
        held,
        asker,
        Kind::FollowUp,
        number,
        false,
        vec![(to, name.clone(), left(sleeps), Some(file))],
    );
    if sleeps {
        // Whether there is room is asked once no lock of this delivery is held ([`room_said`]).
        return Ok(task(Answered::WaitsForRoom {
            of: to,
            name,
            instruction: number,
            why: String::new(),
        }));
    }
    Ok(task(Answered::Sent {
        kind: Kind::FollowUp,
        to: name,
        instruction: number,
        not_woken,
        not_handed: sent.into_iter().find_map(|to| to.not_handed),
    }))
}

/// **Why purlis cannot say chat `to` will be handed the text of a follow-up left for it**, or
/// of an answer no command of its waits for (#9718), or `None` where it can. A message waits on
/// this machine: a chat here reads it off disk, and one on a pool's runner asks for it over its
/// link as its turn begins. So one whose link is down is told nothing yet, and one whose hook
/// never asked may be of a purlis too old to.
fn why_not_handed(held: &Held, to: u32) -> Option<String> {
    let pool = held.chats().pool_of(to)?;
    let down = held.chats().sessions().reconnecting().contains(&to);
    if ledger(held).talk.asks_for_messages(to) {
        return down.then(|| {
            format!(
                "the link to pool {pool}'s runner, where it runs, is down. It is handed the \
                 message at its next turn once the link is back"
            )
        });
    }
    let link = if down { ", whose link is down" } else { "" };
    Some(format!(
        "it runs on pool {pool}'s runner{link}, and has not asked this app for its messages \
         since it or the app last started. Where that runner's purlis is too old to ask, it is \
         told that a message came and never its text, for as long as it runs there. An answer \
         sent while it waits on a question of its own does reach it with its text"
    ))
}

/// The tasks of chat `asker` a `tell --all` is for: listed under it, not finished, and not one
/// the person started from its tab.
fn live_tasks(held: &Held, asker: u32) -> Vec<(u32, String)> {
    list(held, asker)
        .0
        .into_iter()
        .filter(|row| !row.finished && !row.by_person && row.chat != 0)
        .map(|row| (row.chat, row.name))
        .collect()
}

/// **How many tasks chat `asker` asked for still work on this machine**: listed under it and
/// not finished, whoever started them, and on no pool's runner. A move of the chat to a runner
/// waits for none to be left (`crate::chatmoves`).
pub(crate) fn tasks_working_here(held: &Held, asker: u32) -> usize {
    list(held, asker)
        .0
        .into_iter()
        .filter(|row| !row.finished && row.chat != 0)
        .filter(|row| held.chats().pool_of(row.chat).is_none())
        .count()
}

/// **One follow-up from chat `asker` to every task of its that is still working** (#3904):
/// one instruction, numbered once, delivered to each as [`tell`] delivers it. A task it cannot
/// reach (finished, being cancelled, at the pair's limit) is said with why, beside those it
/// reached. Refused only where it reached none. Under one hold of `deciding`, as [`tell`] is.
fn tell_all(
    held: &Held,
    asker: u32,
    said: &str,
    deciding: &crate::handoff::Deciding<'_>,
) -> Result<Answer, String> {
    let text = dispatchtalk::text(said)?;
    let tasks = live_tasks(held, asker);
    if tasks.is_empty() {
        return Err(NO_LIVE_TASKS.to_owned());
    }
    let asker_key = key(held, asker);
    let number = ledger(held).talk.instruction(&asker_key);
    let to: Vec<SentOne> = tasks
        .into_iter()
        .map(
            |(chat, name)| match tell_numbered(held, asker, chat, &text, Some(number), deciding) {
                Ok(told) => (chat, name, left(told.sleeps), Some(told.file)),
                Err(why) => (
                    chat,
                    name,
                    dispatchtalk::Delivered::Undeliverable { why },
                    None,
                ),
            },
        )
        .collect();
    if to
        .iter()
        .all(|(_, _, state, _)| matches!(state, dispatchtalk::Delivered::Undeliverable { .. }))
    {
        let why: Vec<String> = to.iter().map(|(_, _, state, _)| state.say()).collect();
        return Err(format!(
            "no task of this chat's could be sent it. Nothing was sent: {}",
            why.join("; ")
        ));
    }
    Ok(task(Answered::SentAll {
        instruction: number,
        to: record_with(held, asker, Kind::FollowUp, Some(number), true, to),
    }))
}

/// What `tell --all` is told where the chat has no task still working.
const NO_LIVE_TASKS: &str = "this chat has no task still working to tell: `purlis dispatch \
    list` shows its tasks. Nothing was sent.";

/// A progress note from task `sender` to its asking chat, acknowledging instruction `ack` of
/// that chat's where it names one (#3904). With an acknowledgement, the note may be empty: the
/// acknowledgement is recorded, and nothing more is sent. With `waiting`, the task declares
/// what it waits on and for how long (#9559): once the note is taken, no quiet note is made of
/// it before then ([`crate::silence::declared`]). Without, a wait it declared before is over
/// ([`crate::silence::wait_ended`]).
fn note(
    held: &Held,
    sender: u32,
    said: &str,
    ack: Option<u32>,
    waiting: Option<&purlis_core::silence::Waiting>,
) -> Result<Answer, String> {
    let waiting = waiting
        .cloned()
        .map(purlis_core::silence::Waiting::sound)
        .transpose()?;
    let answer = noted_or_acknowledged(held, sender, said, ack)?;
    match waiting {
        Some(waiting) => crate::silence::declared(held, sender, &waiting),
        None => crate::silence::wait_ended(held, sender),
    }
    Ok(answer)
}

/// [`note`], but for the wait it declares.
fn noted_or_acknowledged(
    held: &Held,
    sender: u32,
    said: &str,
    ack: Option<u32>,
) -> Result<Answer, String> {
    let Some(number) = ack else {
        return send_up(held, sender, Kind::Note, said);
    };
    let record = held.chats().handed_from(sender);
    let from = dispatchtalk::up(record.as_ref())?.clone();
    let (asker, task_key) = (key(held, from.chat), key(held, sender));
    ledger(held).talk.acknowledge(&asker, &task_key, number)?;
    held.tasks().changed();
    if said.trim().is_empty() {
        return Ok(task(Answered::Acknowledged {
            instruction: number,
            to: held
                .chats()
                .shown_name(from.chat)
                .unwrap_or_else(|| from.name.clone()),
        }));
    }
    send_up(held, sender, Kind::Note, said)
}

/// **The lock one drain of chat `chat`'s queue holds** (#3902): one drain of a chat at a time,
/// so no message is delivered twice; drains of different chats run side by side.
///
/// **Lock order**: a drain's lock is taken before the ledger's and never while the ledger is
/// held, and a drain never takes another chat's drain lock (nothing a delivery runs drains).
/// `Chats::deciding()` is taken before it (#11059): a close holds that as it drains, and a tell is
/// delivered under it.
fn draining(chat: u32) -> Arc<Mutex<()>> {
    static DRAINS: Mutex<std::collections::BTreeMap<u32, Arc<Mutex<()>>>> =
        Mutex::new(std::collections::BTreeMap::new());
    let mut drains = DRAINS.lock().unwrap_or_else(PoisonError::into_inner);
    // A drain lock nobody holds is let go of, so the map holds only those in use.
    drains.retain(|_, lock| Arc::strong_count(lock) > 1);
    Arc::clone(drains.entry(chat).or_default())
}

/// How a drain treats what a limit holds back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Drain {
    /// It waits, with everything after it, for the next drain.
    Waits,
    /// The sender is closing: nothing is held back, and what cannot be delivered is reported
    /// where the person reads it.
    Closing,
}

/// **Delivers what chat `sender` queued while the app did not answer** (#3902,
/// [`purlis_core::dispatchqueue`]), oldest first, each once: removed as it is delivered or found
/// undeliverable ([`draining`]).
///
/// A message a limit holds back stays, with every one after it, for the next drain: order is
/// kept. One that cannot be delivered (its task has finished, it is not the sender's task, it
/// does not check) is removed and recorded undeliverable, with why, for `purlis dispatch list`;
/// but for `fresh`, the one the asking command has just queued, whose answer is its own, as a
/// live send's is.
///
/// Answers `fresh`'s fate where this drain found it: `None` where it did not (another drain
/// took it first), for [`what_became_of`] to answer.
fn deliver_queued(held: &Held, sender: u32, fresh: Option<&str>) -> Option<Answer> {
    let socket = queue_of(held, sender)?;
    waking_after(held, || {
        let deciding = held.chats().deciding();
        drain_locked(held, &socket, sender, fresh, Drain::Waits, &deciding)
    })
}

/// Where chat `sender`'s queue is, where it holds anything: no lock is taken for one that does not.
fn queue_of(held: &Held, sender: u32) -> Option<std::path::PathBuf> {
    let socket = held.hooks().socket()?;
    purlis_core::dispatchqueue::holds(socket, sender).then(|| socket.to_path_buf())
}

/// **`deliver`, with the chats it wakes woken once it returns** (the rule at the top of this
/// module): what a drain, or a carried message, delivers under chat `sender`'s drain lock.
fn waking_after<T>(held: &Held, deliver: impl FnOnce() -> T) -> T {
    // **Nothing is typed into a pane while the drain lock is held** (the rule at the top of this
    // module): the chats each delivery wakes are collected, and woken once it is let go. A
    // closing chat's drain collects them already, for after the close's hold ([`sender_ending`]).
    let collects = WAKES.with(|wakes| {
        let mut wakes = wakes.borrow_mut();
        let outer = wakes.is_none();
        if outer {
            *wakes = Some(Vec::new());
        }
        outer
    });
    let answered = deliver();
    if collects {
        let wakes = WAKES
            .with(|wakes| wakes.borrow_mut().take())
            .unwrap_or_default();
        for wake in wakes {
            wake_now(held, wake);
        }
    }
    answered
}

/// Drains chat `sender`'s queue under its drain lock ([`draining`]), which is let go as it returns.
fn drain_locked(
    held: &Held,
    socket: &std::path::Path,
    sender: u32,
    fresh: Option<&str>,
    how: Drain,
    deciding: &crate::handoff::Deciding<'_>,
) -> Option<Answer> {
    use purlis_core::dispatchqueue::{self, Found};
    let socket = socket.to_path_buf();
    let lock = draining(sender);
    let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let sender_key = key(held, sender);
    let mut answered = None;
    for found in dispatchqueue::waiting(&socket, sender) {
        let message = match found {
            Found::Message(message) => message,
            // A copy of one delivered before: the floor was raised before it was, so an app
            // that stopped between the two leaves it behind. It is not delivered again.
            Found::Delivered(path) => {
                dispatchqueue::drop_unchecked(&path);
                continue;
            }
            Found::Unchecked(path) => {
                tracing::warn!(
                    "purlis: a message in chat {sender}'s queue does not check, so it is removed \
                     and not delivered ({})",
                    path.display()
                );
                dispatchqueue::drop_unchecked(&path);
                kept_record(
                    held,
                    sender,
                    Kind::FollowUp,
                    None,
                    vec![(
                        0,
                        "a message in this chat's queue".to_owned(),
                        dispatchtalk::Delivered::Undeliverable {
                            why: DID_NOT_CHECK.to_owned(),
                        },
                    )],
                );
                held.tasks().changed();
                continue;
            }
        };
        let is_fresh = fresh == Some(message.id.as_str());
        if how == Drain::Waits
            && let Some(limit) = held_back(held, sender, &message.what)
        {
            if !is_fresh {
                // It waits, and so does every message after it.
                break;
            }
            dispatchqueue::delivered(&socket, sender, &message);
            answered = Some(no(limit));
            break;
        }
        let before = ledger(held).talk.recorded(&sender_key);
        // **At most once**: the floor is raised and the file removed before the message is
        // delivered, so an app that stops in between never delivers it a second time.
        dispatchqueue::delivered(&socket, sender, &message);
        let outcome = delivered_now(held, sender, &message.what, deciding);
        match outcome {
            Ok(answer) => {
                let mut ledger = ledger(held);
                // Only where this delivery kept a record: an acknowledgement alone keeps none.
                if ledger.talk.recorded(&sender_key) > before {
                    ledger.talk.mark_last_queued(&sender_key, &message.id);
                }
                drop(ledger);
                if is_fresh {
                    answered = Some(answer);
                }
            }
            Err(why) if is_fresh => answered = Some(no(why)),
            Err(why) if how == Drain::Closing => not_delivered(held, sender, &message, why),
            Err(why) => undeliverable(held, sender, &message.id, &message.what, why),
        }
    }
    answered
}

/// What a message that did not check is said to be, in its sender's list.
const DID_NOT_CHECK: &str = "it did not check under a key the app issued this chat: it was \
    changed, written by something else, or is a copy of one already delivered, so it was \
    removed";

/// The ask a queued message is, made now.
fn delivered_now(
    held: &Held,
    sender: u32,
    what: &purlis_core::dispatchqueue::Queued,
    deciding: &crate::handoff::Deciding<'_>,
) -> Result<Answer, String> {
    use purlis_core::dispatchqueue::Queued;
    match what {
        Queued::Tell { to, text } => tell(held, sender, *to, text, deciding),
        Queued::TellAll { text } => tell_all(held, sender, text, deciding),
        Queued::Note { text, ack, waiting } => note(
            held,
            sender,
            text.as_deref().unwrap_or_default(),
            *ack,
            waiting.as_ref(),
        ),
        Queued::Question { text } => send_up(held, sender, Kind::Question, text),
        Queued::Answer { to, text } => answer_it(held, sender, *to, text),
    }
}

/// **Delivers message `id`, which chat `sender` queued on a pool's runner** (#4804), carried by
/// that runner's host, which reads the queue there and removes the message once this answers.
///
/// Delivered as a drain here delivers one, under the same drain lock, **once by its id**: one
/// this app holds a record of was delivered already, its answer lost with the link, and is
/// answered with what became of it, not delivered again. One a limit holds back is answered
/// still queued, and stays on the runner, with every one after it. One that cannot be
/// delivered is recorded undeliverable, for `purlis dispatch list`, and refused with why.
fn carried(
    held: &Held,
    sender: u32,
    id: &str,
    message: &purlis_core::dispatchqueue::Queued,
) -> Answer {
    waking_after(held, || {
        let deciding = held.chats().deciding();
        let lock = draining(sender);
        let _one = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let sender_key = key(held, sender);
        let delivered_before = ledger(held)
            .talk
            .records(&sender_key)
            .iter()
            .any(|record| record.id.as_deref() == Some(id));
        if delivered_before {
            return what_became_of(held, sender, id);
        }
        if held_back(held, sender, message).is_some() {
            return task(Answered::Queued {
                id: id.to_owned(),
                delivered: false,
            });
        }
        let before = ledger(held).talk.recorded(&sender_key);
        match delivered_now(held, sender, message, &deciding) {
            Ok(answer) => {
                let mut ledger = ledger(held);
                // Only where this delivery kept a record: an acknowledgement alone keeps none.
                if ledger.talk.recorded(&sender_key) > before {
                    ledger.talk.mark_last_queued(&sender_key, id);
                }
                answer
            }
            Err(why) => {
                undeliverable(held, sender, id, message, why.clone());
                no(why)
            }
        }
    })
}

/// **What became of queued message `id` of chat `sender`'s**, where no drain of this ask found
/// it (#3902): still queued, delivered, or undeliverable with why, by the queue and the record.
fn what_became_of(held: &Held, sender: u32, id: &str) -> Answer {
    use purlis_core::dispatchqueue::{self, Found};
    let waits = held.hooks().socket().is_some_and(|socket| {
        dispatchqueue::waiting(socket, sender)
            .iter()
            .any(|found| matches!(found, Found::Message(message) if message.id == id))
    });
    if waits {
        return task(Answered::Queued {
            id: id.to_owned(),
            delivered: false,
        });
    }
    let sender_key = key(held, sender);
    let records = ledger(held).talk.records(&sender_key);
    let Some(record) = records
        .into_iter()
        .rev()
        .find(|record| record.id.as_deref() == Some(id))
    else {
        return no(format!(
            "the app holds no record of the message this chat queued as {id}: `purlis \
             dispatch list` shows where this chat's messages stand"
        ));
    };
    match record.to.iter().find_map(|to| match &to.state {
        dispatchtalk::Delivered::Undeliverable { why } => Some(why.clone()),
        _ => None,
    }) {
        Some(why) if record.to.len() == 1 => no(why),
        _ => task(Answered::Queued {
            id: id.to_owned(),
            delivered: true,
        }),
    }
}

/// **What a `Deliver` from a chat on a pool's runner is told** (#4560): only a runner's host
/// from before #4804 hands one on, as a host since carries each message itself
/// ([`What::Carried`]). The message stays on the runner's disk, where this app does not read
/// it: said plainly, so the chat does not wait on a message that never left.
fn queued_on_an_older_runner(held: &Held, sender: u32) -> Option<Answer> {
    let pool = crate::hooks::heard_from_a_pool().or_else(|| held.chats().pool_of(sender))?;
    Some(no(format!(
        "nothing was sent: this chat runs on pool {pool}'s runner, whose purlis is too old to \
         carry a message queued there to the app. Do not wait for an answer to it; carry on with \
         what you can, and put what you would have sent in your report"
    )))
}

/// The kind of a queued message, and the chat it names, where it names one.
fn queued_to(what: &purlis_core::dispatchqueue::Queued) -> (Kind, Option<u32>) {
    use purlis_core::dispatchqueue::For;
    let to = match what.to() {
        For::Task(to) => Some(to),
        For::Tasks | For::Asker => None,
    };
    (what.kind(), to)
}

/// A queued message the app could not deliver, recorded for its sender's list (#3902).
fn undeliverable(
    held: &Held,
    sender: u32,
    id: &str,
    what: &purlis_core::dispatchqueue::Queued,
    why: String,
) {
    let (kind, to) = queued_to(what);
    let name = to
        .and_then(|to| held.chats().shown_name(to))
        .or_else(|| {
            held.chats()
                .handed_from(sender)
                .map(|from| from.name.clone())
        })
        .unwrap_or_else(|| "its asking chat".to_owned());
    let sender_key = key(held, sender);
    record_with(
        held,
        sender,
        kind,
        None,
        matches!(what, purlis_core::dispatchqueue::Queued::TellAll { .. }),
        vec![(
            to.unwrap_or(0),
            name,
            dispatchtalk::Delivered::Undeliverable { why },
            None,
        )],
    );
    ledger(held).talk.mark_last_queued(&sender_key, id);
    held.tasks().changed();
}

/// **A message chat `sender` queued and closed before it could be delivered** (#3902): kept on
/// the dispatch record of the task it is between, with why, where the person reads it in the
/// Dispatches tab. A message between no task and its asking chat is said in the log.
fn not_delivered(
    held: &Held,
    sender: u32,
    message: &purlis_core::dispatchqueue::Waiting,
    why: String,
) {
    let (kind, to) = queued_to(&message.what);
    let text = message.what.text().map_or_else(
        || {
            message
                .what
                .acknowledges()
                .map(|n| format!("(acknowledges instruction {n})"))
                .unwrap_or_default()
        },
        str::to_owned,
    );
    // The task the message is between: the one it names, or the sender itself going up.
    let task = to.or_else(|| {
        matches!(kind, Kind::Note | Kind::Question)
            .then_some(sender)
            .filter(|_| held.chats().handed_from(sender).is_some())
    });
    match task {
        Some(task) => crate::dispatches::not_delivered(held, task, kind, &text, &why),
        None => tracing::warn!(
            "purlis: chat {sender} closed with a {} queued that could not be delivered ({why})",
            kind.word()
        ),
    }
}

/// **The limit's refusal, where a pair a queued message is between has reached it now**
/// (#3902): the message waits for the next drain rather than being dropped. A `tell --all`
/// waits while any of the sender's live tasks' pairs is at its limit.
fn held_back(
    held: &Held,
    sender: u32,
    what: &purlis_core::dispatchqueue::Queued,
) -> Option<String> {
    use purlis_core::dispatchqueue::Queued;
    let pairs: Vec<(u32, u32)> = match what {
        Queued::Tell { to, .. } | Queued::Answer { to, .. } => vec![(sender, *to)],
        Queued::Note { text, .. } if text.as_deref().is_none_or(|t| t.trim().is_empty()) => {
            return None;
        }
        Queued::Note { .. } | Queued::Question { .. } => {
            vec![(held.chats().handed_from(sender)?.chat, sender)]
        }
        Queued::TellAll { .. } => live_tasks(held, sender)
            .into_iter()
            .map(|(task, _)| (sender, task))
            .collect(),
    };
    pairs.into_iter().find_map(|(asker, task)| {
        let limits = limits_between(held, asker, task);
        let sent = held
            .tasks()
            .ledger()
            .talk
            .in_the_last_minute(asker, task, Instant::now());
        dispatchtalk::may_send(&limits, sent).err()
    })
}

/// What chat `sender` sent lately, and what it still has queued (#3902, #3904).
fn records(held: &Held, sender: u32) -> Vec<dispatchtalk::Record> {
    use purlis_core::dispatchqueue::{self, Found};
    // The chats are asked before the ledger is taken.
    let sender_key = key(held, sender);
    let mut records = ledger(held).talk.records(&sender_key);
    let Some(socket) = held.hooks().socket() else {
        return records;
    };
    for found in dispatchqueue::waiting(socket, sender) {
        let Found::Message(message) = found else {
            continue;
        };
        let (kind, to) = queued_to(&message.what);
        let to_all = matches!(
            message.what,
            purlis_core::dispatchqueue::Queued::TellAll { .. }
        );
        let to = if to_all { None } else { Some(to.unwrap_or(0)) };
        records.push(dispatchtalk::Record {
            id: Some(message.id.clone()),
            kind,
            instruction: None,
            to_all,
            to: to
                .map(|chat| dispatchtalk::Delivery {
                    not_handed: None,
                    waits_in: None,
                    waits_for: None,
                    chat,
                    key: String::new(),
                    name: if chat == 0 {
                        "its asking chat".to_owned()
                    } else {
                        held.chats()
                            .shown_name(chat)
                            .unwrap_or_else(|| format!("chat {chat}"))
                    },
                    state: dispatchtalk::Delivered::Queued,
                })
                .into_iter()
                .collect(),
            queued: true,
        });
    }
    records
}

/// **Delivers what every chat queued**, once the project's chats and their tasks are back
/// (#3902): what a chat queued while the app was away reaches its task with nobody acting.
///
/// **Off the launch path**: a thread of its own, started as the launch finishes, so nothing is
/// added to the time the window takes to come up; [`deliver_all_queued_now`] is the drain.
pub(crate) fn deliver_all_queued(held: &Held) {
    let Some(socket) = held.hooks().socket() else {
        return;
    };
    // Nothing queued and nothing left, nothing started: a look at two folders.
    if purlis_core::dispatchqueue::chats(socket).is_empty()
        && purlis_core::dispatchqueue::undelivered::to_place(socket).is_empty()
    {
        return;
    }
    let weak = held.weak();
    let spawned = std::thread::Builder::new()
        .name("purlis-queue-at-open".into())
        .spawn(move || {
            if let Some(held) = weak.upgrade() {
                deliver_all_queued_now(&held);
            }
        });
    if let Err(why) = spawned {
        tracing::warn!(
            "purlis: what chats queued while the app was away is delivered when each is next \
             heard from ({why})"
        );
    }
}

/// [`deliver_all_queued`], on this thread.
pub(crate) fn deliver_all_queued_now(held: &Held) {
    let Some(socket) = held.hooks().socket() else {
        return;
    };
    for chat in purlis_core::dispatchqueue::chats(socket) {
        if held.chats().shown_name(chat).is_some() {
            deliver_queued(held, chat, None);
        }
    }
    place_undelivered(held);
}

/// **What chats that did not come back left queued is recorded where the person reads it**
/// (#3958, [`purlis_core::dispatchqueue::undelivered`]): the spool set it aside as it cleared
/// their queues, when the project opened without them.
///
/// Each message is kept, marked not delivered, on the running dispatch record it was between
/// ([`kept_on_its_dispatch`]). What finds no running record is kept as one notice in the Inbox
/// a sender, naming it and how many
/// ([`purlis_core::dispatchqueue::undelivered::keep_as_notice`]), so nothing is cleared with no
/// record the person can see. A message is placed once: a report an app that stopped left
/// behind places nothing a record or a notice holds already, by id.
pub(crate) fn place_undelivered(held: &Held) {
    use purlis_core::dispatchqueue::undelivered::{self, Message};
    let Some(socket) = held.hooks().socket().map(std::path::Path::to_path_buf) else {
        return;
    };
    let reports = undelivered::to_place(&socket);
    if reports.is_empty() {
        return;
    }
    let records = purlis_core::dispatchrecord::list(held.root());
    let mut seen = std::collections::HashSet::new();
    for (path, report) in reports {
        let unplaced: Vec<Message> = report
            .messages
            .iter()
            // One message in two reports is placed from the first.
            .filter(|message| seen.insert(message.id.clone()))
            .filter(|message| !kept_on_its_dispatch(held, &records, report.sender, message))
            .cloned()
            .collect();
        if unplaced.is_empty() {
            undelivered::placed(&path);
            continue;
        }
        // The sender's name as the newest record of it says it, where one does.
        let name = records
            .iter()
            .flat_map(|record| [&record.worker.chat, &record.asker.chat])
            .find(|chat| chat.chat == report.sender)
            .map(|chat| chat.name.clone());
        undelivered::keep_as_notice(&path, &report, unplaced, name);
    }
    held.tasks().changed();
}

/// **Keeps chat `sender`'s undelivered `message` on the running dispatch records it was
/// between** (#3958), found in `records` by the numbers the chats had when it was queued, and
/// started no later than it was: a follow-up or an answer on the record of the task it names
/// that its sender asked for, a note or a question on the sender's own record as a task, a
/// follow-up to every task on each running record its sender asked for. Whether any record
/// holds it now, kept by this look or by one before it.
fn kept_on_its_dispatch(
    held: &Held,
    records: &[purlis_core::dispatchrecord::Record],
    sender: u32,
    message: &purlis_core::dispatchqueue::undelivered::Message,
) -> bool {
    use purlis_core::dispatchqueue::For;
    let queued_at = jiff::Timestamp::from_second(message.at).ok();
    let between = |record: &&purlis_core::dispatchrecord::Record| {
        record.running()
            && str::parse::<jiff::Timestamp>(&record.started)
                .ok()
                .zip(queued_at)
                .is_some_and(|(started, queued)| started <= queued)
    };
    let on: Vec<&purlis_core::dispatchrecord::Record> = match message.what.to() {
        For::Task(to) => records
            .iter()
            .filter(between)
            .find(|record| record.worker.chat.chat == to && record.asker.chat.chat == sender)
            .into_iter()
            .collect(),
        For::Tasks => records
            .iter()
            .filter(between)
            .filter(|record| record.asker.chat.chat == sender)
            .collect(),
        For::Asker => records
            .iter()
            .filter(between)
            .find(|record| record.worker.chat.chat == sender)
            .into_iter()
            .collect(),
    };
    let mut kept = false;
    for record in on {
        kept |= crate::dispatches::undelivered_on(held, record, message);
    }
    kept
}

/// **Chat `chat` is closing** (#3902): what it still has queued is delivered now, held back by
/// no limit, and what cannot be is kept on the dispatch record it is about, where the person
/// reads it ([`not_delivered`]). The spool clears its folder as the chat ends. Then the records
/// of what it sent go with it.
///
/// **Nothing is typed into a pane here**: a close runs under `Chats::deciding()`. Each chat a
/// delivery would wake ([`woken`]) is woken by a thread of its own once that hold is let go.
pub(crate) fn sender_ending(held: &Held, chat: u32, deciding: &crate::handoff::Deciding<'_>) {
    WAKES.with(|wakes| *wakes.borrow_mut() = Some(Vec::new()));
    if let Some(socket) = queue_of(held, chat) {
        drain_locked(held, &socket, chat, None, Drain::Closing, deciding);
    }
    let wakes = WAKES
        .with(|wakes| wakes.borrow_mut().take())
        .unwrap_or_default();
    let key = key(held, chat);
    ledger(held).talk.forget_records(&key);
    if wakes.is_empty() {
        return;
    }
    let weak = held.weak();
    let spawned = std::thread::Builder::new()
        .name("purlis-queue-wake".into())
        .spawn(move || {
            let Some(held) = weak.upgrade() else { return };
            // Once the close that drained them has let go of the hold.
            drop(held.chats().deciding());
            for wake in wakes {
                wake_now(&held, wake);
            }
        });
    if let Err(why) = spawned {
        tracing::warn!(
            "purlis: the chats a closing chat's messages were left for are not woken ({why}); \
             each reads them on its next turn"
        );
    }
}

/// **Runs `run` with every chat it would wake collected, and wakes them on a thread of their
/// own once it has returned** (#5772): what a dispatch ask and a report do, so neither the
/// asker's answer nor the reports after this one wait on typing into a pane. Within a
/// collection already under way (a drain inside an ask), the outer one wakes them.
fn woken_after<T>(held: &Held, run: impl FnOnce() -> T) -> T {
    let outer = WAKES.with(|wakes| {
        let mut wakes = wakes.borrow_mut();
        let outer = wakes.is_none();
        if outer {
            *wakes = Some(Vec::new());
        }
        outer
    });
    let ran = run();
    if outer {
        let wakes = WAKES
            .with(|wakes| wakes.borrow_mut().take())
            .unwrap_or_default();
        wake_later(held, wakes);
    }
    ran
}

/// [`woken_after`], for a test of what happens between a tell and the wake it leaves.
#[cfg(test)]
pub(crate) fn woken_after_in_a_test(held: &Held, run: impl FnOnce()) {
    woken_after(held, run);
}

/// Wakes `wakes` in order on a thread of its own. A thread that will not start wakes them
/// here: late is better than never, and a chat not woken reads them only on its next turn.
fn wake_later(held: &Held, wakes: Vec<Wake>) {
    if wakes.is_empty() {
        return;
    }
    let weak = held.weak();
    let (tx, rx) = std::sync::mpsc::channel::<Vec<Wake>>();
    let spawned = std::thread::Builder::new()
        .name("purlis-queue-wake".into())
        .spawn(move || {
            let Ok(wakes) = rx.recv() else { return };
            let Some(held) = weak.upgrade() else { return };
            for wake in wakes {
                wake_now(&held, wake);
            }
            #[cfg(test)]
            woke_later::done();
        });
    match spawned {
        Ok(_) => {
            #[cfg(test)]
            woke_later::started();
            let _ = tx.send(wakes);
        }
        Err(why) => {
            tracing::warn!("purlis: a thread to wake chats did not start ({why}); woken here");
            for wake in wakes {
                wake_now(held, wake);
            }
        }
    }
}

/// What a test waits on: every [`wake_later`] thread started on this process has woken its
/// chats. A test that reads what was typed after an ask calls [`woke_later::settled`] first.
#[cfg(test)]
pub(crate) mod woke_later {
    use std::sync::{Condvar, Mutex};

    static RUNNING: Mutex<usize> = Mutex::new(0);
    static SETTLED: Condvar = Condvar::new();

    pub(super) fn started() {
        *RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
    }

    pub(super) fn done() {
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *running = running.saturating_sub(1);
        SETTLED.notify_all();
    }

    /// Waits, up to ten seconds, until no wake thread is running.
    pub(crate) fn settled() {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *running > 0 {
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return;
            }
            running = SETTLED
                .wait_timeout(running, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

/// A chat a delivery wakes: typed the line, where it takes one now.
enum Wake {
    ToldOrSettled(u32),
    /// There may be room under the task limits for the tells that wait for it (#10646).
    Room,
    /// A parent's tell landed for it: a hibernated task is woken to read it (SC-4j, #7639).
    Tell(u32),
    /// Chat `by`'s tell landed for `task`, which was awake: one that waits on its request and has
    /// fallen asleep since is woken only where there is room (#10646).
    Told {
        task: u32,
        by: u32,
    },
    /// What its pane typed while it was hibernated is typed into its woken run (SC-4j, #7639).
    Typed(u32),
    /// A task waiting on its request may be at rest: it is hibernated (#10641).
    Rest(u32),
    /// Chats above tasks waiting on their requests ended, or a `launch` settled (#10649).
    Waits {
        launch: bool,
    },
    /// The person closed a task that waited on its request (#10649), or a limit of theirs did.
    WaitClosed(crate::waitends::Closing),
    /// The merge watch is told which requests tasks wait on now (#10650).
    Requests,
}

thread_local! {
    /// Where a drain on this thread collects the chats it would wake, so none is typed into
    /// under its drain lock ([`drain_locked`]) or a close's `Chats::deciding()` ([`sender_ending`]);
    /// `None` everywhere else.
    static WAKES: std::cell::RefCell<Option<Vec<Wake>>> = const { std::cell::RefCell::new(None) };
}

/// **`wake`, now, or once the drain or the close it is under has let go** ([`drain_locked`],
/// [`sender_ending`]): what every delivery wakes its reader by.
fn woken(held: &Held, wake: Wake) {
    let wake = WAKES.with(|wakes| match wakes.borrow_mut().as_mut() {
        Some(later) => {
            later.push(wake);
            None
        }
        None => Some(wake),
    });
    if let Some(wake) = wake {
        wake_now(held, wake);
    }
}

/// Wakes the chat `wake` names, now.
fn wake_now(held: &Held, wake: Wake) {
    match wake {
        Wake::ToldOrSettled(chat) => told_or_settled(held, chat),
        Wake::Tell(chat) => {
            told_or_woken(held, chat);
            wake_tried(held, chat);
        }
        Wake::Told { task, by } => {
            if told_awake(held, task) {
                room_later(held);
            } else if waiting_on_its_request(held, task).is_some() {
                asleep_since(held, task, by);
            } else {
                wake_now(held, Wake::Tell(task));
            }
        }
        Wake::Room => {
            let granted = {
                let deciding = held.chats().deciding();
                let_through(held, &deciding)
            };
            for task in granted {
                wake_now(held, Wake::Tell(task));
            }
        }
        Wake::Typed(chat) => held.deliver_held(chat),
        Wake::Rest(chat) => rests(held, chat),
        Wake::Waits { launch } => crate::waitends::look(held, launch),
        Wake::WaitClosed(closed) => crate::waitends::closed_by_the_person(held, &closed),
        Wake::Requests => crate::requestends::told_now(held),
    }
}

/// The tasks waiting on their requests are looked at, on a thread of its own, since a look reads
/// dispatch records and may end a program: nothing where none waits.
pub(crate) fn look_at_waits(held: &Held, launch: bool) {
    if held.chats().any_waits_on_its_request() {
        woken_later(held, Wake::Waits { launch });
    } else {
        held.tasks().take_ended();
    }
}

/// The person closed `waited`, a task that waited on its request, where it was one, or purlis did at
/// a limit of theirs: the chat above it is told, on a thread of its own.
pub(crate) fn waiting_task_closed(held: &Held, waited: Option<crate::waitends::Closing>) {
    if let Some(closed) = waited {
        woken_later(held, Wake::WaitClosed(closed));
    }
}

/// **A tell landed for chat `chat`** (SC-4j, #7639; ADR 0076 as amended 2026-11-25): a
/// hibernated task, or one being hibernated, is woken, and the tell follows it to its woken
/// run (`followed`), which is told it once it takes a line, after its wake line. One that is
/// not, or whose act of hibernation gave way, is told it now. A wake that is refused leaves
/// the tell waiting for the next one.
///
/// **A latch between the look and the line strands no tell**: one that was not hibernated as
/// this looked, but whose act of hibernation latched before [`tell_the_chat`] typed, is typed
/// nothing there, and is woken here as if it had been.
fn told_or_woken(held: &Held, chat: u32) {
    if told_awake(held, chat) {
        return;
    }
    if held.wake_on_its_own(chat).is_none() && held.hibernated().of(chat).is_none() {
        tell_the_chat(held, chat);
    }
}

/// Types chat `chat` its line where it is awake. False where it is hibernated, or being
/// hibernated, so that only a wake tells it.
fn told_awake(held: &Held, chat: u32) -> bool {
    if !hibernated_or_in_flight(held, chat) && tell_the_chat(held, chat) {
        return true;
    }
    // Not typed for another reason (a turn under way, a stop): told at its next line, as every
    // chat that is not hibernated is. Looked at again: its hibernation may have latched since.
    !hibernated_or_in_flight(held, chat)
}

/// Task `task`'s record of who dispatched it and the number of the request it waits on, where it
/// waits on one (#10636).
pub(crate) fn waiting_on_its_request(held: &Held, task: u32) -> Option<(HandedFrom, u64)> {
    let from = held.chats().handed_from(task)?;
    let request = from.report.request()?;
    (from.mode == Mode::Task).then_some((from, request))
}

/// **Task `task` may have come to rest while it waits on its request** (#10641): it is looked at
/// again on a thread of its own ([`rests`]), after whatever this wakes, since a hibernation waits
/// for its program to end and this is called as a hook is heard, a program ends and a chat
/// closes. Nothing for any other chat.
fn rest_later(held: &Held, task: u32) {
    if waiting_on_its_request(held, task).is_none()
        || hibernated_or_in_flight(held, task)
        || !seen(held, task).waiting
    {
        return;
    }
    woken_later(held, Wake::Rest(task));
}

/// `wake`, on a thread of its own, or with those this thread collects ([`WAKES`]).
fn woken_later(held: &Held, wake: Wake) {
    let wake = WAKES.with(|wakes| match wakes.borrow_mut().as_mut() {
        Some(later) => {
            later.push(wake);
            None
        }
        None => Some(wake),
    });
    if let Some(wake) = wake {
        wake_later(held, vec![wake]);
    }
}

// ---- room under the task limits for a task that wakes (#10646) --------------------------------

/// **Whether a chat works now, as the task limits count it** (#10646):
/// [`crate::handoff::still_working`], but a task waiting on its request does not while it
/// sleeps, and does once a tell was let through to wake it. Read before the chats are locked,
/// so it can be asked under [`crate::chats::Chats::deciding_over`].
pub(crate) fn at_work(held: &Held) -> impl Fn(u32) -> bool + '_ {
    let granted: Vec<u32> = held
        .tasks()
        .for_room()
        .iter()
        .filter(|one| one.granted)
        .map(|one| one.task)
        .collect();
    let asleep: Vec<u32> = held
        .hibernated()
        .now()
        .into_iter()
        .filter(|task| !granted.contains(task) && waiting_on_its_request(held, *task).is_some())
        .collect();
    move |chat| {
        granted.contains(&chat)
            || !asleep.contains(&chat) && crate::handoff::still_working(held, chat)
    }
}

/// How a follow-up stands as it is left: for a task that `sleeps`, queued until it is let
/// through.
fn left(sleeps: bool) -> dispatchtalk::Delivered {
    if sleeps {
        dispatchtalk::Delivered::Queued
    } else {
        dispatchtalk::Delivered::Delivered
    }
}

/// **Lets through every told task there is room to wake** (#10646), in the order they were told:
/// each counts as running from here, so its wake is on its way before the next is asked of. The
/// ones it answers are for whoever asked to wake, once it has let go of `_deciding`, which the
/// counts are held still under.
fn let_through(held: &Held, _deciding: &crate::handoff::Deciding<'_>) -> Vec<u32> {
    let waiting: Vec<ForRoom> = held
        .tasks()
        .for_room()
        .iter()
        .filter(|one| !one.granted)
        .cloned()
        .collect();
    if waiting.is_empty() {
        return Vec::new();
    }
    let default = purlis_core::start::persona_for_a_new_chat(held.root());
    let mut granted = Vec::new();
    for one in waiting {
        // Its request ended since it was told: it is not woken to end.
        if held.tasks().ledger().wait_is_over(one.task) {
            told_no_more(held, one.task);
            continue;
        }
        // One awake already counts as it is.
        let why = if hibernated_or_in_flight(held, one.task) {
            let at_work = at_work(held);
            held.chats()
                .deciding_over(|open, starting| {
                    purlis_core::dispatchdecision::no_room_to_wake(
                        held.root(),
                        one.task,
                        open,
                        default.as_deref(),
                        &|n| starting(n) || at_work(n),
                    )
                })
                .map(|reached| dispatched::no_room(&reached))
        } else {
            None
        };
        let lets = why.is_none();
        if let Some(kept) = held
            .tasks()
            .for_room()
            .iter_mut()
            .find(|kept| kept.task == one.task)
        {
            kept.granted = lets;
            if !lets {
                kept.why = why;
            }
        }
        if lets {
            granted.push(one.task);
            // One nobody was told waits is delivered as any tell is, its wake to follow.
            if one.why.is_none() {
                ledger(held)
                    .talk
                    .queued_became(&one.key, &dispatchtalk::Delivered::Delivered);
            }
        }
    }
    granted
}

/// **`answer`, once it is known whether there is room to wake the sleeping tasks it told**
/// (#10646): sent, queued with the limit that holds it, or refused where a task's request ended
/// since it was left (#11059). Asked here, after the sender's queue
/// has let go of its lock, since a close takes that lock under [`crate::chats::Chats::deciding`].
fn room_said(held: &Held, answer: Answer) -> Answer {
    let Answer::Task(answered) = answer else {
        return answer;
    };
    let asks = match &*answered {
        Answered::WaitsForRoom { .. } => true,
        Answered::SentAll { to, .. } => to
            .iter()
            .any(|to| to.state == dispatchtalk::Delivered::Queued),
        _ => false,
    };
    if !asks {
        return Answer::Task(answered);
    }
    #[cfg(test)]
    crate::planes::tests_pause::before_a_tell_is_let_through(held.root());
    let told: Vec<u32> = match &*answered {
        Answered::WaitsForRoom { of, .. } => vec![*of],
        Answered::SentAll { to, .. } => to.iter().map(|to| to.chat).collect(),
        _ => Vec::new(),
    };
    let (granted, over) = {
        let deciding = held.chats().deciding();
        let granted = let_through(held, &deciding);
        let ledger = held.tasks().ledger();
        let over: Vec<u32> = told
            .into_iter()
            .filter(|task| ledger.wait_is_over(*task))
            .collect();
        (granted, over)
    };
    for task in granted {
        woken(held, Wake::Tell(task));
    }
    let waits = |task: u32| held.tasks().waits_with(task);
    task(match *answered {
        Answered::WaitsForRoom { of, name, .. } if over.contains(&of) => {
            return no(ending_with_its_request(&name, of));
        }
        Answered::WaitsForRoom {
            of,
            name,
            instruction,
            ..
        } => match waits(of) {
            Some(why) => Answered::WaitsForRoom {
                of,
                name,
                instruction,
                why,
            },
            None => Answered::Sent {
                kind: Kind::FollowUp,
                to: name,
                instruction,
                not_woken: held.hibernated().why_not_woken(of),
                not_handed: None,
            },
        },
        Answered::SentAll {
            instruction,
            mut to,
        } => {
            for to in &mut to {
                if to.state == dispatchtalk::Delivered::Queued && over.contains(&to.chat) {
                    let why = ending_with_its_request(&to.name, to.chat);
                    to.state = dispatchtalk::Delivered::Undeliverable { why };
                } else if to.state == dispatchtalk::Delivered::Queued {
                    to.waits_for = waits(to.chat);
                    if to.waits_for.is_none() {
                        to.state = dispatchtalk::Delivered::Delivered;
                    }
                }
            }
            Answered::SentAll { instruction, to }
        }
        other => other,
    })
}

/// **Waiting task `task` fell asleep after chat `by`'s tell was said to be sent, and before the
/// task was handed it** (#10646): it waits for room as a tell to a sleeping task does. Where there
/// is none, the tell is queued after all, and `by` is told so.
fn asleep_since(held: &Held, task: u32, by: u32) {
    let (sender, told) = (key(held, by), key(held, task));
    held.tasks().waits_for_room(task, told.clone(), by);
    let granted = {
        let deciding = held.chats().deciding();
        let_through(held, &deciding)
    };
    if let Some(why) = held.tasks().waits_with(task) {
        let name = held
            .chats()
            .shown_name(task)
            .unwrap_or_else(|| format!("chat {task}"));
        let word = dispatchtalk::WentOutWord {
            chat: task,
            task: name,
            not_woken: None,
            waits_for: Some(why),
        };
        {
            let mut ledger = ledger(held);
            ledger.talk.queued_after_all(&sender, &told);
            ledger.talk.went_out_word(by, word);
            ledger.landed(by, Landed::WentOut(task));
        }
        woken_later(held, Wake::ToldOrSettled(by));
    }
    for one in granted {
        wake_now(held, Wake::Tell(one));
    }
}

/// There may be room for the tells that wait for it, looked at on a thread of its own: nothing
/// where none waits.
pub(crate) fn room_later(held: &Held) {
    if held.tasks().for_room().iter().any(|one| !one.granted) {
        woken_later(held, Wake::Room);
    }
}

/// **The wake of told task `task` was tried** (#10646). Awake under a new number, it was dealt
/// with there ([`followed`]). Still asleep, its senders who were told it waits are told why, and
/// what they said is kept for its next wake. Either way the next in line is looked at.
fn wake_tried(held: &Held, task: u32) {
    let tried = {
        let mut waiting = held.tasks().for_room();
        waiting
            .iter()
            .position(|one| one.task == task && one.granted)
            .map(|at| waiting.remove(at))
    };
    if let Some(tried) = tried {
        let not_woken = hibernated_or_in_flight(held, task).then(|| {
            held.hibernated()
                .why_not_woken(task)
                .unwrap_or_else(|| "purlis could not start it".to_owned())
        });
        went_out(held, &tried, task, not_woken);
    }
    room_later(held);
}

/// **purlis's words of the waiting tasks of chat `chat` are kept until a turn of it has them**
/// (#10653), a restart of the app included: called as one is left for it.
pub(crate) fn words_kept(held: &Held, chat: u32) {
    let key = key(held, chat);
    ledger(held).talk.keep_words(chat, &key);
}

/// Chat `chat` is back from a restart: the words kept for it are its again. Answers whether there
/// were any.
pub(crate) fn words_back(held: &Held, chat: u32) -> bool {
    let key = key(held, chat);
    ledger(held).words_brought_back(chat, &key)
}

/// **The tells that waited for room to wake one of `tasks` before a restart wait for it again**
/// (#10653), in the order they were told, by the messages left for each: where its sender was told
/// that it waits, it is told as it goes out.
pub(crate) fn room_again(held: &Held, tasks: &[u32]) {
    let mut waited: Vec<(String, ForRoom)> = Vec::new();
    for task in tasks {
        if held.hibernated().of(*task).is_none() {
            continue;
        }
        let left = dispatchtalk::waiting(held.root(), *task);
        let Some((first, _)) = left.first() else {
            continue;
        };
        let mut senders: Vec<u32> = Vec::new();
        for (_, message) in &left {
            if !senders.contains(&message.chat)
                && held.chats().recorded_chat(message.chat).is_some()
            {
                senders.push(message.chat);
            }
        }
        let key = key(held, *task);
        let why = ledger(held)
            .talk
            .is_queued(&key)
            .then(|| "a task limit left no room to wake it".to_owned());
        let one = ForRoom {
            task: *task,
            key,
            senders,
            why,
            granted: false,
        };
        waited.push((first.clone(), one));
    }
    waited.sort_by(|(one, _), (other, _)| one.cmp(other));
    {
        let mut waiting = held.tasks().for_room();
        for (_, one) in waited {
            if !waiting.iter().any(|kept| kept.task == one.task) {
                waiting.push(one);
            }
        }
    }
    room_later(held);
}

/// What `one` held for its task, chat `now`, has gone out, or `not_woken` says why the task was
/// not started: each sender told that it waited is told so, by purlis's own note and its line.
fn went_out(held: &Held, one: &ForRoom, now: u32, not_woken: Option<String>) {
    let name = held
        .chats()
        .shown_name(now)
        .unwrap_or_else(|| format!("chat {now}"));
    let mut ledger = ledger(held);
    if not_woken.is_none() {
        ledger
            .talk
            .queued_became(&one.key, &dispatchtalk::Delivered::Delivered);
    }
    if one.why.is_none() {
        return;
    }
    for sender in &one.senders {
        let word = dispatchtalk::WentOutWord {
            chat: now,
            task: name.clone(),
            not_woken: not_woken.clone(),
            waits_for: None,
        };
        ledger.talk.went_out_word(*sender, word);
        ledger.landed(*sender, Landed::WentOut(now));
    }
    drop(ledger);
    for sender in &one.senders {
        words_kept(held, *sender);
    }
    for sender in &one.senders {
        woken_later(held, Wake::ToldOrSettled(*sender));
    }
}

/// **Hibernates task `task`, waiting on its request, where it is at rest** (#10641), by the act
/// a person's Hibernate does ([`Held::hibernate_chat`]): its program ends, its conversation is
/// kept, and a tell wakes it as the same chat. Refused for a passing reason (work of its own out,
/// a task of its own open, a line about to start a turn of it), it waits awake, and is looked at
/// again at its next rest. **One that can never be put to sleep** (its harness does not say what
/// work it leaves running, #11136, or cannot pick its conversation up again, or it is on a runner,
/// #11132) ends with its report ([`crate::waitstarts::could_not_sleep`]). Once it sleeps,
/// the chat that asked, which may be waiting on a request too with this task open, is looked at in
/// turn.
fn rests(held: &Held, task: u32) {
    let mut at = Some(task);
    while let Some(one) = at.take() {
        if hibernates_at_rest(held, one) {
            at = held.chats().handed_from(one).map(|from| from.chat);
        }
    }
    room_later(held);
}

/// [`rests`], for one task: whether it was hibernated now.
fn hibernates_at_rest(held: &Held, task: u32) -> bool {
    let Some((from, _)) = waiting_on_its_request(held, task) else {
        return false;
    };
    // A run that has had no turn yet was woken a moment ago, and its first is about to begin.
    let had_a_turn = held.board().glance(task).turns > 0;
    if !had_a_turn
        || hibernated_or_in_flight(held, task)
        || held.chats().ending()
        || held.stopping().is_stopping(task)
        || held.stopping().is_cancelling(task)
        || !held.tasks().ledger().may_rest(task, &from)
    {
        return false;
    }
    match held.hibernate_waiting_at_rest(task) {
        Ok(()) => {
            held.tell_hibernated(task);
            held.tasks().changed();
            true
        }
        // Every reason that may pass is said before one that lasts, so it is at rest.
        Err(crate::hibernation::Refused::Not(why)) if why.lasts() => {
            let why = waitingwords::never_sleeps(why).to_owned();
            crate::waitstarts::could_not_sleep(held, task, why);
            false
        }
        // It waits awake.
        Err(crate::hibernation::Refused::Not(_)) => false,
        Err(crate::hibernation::Refused::Said(why)) => {
            tracing::info!("purlis: waiting task {task} was not hibernated ({why})");
            crate::waitstarts::could_not_sleep(held, task, waitingwords::not_put_to_sleep(&why));
            false
        }
    }
}

/// **Whether a tell can start waiting task `task` again once its program has ended** (#10641): it
/// waits on its request, runs on this machine, and its harness picks its conversation up by id.
pub(crate) fn may_sleep_on(held: &Held, task: u32) -> bool {
    if waiting_on_its_request(held, task).is_none() {
        return false;
    }
    let facts = crate::hibernation::facts_of(held, task, false);
    facts.resumes_by_id && !facts.on_a_runner
}

/// **Task `task`'s program ended by itself while it waited on its request** (#10641), or with its
/// session host, or as every agent was stopped: it goes on waiting, as a hibernated chat whose
/// conversation is kept, so the next tell wakes it, and the chat that asked is told. Not one
/// being cancelled, one that closed or is being closed, by Close now or a stop its asking chat is
/// in too, one purlis's quit ends, nor one nothing could resume.
pub(crate) fn ended_while_waiting(held: &Held, task: u32) {
    let Some((from, _)) = waiting_on_its_request(held, task) else {
        return;
    };
    if held.hibernated().of(task).is_some()
        || held.chats().ending()
        || held.stopping().is_cancelling(task)
        || held.stopping().closes(task, from.chat)
        || !may_sleep_on(held, task)
    {
        return;
    }
    let by = crate::hibernation::By::HostCrash;
    held.hibernated()
        .asleep(task, by, held.chats().own_now(task));
    held.chats()
        .mark_hibernated(task, Some(crate::hibernation::mark_of(by)));
    let below = held.stopping().take_ended_below(task);
    program_stopped(held, task, below);
}

/// **The window and the chat that asked are told that waiting task `task`'s program stopped**
/// (#10641), and that a tell starts it again: purlis's own note, for that chat's next turn, and
/// its line where it takes one, typed on a thread of its own. `below` names the tasks below it
/// that the person's stop ended with it.
pub(crate) fn program_stopped(held: &Held, task: u32, below: Vec<String>) {
    held.tell_hibernated(task);
    held.tasks().changed();
    let Some((from, request)) = waiting_on_its_request(held, task) else {
        return;
    };
    if held.chats().recorded_chat(from.chat).is_none() {
        return;
    }
    let name = held
        .chats()
        .shown_name(task)
        .unwrap_or_else(|| format!("chat {task}"));
    {
        let mut ledger = held.tasks().ledger();
        let word = dispatchtalk::StoppedWord {
            chat: task,
            task: name,
            request,
            below,
        };
        ledger.talk.stopped_word(from.chat, word);
        ledger.landed(from.chat, dispatched::Landed::StoppedWaiting(task));
    }
    words_kept(held, from.chat);
    wake_later(held, vec![Wake::ToldOrSettled(from.chat)]);
}

/// [`crate::requestends::told_now`], on a thread of its own.
pub(crate) fn requests_told_later(held: &Held) {
    woken_later(held, Wake::Requests);
}

/// **The request task `task` waited on ended** (#10650): its program is set to end
/// ([`purlis_core::dispatched::Ledger::wait_over`]). Answers whether a turn of it is under way,
/// which it ends with. Under the caller's hold of the lock a report is taken under.
pub(crate) fn wait_over(held: &Held, task: u32) -> bool {
    let (seen, asleep) = (seen(held, task), hibernated_or_in_flight(held, task));
    held.tasks().ledger().wait_over(task, seen, asleep)
}

/// **The chat that asked for task `word.chat` is left purlis's note that its request ended**
/// (#10650), where it is open, for its next turn: under the caller's hold of the lock a report is
/// taken under, before anything is written of the wait's end that a launch would read as said.
pub(crate) fn request_ended_word(
    held: &Held,
    from: &HandedFrom,
    word: purlis_core::requestended::Word,
) {
    if held.chats().recorded_chat(from.chat).is_some() {
        request_ended_said(held, from.chat, word);
    }
}

/// Open chat `to` is left `word`, purlis's note that a request ended, for its next turn.
pub(crate) fn request_ended_said(held: &Held, to: u32, word: purlis_core::requestended::Word) {
    let task = word.chat;
    {
        let mut ledger = held.tasks().ledger();
        ledger.talk.request_ended_word(to, word);
        ledger.landed(to, dispatched::Landed::RequestEnded(task));
    }
    words_kept(held, to);
}

/// **Task `task`, whose wait is over, is told nothing more** (#10659): what waits for room to wake
/// it is let go of, and what was queued for it is said to be undeliverable. Under the caller's hold
/// of the lock a report is taken under.
pub(crate) fn told_no_more(held: &Held, task: u32) {
    held.tasks().for_room().retain(|one| one.task != task);
    never_woken(held, &key(held, task));
}

/// [`told_or_settled`] of chat `chat`, on a thread of its own, for a caller that holds a lock.
pub(crate) fn told_or_settled_later(held: &Held, chat: u32) {
    woken_later(held, Wake::ToldOrSettled(chat));
}

/// **The request task `task` waited on ended** (#10650): the chat that asked is typed its line for
/// the note left for it, where it takes one. The task, unless it is `in_a_turn`, is looked at to
/// end once it has had its moment.
pub(crate) fn request_ended(held: &Held, from: &HandedFrom, task: u32, in_a_turn: bool) {
    if held.chats().recorded_chat(from.chat).is_some() {
        wake_later(held, vec![Wake::ToldOrSettled(from.chat)]);
    }
    held.tasks().changed();
    if !in_a_turn {
        let moment = dispatched::A_TURN_SETTLES_WITHIN;
        end_look_after(held, task, moment, Looked::WaitedOut);
    }
}

/// Whether chat `chat` is hibernated, or its act of hibernation is in flight.
fn hibernated_or_in_flight(held: &Held, chat: u32) -> bool {
    let hibernated = held.hibernated();
    hibernated.of(chat).is_some() || hibernated.in_flight(chat)
}

/// A follow-up left for a task: the task's name, the instruction's number, the name of the file
/// it is left in, and whether the task sleeps while it waits on its request, so that it is woken
/// only under the task limits (#10646).
struct Told {
    name: String,
    number: Option<u32>,
    file: String,
    sleeps: bool,
}

/// **The record and the name of task `to`, where `asker` is an open chat above the one that asked
/// for it** (#10646), at most [`ABOVE_MAX_HOPS`] steps up, and `to` waits on its request. By the
/// dispatch records, through the one loader that reads them.
///
/// [`ABOVE_MAX_HOPS`]: purlis_core::dispatchrecord::ABOVE_MAX_HOPS
fn told_from_above(held: &Held, asker: u32, to: u32) -> Option<(HandedFrom, String)> {
    use purlis_core::dispatchrecord::{ABOVE_MAX_HOPS, lineage_of};
    let (from, _) = waiting_on_its_request(held, to)?;
    let (above, below) = (held.chats().id_of(asker)?, held.chats().id_of(to)?);
    if !lineage_of(held.root(), &below, ABOVE_MAX_HOPS).above(&above) {
        return None;
    }
    Some((from, held.chats().shown_name(to)?))
}

/// What the sender of a follow-up to task `to`, called `name`, is told where its request ended.
fn ending_with_its_request(name: &str, to: u32) -> String {
    format!(
        "'{name}' (chat {to}) is ending: the request it waited on merged or closed. A message \
         would reach no turn of its work. Dispatch a new task for more."
    )
}

/// [`tell`], as instruction `number`, or one numbered here once every check has let it through.
/// One from a chat above the asking chat has no number: a task acknowledges only what its asking
/// chat sent it.
fn tell_numbered(
    held: &Held,
    asker: u32,
    to: u32,
    said: &str,
    number: Option<u32>,
    _deciding: &crate::handoff::Deciding<'_>,
) -> Result<Told, String> {
    let mut kind = Kind::FollowUp;
    let (from, name) = owned(held, asker, to).or_else(|why| {
        kind = Kind::FromAbove;
        told_from_above(held, asker, to)
            .ok_or_else(|| or_finished(held, asker, to, why, "no turn left to read a message in"))
    })?;
    let seen = seen(held, to);
    let state = held.tasks().ledger().state(to, &from, seen);
    if seen.ended || state == dispatched::State::Cancelling {
        return Err(format!(
            "'{name}' (chat {to}) has finished: it is {}. A message would reach no turn of its \
             work. Dispatch a new task for more.",
            state.say()
        ));
    }
    // One whose request ended is ending with it, though its turn may still report (#10659).
    if held.tasks().ledger().wait_is_over(to) {
        return Err(ending_with_its_request(&name, to));
    }
    // A task that reported while its program still runs is told too (#3899).
    dispatchtalk::still_working(&name, to, &from, seen, &state.say())?;
    let text = dispatchtalk::text(said)?;
    #[cfg(test)]
    crate::planes::tests_pause::a_tell_is_checked(held.root());
    let from_name = shown_from(held, asker)?;
    let limits = limits_between(held, asker, to);
    let asker_key = key(held, asker);
    let number = {
        let mut ledger = ledger(held);
        ledger.talk.count(asker, to, &limits, Instant::now())?;
        (kind == Kind::FollowUp)
            .then(|| number.unwrap_or_else(|| ledger.talk.instruction(&asker_key)))
    };
    let message = Message {
        kind,
        from: from_name,
        chat: asker,
        text,
        instruction: number,
    };
    held.chats().hands_words_to(asker, to, None);
    let file = dispatchtalk::leave(held.root(), to, &message).map_err(kept)?;
    held.tasks().ledger().landed(to, Landed::FollowUp);
    // One more message on the task's dispatch record (#1452), now that it is kept.
    crate::dispatches::message(held, to, &message);
    let sleeps = waiting_on_its_request(held, to).is_some() && hibernated_or_in_flight(held, to);
    if sleeps {
        let key = key(held, to);
        held.tasks().waits_for_room(to, key, asker);
        woken(held, Wake::Room);
    } else {
        woken(
            held,
            Wake::Told {
                task: to,
                by: asker,
            },
        );
    }
    Ok(Told {
        name,
        number,
        file: name_of(&file),
        sleeps,
    })
}

/// **Whether task `task`, with record `from`, may still talk with the chat that asked for it**:
/// send it a progress note or a question, and be answered. While it owes its report, and
/// while it may send one more (`Owed::Again`, #1768): its report came out blocked, or the
/// person took it up again after it, and it may need to ask before it can finish (#1786). So
/// may one that waits on its request (#10636), of a fix it was told.
/// Not once the person's stop is recorded on a task owed one more, which takes no report
/// then either (`handoff::report_under`). Its later report ends this, as its first would have.
fn talks(held: &Held, task: u32, from: &HandedFrom) -> bool {
    purlis_core::taskreport::may_still_report(from.report, held.stopping().is_stopping(task))
}

/// A progress note or a question from task `sender` to the chat that dispatched it. The
/// recipient is the app's record of `sender`, never anything the message says.
fn send_up(held: &Held, sender: u32, kind: Kind, said: &str) -> Result<Answer, String> {
    let record = held.chats().handed_from(sender);
    let from = dispatchtalk::up(record.as_ref())?;
    if !talks(held, sender, from) {
        return Err(dispatchtalk::ALREADY_REPORTED.to_owned());
    }
    let asker = from.chat;
    // **A chat ending because the app quits has not gone** (#4553): it comes back with the app.
    let asker_gone = seen(held, asker).ended && !held.chats().ending();
    if asker_gone && kind != Kind::Question {
        return Err(format!(
            "'{}', the chat that asked for this task, has closed, so nobody is left to read a \
             {}. Finish what you can and send the task's report, which is kept for its \
             workspace.",
            from.name,
            kind.word()
        ));
    }
    let text = dispatchtalk::text(said)?;
    let message = Message {
        kind,
        from: shown_from(held, sender)?,
        chat: sender,
        text: text.clone(),
        instruction: None,
    };
    let limits = limits_between(held, asker, sender);
    let sender_key = key(held, sender);
    let words = held.chats().words_of(sender, asker, from.id.as_deref());
    // Before the hold, which waits for no disk: that is written, or undone, once it is let go of.
    let readied = (!asker_gone).then(|| held.chats().readies(&words));
    {
        // One hold from "has it a question open" to "this is its question", so of two
        // questions sent at once one is asked and the other refused with nothing left behind.
        let mut ledger = ledger(held);
        if kind == Kind::Question && ledger.talk.asks(sender).is_some() {
            return Err(dispatchtalk::ALREADY_ASKING.to_owned());
        }
        if asker_gone {
            // Nobody is left to see it, so it is the person's from here (#4556).
            ledger.talk.known_as(sender, &sender_key, asker);
            ledger.talk.ask(sender, &text, None)?;
            ledger.talk.reach(
                sender,
                dispatchtalk::Reached::AskerGone,
                None,
                now_secs(SystemTime::now()),
            );
        } else {
            ledger.talk.count(asker, sender, &limits, Instant::now())?;
            if let Some(readied) = &readied {
                readied.are_given();
            }
            let file = dispatchtalk::leave(held.root(), asker, &message).map_err(kept)?;
            if kind == Kind::Question {
                ledger.talk.known_as(sender, &sender_key, asker);
                ledger.talk.ask(sender, &text, Some(file))?;
                ledger.landed(asker, Landed::Question(sender));
            }
        }
        // Its last note is what its list row shows (#3905).
        if kind == Kind::Note {
            ledger.noted(sender, &text, SystemTime::now());
        }
    }
    drop(readied);
    written_trail(held);
    // Kept, so it counts on this task's dispatch record (#1452): a note as a question does.
    crate::dispatches::message(held, sender, &message);
    // When it last sent a note, for its liveness (#3900).
    if kind == Kind::Note {
        held.tasks().ledger().heard_doing(
            sender,
            purlis_core::dispatchliveness::Did::SentANote,
            SystemTime::now(),
        );
        held.hooks().home().changed();
    }
    if kind == Kind::Question {
        // Its row says whom it is asking from now (#1484): no hook reports a question. The row
        // reads it from the asks registry (#4564), so the window reads that again too.
        held.rows_changed();
        held.chats().asks_may_have_moved();
        // A command of the asking chat's that waits on this task is answered with it; a chat
        // that is waiting for the person is typed the line. A note is neither: it is read on
        // the asking chat's next turn, and starts none.
        held.tasks().changed();
        // The asking chat is typed the line where it takes one. Where it does not, and its
        // turn's end was held for this task, it is the one who must act and the person the
        // one who can see that (#1491): this task no longer counts toward its wait.
        woken(held, Wake::ToldOrSettled(asker));
    }
    let to = held
        .chats()
        .shown_name(asker)
        .unwrap_or_else(|| from.name.clone());
    kept_record(
        held,
        sender,
        kind,
        None,
        vec![(asker, to.clone(), dispatchtalk::Delivered::Delivered)],
    );
    Ok(task(Answered::Sent {
        kind,
        to,
        instruction: None,
        not_woken: None,
        not_handed: None,
    }))
}

/// Chat `asker` answers the question task `to` asked it. Refused unless `asker` dispatched
/// `to`, `to` is still working, and the app holds a question `to` asked that is still open.
///
/// **Nothing an answer says is typed into `to`**, whatever its tab is showing: the answer is
/// left for its next turn, and handed to the command of its that waits. A prompt the task is
/// showing the person is not a question held here, so it cannot be answered this way.
fn answer_it(held: &Held, asker: u32, to: u32, said: &str) -> Result<Answer, String> {
    let (from, name) = owned(held, asker, to)
        .map_err(|why| or_finished(held, asker, to, why, "no question left to answer"))?;
    {
        // Where the person answered it first (#1496), the refusal says so; and where they
        // answered an earlier question this chat has not been told of, it waits a turn.
        let ledger = held.tasks().ledger();
        if !talks(held, to, &from) {
            return Err(ledger.talk.nothing_to_answer(&name, to));
        }
        ledger.talk.may_answer(to, asker, &name)?;
    }
    let text = dispatchtalk::text(said)?;
    let asker_name = shown_from(held, asker)?;
    let message = Message {
        kind: Kind::Answer,
        from: asker_name.clone(),
        chat: asker,
        text: text.clone(),
        instruction: None,
    };
    let limits = limits_between(held, asker, to);
    // A reply to a command on a runner goes over its link: with that down, none reaches it.
    let link_down = held.chats().sessions().reconnecting().contains(&to);
    let words = held.chats().words_of(asker, to, None);
    // Before the hold, which waits for no disk: that is written, or undone, once it is let go of.
    let readied = held.chats().readies(&words);
    let (number, waits_in) = {
        // The hold the person's own answer is taken under ([`person_answers`]): of the two,
        // one is the answer and the other is told who gave it.
        let mut ledger = held.tasks().ledger();
        // Asked again under the hold, before anything is counted or left.
        ledger.talk.may_answer(to, asker, &name)?;
        ledger.talk.count(asker, to, &limits, Instant::now())?;
        readied.are_given();
        let file = dispatchtalk::leave(held.root(), to, &message).map_err(kept)?;
        // Under the hold the wait looks under: one parked now finds this answer.
        let waited_for = !link_down && held.tasks().awaits_an_answer(to);
        let waits_in = (!waited_for).then(|| name_of(&file));
        let given = dispatchtalk::Given {
            from: asker_name,
            text,
            file: Some(file),
            by_person: false,
        };
        let number = ledger.talk.answer(to, asker, &name, given)?;
        ledger.landed(to, Landed::Answer);
        (number, waits_in)
    };
    drop(readied);
    written_trail(held);
    crate::dispatches::answered(held, to, &message, number);
    // Answered: its row stops saying it is asking (#1484), as the asks registry says (#4564).
    held.rows_changed();
    held.chats().asks_may_have_moved();
    held.tasks().changed();
    // Typed the line where it takes one; where it does not, its held end of turn is the
    // person's from here (#1491).
    woken(held, Wake::ToldOrSettled(to));
    let sent = record_with(
        held,
        asker,
        Kind::Answer,
        None,
        false,
        vec![(
            to,
            name.clone(),
            dispatchtalk::Delivered::Delivered,
            waits_in,
        )],
    );
    Ok(task(Answered::Sent {
        kind: Kind::Answer,
        to: name,
        instruction: None,
        not_woken: None,
        not_handed: sent.into_iter().find_map(|to| to.not_handed),
    }))
}

/// **Where a question chat `chat`'s harness would ask the person goes** (#4555, ADR 0107), by
/// the app's own record of that chat and never by anything it says: to its asking chat as any
/// task's question does, or back to the person where there is none to answer. A handoff, a
/// task the person started from a tab and their own chats all have none ([`dispatchtalk::up`]).
///
/// A refusal is answered as one, and the harness's prompt asks in the pane and the Inbox: a
/// failed redirect drops nothing.
fn route(held: &Held, chat: u32, text: &str) -> Answer {
    let record = held.chats().handed_from(chat);
    let Ok(from) = dispatchtalk::up(record.as_ref()) else {
        return task(Answered::ToThePerson);
    };
    if !talks(held, chat, from) {
        return task(Answered::ToThePerson);
    }
    if held.tasks().ledger().talk.asks(chat).is_some() {
        return task(Answered::AlreadyAsking {
            why: dispatchtalk::ALREADY_ASKING.to_owned(),
        });
    }
    send_up(held, chat, Kind::Question, text).unwrap_or_else(|why| {
        // The harness's prompt asks in the pane and the Inbox: said once (#4557).
        ledger(held).talk.failed(
            chat,
            purlis_core::eventlog::questions::Failure::NotRedirected,
        );
        written_trail(held);
        no(why)
    })
}

/// **Chat `asker` passes the question task `to` asked it on to the person** (#4554, ADR 0107).
/// Refused unless `asker` dispatched `to`, by the app's record, as [`answer_it`] is. Nothing it
/// sends carries the question: it reaches them in the task's own words, and from here it is one
/// of their asks.
fn pass_on(held: &Held, asker: u32, to: u32, note: Option<&str>) -> Result<Answer, String> {
    let (from, name) = owned(held, asker, to)
        .map_err(|why| or_finished(held, asker, to, why, "no question left to pass on"))?;
    let note = dispatchtalk::pass_on_note(note)?;
    {
        let mut ledger = ledger(held);
        if !talks(held, to, &from) {
            return Err(ledger.talk.nothing_to_answer(&name, to));
        }
        // **One passed on already is answered as passed on** (#8368): the ask is made again
        // where the app answered the first too late, and it did reach the person. One with
        // another note is no such retry (#9770): the person has the first, and is sent no
        // second, so it is refused and never answered as done.
        let passed_on_with = match ledger.talk.standing(to) {
            Some(dispatchtalk::Standing::ReachedPerson {
                why: dispatchtalk::Reached::PassedOn,
                note,
                ..
            }) => Some(note.clone()),
            _ => None,
        };
        match passed_on_with {
            Some(first) if note.is_some() && note != first => {
                return Err(dispatchtalk::passed_on_already(&name, to));
            }
            Some(_) => {}
            None => {
                ledger
                    .talk
                    .pass_on(to, asker, &name, note, now_secs(SystemTime::now()))?;
            }
        }
    }
    written_trail(held);
    held.rows_changed();
    held.tasks().changed();
    held.chats().asks_may_have_moved();
    Ok(task(Answered::PassedOn { to: name }))
}

/// Waits for the answer to the question task `asked.chat` asked its asking chat, for as long
/// as the ask says and no longer than a wait may be. Held and bounded as [`wait`] is.
pub fn await_answer(held: &Weak<Held>, asked: &Asked, connection: u64) -> Answer {
    let What::AwaitAnswer { within_secs } = asked.what else {
        return no("not a wait".to_owned());
    };
    let sender = asked.chat;
    let until = Instant::now() + Duration::from_secs(u64::from(dispatched::wait_secs(within_secs)));
    let mut parked = None;
    // Whether its runner's link was seen up since the wait began: a link lost after that took
    // the command's line with it, so nobody waits here any more (#9718).
    let mut linked = false;
    loop {
        let Some(held) = held.upgrade() else {
            return no("this project has been closed".to_owned());
        };
        let record = held.chats().handed_from(sender);
        let from = match dispatchtalk::up(record.as_ref()) {
            Ok(from) => from.clone(),
            Err(why) => return no(why),
        };
        let tasks = Arc::clone(held.tasks_shared());
        let link_down = held.chats().sessions().reconnecting().contains(&sender);
        linked |= !link_down;
        // Before the queue is delivered: an answer in it is one this wait is here for (#9718).
        if parked.is_none() {
            match tasks.park(sender, true) {
                Ok(place) => parked = Some(place),
                Err(why) => return no(why),
            }
        }
        // Each time the wait looks again (#3902): an answer its asking chat queued since is
        // delivered now.
        deliver_queued(&held, from.chat, None);
        // As in [`send_up`]: a quit is no chat going.
        let asker_gone = seen(&held, from.chat).ended && !held.chats().ending();
        let hung_up = held.hooks().asker_gone(connection) || (linked && link_down);
        let ledger = tasks.ledger();
        if let Some(given) = ledger.talk.answered(sender) {
            return task(Answered::Replied {
                what: Reply::Answered {
                    from: given.from.clone(),
                    text: given.text.clone(),
                    by_person: given.by_person,
                },
            });
        }
        if ledger.talk.asks(sender).is_none() {
            return no("this chat has no question waiting for an answer".to_owned());
        }
        if asker_gone {
            // The question is the person's from here, and this task's turn may end (#4556). The
            // one look moves it, so the window, the bell and the trail hear of it.
            drop(ledger);
            look_at_questions(&held);
            return task(Answered::Replied {
                what: Reply::AskerGone,
            });
        }
        if hung_up || Instant::now() >= until {
            // Its place goes while the ledger is held: an answer given next is not taken for
            // one this wait is still here for.
            drop(parked.take());
            return task(Answered::Replied {
                what: Reply::NotYet { from: from.name },
            });
        }
        drop(held);
        let left = until.saturating_duration_since(Instant::now());
        let _ = tasks
            .moved
            .wait_timeout(ledger, left.min(A_WAIT_LOOKS_EVERY))
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// A question a task is paused on, as the window shows it to be answered (#1496).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TaskQuestion {
    /// The task, by the name the person sees it under.
    pub task: String,
    /// The chat it asked, by its name.
    pub asked: String,
    /// **The question's number**: what an answer is for (`answer_task_question`). The app
    /// numbers each question as it is asked, so a later question in the same words is
    /// another question.
    pub number: u32,
    /// What it asked, **as text**: a chat's own words, never drawn as markup.
    pub question: String,
}

/// The question task `task` has put to its asking chat and is paused on, where the person may
/// answer it now: `None` for a chat that is no task, one that may no longer talk with its
/// asking chat ([`talks`]) or has ended, and one that asks nothing.
pub fn question_of(held: &Held, task: u32) -> Option<TaskQuestion> {
    let from = held.chats().handed_from(task)?;
    if from.mode != Mode::Task || !talks(held, task, &from) || seen(held, task).ended {
        return None;
    }
    let (number, question) = held
        .tasks()
        .ledger()
        .talk
        .open(task)
        .map(|(number, text)| (number, text.to_owned()))?;
    Some(TaskQuestion {
        task: dispatchtalk::chat_shown(&held.chats().shown_name(task)?),
        asked: dispatchtalk::chat_shown(
            &held
                .chats()
                .shown_name(from.chat)
                .unwrap_or_else(|| from.name.clone()),
        ),
        number,
        question,
    })
}

/// **Moves each task's question nobody has handled on to the person** (#4556, ADR 0107): the
/// one look behind the clock and a chat's end. What `Talk::look` decides from the app's own
/// record of who has gone. And each question closed unanswered since the last look is said once,
/// as one Update and one line of the log.
pub fn look_at_questions(held: &Held) {
    // **A quit ends every chat, and none of them has gone**: each comes back with the app, and
    // what a question stood at is what the next launch reads (#4553).
    if held.chats().ending() {
        return;
    }
    let askers = ledger(held).talk.askers();
    // **A chat on a runner whose link is down** (#4560): it can take no turn this window hears
    // until the link is back, so no turn hands it the question. Its time starts as a stuck
    // chat's does, and a link back within it costs the question nothing.
    let reconnecting: std::collections::HashSet<u32> =
        held.chats().sessions().reconnecting().into_iter().collect();
    let mut gone = std::collections::HashSet::new();
    let mut stuck = std::collections::HashSet::new();
    for asker in askers {
        let seen = seen(held, asker);
        if seen.ended {
            gone.insert(asker);
        } else if seen.prompt_showing() || reconnecting.contains(&asker) {
            // Stopped on an ask, or on a usage limit, which a harness says as a prompt that
            // waits for Enter: it can take no turn, so its time starts now.
            stuck.insert(asker);
        }
    }
    let now = now_secs(SystemTime::now());
    let (moved, closed) = {
        let mut ledger = ledger(held);
        (
            ledger.talk.look(now, &gone, &stuck),
            ledger.talk.take_closed_unanswered(),
        )
    };
    for one in &closed {
        question_closed(held, *one);
    }
    written_trail(held);
    if !moved.is_empty() || !closed.is_empty() {
        held.rows_changed();
        held.tasks().changed();
        held.chats().asks_may_have_moved();
    }
}

/// **Writes each step of a question since the last write** (#4557), metadata alone, with one
/// Update and one log line for a failure. Best effort, as a browser's events are: a log that is
/// not open costs the record and nothing of the question. No ledger may be held here.
fn written_trail(held: &Held) {
    use purlis_core::eventlog::questions::{Failure, Step};
    let trail = ledger(held).talk.take_trail();
    for (task, step) in trail {
        if let Err(why) = held.hooks().record_question(held.root(), task, step) {
            tracing::debug!("purlis: a step of a question was not recorded ({why})");
        }
        let Step::Failed { what } = step else {
            continue;
        };
        let name = held
            .chats()
            .shown_name(task)
            .unwrap_or_else(|| "A task".to_owned());
        let says = match what {
            Failure::NotReadBack => format!(
                "'{name}' asked a question before purlis restarted that could not be read back, \
                 so it was told to ask again."
            ),
            Failure::NotRedirected => format!(
                "'{name}' asked a question that could not go to its asking chat, so it stays in \
                 its pane and the Inbox."
            ),
        };
        tracing::warn!("purlis: {says}");
        noted(
            held,
            format!("question-failed:{task}:{what:?}"),
            purlis_core::inboxupdates::Kind::QuestionFailed,
            task,
            says,
        );
    }
}

/// The one Update and log line for a question closed unanswered, because its task ended.
fn question_closed(held: &Held, closed: dispatchtalk::ClosedUnanswered) {
    let says = held.chats().shown_name(closed.task).map_or_else(
        || "A task ended before its question was answered.".to_owned(),
        |name| format!("'{name}' ended before its question was answered."),
    );
    tracing::info!("purlis: {says}");
    noted(
        held,
        format!("task-question:{}:{}", closed.task, closed.number),
        purlis_core::inboxupdates::Kind::QuestionClosed,
        closed.task,
        says,
    );
}

/// Keeps one Update about task `task`. A key kept already is left as it is, so it is said once.
fn noted(held: &Held, key: String, kind: purlis_core::inboxupdates::Kind, task: u32, says: String) {
    held.tell_question_update(purlis_core::inboxupdates::Update {
        key,
        kind,
        at: now_secs(SystemTime::now()),
        session: Some(task),
        chain: held.chats().shown_name(task).into_iter().collect(),
        says,
        read: false,
        dismissed: false,
        baselined: false,
    });
}

/// The event a project's windows are sent once an update the app made itself is kept (#9491), so
/// an Inbox open in any of them reads it. It carries the project.
pub const UPDATE_KEPT: &str = "inbox-update-kept";

/// Told each Update a task's question (#4556, #4557) or a merge (#9463, #10662) makes, with its
/// project's root: the app keeps it ([`keep_update`]), and says whether it did.
pub type UpdateTeller =
    Arc<dyn Fn(&std::path::Path, purlis_core::inboxupdates::Update) -> bool + Send + Sync>;

/// Whether an Update of the project at a root can be kept now ([`can_keep_update`]).
pub type UpdateProbe = Arc<dyn Fn(&std::path::Path) -> bool + Send + Sync>;

/// **What tells the app's windows of each Update** (#9491): `keep` keeps it, then every window of
/// its project is sent [`UPDATE_KEPT`], so an Inbox open in any of them reads it.
pub fn telling_windows<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    keep: fn(&std::path::Path, purlis_core::inboxupdates::Update) -> bool,
) -> UpdateTeller {
    Arc::new(move |root, update| {
        let kept = keep(root, update);
        let plane = crate::planes::PlaneId::of(root);
        crate::windows::emit_for_plane(&app, &plane, UPDATE_KEPT, &plane);
        kept
    })
}

/// Keeps `update` for the project at `root`, in this machine's Inbox: whether it is there.
pub fn keep_update(root: &std::path::Path, update: purlis_core::inboxupdates::Update) -> bool {
    let now = update.at;
    let Some(store) = purlis_core::inboxupdates::Store::here() else {
        return false;
    };
    match store.note(root, vec![update], now) {
        Ok(_) => true,
        Err(why) => {
            tracing::warn!("purlis: an Inbox update was not kept ({why})");
            false
        }
    }
}

/// Whether this machine's Inbox takes an Update of the project at `root` now.
pub fn can_keep_update(root: &std::path::Path) -> bool {
    purlis_core::inboxupdates::Store::here().is_some_and(|store| store.can_note(root).is_ok())
}

/// **Every task question waiting on the person**, oldest first (ADR 0107): each one the task
/// may still be answered in ([`question_of`]), read from the one state behind the row, the ✋
/// and the Inbox. The asks registry derives its items from this and stores none.
pub fn reached_the_person(held: &Held) -> Vec<(dispatchtalk::ReachedYou, TaskQuestion)> {
    let reached = held.tasks().ledger().talk.reached();
    reached
        .into_iter()
        .filter_map(|one| {
            let question = question_of(held, one.task)?;
            Some((one, question))
        })
        .collect()
}

/// **Every task question still with its asking chat** (#4564): what its task's row says.
pub fn with_asking_chat(held: &Held) -> Vec<dispatchtalk::WithAskingChat> {
    held.tasks().ledger().talk.with_asking_chat()
}

/// **The person answers question `number`, which task `task` put to its asking chat** (#1496,
/// V100-46). `number` and `question` are the question as the window showed it, its number
/// and its words, and `said` is what they typed.
///
/// Refused, with a sentence for the person and nothing sent, where the chat is not a task
/// that is still working, where it is paused on no question or on another one (**another
/// number, though its words be the same**), where the asking chat answered first, and where
/// the text is not one purlis hands a chat (`dispatchtalk::person_text`). **The text is never
/// cut**: it is sent whole or not at all.
///
/// Taken, the question is closed under the hold the asking chat's answer is taken under, and:
///
/// - the task has the answer **as the person's**, from its waiting command or on its next
///   turn, quoted as data under purlis's sentence;
/// - the asking chat is told the person answered, with the question and the answer, on its
///   next turn, and the question it had not read yet is no longer left for it;
/// - the dispatch's record keeps the answer with who said it, for the Activity view;
/// - the task's wait on the person ends, and the turn the answer begins is no background turn;
/// - each of the two is typed purlis's one line where it may be typed one, and never while
///   the person is typing in it ([`tell_the_chat`]).
///
/// **The pair's messages-a-minute limit is not asked.** It is there so two chats cannot drive
/// each other in a loop, and the person is not a chat: their answer is not counted against
/// the pair, and a limit of 0 does not stop it.
pub fn person_answers(
    held: &Held,
    task: u32,
    number: u32,
    question: &str,
    said: &str,
) -> Result<(), String> {
    the_person_s_word(held, task, number, question, said, false)
}

/// **The person says otherwise to the answer task `task`'s asking chat gave question
/// `number`** (#4566): the window's Say otherwise, once it drew that answer
/// ([`chat_answered_of`]). Reaches each chat as [`person_answers`] does, marked as overriding.
/// Only this says otherwise (#5005): a plain answer that comes after the chat's is refused,
/// since the person never saw what it would override.
pub fn person_overrides(
    held: &Held,
    task: u32,
    number: u32,
    question: &str,
    said: &str,
) -> Result<(), String> {
    the_person_s_word(held, task, number, question, said, true)
}

fn the_person_s_word(
    held: &Held,
    task: u32,
    number: u32,
    question: &str,
    said: &str,
    overrides: bool,
) -> Result<(), String> {
    let name = held
        .chats()
        .shown_name(task)
        .ok_or_else(|| format!("Chat {task} is not open, so your answer was not sent."))?;
    let from = held
        .chats()
        .handed_from(task)
        .filter(|from| from.mode == Mode::Task)
        .ok_or_else(|| dispatchtalk::not_the_person_s_to_answer(&name, None))?;
    let seen_now = seen(held, task);
    if !talks(held, task, &from) || seen_now.ended {
        let state = held.tasks().ledger().state(task, &from, seen_now).say();
        return Err(dispatchtalk::finished_for_the_person(&name, &state));
    }
    let text = dispatchtalk::person_text(said)?;
    // The asking chat, while it is open: one that has closed is told nothing, and its number
    // may be another chat's by now.
    let asker = Some(from.chat).filter(|asker| !seen(held, *asker).ended);
    let unread = if overrides {
        held.tasks()
            .ledger()
            .person_overrides(task, &name, asker, number, question, &text)?
    } else {
        held.tasks()
            .ledger()
            .person_answers(task, &name, asker, number, question, &text)?
    };
    // The question the asking chat had not read: it is told it was answered, and not asked it.
    if let Some(file) = unread {
        purlis_core::handback::took(held.root(), &file);
    }
    written_trail(held);
    // One more message on the task's dispatch record, kept as the person's (#1495).
    crate::dispatches::person_answered(held, task, &text, number);
    held.tasks().changed();
    // **Their answer is their reply** (#4562): purlis types the line that hands it over, and the
    // turn that line begins is theirs. The asking chat's own wait stays: they answered the task.
    held.tasks().ledger().person_sent(task);
    held.person_replied(task);
    tell_the_chat(held, task);
    if let Some(asker) = asker {
        tell_the_chat(held, asker);
    }
    Ok(())
}

/// **The question a task is paused on, for the window to show before the person answers it**
/// (#1496): chat `session`'s question to its asking chat. `null` where there is none to
/// answer: the chat is no task, has reported or ended, or asks nothing now.
#[tauri::command]
#[specta::specta]
pub(crate) fn task_question(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
) -> Result<Option<TaskQuestion>, String> {
    let held = planes.held(&plane)?;
    Ok(question_of(&held, session))
}

/// **What an asking chat answered a task's question, as the window shows it** (#4566): the line
/// a quiz leaves when an agent answered it first, which says who said what and offers the
/// person's later word.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatAnsweredShown {
    /// The task, by the name the person sees it under.
    pub task: String,
    /// The asking chat that answered, by its name.
    pub from: String,
    /// What it answered, masked, **as text**: a chat's own words, never drawn as markup.
    pub said: String,
    /// The question it answered, in the task's words: what the person's word is held to
    /// (`answer_task_question`).
    pub question: String,
}

/// What task `task`'s asking chat answered its question `number`, while the person may still
/// say otherwise to it: `None` once the task has asked another, ended or been told the
/// person's word, and for a chat that is no task.
pub fn chat_answered_of(held: &Held, task: u32, number: u32) -> Option<ChatAnsweredShown> {
    let from = held.chats().handed_from(task)?;
    if from.mode != Mode::Task || seen(held, task).ended {
        return None;
    }
    let answered = held.tasks().ledger().talk.chat_answered(task, number)?;
    Some(ChatAnsweredShown {
        task: dispatchtalk::chat_shown(&held.chats().shown_name(task)?),
        from: dispatchtalk::chat_shown(&answered.from),
        said: answered.text,
        question: answered.question,
    })
}

/// **What an asking chat answered task `session`'s question `number`** (#4566): read by a quiz
/// the person had open when an agent answered it first, for the line it leaves. `null` where
/// nobody but the person can be said to have answered it, or it can no longer be overridden.
///
/// **The window's alone**, as `task_question` is: it reads words a chat wrote. On a blocking
/// thread, as it waits on the dispatch ledger's lock (#1949).
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_question_answered(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
    number: u32,
) -> Result<Option<ChatAnsweredShown>, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_question_answered",
        "reading what a chat answered a task",
        move || Ok(chat_answered_of(&held, session, number)),
    )
    .await
}

/// **The person answers the question a task put to its asking chat** (#1496, V100-46): chat
/// `session`'s question `number` (`task_question`, or a line's `asks`), which read `question`
/// as the window showed it, with `text`. It answers that question and no other: a question
/// the task asked later is refused, though its words be the same.
///
/// The task is handed the answer as the person's and carries on; the asking chat is told the
/// person answered and does not answer again. An error is a sentence for the person, and
/// nothing was sent: the question was answered first by the asking chat, the task has moved
/// on, or the text is empty, too long or holds a character purlis hands to no chat.
///
/// `overrides` is the person's Say otherwise to an answer the asking chat gave first, which
/// the window drew (`task_question_answered`), and nothing else sends it (#5005): without it,
/// an answer that arrives after the chat's is refused, as the person never saw that answer.
///
/// **The window's alone.** No chat's command, hook or tool reaches it, and no link serves it
/// (`purlis_session_protocol::ui::WINDOW_ONLY`): what it sends reaches a chat marked as the
/// person's. On a blocking thread, as it writes the dispatch's record.
#[tauri::command]
#[specta::specta]
pub(crate) async fn answer_task_question(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
    number: u32,
    question: String,
    text: String,
    overrides: bool,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "answer_task_question",
        "answering a task's question",
        move || {
            if overrides {
                person_overrides(&held, session, number, &question, &text)
            } else {
                person_answers(&held, session, number, &question, &text)
            }
        },
    )
    .await
}

/// The person sent `bytes` from chat `chat`'s pane.
///
/// **Any key of theirs holds back what purlis would type into that chat**, until its harness
/// next says a turn began or ended: they may have opened a picker of the harness's own, which
/// no hook reports.
///
/// **And in a task still working, a prompt they send is them stepping in**
/// (`dispatched::steps_in`): its report will say so. The fact is kept, and nothing of the
/// bytes. `submitted` is the line an Enter in `bytes` sent, by how many bytes they had typed on
/// it where that could be followed, and `None` where they sent nothing (#1463).
pub fn person_typed(held: &Held, chat: u32, bytes: &[u8], submitted: Option<Option<usize>>) {
    if !crate::smartclose::typed_by_the_operator(bytes) {
        return;
    }
    // **A line the person sends is their reply** (#4562), before the bytes go: it ends a wait a
    // background turn runs over, and whatever turn begins next is theirs. An answer to a prompt
    // the turn is stopped on is no reply to what they were waited on for.
    if dispatched::steps_in(false, submitted) && !held.hooks().board().waits_on_its_prompt(chat) {
        held.tasks().ledger().person_sent(chat);
        held.person_replied(chat);
    }
    let (took_over, first_key, stepped_in) = {
        let mut ledger = held.tasks().ledger();
        let first_key = !ledger.keyed(chat);
        (
            ledger.person_keyed(chat),
            first_key,
            ledger.stepped_in(chat),
        )
    };
    let from = held.chats().handed_from(chat);
    let reported = from
        .as_ref()
        .is_some_and(|from| from.mode == Mode::Task && from.report.reported());
    // **A key of theirs in a task that had reported is the person taking it over** (#1485):
    // its end stood down, for good, and its record says so for the next launch. A blocked
    // task had no end to stand down, and its record says so all the same (#1768): its later
    // report does not end it either. Written once a turn, not at every key.
    if took_over || (reported && first_key) {
        crate::finished::taken_over(held, chat);
    }
    // **And it may report once more** (#1768): what it finds now reaches the chat that asked.
    // Its record holds that across a relaunch. Decided under the lock a report is taken under,
    // as everything a chat owes is.
    if from.as_ref().is_some_and(|from| from.report == Owed::Sent) && reported {
        let _deciding = held.chats().deciding();
        if held
            .chats()
            .handed_from(chat)
            .is_some_and(|now| now.report == Owed::Sent)
        {
            held.chats().owes(chat, Owed::Again);
        }
    }
    if stepped_in {
        return;
    }
    let owes = from.is_some_and(|from| from.mode == Mode::Task && from.report == Owed::Due);
    if owes && dispatched::steps_in(held.board().glance(chat).asking, submitted) {
        held.tasks().ledger().person_typed(chat);
    }
}

/// Whether the person typed in task `task`'s pane while it worked.
pub fn stepped_in(held: &Held, task: u32) -> bool {
    held.tasks().ledger().stepped_in(task)
}

/// Waits for task `of`'s report on behalf of the chat that dispatched it, for as long as the
/// ask says and no longer than a wait may be.
///
/// Every look is a fresh judgement from the app's records, so a task that is closed, or a
/// project that is let go, ends the wait at once; and so does a command that hung up
/// (`connection`'s asker gone). Nothing is held across a look but the ledger's own lock, and
/// that only while it sleeps on its condition.
pub fn wait(held: &Weak<Held>, asked: &Asked, connection: u64) -> Answer {
    let What::Wait { of, within_secs } = asked.what else {
        return no("not a wait".to_owned());
    };
    let until = Instant::now() + Duration::from_secs(u64::from(dispatched::wait_secs(within_secs)));
    let mut parked = None;
    // When this wait last saw the task being started, and by what name (#10245).
    let mut was_starting: Option<(Instant, String)> = None;
    loop {
        let Some(held) = held.upgrade() else {
            return no("this project has been closed".to_owned());
        };
        // Each time the wait looks again (#3902): what the two chats queued since is
        // delivered, so a message queued during a long wait arrives in it.
        deliver_queued(&held, asked.chat, None);
        deliver_queued(&held, of, None);
        let tasks = Arc::clone(held.tasks_shared());
        // **It waits for disk** (#8208): answered at once with what it needs, never waited out.
        if let Some((name, needs)) = crate::diskwait::standing(&held, asked.chat, of) {
            return task(Answered::Waited {
                of,
                name,
                what: Waited::ForDisk { needs },
            });
        }
        // Read before the task is looked for: one that starts in between is found there.
        if let Some(starting) = its_starting_task(&held, asked.chat, of) {
            was_starting = Some((Instant::now(), starting.name));
        }
        let (from, name) = match owned(&held, asked.chat, of) {
            Ok(owned) => owned,
            // Its tab was closed: the chat that asked is told how it ended, not that the
            // task was never its own.
            Err(why) => {
                let ledger = tasks.ledger();
                let Some(gone) = ledger.gone(asked.chat, of) else {
                    drop(ledger);
                    // **Still being started, or just now over** (#10245): waited on as a task that
                    // works is. Its chat opens, or its end is told, a moment after it is no
                    // longer starting.
                    if let Some((seen, name)) = &was_starting
                        && seen.elapsed() < ITS_END_IS_TOLD_WITHIN
                    {
                        if parked.is_none() {
                            match tasks.park(asked.chat, false) {
                                Ok(place) => parked = Some(place),
                                Err(why) => return no(why),
                            }
                        }
                        if held.hooks().asker_gone(connection) || Instant::now() >= until {
                            return task(Answered::Waited {
                                of,
                                name: name.clone(),
                                what: Waited::Running {
                                    state: being_started(asked.chat, name),
                                },
                            });
                        }
                        // Only the ledger is kept while this sleeps, as below.
                        drop(held);
                        let left = until.saturating_duration_since(Instant::now());
                        let _ = tasks
                            .moved
                            .wait_timeout(tasks.ledger(), left.min(A_WAIT_LOOKS_EVERY))
                            .unwrap_or_else(PoisonError::into_inner);
                        continue;
                    }
                    // One a launch could not start again is still this chat's task (#1497):
                    // it is told where it stands, at once, and not that the task is not its
                    // own. Its report comes if the person ends it.
                    return match crate::unstarted::standing(&held, asked.chat, of) {
                        Some((name, state)) => task(Answered::Waited {
                            of,
                            name,
                            what: Waited::Running { state },
                        }),
                        // A task that finished before this app started is answered from its
                        // dispatch record (#5754, #1463).
                        None => match report_on_disk(&held, asked.chat, of) {
                            Some((name, report)) => task(Answered::Waited {
                                of,
                                name,
                                what: Waited::Reported {
                                    report: Box::new(report),
                                },
                            }),
                            None => no(why),
                        },
                    };
                };
                return task(Answered::Waited {
                    of,
                    name: gone.name.clone(),
                    what: match &gone.report {
                        Some(report) => Waited::Reported {
                            report: Box::new(report.clone()),
                        },
                        None => Waited::Ended,
                    },
                });
            }
        };
        if parked.is_none() {
            match tasks.park(asked.chat, false) {
                Ok(place) => parked = Some(place),
                Err(why) => return no(why),
            }
        }
        let seen = seen(&held, of);
        let hung_up = held.hooks().asker_gone(connection);
        // **A hibernated task sends nothing until it is woken** (SC-4j, #7639): answered at
        // once, never waited out. Not an end: no *ended without a report* is said of it.
        // With why its last wake was refused, where one was, so the asking chat is not told
        // again that a tell wakes it.
        let hibernated = held.hibernated().of(of).map(|_| Waited::Hibernated {
            not_woken: held.hibernated().why_not_woken(of),
        });
        let mut ledger = tasks.ledger();
        let ended = ledger.waited(of, &from, seen).or(hibernated).or_else(|| {
            (hung_up || Instant::now() >= until).then(|| Waited::Running {
                state: said_of(&held, of, ledger.state(of, &from, seen)),
            })
        });
        if let Some(what) = ended {
            drop(ledger);
            // A report the app no longer holds in memory, after a restart or once a turn read
            // it, is the one its dispatch record keeps (#5754, #1463).
            let what = match what {
                Waited::AlreadyRead => report_on_disk(&held, asked.chat, of).map_or(
                    Waited::AlreadyRead,
                    |(_, report)| Waited::Reported {
                        report: Box::new(report),
                    },
                ),
                what => what,
            };
            return task(Answered::Waited { of, name, what });
        }
        // The project is let go of while this sleeps: only the ledger is kept.
        drop(held);
        let left = until.saturating_duration_since(Instant::now());
        let _ = tasks
            .moved
            .wait_timeout(ledger, left.min(A_WAIT_LOOKS_EVERY))
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// **The report task `of` sent chat `asker`, read from the task's dispatch record** (#5754,
/// #1463): what a wait answers where the app no longer holds the report's text. The asking
/// chat is matched by its id, or the id of the chat it resumed, never its number alone.
fn report_on_disk(
    held: &Held,
    asker: u32,
    of: u32,
) -> Option<(String, purlis_core::handback::Handback)> {
    let resumed_from = held
        .chats()
        .recorded_chat(asker)
        .and_then(|chat| chat.identity.resumed_from);
    let asker = crate::dispatches::chat_ref(held, asker)?;
    let records = purlis_core::dispatchrecord::list(held.root());
    purlis_core::dispatchrestart::report_on_disk(
        held.root(),
        &records,
        &asker,
        resumed_from.as_deref(),
        of,
    )
}

/// The tasks under chat `asker`: the ones still open, in the order they were started, then
/// the ones that have finished and are still listed.
///
/// **One list, read from the one place that says which chats those are and where each stands**
/// ([`crate::handoff::persona_chats`], #1443, D-T59-j2): what closing the chat asks about, what
/// the window marks a task with and what `purlis dispatch list` prints are the same chats in
/// the same words. A task the chat dispatched itself says more where the app knows more: that
/// it is idle, cancelling, asking this chat a question, or how it reported. A task the person
/// started from this chat is listed too, by name and standing, and marked as theirs:
/// the list gives the chat nothing over it ([`dispatched::owned`]).
///
/// **The store is read once for the whole list** (felt speed round 2): every row's record, the
/// finished rows and the ones a launch could not start again are answered from one
/// [`purlis_core::dispatchrecord::Ledger`], which reads the running records and, of the ended
/// ones, only those this chat asked for. How long each step took is in what it returns.
fn list(held: &Held, asker: u32) -> (Vec<Row>, ListSteps) {
    use crate::handoff::PersonaChatState;

    let started = std::time::Instant::now();
    let now = SystemTime::now();
    let store = purlis_core::dispatchrecord::ledger(held.root());
    let open = held.chats().open_now();
    let mut rows: Vec<Row> = crate::handoff::persona_chats(held, asker)
        .into_iter()
        .filter_map(|listed| {
            let open = open.iter().find(|open| open.session == listed.session)?;
            let from = open.from.as_ref()?;
            // Where it works on a branch of its own, by the dispatch's record (#1453). Read
            // before the ledger is taken: it asks the chats, and reads a file.
            let branch = crate::dispatches::branch_listed(held, &store, listed.session);
            // And asked before it too: a stop is decided under a lock of its own.
            let being_stopped = held.stopping().is_stopping(listed.session);
            // purlis's stop at a limit says so, never "by the person" (#1512).
            let at_a_limit = held.stopping().limit_of(listed.session);
            // Whether its program runs, by the board (#3900). Asked before the ledger is
            // taken, as all of the chat's standing is: no other ask waits on the ledger's lock
            // while the board and the chats are asked.
            let seen_now = seen(held, listed.session);
            let running = !seen_now.ended;
            // Its notes that wait in purlis's queue (#8260): read off disk, so before the
            // ledger is taken too.
            let notes_waiting = held.hooks().socket().and_then(|socket| {
                dispatched::NotesWaiting::of(
                    purlis_core::dispatchqueue::notes_waiting(socket, listed.session),
                    jiff::Timestamp::now().as_second(),
                )
            });
            let ledger = held.tasks().ledger();
            let own = dispatched::owned(asker, listed.session, Some(from)).is_ok();
            let state = match (own, listed.state) {
                // The person is stopping it (#1488): said first, whoever's task it is.
                _ if being_stopped => match at_a_limit {
                    Some(reached) => dispatched::being_stopped_as(reached),
                    None => dispatched::BEING_STOPPED.to_owned(),
                },
                // Waiting on the person, by the board or by an ask the app holds open: the
                // standing knows both, and is the word for it. A cancel under way is said
                // first: that is what this chat asked for.
                // Asked of the hold this row is built under: the ledger's lock is not one a
                // thread may take twice.
                (true, PersonaChatState::WaitingOnOperator)
                    if !ledger.cancelling(listed.session) =>
                {
                    listed.said.clone()
                }
                (true, _) => said_of(
                    held,
                    listed.session,
                    ledger.state(listed.session, from, seen_now),
                ),
                (false, _) => listed.said.clone(),
            };
            let last_note = ledger.last_note(listed.session);
            Some(Row {
                chat: listed.session,
                name: listed.name,
                persona: listed.persona,
                place: open
                    .workspace
                    .clone()
                    .map_or(Place::PlaneRoot, Place::Workspace)
                    .word()
                    .to_owned(),
                state,
                age_secs: ledger.age(listed.session, now).map(|age| age.as_secs()),
                by_person: !own,
                branch: branch.as_ref().map(|(branch, _)| branch.clone()),
                branch_stands: branch.map(|(_, stands)| stands),
                notes_waiting,
                finished: false,
                // A long-running task, and its last note (#3905).
                long: from.long,
                last_note: last_note.and_then(|note| note.text.clone()),
                noted_secs: last_note.map(|note| note.ago(now).as_secs()),
                waits_to_start: false,
                was: None,
                waiting: None,
                liveness: Some(ledger.liveness(listed.session, running, now)),
            })
        })
        .collect();
    let mut steps = ListSteps {
        rows: started.elapsed(),
        ..ListSteps::default()
    };
    // Then the ones that have finished, whose programs purlis ended (#1485): from their
    // dispatch records, until their rows are cleared or this chat ends.
    let finishing = std::time::Instant::now();
    rows.extend(crate::finished::listed_for(held, asker, &store));
    steps.finished = finishing.elapsed();
    // Then the ones a launch could not start again, by the number each had: waiting on the
    // person, and not somebody else's.
    let unstarting = std::time::Instant::now();
    rows.extend(crate::unstarted::listed_for(held, asker, &store));
    steps.unstarted = unstarting.elapsed();
    // **And the ones whose start is under way** (#8371): what a dispatch of the same name
    // is refused for, so listed by the number a cancel takes, never hidden.
    rows.extend(starting_rows(held, asker));
    // And the ones waiting for disk (#8208), each under its number.
    rows.extend(crate::diskwait::rows(held, asker));
    // **And the ones waiting on the person's answer about the sandbox** (#9842): no chat yet,
    // so no number, but never hidden from the chat that asked for them.
    rows.extend(waiting_on_the_sandbox_rows(held, asker));
    // And the ones nothing brought back at all, orphaned by a restart (#3900), marked so.
    let orphaning = std::time::Instant::now();
    rows.extend(crate::finished::orphans_listed_for(held, asker));
    steps.finished += orphaning.elapsed();
    (rows, steps)
}

/// What a task whose start is under way is said to be doing (#8371).
const BEING_STARTED: &str = "being started";

/// How long after a task was last seen starting a wait on it still looks for what became of it:
/// its start's end is told a moment after its slot is let go (#10245).
const ITS_END_IS_TOLD_WITHIN: Duration = Duration::from_secs(10);

/// What chat `asker`'s task `name` whose start is under way is said to be doing, with the stage
/// its start has reached where the chat is told them (#10245, `crate::startnotes`).
fn being_started(asker: u32, name: &str) -> String {
    match crate::startnotes::stage_of(None, asker, name) {
        Some(stage) => format!("{BEING_STARTED}: {stage}"),
        None => BEING_STARTED.to_owned(),
    }
}

/// Chat `asker`'s own task numbered `of`, while its start is under way. Never one the person
/// asked for from its tab.
fn its_starting_task(held: &Held, asker: u32, of: u32) -> Option<crate::chats::StartingTask> {
    held.chats()
        .starting_tasks_of(asker)
        .into_iter()
        .find(|starting| starting.number == of && !starting.by_person)
}

/// **The rows of chat `asker`'s tasks whose start is under way** (#8371): each under the
/// number its start was dealt, with the name it was reserved under. A cancel of one is
/// carried out as soon as its chat has started.
fn starting_rows(held: &Held, asker: u32) -> Vec<Row> {
    held.chats()
        .starting_tasks_of(asker)
        .into_iter()
        .map(|starting| Row {
            chat: starting.number,
            state: if held.tasks().cancelled_once_started(starting.number) {
                format!("{BEING_STARTED}, cancelled once it has")
            } else {
                being_started(asker, &starting.name)
            },
            name: starting.name,
            persona: starting.persona,
            place: Place::PlaneRoot.word().to_owned(),
            age_secs: None,
            by_person: starting.by_person,
            branch: None,
            branch_stands: None,
            notes_waiting: None,
            finished: false,
            long: false,
            last_note: None,
            noted_secs: None,
            waits_to_start: false,
            was: None,
            waiting: None,
            liveness: None,
        })
        .collect()
}

/// What a task waiting on the person's answer about the sandbox is said to be doing (#9842).
pub(crate) fn waiting_on_the_sandbox(root: u32) -> String {
    format!(
        "waiting on the person's answer about the sandbox, asked on chat {root}'s pane: it has \
         no chat yet, so no chat number, and starts on their answer, or sandboxed once nobody has \
         answered for {} minutes",
        purlis_core::sandbox::passon::WAITS_FOR.as_secs() / 60
    )
}

/// **The rows of chat `asker`'s tasks waiting on a question about the sandbox** (#9842), each
/// under chat 0: no chat has started for it, so a wait has no number to take. Each carries its
/// number in the question, which a cancel takes (#9940).
fn waiting_on_the_sandbox_rows(held: &Held, asker: u32) -> Vec<Row> {
    held.chats()
        .pass_on()
        .waiting_of(asker)
        .into_iter()
        .map(|waiting| Row {
            chat: 0,
            name: waiting.name,
            persona: waiting.persona,
            place: Place::PlaneRoot.word().to_owned(),
            state: waiting_on_the_sandbox(waiting.root),
            age_secs: None,
            by_person: false,
            branch: None,
            branch_stands: None,
            notes_waiting: None,
            finished: false,
            long: false,
            last_note: None,
            noted_secs: None,
            waits_to_start: true,
            was: None,
            waiting: Some(waiting.id),
            liveness: None,
        })
        .collect()
}

impl Tasks {
    /// Whether task `task`, whose start is under way, is to be cancelled once it has started.
    fn cancelled_once_started(&self, task: u32) -> bool {
        self.cancel_once_started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&task)
    }
}

/// **Chat `asker`'s list, shared with a list of its that is under way** (felt speed round 2):
/// a chat that asks again while its last list is still being answered (one had sixteen in
/// flight at once, each reading the store) waits for that one and is given its rows, so a
/// chat's lists cost one reading of the store at a time however many it sends.
fn listed_once(held: &Held, asker: u32) -> (Vec<Row>, ListSteps) {
    let tasks = held.tasks();
    let in_flight = tasks.list_in_flight(asker);
    let mut ran = false;
    let (rows, steps) = in_flight
        .get_or_init(|| {
            ran = true;
            list(held, asker)
        })
        .clone();
    if ran {
        tasks.list_landed(asker, &in_flight);
    }
    (
        rows,
        ListSteps {
            shared: !ran,
            ..steps
        },
    )
}

/// How long a list's steps took (felt speed round 2), said where the ask was slow.
#[derive(Debug, Clone, Copy, Default)]
struct ListSteps {
    /// The open rows.
    rows: std::time::Duration,
    /// The finished rows, and the ones orphaned by a restart.
    finished: std::time::Duration,
    /// The ones a launch could not start again.
    unstarted: std::time::Duration,
    /// Whether these rows were another list's of the same chat, under way when this one came.
    shared: bool,
}

/// A chat's list under way, which a list of its that comes meanwhile waits for and shares.
type InFlight = Arc<std::sync::OnceLock<(Vec<Row>, ListSteps)>>;

/// Task `task`'s liveness now (#3900), as its asking chat's list and roster say it.
pub(crate) fn liveness(held: &Held, task: u32) -> purlis_core::dispatchliveness::Liveness {
    let running = !seen(held, task).ended;
    held.tasks()
        .ledger()
        .liveness(task, running, SystemTime::now())
}

/// Cancels task `of` for the chat that dispatched it: the cancel is recorded, and its turn is
/// ended and it is asked for a short report as soon as purlis may send its pane anything.
///
/// **By the stop machine** (#1459, `crate::stopping::cancel`): one bounded turn to report, then
/// its end, as the person's stop gives a task, but for who may ask and what the asking chat is
/// told: its report, as `cancelled`.
fn cancel(held: &Held, asker: u32, of: u32) -> Result<Answer, String> {
    let (name, nobody_to_ask) = {
        // Under the lock a report is taken under, so a cancel and a report in flight land in
        // one order: either the task has reported and the cancel is refused, or the cancel is
        // recorded first and the report is delivered as cancelled.
        let deciding = held.chats().deciding();
        let (from, name) = match owned(held, asker, of) {
            Ok(owned) => owned,
            Err(why) => {
                drop(deciding);
                return cancel_not_open(held, asker, of).unwrap_or_else(|| {
                    Err(or_finished(held, asker, of, why, "nothing to cancel"))
                });
            }
        };
        // The person is stopping it already: that ends it and tells this chat, and a chat in
        // a stop is not cancelled as well (D-T59-j3).
        if held.stopping().is_stopping(of) {
            return Err(match held.stopping().limit_of(of) {
                Some(reached) => dispatched::being_stopped_at_a_limit(&name, of, reached),
                None => dispatched::being_stopped(&name, of),
            });
        }
        // The person has typed in it: it is theirs (#3785, ruled 2026-10-29), as a close is
        // refused for it.
        if stepped_in(held, of) || held.tasks().ledger().keyed(of) {
            return Err(dispatched::the_person_typed_in(&name, of, "cancel"));
        }
        // A task that reported while its program still runs is cancelled too (#3899).
        let seen = seen(held, of);
        let began = held.tasks().ledger().cancel(of, &name, &from, seen)?;
        // One waiting on its request with no program running is asked for no report: its wait
        // ends now, and it is woken for nothing (#10636).
        let nobody_to_ask =
            from.report.request().is_some() && (seen.ended || hibernated_or_in_flight(held, of));
        if began && !nobody_to_ask {
            crate::stopping::cancel(held, of, &deciding);
        }
        (name, began && nobody_to_ask)
    };
    if nobody_to_ask {
        cancelled_without_a_report(held, of);
    }
    // What the cancel asks for, carried out with the lock let go.
    held.stops_carry_on();
    Ok(task(Answered::Cancelling { of, name }))
}

/// **Cancelled task `task` ended its cancel's turn without a report, having reported before
/// the cancel** (#3899): its report stands, and its program is ended as a task's is at its
/// report, once that turn has settled, on a thread of this module's own ([`end_look_after`]).
/// Nothing for a task that is not such a one.
///
/// **One that waited on its request had not ended** (#10636): its wait ends here, whether or not
/// its program runs, and its dispatch record ends as cancelled.
pub(crate) fn cancelled_without_a_report(held: &Held, task: u32) {
    // Only while it is still running after a report, by the one rule (#3899): one that
    // reported in the cancel's turn is ending at that report already, and one whose program
    // has ended has nothing left to end.
    let ended = seen(held, task).ended;
    let ends = {
        // Under the lock a report is taken under: one it sends meanwhile lands first or not at
        // all.
        let _deciding = held.chats().deciding();
        match held.chats().handed_from(task).map(|from| from.report) {
            Some(Owed::Waiting { request }) => wait_cancelled(held, task, request),
            Some(report) if dispatched::still_running_after_report(report, ended) => {
                held.tasks().ledger().cancelled_without_a_report(task)
            }
            _ => false,
        }
    };
    // Whoever cancelled it knows that its wait ended.
    crate::waitback::write_told(held);
    if ends {
        end_look_after(
            held,
            task,
            dispatched::A_TURN_SETTLES_WITHIN,
            Looked::WaitedOut,
        );
    }
}

/// Task `task`, cancelled while it waited on request `request`, waits no more: its dispatch
/// record ends as cancelled, with the words of the last report this app keeps of it. Answers
/// whether its program is now to be ended. Under the caller's hold of the lock a report is taken
/// under.
fn wait_cancelled(held: &Held, task: u32, request: u64) -> bool {
    let said = {
        let mut ledger = held.tasks().ledger();
        if !ledger.cancelled_while_waiting(task) {
            return false;
        }
        ledger.report(task).map(|kept| kept.report.summary.clone())
    };
    crate::dispatches::reported(
        held,
        task,
        purlis_core::dispatchrecord::Outcome::Cancelled,
        &said.unwrap_or_else(|| dispatched::cancelled_while_waiting_on(request)),
        None,
        None,
        None,
    );
    held.chats().owes(task, Owed::Sent);
    true
}

/// **A cancel of chat `asker`'s task `of` that has no chat open here** (#8371), or `None`
/// where `of` is no such task of its:
///
/// - **its start is under way**: the cancel is kept, and carried out as soon as its chat has
///   started ([`started`]); its report reaches the asking chat as `cancelled`, as any
///   cancel's does;
/// - **it waits for disk** (#8208): it leaves the queue, and never starts;
/// - **its chat never started** (its record was written before its folder was cut, and
///   nothing started on it): its dispatch ends now, as one that did not start, which frees its
///   folder for removal.
///
/// **One the person asked for from `asker`'s tab is refused** as an open one is (#1438,
/// #8564 round 2): it is theirs, and `asker` cancels nothing of it.
fn cancel_not_open(held: &Held, asker: u32, of: u32) -> Option<Result<Answer, String>> {
    if let Some(name) =
        crate::diskwait::cancel(held, asker, of, crate::diskwait::CANCELLED_WHILE_IT_WAITED)
    {
        return Some(Ok(task(Answered::Closed {
            of,
            name,
            left: None,
        })));
    }
    if let Some(starting) = held
        .chats()
        .starting_tasks_of(asker)
        .into_iter()
        .find(|starting| starting.number == of)
    {
        if starting.by_person {
            return Some(Err(dispatched::asked_by_the_person(of)));
        }
        let kept = || {
            held.tasks()
                .cancel_once_started
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        kept().insert(of);
        // Its start may have ended between the look and the keeping, before [`started`]
        // could find the cancel: where it is no longer starting and the cancel is still kept,
        // it is carried out here, on the chat as it now stands.
        let (_, starting_now) = held.chats().numbers_held();
        if !starting_now.contains(&of) && kept().remove(&of) {
            return Some(cancel(held, asker, of));
        }
        return Some(Ok(task(Answered::Cancelling {
            of,
            name: starting.name,
        })));
    }
    let never = crate::finished::never_started(held, asker, of)?;
    if never.by_person {
        return Some(Err(dispatched::asked_by_the_person(of)));
    }
    let (id, name) = (never.id, never.name);
    let ended = purlis_core::dispatchrecord::did_not_start(
        held.root(),
        &id,
        CANCELLED_BEFORE_IT_STARTED,
        1,
        jiff::Timestamp::now(),
    );
    Some(match ended {
        Ok(_) => Ok(task(Answered::Closed {
            of,
            name,
            left: None,
        })),
        Err(why) => Err(format!(
            "purlis could not end the dispatch of '{}' (chat {of}): {why}. The Dispatches \
             tab shows it.",
            purlis_core::personas::one_line(&name)
        )),
    })
}

/// Why a task cancelled before its chat started did not start (#8371), as its row says it.
const CANCELLED_BEFORE_IT_STARTED: &str =
    "the chat that dispatched it cancelled it before its chat started";

/// The app started the persona chat `task`. **A cancel asked while its start was under way**
/// (#8371) is carried out now.
pub fn started(held: &Held, task: u32) {
    held.tasks().ledger().started(task, SystemTime::now());
    crate::turnfeed::task_started(held, task);
    let cancelled = held
        .tasks()
        .cancel_once_started
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&task);
    // For the chat its record names as its asker now: a restart of the chat that cancelled it
    // moved that to the chat started in its place (#8564 round 2).
    let asker = cancelled
        .then(|| held.chats().handed_from(task))
        .flatten()
        .map(|from| from.chat);
    if cancelled && asker.is_none() {
        tracing::info!(
            "purlis: a task cancelled while it started has no record of the chat that asked \
             for it, so its cancel could not be carried out"
        );
    }
    // On a thread of its own: a start is said here under locks a cancel takes too.
    if let Some(asker) = asker {
        let held = held.weak();
        std::thread::spawn(move || {
            if let Some(held) = held.upgrade()
                && let Err(why) = cancel(&held, asker, task)
            {
                tracing::info!(
                    "purlis: a task cancelled while it started could not be cancelled ({why})"
                );
            }
        });
    }
}

/// Chat `task` was put back by a launch (#1463): where it is a dispatch's running task among
/// `records`, the ledger keeps the start its record says, so its row says its age again. And
/// where it is a task, how it came back (#3900): `kept` that its program ran on in the session
/// host and was reattached, else that the restart ended it and it was started again; `None` for
/// one that waits on its request asleep (#10653), which no start brought back.
pub fn brought_back(
    held: &Held,
    task: u32,
    records: &[purlis_core::dispatchrecord::Record],
    kept: Option<bool>,
) {
    use purlis_core::dispatchliveness::Restart;
    let is_a_task = held
        .chats()
        .handed_from(task)
        .is_some_and(|from| from.mode == Mode::Task);
    let Some(me) = crate::dispatches::chat_ref(held, task) else {
        return;
    };
    let record = records.iter().find(|record| {
        record.running() && purlis_core::dispatchrecord::same_chat(&record.worker.chat, &me)
    });
    if record.is_none() && !is_a_task {
        return;
    }
    let restart = match kept {
        Some(true) => Restart::KeptRunning,
        Some(false) => Restart::StartedAgain,
        None => Restart::StartedHere,
    };
    question_brought_back(held, task);
    let mut ledger = held.tasks().ledger();
    ledger.brought_back(task, record.map(|record| record.started.as_str()), restart);
    if record
        .and_then(|record| record.waits.as_ref())
        .is_some_and(|waits| waits.fix_owed)
    {
        ledger.still_owes_a_fix(task);
    }
    // The last note it sent is on its record, which a restart keeps (#3900): it was heard from
    // then, though not by this app. What it ran is kept in memory only. And its list row says
    // that note again, with its words where the record kept them (#3956).
    if let Some(note) = record.and_then(purlis_core::dispatchrecord::last_note_of) {
        let at = SystemTime::from(note.at);
        ledger.heard_doing(task, purlis_core::dispatchliveness::Did::SentANote, at);
        ledger.noted_before(task, note);
    }
}

/// **Task `task` is back from a restart** (#4553): what it had open is open again, where it
/// stood, and its asking chat is told of it again if it has not had it, since a line it was due
/// died with the last run.
pub fn question_brought_back(held: &Held, task: u32) {
    let key = key(held, task);
    let me = crate::dispatches::chat_ref(held, task);
    // Asked only where the record of questions could not say: it reads the dispatch records.
    let asked = || {
        me.as_ref().is_some_and(|me| {
            purlis_core::dispatchrecord::running(held.root())
                .iter()
                .any(|record| {
                    purlis_core::dispatchrecord::same_chat(&record.worker.chat, me)
                        && purlis_core::dispatchrecord::asked_and_unanswered(&record.talk)
                })
        })
    };
    let mut ledger = ledger(held);
    let back = ledger
        .talk
        .restored(task, &key, held.root(), now_secs(SystemTime::now()), &asked);
    if back == dispatchtalk::Restored::Open
        && ledger.talk.handed_at(task).is_none()
        && let Some(asker) = ledger.talk.asked_of(task)
    {
        ledger.landed(asker, Landed::Question(task));
    }
}

/// A launch has put back the tasks with the keys `back`: a question kept for any other closes,
/// its task having ended, and is said (#4553).
pub fn only_these_came_back(held: &Held, back: &[String]) {
    ledger(held).talk.only_these_came_back(back);
    look_at_questions(held);
}

/// **Each asking chat that has a question it was never handed is told** (#4553): the line it was
/// due died with the last run, and an idle chat would otherwise have no turn to see it. Typed
/// where it may be typed one; else it reaches the chat when it next moves.
pub fn askers_told_again(held: &Held) {
    let askers = ledger(held).talk.askers_not_handed();
    for asker in askers {
        tell_the_chat(held, asker);
    }
}

/// Seconds since 1970 at `at`.
fn now_secs(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Whether the chat that asked cancelled `task`.
pub fn was_cancelled(held: &Held, task: u32) -> bool {
    held.tasks().ledger().cancelled(task)
}

/// Task `task`'s report was delivered for the chat `asker`: left in `file` for its next turn
/// where that chat is open. A command waiting on it has it now. **Nothing is typed here**: it
/// is called under the lock a report is taken under, and [`told_or_settled`] follows once that is let
/// go.
pub fn reported(
    held: &Held,
    task: u32,
    asker: u32,
    report: purlis_core::handback::Handback,
    file: Option<std::path::PathBuf>,
) {
    crate::turnfeed::task_reported(held, task, asker, &report);
    held.tasks().ledger().reported(task, asker, report, file);
    held.tasks().changed();
}

/// Task `task`'s report was kept for its workspace, because the chat that asked, `asker`, has
/// gone (#1510, V100-64): a command waiting on it has it now, and **its program is to be
/// ended, as a task's whose report reached its chat** (`Ledger::reported_with_its_asker_gone`).
/// Decided from what this app holds of the delivery it just made, never from a record on
/// disk. Under the lock a report is taken under, as [`reported`] is.
pub fn reported_with_its_asker_gone(
    held: &Held,
    task: u32,
    asker: u32,
    report: purlis_core::handback::Handback,
) {
    held.tasks()
        .ledger()
        .reported_with_its_asker_gone(task, asker, report);
    held.tasks().changed();
}

/// **Task `task` reported while it waits on its request** (#10641): as [`reported`], with `file`
/// none where the chat that asked has gone, and it ends nothing.
pub fn reported_while_waiting(
    held: &Held,
    task: u32,
    asker: u32,
    report: purlis_core::handback::Handback,
    file: Option<std::path::PathBuf>,
) {
    if file.is_some() {
        crate::turnfeed::task_reported(held, task, asker, &report);
    }
    held.tasks()
        .ledger()
        .reported_while_waiting(task, asker, report, file);
    held.tasks().changed();
}

/// Whether task `task` has a question open with the chat that dispatched it: asked, and not
/// answered yet. What its row in the window says it is waiting on (#1484).
pub fn asks_its_asker(held: &Held, task: u32) -> bool {
    held.tasks().ledger().talk.asks(task).is_some()
}

/// **What chat `chat` waits on that is not the person** (#1491), by this project's own
/// records at this moment: how many tasks below it, at any depth, still owe their report
/// ([`crate::handoff::owing_below`]); whether it is a task paused on a question to the chat
/// that dispatched it, while that chat is open and its program runs; whether it is a task that
/// chat waits on at all (#6036); and whether a line of
/// purlis's own is about to start a turn of it (`Ledger::line_coming`).
///
/// Takes the chats, the board and the ledger in turn and holds none across another: never
/// called with the board held.
pub fn waits(held: &Held, chat: u32) -> purlis_core::state::Waits {
    waits_as(held, chat, false)
}

/// [`waits`], asked as chat `chat`'s own turn ends where `turn_ends`: what the board is told
/// as that end is applied (`purlis_core::state::Board::reported_while`), so it raises no
/// needs-you item while the next move is a task's, the asking chat's, or a turn purlis is
/// about to start.
pub fn waits_as(held: &Held, chat: u32, turn_ends: bool) -> purlis_core::state::Waits {
    let tasks = crate::handoff::owing_below(held, chat).len();
    // Read off the ledger before the turn that begins makes it forget (#4562), and off the board
    // as it stands before that turn: its own work may be out after its wait lapsed (#4647).
    let own_work = held.board().glance(chat).wakes_on_its_own_work;
    let background_turn = held.tasks().ledger().background_turn(chat, own_work);
    // Only while it still owes its report, and only while the chat it asked can answer: a
    // question to a chat that has closed, or whose program has ended, is nobody's.
    let its_asker = held
        .chats()
        .owed_task_report(chat)
        .is_some_and(|from| asks_its_asker(held, chat) && !seen(held, from.chat).ended);
    // A task reports to the chat that dispatched it (ADR 0107), so the end of any turn of its
    // is that chat's next move, while that chat can make one (#6036). Not a task the person
    // asked for from a chat's tab: that one is theirs.
    let its_dispatcher = held.chats().handed_from(chat).is_some_and(|from| {
        from.mode == Mode::Task && !from.by_person && !seen(held, from.chat).ended
    });
    // A chat the person is stopping, or its own chat cancelling, is typed that stop's line and
    // no other.
    let line_coming = !held.stopping().in_its_last_turn(chat)
        && held
            .tasks()
            .ledger()
            .line_coming(chat, seen(held, chat), turn_ends);
    // A sandbox block's Notice raised in the turn that ends asks the person (#1663, #3878).
    let on_a_notice = turn_ends && {
        let glance = held.board().glance(chat);
        held.chats()
            .blocks()
            .waits_on_a_notice(chat, glance.turns, true)
    };
    purlis_core::state::Waits {
        tasks: u32::try_from(tasks).unwrap_or(u32::MAX),
        its_asker,
        its_dispatcher,
        line_coming,
        on_a_notice,
        background_turn,
        // Stamped as the report is applied (`hooks::waits_at`).
        now: 0,
    }
}

/// **Whether the end of turn held for chat `chat` is the person's now, and if it is, makes
/// it the needs-you item** (#1491). The one place a held end is released: the board holds
/// one for `chat`, nothing is left for it to wait on by the project's records ([`waits`]),
/// and no line of purlis's own is about to start a turn of it.
///
/// **Asked wherever what a chat waits on may have gone**, for that chat and every chat above
/// it ([`settle_above`]): a task reported, was stopped, was closed, died or was ended; a
/// question was answered or the chat it was put to went; the chat's own turn ended; and the
/// line typed into it was never taken. It reads and never types, so it may be called under
/// the lock a report is taken under.
///
/// The rule it keeps: a chat that needs the person is never left idle with no hand.
pub fn settle(held: &Held, chat: u32) {
    // Two statements: the board is let go before the records are read, which read it too.
    let holds = held.hooks().board().held(chat);
    if !holds || waits(held, chat).on_something() {
        return;
    }
    held.rested(chat);
}

/// [`settle`], for chat `chat` and every chat above it by task links: a task far below may
/// have been the last thing each of them waited on. Each chat once, and no deeper than a
/// chain may go.
pub fn settle_above(held: &Held, chat: u32) {
    let mut at = Some(chat);
    let mut seen_already = Vec::new();
    while let Some(one) = at {
        if seen_already.contains(&one)
            || seen_already.len() > purlis_core::dispatchdecision::DEEPEST as usize
        {
            break;
        }
        seen_already.push(one);
        settle(held, one);
        at = held
            .chats()
            .handed_from(one)
            .filter(|from| from.mode == Mode::Task)
            .map(|from| from.chat);
    }
}

/// **The person answered an Ask of chat `chat`'s in the window** (#10092): purlis's one line
/// for it is kept for the chat's next turn, and a chat waiting for that answer is typed
/// purlis's line, so its hook hands it over and it carries on by itself; a chat at work is
/// typed it as its turn ends ([`moved`]). It is the answer's own words that reach the chat,
/// never the line: an Allow says retry, and a Keep blocked or Keep off says don't.
///
/// **Woken on a thread of its own** ([`wake_later`]): an answer is told from under the locks
/// of the Ask it answers, and nothing is typed into a pane under them.
pub fn ask_answered(held: &Held, chat: u32, outcome: purlis_core::askoutcome::Outcome) {
    if held.tasks().ledger().ask_answered(chat, outcome) {
        wake_later(held, vec![Wake::Tell(chat)]);
    }
}

/// **Hands chat `chat` a message the person sent it from their paired phone** (#9764), at the
/// turn purlis's own line starts, by the chat's own hook, as the person's words in the window
/// are: quoted as data inside purlis's own words. Nothing of the message is ever typed.
///
/// **Done only once the chat has it.** A chat at work, or showing a prompt, is sent nothing,
/// since the turn the phone saw is not the one it would reach. A message the chat has not taken
/// within [`HANDED_WITHIN`] is taken back, so nothing kept only in this window's memory is ever
/// said to be sent, and a later try is a message of its own.
///
/// `action` is the phone's own id of what it asked for, where its host named one (#10351).
pub fn from_a_phone(
    held: &Held,
    chat: u32,
    text: String,
    action: Option<String>,
) -> purlis_session_protocol::asks::AskOutcome {
    use purlis_session_protocol::asks::AskOutcome;
    let glance = held.board().glance(chat);
    if glance.in_its_turn() || glance.asking {
        // A turn nobody typed runs over a wait on the person, which the phone rightly shows
        // through it (#4562): the refusal says both.
        let waits_through_it = !glance.asking && held.hooks().board().background_turn(chat);
        let why = if waits_through_it {
            "this chat works in the background now, so nothing was sent. It still waits for you: \
             send it again in a moment"
        } else {
            "this chat is at work, so nothing was sent. Send it once the chat waits for you"
        };
        return AskOutcome::Refused {
            why: why.to_owned(),
        };
    }
    if let Some(why) = takes_none_from_a_phone(held, chat) {
        return AskOutcome::Refused { why };
    }
    // Kept as sent before the line that starts its turn is typed, so that turn finds it waiting.
    let (number, sent) = crate::turnfeed::from_a_phone(held, chat, text, action);
    let came_to = match told(held, chat) {
        // Its prompt is read as the line is typed too: where it is not empty then, the message is
        // taken back at once, unless the chat has it all the same. **What it came to is asked
        // once**: a message taken back is waited on no more, so a second answer is of nothing.
        Err(not_empty) => {
            match crate::turnfeed::phone_message_came_to(held, chat, number, sent.as_ref(), true) {
                Some(purlis_core::dispatched::PhoneMessage::TakenBack) | None => {
                    // What else keeps a phone's message out by now, a program that ended say, is
                    // told before what the prompt held.
                    return AskOutcome::Refused {
                        why: takes_none_from_a_phone(held, chat)
                            .unwrap_or_else(|| refused_by_its_prompt(not_empty)),
                    };
                }
                Some(came_to) => came_to,
            }
        }
        Ok(_) => handed_or_out_of_time(held, chat, number, sent.as_ref()),
    };
    match came_to {
        purlis_core::dispatched::PhoneMessage::Handed => AskOutcome::Done {},
        purlis_core::dispatched::PhoneMessage::TakenBack => AskOutcome::Refused {
            why: "the chat did not take the message in time, so nothing was sent. Send it again \
                  once the chat waits for you"
                .to_owned(),
        },
        // Neither sent nor refused: the phone looks at the chat before it sends again.
        purlis_core::dispatched::PhoneMessage::OnItsWay => AskOutcome::NotKnown {},
    }
}

/// Waits for what the message from a phone kept for chat `chat` as `number` comes to, no longer
/// than [`HANDED_WITHIN`].
fn handed_or_out_of_time(
    held: &Held,
    chat: u32,
    number: u32,
    sent: Option<&crate::turnfeed::Sent>,
) -> purlis_core::dispatched::PhoneMessage {
    let until = std::time::Instant::now() + HANDED_WITHIN;
    // Done only where the chat's hook read it: one no longer kept for another reason (its line
    // not taken, its chat closed) was never handed over.
    loop {
        // Out of time, it is taken back under the hold the hook hands it under: the chat has it,
        // it never will, or the line typed for it is still to start its turn, which then hands
        // it over.
        let out_of_time = std::time::Instant::now() >= until;
        if let Some(came_to) =
            crate::turnfeed::phone_message_came_to(held, chat, number, sent, out_of_time)
        {
            return came_to;
        }
        std::thread::sleep(HANDED_LOOKED_AT_EVERY);
    }
}

/// **Why chat `chat`, at rest, can be handed no message from a phone now, however long it is
/// waited for**: what the phone is told at once, with what to do about it. None where purlis's
/// line can be typed into it, or can once it is heard from, as a chat that is still starting is.
///
/// Only a prompt known to be empty takes the line ([`InPrompt`], ADR 0139 as amended
/// 2026-12-26). Read from the keys followed on this computer, by the window or, where it did not
/// follow them from the chat's start, by the session host; never from what the terminal shows.
/// The chat itself takes the person's own line there all the same, which is what each refusal says
/// to send.
fn takes_none_from_a_phone(held: &Held, chat: u32) -> Option<String> {
    if hibernated_or_in_flight(held, chat) {
        return Some(
            "this chat is hibernated, so nothing was sent. Resume it on your computer, then send \
             it again"
                .to_owned(),
        );
    }
    if held.stopping().in_its_last_turn(chat) {
        return Some("this chat is being stopped, so nothing was sent".to_owned());
    }
    if seen(held, chat).ended {
        return Some(
            "this chat's program has ended, so nothing was sent. Start it again on your \
             computer, then send it again"
                .to_owned(),
        );
    }
    match held.left_in_prompt_for_a_phone(chat) {
        (InPrompt::Nothing, _) => None,
        (left, cause) => Some(refused_by_its_prompt(NotEmpty::Holds(left, cause))),
    }
}

/// What a phone is told of a chat whose prompt is not known to be empty, for `not_empty`.
fn refused_by_its_prompt(not_empty: NotEmpty) -> String {
    let (left, cause) = match not_empty {
        NotEmpty::Holds(left, cause) => (left, cause),
        NotEmpty::BeingTypedIn => {
            return "this chat is being typed in on your computer, so nothing was sent. Send it \
                    again in a moment"
                .to_owned();
        }
        NotEmpty::NotAsked => {
            return "this chat is still taking what was sent to it before, so nothing was sent. \
                    Send it again in a moment"
                .to_owned();
        }
    };
    let why = match left {
        InPrompt::Words => {
            "this chat has words not sent on your computer, so nothing was sent. Open the chat \
             there and press Enter to send them or Backspace to delete them, then send it again"
        }
        // Backspace takes back the person's own words, and never says that this went.
        InPrompt::PutThere => {
            "this chat has a prompt waiting to be sent on your computer, so nothing was sent. \
             Open the chat there and press Enter to send it or Ctrl+C to clear it, then send \
             yours again"
        }
        InPrompt::NotSeen => {
            "after a restart purlis does not know what is typed in this chat on your computer, so \
             nothing was sent. Open the chat there and send it a message, then send yours again"
        }
        // Only a line sent there, and its turn, make it known again.
        InPrompt::Nothing | InPrompt::NotKnown => return not_known(cause),
    };
    why.to_owned()
}

/// What a phone is told of a chat whose prompt is not known to be empty: why, and what makes it
/// known. **Within the 200 characters the session host keeps of a refusal**, so what to do is
/// never what is cut.
pub(crate) fn not_known(cause: crate::smartclose::Unsure) -> String {
    format!(
        "Nothing was sent: the prompt may not be empty, as {}. {}.",
        cause.said(),
        cause.cleared_by()
    )
}

/// How long a message from a phone waits for its chat's hook to take it: well inside the host's
/// own wait for the window's answer, so the window's answer is always the one the phone hears.
const HANDED_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

/// How often a message from a phone is looked at while it waits to be taken.
const HANDED_LOOKED_AT_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// **Chat `chat` may now be told what was left for its next turn**: typed purlis's one line,
/// where it may be sent one. Never called under `Chats::deciding()`.
///
/// Then it and every chat above it are looked at as chats that may have nothing left to wait
/// on ([`settle_above`]): where no line was typed, a held end of turn is the person's once
/// nothing will prompt the chat. Where one was, the chat is about to work, and a clock looks
/// again if its harness never takes the line ([`line_typed_into`]).
pub fn told_or_settled(held: &Held, chat: u32) {
    tell_the_chat(held, chat);
    settle_above(held, chat);
}

/// The line typed into chat `chat` was given its time and no turn began on it: its harness
/// had something open that no hook reports. The chat is no longer about to work, and is
/// looked at as one nothing will prompt ([`settle`]). Nothing where a turn did begin.
pub fn line_not_taken(held: &Held, chat: u32) {
    // One hold of the ledger for both, so no turn begins in between and takes what was let go of
    // for delivered.
    let waited = {
        let mut ledger = held.tasks().ledger();
        let waited = ledger.line_not_taken(chat);
        if waited {
            ledger.keep_turns(|turns| turns.none_sent(chat));
        }
        waited
    };
    if waited {
        settle_above(held, chat);
        // No hook says a line lapsed: a waiting task kept awake for it is at rest now.
        rest_later(held, chat);
    }
}

/// purlis typed its line into chat `chat`: in the time a typed line is taken within, the chat
/// is looked at again ([`line_not_taken`]). On a thread of its own, holding the project
/// weakly. A test turns the clock on where it means the time to pass (`Tasks::on_the_clock`),
/// and calls [`line_not_taken`] itself otherwise.
fn line_typed_into(held: &Held, chat: u32) {
    #[cfg(test)]
    if !held
        .tasks()
        .clocked
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let held = held.weak();
    let _ = std::thread::Builder::new()
        .name("purlis-line-taken".into())
        .spawn(move || {
            std::thread::sleep(dispatched::A_LINE_IS_TAKEN_WITHIN);
            if let Some(held) = held.upgrade() {
                line_not_taken(&held, chat);
            }
        });
}

/// **Task `task`'s report is delivered: its program is now to be ended** (#1485). Called once
/// the lock the report was taken under is let go, by whoever took it. It ends nothing itself:
/// it looks once, for a task whose turn is already over, and sets the bound on how long the
/// rest may take ([`dispatched::ends_within`]).
pub fn delivered(held: &Held, task: u32) {
    if !held.tasks().ledger().ending(task) {
        return;
    }
    end_look_after(
        held,
        task,
        dispatched::ends_within(seen(held, task)),
        Looked::WaitedOut,
    );
    end_look(held, task, Looked::Moved);
}

/// **The end of task `task` stands down, for good**: a Smart close of it is beginning, which is
/// a turn of its own that the pending end must not cut. As for a key of the person's
/// ([`person_typed`]). Nothing where it was not one to end.
pub fn stand_down(held: &Held, task: u32) {
    if held.tasks().ledger().end_stood_down(task) {
        crate::finished::taken_over(held, task);
    }
}

/// What the person is looking at changed (another chat was brought in front, a tab was
/// switched to another chat of its session, or a pane was added to or taken out of a tab):
/// every task whose end was held is looked at again, since one of them may have been held
/// because the person had it in front of them.
pub fn front_moved(held: &Held) {
    let held_back = held.tasks().ledger().held_back();
    for task in held_back {
        end_look(held, task, Looked::Moved);
    }
}

/// Looks at task `task`, which has reported, and does the next thing toward ending its
/// program (`Ledger::end_step`). `looked` says why it is looked at.
///
/// **The end is only ever made here on a thread this module started**
/// ([`end_look_after`]): a look for [`Looked::Moved`] answers at most "settle", so the thread
/// that heard a hook or a program's end never closes a chat.
pub(crate) fn end_look(held: &Held, task: u32, looked: Looked) {
    end_look_reading(held, task, looked, &is_held_back);
}

/// [`end_look`], reading whether the task is held back with `held_back`: [`is_held_back`] in
/// the app, and a read a test can make change between the look's two reads of it.
pub(crate) fn end_look_reading(
    held: &Held,
    task: u32,
    looked: Looked,
    held_back: &dyn Fn(&Held, u32) -> bool,
) {
    if !held.tasks().ledger().ending(task) {
        return;
    }
    // The person's stop ends it, and says so in its own word; and a quit ends nothing here:
    // the chats it leaves are the ones the next launch reads.
    if held.stopping().is_stopping(task) || held.chats().ending() {
        return;
    }
    let seen = seen(held, task);
    // Read before the ledger is taken: it asks the chats and the board. **Held back** while a
    // chat it started is at work, and while the person is looking at it: it is on screen in
    // the tab in front, as a pane's own chat or as the task a pane shows (`Chats::looked_at`,
    // #1486, #1489). It is not ended under them, and is ended when they move away from it
    // ([`front_moved`]).
    //
    // **The window's two words do not arrive together.** A task moved from a tab of its own
    // to a pane beside its session is said as "the session is in front" and then "the task is
    // beside it", and between the two nobody is looking at it here. That is safe only because
    // a look for [`Looked::Moved`] answers at most "settle", and the look after the settle
    // reads this again: by then the second word has landed.
    let read = held_back;
    let held_back = read(held, task);
    let step = held
        .tasks()
        .ledger()
        .end_step(task, seen, held_back, looked);
    match step {
        Ends::Nothing => {}
        // Held, and the person may have looked away between the read above and the answer:
        // the look their move made found nothing held yet. Read once more, and look as that
        // move would have.
        Ends::Hold => {
            if held_back && held.tasks().ledger().held_back().contains(&task) && !read(held, task) {
                end_look(held, task, Looked::Moved);
            }
        }
        // What held it has gone and its bound passed meanwhile: the bound is set again.
        Ends::Bound => end_look_after(held, task, dispatched::ends_within(seen), Looked::WaitedOut),
        Ends::Settle => end_look_after(
            held,
            task,
            dispatched::A_TURN_SETTLES_WITHIN,
            Looked::Settled,
        ),
        Ends::End => end_it(held, task),
    }
}

/// Whether something that is not task `task`'s own turn holds its end back: a chat it started
/// is at work, or it is the chat the person is looking at.
fn is_held_back(held: &Held, task: u32) -> bool {
    held.chats().looks_at(task) || !crate::handoff::running_below(held, task).is_empty()
}

/// Ends task `task`'s program, its report delivered: the chat is closed as its tab's Close
/// closes it, under the lock a report is taken under, and the window takes its tab away where
/// it had one. Its finished row is its dispatch record's ([`crate::finished`]).
fn end_it(held: &Held, task: u32) {
    if let Err(why) = held.close_chat(task) {
        tracing::warn!("purlis: task chat {task}, reported, did not end cleanly ({why})");
    }
    held.tell_stop(task, crate::stopping::StopPhase::Stopped);
}

/// Looks at task `task`'s end again in `after`, as `looked`. On a thread of its own, holding
/// the project weakly: a closed project is not kept open by it.
fn end_look_after(held: &Held, task: u32, after: Duration, looked: Looked) {
    #[cfg(test)]
    if !held
        .tasks()
        .clocked
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    // A bound set anew since this one, as the task's own work ended, makes this one stale
    // (#3921): it looks at nothing.
    let epoch = held.tasks().ledger().bound_epoch(task);
    let held = held.weak();
    let _ = std::thread::Builder::new()
        .name("purlis-task-end".into())
        .spawn(move || {
            std::thread::sleep(after);
            if let Some(held) = held.upgrade() {
                let stale =
                    looked == Looked::WaitedOut && held.tasks().ledger().bound_epoch(task) != epoch;
                if !stale {
                    end_look(&held, task, looked);
                }
            }
        });
}

/// Types the line that says something was left for its next turn into chat `chat`, where
/// there is something it was not told of and it may be sent a line now: the reports and
/// questions of tasks it dispatched, and a message from the chat that dispatched it. Answers
/// whether a line was typed.
fn tell_the_chat(held: &Held, chat: u32) -> bool {
    told(held, chat).unwrap_or(false)
}

/// [`tell_the_chat`], saying where the chat's prompt kept a phone's message back: its line is typed
/// only at a prompt known to be empty, as it is taken up and as it is typed.
pub(crate) fn told(held: &Held, chat: u32) -> Result<bool, NotEmpty> {
    // **A hibernated chat has no program to type into** (SC-4j, #7639): what was left for it
    // stays, for the run it wakes as. A report never wakes it; a tell does (`told_or_woken`).
    if hibernated_or_in_flight(held, chat) {
        return Ok(false);
    }
    // A chat the person is stopping, or its own chat cancelling, is typed that stop's one line
    // and no other.
    if held.stopping().in_its_last_turn(chat) {
        return Ok(false);
    }
    // A session whose tasks the person is stopping all at once is typed one line for all of
    // their words, once the last has ended (#1498).
    if held.stopping().holds_word_for(chat) {
        return Ok(false);
    }
    let seen = seen(held, chat);
    // And as the line is typed, for a phone's message ([`Held::type_at_an_empty_prompt`]).
    let for_a_phone = held.tasks().ledger().holds_a_line_for_a_phone(chat);
    let (prompt, cause) = if for_a_phone {
        held.left_in_prompt_for_a_phone(chat)
    } else {
        held.closing().left_in_prompt_and_why(chat)
    };
    let (landed, begun) = {
        let mut ledger = held.tasks().ledger();
        let landed = ledger.nudge_step_at(chat, seen, prompt);
        (landed, ledger.begun_so_far(chat))
    };
    if landed.is_empty() {
        return match prompt {
            InPrompt::Nothing => Ok(false),
            left => Err(NotEmpty::Holds(left, cause)),
        };
    }
    let line = dispatched::nudge(&landed);
    // A line for a phone's message alone is no message of its own: that message is kept already.
    let sent = landed
        .iter()
        .any(|one| *one != dispatched::Landed::FromAPhone)
        .then(|| crate::turnfeed::sent(held, chat, &line))
        .flatten();
    let typed = if landed.contains(&dispatched::Landed::FromAPhone) {
        held.type_at_an_empty_prompt(chat, &line_as_sent(&line))
    } else {
        type_line(held, chat, &line).map_err(NotTyped::Refused)
    };
    if let Err(why) = typed {
        crate::turnfeed::not_sent(held, sent);
        let why = match why {
            NotTyped::Refused(why) => why,
            NotTyped::NotEmpty(not_empty) => {
                held.tasks().ledger().not_nudged(chat, landed, begun);
                settle(held, chat);
                return Err(not_empty);
            }
        };
        held.tasks().ledger().line_refused(chat);
        // An end of turn looked at while the line was being typed was held for it.
        settle(held, chat);
        tracing::warn!(
            "purlis: chat {chat} was not told what was left for it ({why}); it reaches its \
             next turn"
        );
        return Ok(false);
    }
    // The line starts a turn: a task that had reported is working again from now (#1485),
    // and a chat whose end was held is about to work (#1491).
    held.tasks().ledger().line_typed(chat);
    line_typed_into(held, chat);
    Ok(true)
}

/// One line and Enter, as a smart close's prompt is sent: a bracketed paste, then a carriage
/// return, in one write.
fn type_line(held: &Held, chat: u32, line: &str) -> Result<(), String> {
    held.type_in_turn(chat, &line_as_sent(line))
}

/// The bytes [`type_line`] types for `line`.
fn line_as_sent(line: &str) -> Vec<u8> {
    format!("{}\r", crate::curation::bracketed(line)).into_bytes()
}

/// A report reached the project from chat `report.chat`'s harness: whatever was waiting for
/// that chat to move is looked at again.
pub fn heard(held: &Held, report: &Report) {
    // **Nothing is typed from the report thread** (#5772): reports are heard one at a time in
    // order, and a line typed here waits on the chat's lane and the session host, holding up
    // every report behind it. The chats it wakes are woken on a thread of their own.
    woken_after(held, || heard_now(held, report));
}

fn heard_now(held: &Held, report: &Report) {
    // A chat a Reopen started was heard from: its harness brought the conversation back.
    reopen_settled(held, report.chat, false);
    // A woken chat was heard from: its harness reads its input, so what its pane typed while
    // it was hibernated is typed into it now, after its wake line (SC-4j, #7639).
    if held.hibernated().holds_for(report.chat) {
        woken(held, Wake::Typed(report.chat));
    }
    // The app hears from it, so what it queued while the app did not answer is delivered
    // now (#3902). One look at a folder where it queued nothing.
    deliver_queued(held, report.chat, None);
    // Activity of its own run's, which a task's quiet stretch is measured from (#1981). A
    // helper's report is the chat's work too.
    crate::silence::heard(
        held,
        report.chat,
        report.event == Event::Stop && report.agent.is_none(),
    );
    // **A turn counts for the prompt only where the chat's own run began it**: a helper's takes no
    // line the person sent the chat, and nor does one the board does not follow.
    let speaker = purlis_core::hookwire::Speaker {
        pid: report.pid,
        conversation: report.conversation.clone(),
    };
    if report.agent.is_none() && held.hooks().board().spoken_by(report.chat, &speaker) {
        let now = std::time::Instant::now();
        match report.event {
            Event::UserPromptSubmit => held.closing().own_turn_began(report.chat, now),
            Event::Stop | Event::StopFailure => {
                if report.detail.work_is_out() {
                    held.closing().work_is_out(report.chat);
                }
                if report.detail.went_on {
                    held.closing().next_end_is_another(report.chat);
                }
                held.closing().own_turn_ended(report.chat, now);
            }
            Event::Notification if report.detail.idle => {
                held.closing().sits_idle(report.chat, now);
            }
            _ => {}
        }
    }
    match report.event {
        Event::UserPromptSubmit => {
            // A background turn over its wait on the person keeps what it asked them (#4563):
            // the board has taken this report already, and says whether it is one.
            let background = held.hooks().board().background_turn(report.chat);
            // A helper's prompt is no turn of the chat's.
            let run = report
                .agent
                .is_none()
                .then(|| held.chats().run_of(report.chat))
                .flatten();
            {
                // One hold of the ledger for both, as `line_not_taken` has.
                let mut ledger = held.tasks().ledger();
                ledger.turn_began_as(report.chat, background);
                if let Some(run) = run {
                    ledger.keep_turns(|turns| turns.turn_began(report.chat, &run));
                }
            }
            said_kept(held, report.chat);
        }
        Event::Stop => {
            held.tasks().ledger().turn_ended(report.chat);
            let missed = report.agent.is_none() && messages_missed(held, report.chat);
            // The chat's own turn, and not one that waits on work of its own (#1981, #3878).
            if report.agent.is_none()
                && !report.detail.helpers_at_work
                && report.detail.own_work.is_nothing()
            {
                owing(held, report.chat, missed);
            }
        }
        _ => {}
    }
    moved(held, report.chat);
}

/// Chat `chat`'s turn ended: where it runs on a pool's runner and messages still wait for it, it
/// is to be told of them again (#9718, [`dispatched::Ledger::messages_missed`]). Answers
/// whether it is.
fn messages_missed(held: &Held, chat: u32) -> bool {
    if !ledger(held).talk.asks_for_messages(chat) {
        return false;
    }
    let waiting: Vec<Message> = dispatchtalk::waiting(held.root(), chat)
        .into_iter()
        .map(|(_, message)| message)
        .collect();
    ledger(held).messages_missed(chat, &waiting)
}

/// **What chat `chat` last said, as the ledger keeps it, told to the board the session host
/// keeps** (#4709), so a window that comes back shows it in the waiting strip at once. The
/// ledger's lock is let go of before the board's is taken.
fn said_kept(held: &Held, chat: u32) {
    let board = held.hooks().shared_board();
    keep_said_masked(held.tasks(), &[chat], |said| {
        let mut board = crate::hooks::held_board(&board);
        for (chat, said) in said {
            board.keep_said(*chat, said);
        }
    });
}

/// **What `chats` last said, read from the ledger and handed to `keep`, until no vault value
/// was remembered meanwhile** (the review of #4972). The ledger's lock is let go of before
/// `keep` runs, so a value remembered between the read and the write is masked, and told to
/// the board, by [`said_masked_kept`] on the thread that remembered it, and the text read
/// before would then overwrite it unmasked. Read again whenever [`seen::generation`] moved,
/// the board always ends on text masked for every value remembered before the last write.
///
/// [`seen::generation`]: purlis_core::secrets::seen::generation
fn keep_said_masked(tasks: &Tasks, chats: &[u32], mut keep: impl FnMut(&[(u32, Vec<String>)])) {
    loop {
        let at = purlis_core::secrets::seen::generation();
        let said: Vec<(u32, Vec<String>)> = {
            let mut ledger = tasks.ledger();
            chats
                .iter()
                .map(|&chat| (chat, ledger.said(chat)))
                .collect()
        };
        keep(&said);
        if purlis_core::secrets::seen::generation() == at {
            return;
        }
    }
}

/// **What each chat last said, masked again for a vault value read since, told to the board the
/// session host keeps** (the review of #4905): a window relaunched from that board may not know
/// the value, so it could not mask it itself. Told when the value is remembered
/// ([`masked_kept_when_remembered`]), and again where the asks are read, which costs nothing
/// when no value came since. The ledger's lock is let go of before the board's is taken.
pub fn said_masked_kept(held: &Held) {
    said_masked_kept_in(held.tasks(), &held.hooks().shared_board());
}

fn said_masked_kept_in(tasks: &Tasks, board: &Mutex<purlis_core::state::Board>) {
    let remasked: Vec<u32> = tasks
        .ledger()
        .said_masked_again()
        .into_iter()
        .map(|(chat, _)| chat)
        .collect();
    if remasked.is_empty() {
        return;
    }
    keep_said_masked(tasks, &remasked, |said| {
        let mut board = crate::hooks::held_board(board);
        for (chat, said) in said {
            board.keep_said(*chat, said);
        }
    });
}

/// **What [`said_masked_kept`] does for a project, each time a vault value is remembered**
/// (the review of #4905), so a chat the window never read since is masked in the host's board
/// too. Told only while the project's [`Held`] keeps what this returns.
pub fn masked_kept_when_remembered(
    tasks: &Arc<Tasks>,
    board: Arc<Mutex<purlis_core::state::Board>>,
) -> purlis_core::secrets::seen::Remembered {
    let tasks = Arc::downgrade(tasks);
    let told: purlis_core::secrets::seen::Remembered = Arc::new(move || {
        if let Some(tasks) = tasks.upgrade() {
            said_masked_kept_in(&tasks, &board);
        }
    });
    purlis_core::secrets::seen::when_remembered(&told);
    told
}

/// **What chat `output.chat`'s turn put out** (#1981), heard on its own line before the turn's
/// end. The message it ended on is kept for every chat, masked and made a report's text
/// (`handback::last_message_summary`), in memory, until its next turn begins: what a question in
/// the Inbox shows (#4550) and, for a task, what a report is made from. Everything else is a
/// task's alone. The chat is the one the line's token is for, and the board has judged the line
/// its adopted run's.
pub fn said(held: &Held, output: purlis_core::hookwire::TurnOutput) {
    crate::turnfeed::heard(held, &output);
    // The prompt is for the turn record alone: the report that follows it begins the turn, and
    // nothing here is decided by it (ADR 0076).
    if matches!(
        output.turn_output,
        purlis_core::hookwire::Output::Prompt { .. }
    ) {
        return;
    }
    if let purlis_core::hookwire::Output::Final { text } = &output.turn_output {
        let kept = purlis_core::handback::last_message_summary(Some(text));
        held.tasks().ledger().said_last(output.chat, kept);
        said_kept(held, output.chat);
    }
    // The question purlis's server asks the person in the harness's form, and its end (#4710):
    // held with that ask, masked again here, and never recorded.
    match &output.turn_output {
        purlis_core::hookwire::Output::Asking { question } => {
            let kept = purlis_core::handback::last_message_summary(Some(question));
            held.tasks().ledger().asks_the_person(output.chat, kept);
        }
        purlis_core::hookwire::Output::Asked => {
            held.tasks().ledger().asked_the_person(output.chat);
        }
        _ => {}
    }
    // What any chat's turn put out is something new, and a command it ran counts toward the
    // same command failing again and again (#6014).
    match &output.turn_output {
        purlis_core::hookwire::Output::Ran {
            command, failed, ..
        } => crate::stuck::ran(held, output.chat, command, *failed),
        _ => crate::stuck::heard(held, output.chat),
    }
    let task = held
        .chats()
        .handed_from(output.chat)
        .is_some_and(|from| from.mode == Mode::Task);
    if !task {
        return;
    }
    // What a turn put out is activity (#1981).
    crate::silence::heard(held, output.chat, false);
    if let purlis_core::hookwire::Output::Ran {
        command,
        exit,
        failed,
    } = output.turn_output
    {
        let ran = dispatched::Ran::shown(&command, exit, failed);
        let mut ledger = held.tasks().ledger();
        ledger.ran(output.chat, ran);
        // When it last ran a command, for its liveness (#3900).
        ledger.heard_doing(
            output.chat,
            purlis_core::dispatchliveness::Did::RanACommand,
            SystemTime::now(),
        );
    }
}

/// **`purlis dispatch close <chat>`** (#1981 D-4, ruled 2026-10-15): closes a finished task
/// the asking chat dispatched itself, and no other chat's. #1485 stands: a task's program ends
/// at its report, and what stays is its finished row, a readable record with Reopen and Clear.
/// Close takes that row away. A task kept open after its report (it came out blocked, or
/// purlis made its report from its last message) has its program ended first, by the chat's
/// own close, as a reported task's always is.
///
/// **Refused where the task is not finished, or not the asking chat's to end**: one still owing
/// its report (cancel asks it for one), one in a turn or showing a prompt, one the person is
/// stopping, one the person typed in or is looking at, and one with a task of its own still at
/// work: the holds the #1485 end keeps ([`is_held_back`]).
///
/// **Under the lock a report is taken under**, as a cancel is: every refusal is read again
/// under it, and the chat is closed in the same hold, so a report, a stop and this close land
/// in one order.
fn close(held: &Held, asker: u32, of: u32, steps: &mut CloseSteps) -> Result<Answer, String> {
    let asked = std::time::Instant::now();
    let (name, above, worker, waited) = {
        let deciding = held.chats().deciding();
        steps.waited = asked.elapsed();
        let locked = std::time::Instant::now();
        let (from, name) = match owned(held, asker, of) {
            Ok(owned) => owned,
            Err(why) => {
                let known = held
                    .tasks()
                    .ledger()
                    .gone(asker, of)
                    .map(|gone| gone.name.clone());
                drop(deciding);
                steps.closing = locked.elapsed();
                let clearing = std::time::Instant::now();
                let answer = close_ended(held, asker, of, known, why);
                steps.row = clearing.elapsed();
                return answer;
            }
        };
        let name = purlis_core::personas::one_line(&name);
        close_refused(held, of, &from, &name)?;
        // How its records name it, read while the chat is still known: its rows are cleared
        // by them below, once the lock is let go, and not by reading every record in the
        // store (#8558).
        let worker = crate::dispatches::chat_ref(held, of);
        let waited = crate::waitends::Closing::of(held, of);
        if let Err(why) = held.close_chat_held(of, &deciding) {
            tracing::warn!(
                "purlis: task chat {of}, closed by its asking chat, did not end cleanly ({why})"
            );
        }
        steps.closing = locked.elapsed();
        (name, from.chat, worker, waited)
    };
    held.stops_carry_on();
    held.told_of_a_close(Some(above));
    held.tell_stop(of, crate::stopping::StopPhase::Stopped);
    let clearing = std::time::Instant::now();
    let worked = worker
        .map(|worker| purlis_core::dispatchrecord::worked_by(held.root(), &worker))
        .unwrap_or_default();
    if worked.is_empty() {
        clear_rows(held, asker, &crate::finished::ended_tasks(held, asker, of));
    }
    // Every finished one it worked for this asker, as `clear_rows` clears every row of it: a
    // chat may have worked more than one (a task started again on its old conversation keeps
    // its id).
    let asked = crate::dispatches::chat_ref(held, asker);
    for record in worked.iter().filter(|record| {
        !record.running()
            && asked
                .as_ref()
                .is_none_or(|asked| purlis_core::dispatchrecord::asked_by(record, asked))
    }) {
        crate::finished::clear_asked_by(held, asker, &record.id);
    }
    let left = waited.map(|closed| {
        let left = closed.left(held, held.chats().id_of(asker).as_deref());
        // The answer below says it.
        closed.told(held);
        left
    });
    steps.row = clearing.elapsed();
    Ok(task(Answered::Closed { of, name, left }))
}

/// How long a close's steps took (#8558), said where the ask was slow: the wait for the lock a
/// dispatch is decided under, the close under it, and the clearing of the task's row after it.
#[derive(Debug, Clone, Copy, Default)]
struct CloseSteps {
    waited: std::time::Duration,
    closing: std::time::Duration,
    row: std::time::Duration,
}

/// Why open task `of`, called `name`, with record `from`, is not one its asking chat may close
/// now (#1981 D-4), or nothing. Asked under the lock a report is taken under.
fn close_refused(held: &Held, of: u32, from: &HandedFrom, name: &str) -> Result<(), String> {
    if from.report == Owed::Due {
        return Err(format!(
            "'{name}' (chat {of}) has not reported yet, so it is not finished. `purlis \
             dispatch cancel {of}` asks it for its report; close it once it has."
        ));
    }
    if held.stopping().is_stopping(of) {
        return Err(format!(
            "'{name}' (chat {of}) is being stopped by the person, and its stop ends it."
        ));
    }
    if stepped_in(held, of) || held.tasks().ledger().keyed(of) {
        return Err(dispatched::the_person_typed_in(name, of, "close"));
    }
    if held.chats().looks_at(of) {
        return Err(format!(
            "the person is looking at '{name}' (chat {of}); close it once they have moved on."
        ));
    }
    if !crate::handoff::running_below(held, of).is_empty() {
        return Err(format!(
            "a task '{name}' (chat {of}) dispatched is still at work; close it once that one \
             has reported."
        ));
    }
    let seen = seen(held, of);
    if seen.running || seen.prompt_showing() {
        return Err(format!(
            "'{name}' (chat {of}) is in a turn now; close it once that turn ends."
        ));
    }
    Ok(())
}

/// **Closes finished task `of`, whose chat has closed already** (#10458): its row is cleared,
/// and there is no program to end. **Its dispatch record says whose it was**, as it does for a
/// wait ([`report_on_disk`]): one the person started is theirs to clear, whether it finished
/// in this launch or an earlier one (#10560). `known` is its name where this app remembers the
/// task, and none for one that finished before the app was started. Closed already, it is
/// answered as closed (#8267). `why` is the refusal where nothing says it was `asker`'s.
fn close_ended(
    held: &Held,
    asker: u32,
    of: u32,
    known: Option<String>,
    why: String,
) -> Result<Answer, String> {
    let ended = crate::finished::ended_tasks(held, asker, of);
    if ended.iter().any(|record| record.asker.by_person) {
        return Err(dispatched::asked_by_the_person(of));
    }
    let name = known
        .or_else(|| ended.first().map(crate::finished::name_of))
        .ok_or(why)?;
    clear_rows(held, asker, &ended);
    Ok(task(Answered::Closed {
        of,
        name: purlis_core::personas::one_line(&name),
        left: None,
    }))
}

/// Clears the rows chat `asker` still has of the finished tasks `ended`.
fn clear_rows(held: &Held, asker: u32, ended: &[purlis_core::dispatchrecord::Record]) {
    for record in ended.iter().filter(|record| !record.cleared) {
        crate::finished::clear_asked_by(held, asker, &record.id);
    }
}

/// **`purlis dispatch read <chat>`** (#1981): what task `of` said last and the commands it ran,
/// for the chat that dispatched it and no other. The app's record of that chat decides whose
/// task it is ([`owned`]), and a task that has closed is read from the app's memory of it,
/// keyed by the chat that asked: every other chat is refused in the one sentence a wait is.
fn output(held: &Held, asker: u32, of: u32) -> Result<Answer, String> {
    let name = match owned(held, asker, of) {
        Ok((_, name)) => name,
        Err(why) => match held.tasks().ledger().gone(asker, of) {
            Some(gone) => gone.name.clone(),
            None => return Err(why),
        },
    };
    let heard = held.tasks().ledger().heard(asker, of).unwrap_or_default();
    // Once it may read them, and with them read: a refused call hands nothing over.
    held.chats().hands_words_to(of, asker, None);
    Ok(task(Answered::Output {
        of,
        name,
        finals: heard.finals.into(),
        ran: heard.ran.into(),
    }))
}

/// **Task `task`'s turn ended** (#1981): where it still owes its report, it is asked for it
/// once in purlis's line, which [`moved`] types where it may; where the turn that line started
/// ended owing too, purlis sends **a report purlis made from its last message**
/// (`crate::handoff::made_from_last_message`). Not while its turn's end is not the end of its
/// work: a task of its own still owes a report, it is paused on a question to the chat that
/// asked, a stop or a cancel of it is under way, which asks for its report itself, or the turn
/// `missed` a message it is told of again (#9718).
fn owing(held: &Held, task: u32, missed: bool) {
    let Some(from) = held.chats().handed_from(task) else {
        return;
    };
    if from.mode != Mode::Task {
        return;
    }
    // A long-running task is never asked, and has none made (#3905). One waiting on its request
    // is asked for a fix it was told, while it is awake (#10636).
    let awake = !hibernated_or_in_flight(held, task);
    let owes = dispatched::owes_at_turn_end(&from)
        || held.tasks().ledger().owes_for_a_fix(task, &from, awake);
    let waits = owes
        && (missed
            || held.stopping().is_stopping(task)
            || held.stopping().is_cancelling(task)
            || asks_its_asker(held, task)
            || !crate::handoff::owing_below(held, task).is_empty());
    let owing = held.tasks().ledger().turn_ended_owing(task, owes, waits);
    if let dispatched::Owing::Make { last } = owing {
        crate::handoff::made_from_last_message(held, task, last.as_deref());
    }
}

/// Chat `chat` moved: its turn ended, a prompt of its was answered, or its program ended.
pub fn moved(held: &Held, chat: u32) {
    // Most lines are from chats nothing here waits on: asked first, so they cost one look.
    if held.tasks().ledger().waits_on(chat) {
        tell_the_chat(held, chat);
        // A task that has reported: its turn's end is when its program is ended (#1485).
        end_look(held, chat, Looked::Moved);
    }
    // And the chat that started this one may be a reported task held back while this one was
    // at work: a turn ending here, as a close does, is when that hold may have gone.
    if let Some(from) = held.chats().handed_from(chat) {
        end_look(held, from.chat, Looked::Moved);
    }
    // **Its own end of turn, where it was held** (#1491): the last report may have landed
    // while that end was on its way, or its harness may take no line. Whatever it waited on
    // is asked again now that the end is applied; a line just typed keeps it held.
    settle(held, chat);
    // And where its program has ended: a task of its that was paused on a question to it has
    // nobody left to answer, and the chats above it may have waited on it.
    if seen(held, chat).ended {
        // A question put to it reaches the person at once (#4556).
        look_at_questions(held);
        for (task, _) in held.chats().tasks_of(chat) {
            settle(held, task);
        }
        if let Some(from) = held.chats().handed_from(chat) {
            settle_above(held, from.chat);
        }
    }
    // A chat a Reopen started that has ended: how that Reopen came out.
    if held.tasks().any_reopening() && seen(held, chat).ended {
        reopen_settled(held, chat, true);
    }
    // A task waiting on its request sleeps at rest, and so does the one that dispatched this
    // chat, where this was the task it stayed awake for (#10641).
    rest_later(held, chat);
    if let Some(from) = held.chats().handed_from(chat) {
        rest_later(held, from.chat);
    }
    // A task that reported, or ended, may leave room for a tell that waits for it (#10646).
    room_later(held);
    // And its report may have started it waiting on its request (#10650).
    crate::requestends::told_later(held);
    held.tasks().changed();
}

/// Chat `session`, which a Reopen of a finished task may have started, was heard from or has
/// gone: the task's row is cleared where the resume worked, and stays, saying why, where the
/// chat ended at once ([`Tasks::reopen_settles`]).
fn reopen_settled(held: &Held, session: u32, ended: bool) {
    if let Some((id, true)) = held.tasks().reopen_settles(session, ended)
        && let Err(why) = purlis_core::dispatchrecord::clear(held.root(), &id)
    {
        tracing::warn!("purlis: a reopened task's row was not cleared ({why})");
    }
}

/// Chat `chat` was closed. `task_of` is its asking chat and its name, where it was a task,
/// read before its record went: that much is kept, so a wait on it says how it ended. Whoever
/// waits on it looks again.
pub fn closed(held: &Held, chat: u32, task_of: Option<(u32, String)>) {
    held.tasks().quiet().forget(chat);
    crate::taskdisk::forget(held, chat);
    if let Some((asker, _)) = &task_of {
        crate::turnfeed::task_closed(held, chat, *asker);
    }
    held.tasks().ledger().forget(
        chat,
        task_of
            .as_ref()
            .map(|(asker, name)| (*asker, name.as_str())),
    );
    // A message is for one chat's turn, and this chat will have no more.
    dispatchtalk::forget(held.root(), chat);
    reopen_settled(held, chat, true);
    // A question put to it reaches the person at once, and one of its own closes (#4556).
    look_at_questions(held);
    // The chat that asked for it may have been waiting for it to go before its own program
    // is ended (#1485). A look only: called under a close's lock, it ends nothing here.
    if let Some((asker, _)) = task_of {
        end_look(held, asker, Looked::Moved);
        rest_later(held, asker);
    }
    held.tasks().left_open(chat, Vec::new());
    // What waited for room to wake it reaches nobody, and it may leave room for another (#10646).
    if let Some(gone) = held.tasks().room_forgets(chat) {
        never_woken(held, &gone.key);
    }
    room_later(held);
    crate::requestends::told_later(held);
    held.tasks().changed();
}

/// **The task the record of messages knows as `key` closed for good** (#10646): what was still
/// queued for it is said to be undeliverable. Asked of every chat that closes, by its id, since a
/// tell stays queued with nothing here waiting for it after a wake that was refused, or a restart
/// of the app.
pub(crate) fn never_woken(held: &Held, key: &str) {
    held.tasks().known_no_more(key);
    ledger(held).talk.queued_became(
        key,
        &dispatchtalk::Delivered::Undeliverable {
            why: "the task closed before it was woken".to_owned(),
        },
    );
}

/// Chat `old` is now `new`: the same chat, started again under a new number. What the app
/// remembers of it, and the messages waiting for its next turn, follow it.
pub fn followed(held: &Held, old: u32, new: u32) {
    // What it queued while the app did not answer goes on with it (#3902): moved to the new
    // number, signed under the new run's key, before the old run ends and its folder is cleared.
    if let Some(socket) = held.hooks().socket() {
        purlis_core::dispatchqueue::moved(socket, old, new);
    }
    held.tasks().ledger().followed(old, new);
    let left = held.tasks().requests_open(old).unwrap_or_default();
    held.tasks().left_open(old, Vec::new());
    held.tasks().left_open(new, left);
    crate::taskdisk::followed(held, old, new);
    crate::turnfeed::task_followed(held, old, new);
    // A cancel under way goes on, as a cancel of the new run (#1459).
    crate::stopping::cancel_followed(held, old, new);
    dispatchtalk::moved(held.root(), old, new);
    // A task that had reported is still to be ended, under its new number (#1485).
    delivered(held, new);
    // Awake again, whoever woke it: what waited for room to wake it has gone out (#10646).
    match held.tasks().room_follows(old, new) {
        Some(one) => went_out(held, &one, new, None),
        // Kept after a wake that was refused, or from before a restart of the app.
        None => {
            let key = key(held, new);
            ledger(held)
                .talk
                .queued_became(&key, &dispatchtalk::Delivered::Delivered);
        }
    }
    held.tasks().changed();
}

#[cfg(test)]
mod said_kept_tests {
    use super::*;

    #[test]
    fn a_vault_value_remembered_between_the_read_and_the_write_is_masked_in_what_is_kept() {
        // The review of #4972: another thread remembers the value after the ledger was read
        // and before the board was written. What is kept last must be masked.
        let tasks = Tasks::default();
        let value = "vault value remembered mid write 4972";
        tasks
            .ledger()
            .said_last(7, format!("Is {value} the right one?"));
        let mut kept: Vec<Vec<String>> = Vec::new();
        keep_said_masked(&tasks, &[7], |said| {
            if kept.is_empty() {
                purlis_core::secrets::seen::remember(value);
            }
            kept.push(said[0].1.clone());
        });
        assert_eq!(
            kept.last().map(Vec::as_slice),
            Some(["Is *** the right one?".to_owned()].as_slice())
        );
    }
}

#[cfg(test)]
mod update_kept_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tauri::{Listener, Manager};

    use super::*;

    static KEPT: AtomicUsize = AtomicUsize::new(0);

    fn kept(_: &std::path::Path, _: purlis_core::inboxupdates::Update) -> bool {
        KEPT.fetch_add(1, Ordering::SeqCst);
        true
    }

    /// #9548, 5: an Update the app keeps itself (a merge to check, #9463) is kept, then its
    /// project's window is sent `inbox-update-kept` with the project, so its Inbox reads it. Red
    /// where the window was not told.
    #[test]
    fn an_update_the_app_keeps_tells_its_projects_window_with_the_project() {
        let app = tauri::test::mock_builder()
            .build(tauri_context!(test = true))
            .expect("the app builds");
        app.manage(crate::planes::Showing::default());
        let window = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .expect("a window");
        let root = std::path::Path::new("/projects/ours");
        let plane = crate::planes::PlaneId::of(root);
        app.state::<crate::planes::Showing>().in_window(
            "main",
            crate::planes::Holding {
                planes: vec![plane.clone()],
                active: Some(0),
            },
        );
        let heard = Arc::new(Mutex::new(Vec::new()));
        let into = heard.clone();
        window.listen(UPDATE_KEPT, move |event| {
            into.lock().unwrap().push(event.payload().to_owned());
        });

        telling_windows(app.handle().clone(), kept)(
            root,
            purlis_core::inboxupdates::Update {
                key: "merge-to-check:o/r:12:0123456789abcdef0123456789abcdef01234567".to_owned(),
                kind: purlis_core::inboxupdates::Kind::MergeToCheck,
                at: 40,
                session: Some(4),
                chain: Vec::new(),
                says: "Merged, but into nightly.".to_owned(),
                read: false,
                dismissed: false,
                baselined: false,
            },
        );

        assert_eq!(KEPT.load(Ordering::SeqCst), 1, "kept first");
        assert_eq!(
            *heard.lock().unwrap(),
            [serde_json::to_string(&plane).expect("a plane id")]
        );
    }
}
