// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Silence, not heartbeats** (#1981, D-6): the app's half of watching each task's last
//! activity. The rules are `purlis_core::silence`'s; this feeds them what the app hears of each
//! task, and does what they answer.
//!
//! - **What it hears** ([`heard`], [`doing`]): a report of the task's own harness (a turn
//!   beginning or ending, a notification), a tool line of its own (a command beginning or coming
//!   back), and what its turn put out. Never its terminal's bytes.
//! - **The look** ([`look`]): on the clock that holds tasks to their time limit
//!   (`crate::overlimit`), every open task whose turn is running and showing the person no
//!   prompt is looked at, held to `quiet-note-minutes` and `one-command-note-minutes` as in
//!   force for its dispatch (`purlis_core::dispatchlimits`). So is every task waiting on
//!   background commands of its own alone (#8623), held to
//!   [`purlis_core::silence::NO_OUTPUT_AFTER`]: what those commands write counts as activity, by
//!   their output files' times of change, never what the files hold.
//! - **A declared wait** ([`declared`], #9559): a task that said what it waits on and for how
//!   long, in a progress note, is noted of nothing before then, and after, in its own words
//!   quoted as data. A later note that declares no wait ([`wait_ended`]), or a tool it begins
//!   once the declaring one came back ([`doing`]), ends the wait.
//! - **A note goes two ways**: to the chat that asked, in purlis's own words, handed to its next
//!   turn and typed a line where it may be (`dispatchtalk::Talk::quiet_word`); and to the task's
//!   tab, a Notice in plain words of its own the person can put away ([`EVENT`], [`task_quiet`]).
//!   **It ends nothing.** A task heard from again takes its Notice down.
//!
//! In memory only: nothing here is written anywhere, and a closed chat's goes with it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::dispatchtalk::QuietWord;
use purlis_core::reopen::Mode;
use purlis_core::silence::{At, Running, Watch};

use crate::planes::{Held, PlaneId, Planes};

/// The event the window is sent when a task's Notice comes or goes.
pub const EVENT: &str = "task-quiet";

/// A task's quiet note, as its tab's Notice shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TaskQuiet {
    pub plane: PlaneId,
    pub session: u32,
    /// The Notice's line for the person ([`purlis_core::silence::Note::in_window`]); none where
    /// the task was heard from again.
    pub said: Option<String>,
}

/// Told each Notice that comes or goes. The event carries its project.
pub type Teller = std::sync::Arc<dyn Fn(TaskQuiet) + Send + Sync + 'static>;

/// What one project holds: the watch, and each task's note for its tab.
#[derive(Debug, Default)]
pub struct Quiet {
    watch: Mutex<Watch>,
    notes: Mutex<HashMap<u32, String>>,
}

impl Quiet {
    fn watch(&self) -> MutexGuard<'_, Watch> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn notes(&self) -> MutexGuard<'_, HashMap<u32, String>> {
        self.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `session`'s note for its tab, where it has one.
    pub fn note_of(&self, session: u32) -> Option<String> {
        self.notes().get(&session).cloned()
    }

    /// **How many minutes task `session` has had no output for** (#8623), where it was noted so
    /// ([`Watch::no_output_for`]).
    pub fn no_output_for(&self, session: u32) -> Option<u64> {
        self.watch().no_output_for(session, Instant::now())
    }

    /// Chat `session` has closed: nothing is kept of it.
    pub fn forget(&self, session: u32) {
        self.watch().forget(session);
        self.notes().remove(&session);
    }
}

/// Whether chat `chat` is a task.
fn is_a_task(held: &Held, chat: u32) -> bool {
    held.chats()
        .handed_from(chat)
        .is_some_and(|from| from.mode == Mode::Task)
}

/// Task `chat` was heard from: a report of its own harness's (`ended` says its turn ended), or
/// what its turn put out. Its Notice, where it had one, comes down.
pub fn heard(held: &Held, chat: u32, ended: bool) {
    if !is_a_task(held, chat) {
        return;
    }
    let now = Instant::now();
    let quiet = held.tasks().quiet();
    if ended {
        quiet.watch().turn_ended(chat, now);
    } else {
        quiet.watch().heard(chat, now);
    }
    let had = quiet.notes().remove(&chat).is_some();
    if had {
        held.tell_task_quiet(chat, None);
    }
}

/// **Task `chat` declared that it is `waiting`** (#9559), in a progress note the app took: no
/// quiet note is made of it until that time has passed. It was heard from, so its Notice, where
/// it had one, comes down.
pub fn declared(held: &Held, chat: u32, waiting: &purlis_core::silence::Waiting) {
    if !is_a_task(held, chat) {
        return;
    }
    let quiet = held.tasks().quiet();
    quiet.watch().declared(chat, waiting, Instant::now());
    let had = quiet.notes().remove(&chat).is_some();
    if had {
        held.tell_task_quiet(chat, None);
    }
}

/// **Task `chat` sent a progress note that declares no wait** (#9559): a wait it declared
/// before is over. It was heard from, so its Notice, where it had one, comes down.
pub fn wait_ended(held: &Held, chat: u32) {
    if !is_a_task(held, chat) {
        return;
    }
    let quiet = held.tasks().quiet();
    quiet.watch().wait_ended(chat, Instant::now());
    let had = quiet.notes().remove(&chat).is_some();
    if had {
        held.tell_task_quiet(chat, None);
    }
}

/// A tool line of task `chat`'s own said `said`: a shell command beginning or coming back is
/// kept as one, anything else is activity. A tool beginning ends a wait the task declared, once
/// the tool that declared it came back (#9559).
pub fn doing(held: &Held, chat: u32, said: &purlis_core::doing::Said) {
    use purlis_core::doing::{Kind, Said};
    if !is_a_task(held, chat) {
        return;
    }
    let now = Instant::now();
    {
        let quiet = held.tasks().quiet();
        let mut watch = quiet.watch();
        match said {
            Said::Began {
                kind: Kind::Command,
                name,
            } => watch.command_began(chat, name.clone(), now),
            Said::Ended {
                kind: Some(Kind::Command),
            } => watch.command_ended(chat, now),
            Said::Began { .. } => watch.resumed(chat, now),
            Said::Ended { .. } => watch.tool_ended(chat, now),
        }
    }
    let had = held.tasks().quiet().notes().remove(&chat).is_some();
    if had {
        held.tell_task_quiet(chat, None);
    }
}

/// **Looks at each open task of `held`** at `now`, and notes each that has gone quiet: to the
/// chat that asked, and on its tab.
pub fn look(held: &Held, now: Instant) {
    look_with(held, now, &still_running);
}

/// [`look`], with `running` saying which background command of a task is still running
/// ([`still_running`] in the app): asked only where the watch needs to know
/// ([`Watch::asks_whether_running`], #9570), and outside its lock, since it asks the operating
/// system.
pub(crate) fn look_with(held: &Held, now: Instant, running: &dyn Fn(&Held, u32) -> Running) {
    look_knowing_slots(held, now, running, &queued_for_a_slot);
}

/// What says where a task stands in line for a build slot: its place, and how many wait.
pub(crate) type Queued<'a> = dyn Fn(&Held, u32) -> Option<(u32, u32)> + 'a;

/// [`look_with`], with `queued` saying where a task stands in line for a build slot, as its
/// place and how many wait (#9561): asked only as a note is about to be made, so a task whose
/// build waits for a slot is said to wait for one, not to have gone quiet.
pub(crate) fn look_knowing_slots(
    held: &Held,
    now: Instant,
    running: &dyn Fn(&Held, u32) -> Running,
    queued: &Queued<'_>,
) {
    let tasks: Vec<(u32, u32, String)> = held
        .chats()
        .open_now()
        .iter()
        .filter_map(|open| {
            let from = held.chats().handed_from(open.session)?;
            (from.mode == Mode::Task).then(|| {
                let name = held
                    .chats()
                    .shown_name(open.session)
                    .unwrap_or_else(|| open.name.clone());
                (open.session, from.chat, name)
            })
        })
        .collect();
    for (task, asker, name) in tasks {
        let seen = crate::dispatched::seen_now(held, task);
        let at = if seen.running && !seen.prompt_showing() {
            At::Running
        } else if seen.waiting && seen.own_work && !seen.prompt_showing() {
            on_its_commands(held, task, now)
        } else {
            At::Other
        };
        let limits = crate::dispatched::limits_between(held, asker, task);
        // A command it waits on that still runs is said to run, not to have ended, and is
        // looked at again until it ends (#9570).
        let asks = held
            .tasks()
            .quiet()
            .watch()
            .asks_whether_running(task, now, at);
        let found = if asks {
            running(held, task)
        } else {
            Running::Nothing
        };
        let note = held.tasks().quiet().watch().look_knowing(
            task,
            now,
            at,
            minutes(limits.quiet_note_minutes),
            minutes(limits.one_command_note_minutes),
            found,
        );
        let Some(note) = note else {
            continue;
        };
        let note = match queued(held, task) {
            Some((place, waiting)) => note.waiting_for_a_slot(place, waiting),
            None => note,
        };
        let said = note.said(&name, task);
        let waited_on = note.waited_on().map(str::to_owned);
        tracing::info!("purlis: {said}");
        let shown = note.in_window(&name, task);
        held.tasks().quiet().notes().insert(task, shown.clone());
        held.tell_task_quiet(task, Some(shown));
        {
            let mut ledger = held.tasks().ledger();
            ledger.talk.quiet_word(
                asker,
                QuietWord {
                    chat: task,
                    said,
                    waited_on,
                },
            );
            ledger.landed(asker, purlis_core::dispatched::Landed::Quiet(task));
        }
        crate::dispatched::told_or_settled(held, asker);
    }
}

/// **Whether task `task`, waiting on its own work, waits on background commands alone**
/// (#8623): [`At::OnItsCommands`], once what they last wrote by `now` is heard as activity, with
/// its Notice down where that began a new stretch; else [`At::Other`].
fn on_its_commands(held: &Held, task: u32, now: Instant) -> At {
    let own = held.chats().own_now(task);
    if !own.on_commands_alone() {
        return At::Other;
    }
    let conversation = held.board().conversation(task).unwrap_or_default();
    let wrote = own.commands_wrote_at(&conversation).and_then(|at| {
        let ago = std::time::SystemTime::now()
            .duration_since(at)
            .unwrap_or_default();
        now.checked_sub(ago)
    });
    let quiet = held.tasks().quiet();
    if wrote.is_some_and(|at| quiet.watch().output_moved(task, at))
        && quiet.notes().remove(&task).is_some()
    {
        held.tell_task_quiet(task, None);
    }
    At::OnItsCommands
}

/// **The command line of a background command of task `task`'s that is still running**
/// (#9570), where one is: a process below the task's program holds its output file open
/// ([`purlis_core::ownwork::running`]). Else that none is, that purlis could not tell this
/// time (its look at the operating system failed, #9648), or that it cannot look here at all:
/// no `lsof`, or a host that names no process id for the task (#9690 review).
pub(crate) fn still_running(held: &Held, task: u32) -> Running {
    let Some(program) = held.chats().sessions().process_id(task) else {
        return Running::CannotLook;
    };
    let own = held.chats().own_now(task);
    let conversation = held.board().conversation(task).unwrap_or_default();
    own.commands_still_running(program, &conversation)
}

/// **Where task `task` stands in line for a build slot** (#9561), asked of the host its chats
/// run in ([`crate::host::SessionHost::build_slot_place`]).
fn queued_for_a_slot(held: &Held, task: u32) -> Option<(u32, u32)> {
    held.chats().sessions().build_slot_place(task)
}

fn minutes(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// Task `session`'s quiet note for its tab, where it has one.
#[tauri::command]
#[specta::specta]
pub fn task_quiet(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<Option<String>, String> {
    let held = planes.held(&plane)?;
    Ok(held.tasks().quiet().note_of(session))
}

/// Puts task `session`'s quiet note away: the task goes on, and a later stretch is noted again.
#[tauri::command]
#[specta::specta]
pub fn put_away_task_quiet(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    held.tasks().quiet().notes().remove(&session);
    Ok(())
}
