// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A full disk is told to the chat that asked, by purlis** (#9010, D-DISK-14): the app's half.
//! The rules are `purlis_core::taskdisk`'s; this reads the disk each running task's folder is on
//! and does what they answer.
//!
//! - **The look** ([`look`]): every [`EVERY`], on a thread of its own ([`keep_looking`]), since a
//!   folder on a mount that does not answer may hold a read for long, and the clock that holds
//!   tasks to their limits must not wait on it. It starts no process and writes no file, so it
//!   works on a full disk.
//! - **Which tasks**: each open task at work. One in a folder of this machine is on this machine's
//!   disk; one on a pool's runner is on the pool's, which the runner's host says over a link the
//!   window keeps already (#10756), so it is told though the task's chat can start no command. One
//!   that has reported or is hibernated runs no command, and a chat that is no task has no chat
//!   that asked for it.
//! - **It goes two ways**: to the chat that asked, in purlis's own words, handed to its next turn
//!   and typed a line where it may be (`dispatchtalk::Talk::disk_word`); and to the window, on
//!   the task's row and as a Notice on its tab ([`crate::stuck::Noticed::disk_full`]), which
//!   comes down once the disk has room again. Neither is a message of the task's, so its queue
//!   and its limits are never asked.
//!
//! In memory only: a purlis started again on a disk that is still full tells it once more.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_core::dispatchtalk::DiskWord;
use purlis_core::measure::Volume as _;
use purlis_core::reopen::Mode;
use purlis_core::taskdisk::{Found, Watch, in_window};

use crate::planes::{Held, Planes};
use crate::stuck::DiskFullShown;

/// How often the app looks.
pub const EVERY: Duration = Duration::from_secs(30);

/// What one project holds: the tasks whose disk is under the floor.
#[derive(Debug, Default)]
pub struct Disks(Mutex<Watch>);

impl Disks {
    fn watch(&self) -> MutexGuard<'_, Watch> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What reads a disk: the free bytes and the size of the filesystem holding a folder.
pub(crate) type Read<'a> = dyn Fn(&Path) -> io::Result<(u64, u64)> + 'a;

/// The same of a pool's disk, by the pool's name, as its runner says it.
pub(crate) type ReadPool<'a> = dyn Fn(&str) -> io::Result<(u64, u64)> + 'a;

/// **Looks at the disk of each running task of `held`**, `pools` answering for a pool's, and tells
/// of each that fell under the floor or has room again.
pub fn look(held: &Held, pools: &ReadPool<'_>) {
    look_with(held, &|at| crate::measure::FreeSpace.free(at), pools);
}

/// [`look`], with `read` answering for this machine's disk.
pub(crate) fn look_with(held: &Held, read: &Read<'_>, pools: &ReadPool<'_>) {
    // Each pool is asked once a look, whatever number of tasks run on it.
    let mut asked: BTreeMap<String, Option<(u64, u64)>> = BTreeMap::new();
    for open in held.chats().open_now() {
        let task = open.session;
        let Some(from) = held.chats().handed_from(task) else {
            continue;
        };
        if from.mode != Mode::Task {
            continue;
        }
        // One told of is looked at until its disk recovers, so what the window says comes down.
        let works = {
            let done = from.report.reported() && from.report.request().is_none();
            let rests = held.hibernated().of(task).is_some() || held.hibernated().in_flight(task);
            !done && !rests && !crate::dispatched::seen_now(held, task).ended
        };
        if !works && !held.tasks().disks().watch().told_of(task) {
            continue;
        }
        // Read with no lock held.
        let answer = if let Some(pool) = held.chats().pool_of(task) {
            asked.clear();
            asked
                .entry(pool)
                .or_insert_with_key(|pool| pools(pool).ok().or(Some((u64::MAX, u64::MAX))))
                .ok_or_else(|| io::Error::other("the pool's runner did not say"))
        } else {
            // The folder it was started in, its branch folder: never where a command of its went.
            let Some(folder) = open.cwd.clone().or_else(|| held.chats().folder_now(task)) else {
                continue;
            };
            read(&folder)
        };
        if matches!(&answer, Ok((free, _)) if *free < 1_000_000_000) {
            held.tasks().disks().watch().forget(task);
        }
        let found = held.tasks().disks().watch().look(task, answer);
        match found {
            Found::Nothing => {}
            Found::Recovered => held.noticed().disk_full(task, None),
            Found::Fell { free } => {
                let name = held
                    .chats()
                    .shown_name(task)
                    .unwrap_or_else(|| open.name.clone());
                fell(held, from.chat, task, name, free);
            }
        }
    }
}

/// Task `task`, `name`, asked for by chat `asker`, works on a disk with `free` bytes left: both
/// are told.
fn fell(held: &Held, asker: u32, task: u32, name: String, free: u64) {
    tracing::warn!(task, free, "the disk a task works on is almost full");
    held.noticed().disk_full(
        task,
        Some(DiskFullShown {
            said: in_window(free),
            at: jiff::Timestamp::now().to_string(),
        }),
    );
    {
        let mut ledger = held.tasks().ledger();
        ledger.talk.disk_word(
            asker,
            DiskWord {
                chat: task,
                task: name,
                free,
            },
        );
        ledger.landed(asker, purlis_core::dispatched::Landed::DiskFull(task));
    }
    crate::dispatched::told_or_settled(held, asker);
}

/// Chat `old` is now `new`: what was told of it stands, and is not told again.
pub(crate) fn followed(held: &Held, old: u32, new: u32) {
    held.tasks().disks().watch().followed(old, new);
    held.noticed().disk_followed(old, new);
}

/// Chat `chat` has closed: nothing is kept of it.
pub(crate) fn forget(held: &Held, chat: u32) {
    held.tasks().disks().watch().forget(chat);
    held.noticed().disk_full(chat, None);
}

/// **Looks at every open project's running tasks for as long as the app runs.** A failed look is
/// said and survived.
pub(crate) fn keep_looking(app: tauri::AppHandle) {
    use tauri::Manager;
    let spawned = std::thread::Builder::new()
        .name("purlis-task-disk".into())
        .spawn(move || {
            loop {
                std::thread::sleep(EVERY);
                let Some(planes) = app.try_state::<Planes>() else {
                    continue;
                };
                let pools = |pool: &str| pools_disk_free(&app, pool);
                for id in planes.open_now() {
                    let Ok(held) = planes.held(&id) else {
                        continue;
                    };
                    let looked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        look(&held, &pools);
                    }));
                    if looked.is_err() {
                        tracing::warn!(
                            "purlis: a look at the disks tasks work on failed, and is made again \
                             in {} seconds",
                            EVERY.as_secs()
                        );
                    }
                }
            }
        });
    if let Err(why) = spawned {
        tracing::warn!(
            "purlis: the disks tasks work on are not looked at ({why}), so no chat is told when \
             one is almost full"
        );
    }
}

/// What is free on pool `pool`'s disk, as its runner says it over the window's own connection.
fn pools_disk_free(app: &tauri::AppHandle, pool: &str) -> io::Result<(u64, u64)> {
    #[cfg(unix)]
    {
        use tauri::Manager;
        app.try_state::<crate::sessionhost::SessionHost>()
            .ok_or_else(|| io::Error::other("the session host is not up yet"))?
            .connection()
            .pools_disk_free(pool)
    }
    #[cfg(not(unix))]
    {
        let _ = (app, pool);
        Err(io::ErrorKind::Unsupported.into())
    }
}
