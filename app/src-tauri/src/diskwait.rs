// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's task waits for disk** (D5, #8208, design §5.5): the app's side of
//! [`purlis_core::diskwait`], which says when a task waits, when one resumes and in what words.
//!
//! - **It waits** ([`gate`]) once it is let through and before anything is made for it, where the
//!   disk its folder would be cut on is below its floor or a task waits for that disk already.
//! - **One starts per reading** ([`resumes`]): the project's measure worker reads each disk waited
//!   for every 60 s, whatever the windows, and as each deletion from the trash ends.
//! - **The person starts one now** ([`start_anyway`]), below the floor and past the others. Its
//!   command is alone in `crate::startanyway`: no chat has a way to it.
//! - **Its asking chat** waits on it, lists it and cancels it by the number it was dealt.
//!
//! - **One order for one disk** ([`LINE`]): the tasks of every open project that wait for it start in
//!   the order they began to wait.
//!
//! **Nothing here holds the person's own act**: New chat and New branch never come this way.
//!
//! While [`purlis_core::sweep::tasks_wait_for_disk`] is false, no new task waits. One that waits
//! already is still started.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use purlis_core::active::Place;
use purlis_core::diskwait::{self, Room, WAITING_FOR_DISK, Waiting};
use purlis_core::dispatchdecision;
use purlis_core::dispatched::Row;
use purlis_core::measure::worker::Worker;
use purlis_core::sweep::Limits;

use crate::chats::Reserved;
use crate::planes::Held;

/// One waiting task of some open project that a reading may start.
struct InLine {
    /// Its project's mark ([`crate::chats::Chats::in_line`]): gone, its place is too.
    project: Weak<()>,
    device: u64,
    since: jiff::Timestamp,
}

/// **The tasks of every open project that wait, by disk**: one disk may hold several projects, and a
/// later task of one passes no earlier task of another. Each project writes its own as its queue
/// moves ([`tell`]).
static LINE: Mutex<Vec<InLine>> = Mutex::new(Vec::new());

/// Since when the oldest task of another open project than `held` has waited for the disk on
/// `device`.
fn waits_elsewhere(held: &Held, device: u64) -> Option<jiff::Timestamp> {
    if purlis_core::diskwait::broken(
        "a_task_of_one_project_waits_behind_another_project_s_on_the_same_disk",
    ) {
        return None;
    }
    let mine = Arc::downgrade(held.chats().in_line());
    LINE.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|one| {
            one.device == device && one.project.strong_count() > 0 && !one.project.ptr_eq(&mine)
        })
        .map(|one| one.since)
        .min()
}

/// `held`'s measure worker, which reads its disks: `None` where it has none.
fn worker(held: &Held) -> Option<Arc<Worker>> {
    held.with_sweeper(|sweeper| sweeper.measure().cloned())
        .flatten()
}

/// The disk `task`'s folder would be cut on, as it reads now. A disk that cannot be read is said
/// in the log, and is `None`: neither full nor with room.
fn room(held: &Held, worker: &Worker, task: &Waiting) -> Option<Room> {
    let at = task.reads_at(held.root())?;
    worker
        .room(&at)
        .map(|room| Room {
            size: if purlis_core::diskwait::broken(
                "on_a_20_gb_disk_a_waiting_task_resumes_at_3_gb_free",
            ) {
                1_000_000_000_000
            } else {
                room.size
            },
            ..room
        })
        .inspect_err(|why| {
            tracing::warn!(
                "purlis: the disk a task's folder goes on could not be read ({why}), so it holds \
                 no task"
            );
        })
        .ok()
}

/// The device of the disk `task`'s folder would be cut on.
fn device(held: &Held, worker: &Worker, task: &Waiting) -> Option<u64> {
    worker.device(&task.reads_at(held.root())?).ok()
}

/// **Whether a task let through goes on to its cut** (R-262): `slot` back where it does, and
/// `None` where it waits, its slot kept with it. `task` is `None` for a dispatch no disk holds.
///
/// One that begins to wait asks for one full sweep at once (R-266). The trash is emptied at the
/// floor's own pace already, since its deleter reads the same disk.
pub(crate) fn gate<'a>(
    held: &Held,
    task: Option<Waiting>,
    slot: Reserved<'a>,
) -> Option<Reserved<'a>> {
    let Some(mut task) = task.filter(|_| purlis_core::sweep::tasks_wait_for_disk()) else {
        return Some(slot);
    };
    // A project being let go of records nothing more, and refuses the start itself.
    let Some(worker) = worker(held).filter(|_| !held.chats().ending()) else {
        return Some(slot);
    };
    // The branch it would be cut from now, should its asking chat's folder go while it waits. Read
    // before the lock: it asks git, as the cut would.
    if task.repo.piece.is_some() {
        task.repo.branch = purlis_core::dispatchplace::stands_on(
            held.root(),
            &task.repo,
            &crate::gitbroker::isolation(),
        );
    }
    {
        let _deciding = held.chats().deciding_on_disk();
        // Its place in line is taken here, and not as it was asked for.
        task.since = jiff::Timestamp::now();
        let room = room(held, &worker, &task);
        // Named apart from its free space, which may fail to read while tasks wait there.
        let others = device(held, &worker, &task).is_some_and(|device| {
            held.chats()
                .start_by_themselves()
                .iter()
                .any(|one| self::device(held, &worker, one) == Some(device))
                || waits_elsewhere(held, device).is_some()
        });
        if !diskwait::holds(room, others, &Limits::default()) {
            return Some(slot);
        }
        tracing::info!(
            "purlis: task {} waits for disk: {room:?}, behind others: {others}",
            task.number()
        );
        held.chats().waits_for_disk(task, slot);
        tell(held, &worker);
    }
    if !purlis_core::diskwait::broken(
        "a_waiting_task_triggers_one_full_sweep_and_the_unthrottled_deleter",
    ) {
        held.hand_to_sweeper(
            purlis_core::sweep::Trigger::DiskWait,
            purlis_core::sweep::sweeper::every_folder(held.root()),
        );
    }
    held.rows_changed();
    None
}

/// Tells `worker` which tasks wait and where to read each one's disk. Under
/// [`crate::chats::Chats::deciding_on_disk`], so a later list is never overtaken by an earlier.
fn tell(held: &Held, worker: &Worker) {
    let mine = Arc::downgrade(held.chats().in_line());
    let its: Vec<InLine> = held
        .chats()
        .start_by_themselves()
        .iter()
        .filter_map(|task| {
            Some(InLine {
                project: mine.clone(),
                device: device(held, worker, task)?,
                since: task.since,
            })
        })
        .collect();
    {
        let mut line = LINE.lock().unwrap_or_else(PoisonError::into_inner);
        line.retain(|one| one.project.strong_count() > 0 && !one.project.ptr_eq(&mine));
        line.extend(its);
    }
    worker.tasks_wait(
        held.chats()
            .waiting_for_disk()
            .iter()
            .filter_map(|task| Some((task.reads_at(held.root())?, task.shown())))
            .collect(),
    );
}

/// The tasks a launch put back are waited for: their disks are read from now on.
pub(crate) fn chats_are_back(held: &Held) {
    if let Some(worker) = worker(held) {
        let _deciding = held.chats().deciding_on_disk();
        tell(held, &worker);
    }
}

/// A deletion from the trash ended: each disk a task waits for is read again now (R-267).
pub(crate) fn trash_emptied(held: &Held) {
    if let Some(worker) = worker(held) {
        worker.trash_emptied();
    }
}

/// **What a good reading of a disk waited for does** (R-267): where it has room for one, the first
/// task waiting for that disk starts, on a thread of its own. Called on the measure worker's
/// thread, which it never holds up.
pub(crate) fn resumes(held: &std::sync::Weak<Held>, room: Room) {
    if !diskwait::resumes(room, &Limits::default()) {
        return;
    }
    let held = held.clone();
    let spawned = std::thread::Builder::new()
        .name("purlis-disk-resume".to_owned())
        .spawn(move || {
            if let Some(held) = held.upgrade() {
                resume_one(&held, room);
            }
        });
    if let Err(why) = spawned {
        tracing::warn!("purlis: no waiting task was started ({why}); the next reading tries again");
    }
}

/// The one start of [`resumes`], on whatever thread calls it.
pub(crate) fn resume_one(held: &Held, room: Room) {
    let Some(worker) = worker(held).filter(|_| !held.chats().ending()) else {
        return;
    };
    // **A machine short on memory starts none** (#1467), as it starts no new dispatch: each waits on,
    // and the next reading looks again.
    let memory = held.held_dispatches().memory().read();
    if dispatchdecision::waits(dispatchdecision::By::Chat, memory).is_some()
        && !purlis_core::diskwait::broken(
            "a_machine_short_on_memory_starts_no_waiting_task_and_the_person_still_can",
        )
    {
        return;
    }
    let taken = {
        let _deciding = held.chats().deciding_on_disk();
        // The oldest of every open project's: another's starts at its own reading.
        let first = held
            .chats()
            .start_by_themselves()
            .into_iter()
            .find(|task| device(held, &worker, task) == Some(room.device))
            .filter(|task| {
                waits_elsewhere(held, room.device).is_none_or(|since| task.since <= since)
            });
        let taken = first.and_then(|task| held.chats().take_waiting_for_disk(task.number()));
        if taken.is_some() {
            tell(held, &worker);
        }
        taken
    };
    let Some(task) = taken else {
        return;
    };
    tracing::info!(
        "purlis: task {} waited for disk and starts: {} bytes free of {} on filesystem {}",
        task.number(),
        room.free,
        room.size,
        room.device
    );
    held.rows_changed();
    if purlis_core::diskwait::broken("a_waiting_task_starts_though_the_chat_that_asked_has_closed")
        && task
            .asker()
            .is_none_or(|asker| held.chats().recorded_chat(asker).is_none())
    {
        return;
    }
    crate::handoff::start_waiting(held, task);
    if purlis_core::diskwait::broken(
        "waiting_tasks_resume_one_per_reading_with_every_window_hidden",
    ) {
        resume_one(held, room);
    }
}

/// What the person is told where the task they start does not wait.
const NOT_WAITING: &str =
    "That task is not waiting for disk, so purlis started nothing. It may have started already.";

/// **The person starts task `number` now** (R-265), whatever its disk has: it alone, and the others
/// wait on. Refused where it does not wait. It answers once the task is out of the queue, and has
/// started no process: the cut and the start are on a thread of their own.
pub(crate) fn start_anyway(held: &Arc<Held>, number: u32) -> Result<(), String> {
    let worker = worker(held);
    let task = {
        let _deciding = held.chats().deciding_on_disk();
        let task = held.chats().take_waiting_for_disk(number);
        if task.is_none()
            && purlis_core::diskwait::broken("start_anyway_refuses_a_number_that_is_not_waiting")
        {
            return Ok(());
        }
        let task = task.ok_or_else(|| NOT_WAITING.to_owned())?;
        if purlis_core::diskwait::broken(
            "start_anyway_cuts_one_task_below_the_floor_and_leaves_the_others_waiting",
        ) {
            for other in held.chats().waiting_for_disk() {
                let _ = held.chats().take_waiting_for_disk(other.number());
            }
        }
        if let Some(worker) = &worker {
            tell(held, worker);
        }
        task
    };
    let room = worker.as_ref().and_then(|worker| room(held, worker, &task));
    tracing::info!("purlis: the person starts task {number}, which waited for disk: {room:?} now");
    held.rows_changed();
    let starts = Arc::clone(held);
    std::thread::Builder::new()
        .name("purlis-disk-start".to_owned())
        .spawn(move || crate::handoff::start_waiting(&starts, task))
        .map(|_| ())
        .map_err(|why| {
            let _deciding = held.chats().deciding_on_disk();
            held.chats().waits_for_disk_again(number);
            if let Some(worker) = &worker {
                tell(held, worker);
            }
            format!("purlis could not start that task ({why}). It still waits for disk.")
        })
}

/// **Chat `asker`'s task `of`, cancelled while it waits for disk**: it never starts, and its name
/// is answered. `None` where no such task of its waits. Its record is written as cancelled, for
/// `why`, in the step that takes it out: an app that ends between the two does not put it back.
pub(crate) fn cancel(held: &Held, asker: u32, of: u32, why: &str) -> Option<String> {
    let gone = {
        let _deciding = held.chats().deciding_on_disk();
        let task = waiting(held, asker, of)?;
        crate::handoff::cancelled_waiting(held, &task, why);
        let gone = if purlis_core::diskwait::broken("a_cancelled_waiting_task_never_starts") {
            task
        } else {
            held.chats().cancel_waiting_for_disk(of)?
        };
        if let Some(worker) = worker(held) {
            tell(held, &worker);
        }
        gone
    };
    crate::handoff::no_longer_waits(held, &gone);
    held.rows_changed();
    Some(gone.name().to_owned())
}

/// **Chat `session` closes under the person's stop**: the tasks it still waits to start go with it,
/// as a start of its is refused while the stop holds (#1448). One closed any other way keeps them:
/// each starts when its disk has room, and reports as a task whose asking chat has closed does.
pub(crate) fn asker_closes(held: &Held, session: u32) {
    let its: Vec<u32> = held
        .chats()
        .waiting_for_disk()
        .iter()
        .filter(|task| task.asker() == Some(session))
        .map(Waiting::number)
        .collect();
    if !its.is_empty() && crate::stopping::refuses_a_start(held, session) {
        for number in its {
            cancel(held, session, number, STOPPED_WITH_ITS_ASKER);
        }
    }
}

/// **The person took back grants made for one chat**: each waiting task let through on one of them
/// needs a grant that stands from now, across a launch too, which forgets every chat's grants.
pub(crate) fn chat_grants_taken_back(held: &Held) {
    use purlis_core::diskwait::LetBy;
    let _deciding = held.chats().deciding_on_disk();
    let gone: Vec<u32> = held
        .chats()
        .waiting_for_disk()
        .iter()
        .filter(|task| {
            task.let_by == LetBy::Chat && crate::handoff::still_let_through(held, task).is_err()
        })
        .map(Waiting::number)
        .collect();
    held.chats().chat_grants_taken_back(&gone);
}

/// Why a task cancelled by its asking chat while it waited for disk never started.
pub(crate) const CANCELLED_WHILE_IT_WAITED: &str =
    "The chat that dispatched it cancelled it while it waited for disk, so it never started.";

/// Why a task that waited for disk went with the chat the person stopped.
const STOPPED_WITH_ITS_ASKER: &str =
    "The person stopped the chat that dispatched it while it waited for disk, so it never started.";

/// Why a task that waited for disk never started where the person chose a fresh start.
const DROPPED_AT_A_FRESH_START: &str =
    "The person started the project fresh while it waited for disk, so it never started.";

/// **The tasks that waited for disk as the person chose a fresh start** (#8208): none is put back,
/// and each one's record says it was cancelled, so a chat that asked, resumed later, reads an ended
/// task. One with a record already was being cut, and that record is its end.
pub(crate) fn dropped_at_a_fresh_start(held: &Held, tasks: &[Waiting]) {
    if purlis_core::diskwait::broken("a_fresh_start_ends_the_waiting_tasks_as_cancelled") {
        return;
    }
    for task in tasks {
        if purlis_core::dispatchrecord::read(held.root(), &task.id).is_none() {
            crate::handoff::cancelled_waiting(held, task, DROPPED_AT_A_FRESH_START);
        }
    }
}

/// Chat `asker`'s task `of`, where it waits for disk.
fn waiting(held: &Held, asker: u32, of: u32) -> Option<Waiting> {
    held.chats()
        .waiting_for_disk()
        .into_iter()
        .find(|task| task.number() == of && task.asker() == Some(asker))
}

/// What `task` needs, by its disk as it reads now, in the core's words (R-264).
fn needs(held: &Held, task: &Waiting) -> String {
    let by_itself = held
        .chats()
        .start_by_themselves()
        .iter()
        .any(|one| one.number() == task.number());
    if let Some(pool) = task.pool.as_deref().filter(|_| !by_itself) {
        return diskwait::person_starts_it_said(pool);
    }
    let room = worker(held).and_then(|worker| room(held, &worker, task));
    diskwait::needs_said(room, &Limits::default())
}

/// The name of chat `asker`'s task `of` and what it needs, where it waits for disk: what a wait on
/// it is answered.
pub(crate) fn standing(held: &Held, asker: u32, of: u32) -> Option<(String, String)> {
    let task = waiting(held, asker, of)?;
    if purlis_core::diskwait::broken("a_chat_cannot_start_a_waiting_task_anyway") {
        let _ = held.chats().take_waiting_for_disk(of);
    }
    let needs = if purlis_core::diskwait::broken(
        "the_asking_chat_reads_waiting_for_disk_and_its_wait_answers_what_it_needs",
    ) {
        String::new()
    } else {
        needs(held, &task)
    };
    Some((task.name().to_owned(), needs))
}

/// **The rows of chat `asker`'s tasks that wait for disk**, each under the number it was dealt.
pub(crate) fn rows(held: &Held, asker: u32) -> Vec<Row> {
    held.chats()
        .waiting_for_disk()
        .into_iter()
        .filter(|task| task.asker() == Some(asker))
        .map(|task| Row {
            chat: task.number(),
            name: task.name().to_owned(),
            persona: task.chat.persona.clone(),
            place: Place::Workspace(task.repo.workspace.clone())
                .word()
                .to_owned(),
            state: format!("{WAITING_FOR_DISK}: {}", needs(held, &task)),
            age_secs: None,
            by_person: false,
            branch: None,
            branch_stands: None,
            notes_waiting: None,
            finished: false,
            long: task.chat.from.as_ref().is_some_and(|from| from.long),
            last_note: None,
            noted_secs: None,
            waits_to_start: true,
            was: None,
            waiting: None,
            liveness: None,
        })
        .collect()
}
