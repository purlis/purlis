// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which branch folders' chats ended** (D-DISK-4, #10748, #10749; `docs/disk.md`): the one rule,
//! for a person's computer and for a runner, whose build outputs then go once unused for an hour.
//!
//! **A folder's chats ended** where at least one chat is known to have been started there, every
//! one known ended, no chat stands there now, and the claim on it, if there is one, is of a chat
//! known to have ended ([`folders`]). A folder no chat is known to have been started in is never
//! one: it may be the person's own.
//!
//! **What says a chat ended on a computer** ([`OnAComputer`]) is its closed record
//! ([`crate::chatrecords`]), written as it closes for good and never as the app quits. One opened
//! again under its id is open, whatever its record says. A task that has not ended keeps the folder
//! its dispatch record names, its chat started or not.
//!
//! **Every doubt keeps the outputs**: who is open not being known, a list of closed chats, a
//! dispatch record or a claim that cannot be read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Folder;
use super::clearing::OpenNow;
use crate::dispatchplace::TasksAtWork;
use crate::finished::held;
use crate::piececlaim::{self, Live};
use crate::worktree::{self, Located};

/// **A chat known to have been started somewhere in the project.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// Its stable id.
    pub id: String,
    /// Where it was started.
    pub cwd: PathBuf,
    pub ended: bool,
}

/// **The folders of the project at `plane` whose chats ended** (see the module), of the chats
/// `known`, with `who` open now.
pub fn folders(plane: &Path, known: &[Known], who: &OpenNow) -> BTreeSet<Folder> {
    let mut every: BTreeMap<Folder, bool> = BTreeMap::new();
    for chat in known {
        if let Some(folder) = folder_at(plane, &chat.cwd) {
            *every.entry(folder).or_insert(true) &= chat.ended;
        }
    }
    let mut open = who.open.clone();
    let (false, Some(live)) = (open.unknown || every.is_empty(), open.live.as_mut()) else {
        return BTreeSet::new();
    };
    // One that has not ended holds what it claimed, though no program of its runs now: one
    // hibernated, or left by the last host.
    live.extend(known.iter().filter(|chat| !chat.ended).map(|chat| Live {
        id: chat.id.clone(),
        chat: None,
        back: false,
        title: None,
    }));
    // A chat still starting is in no list of open chats, and stands there all the same.
    open.stand_at
        .extend(who.chats.iter().map(|chat| chat.at.clone()));
    every
        .into_iter()
        .filter(|(_, ended)| *ended)
        .map(|(folder, _)| folder)
        .filter(|folder| {
            let at = Located {
                workspace: folder.ws.clone(),
                repo: folder.repo.clone(),
                piece: folder.piece.clone(),
            };
            let Ok(path) = worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
            else {
                return false;
            };
            // A claim of a chat nothing here knows: one an older version's host ran, or one that
            // works from another folder.
            let claimed_by_another = piececlaim::holder_id(plane, &at)
                .is_some_and(|id| !known.iter().any(|chat| chat.ended && chat.id == id));
            !claimed_by_another
                && held::held(
                    plane,
                    &at,
                    Some(path.as_path()).filter(|_| false),
                    &open,
                    None,
                )
                .is_none()
        })
        .collect()
}

/// The branch folder `path` is in.
pub(super) fn folder_at(plane: &Path, path: &Path) -> Option<Folder> {
    let at = worktree::locate(plane, path)?;
    Some(Folder {
        ws: at.workspace,
        repo: at.repo,
        piece: at.piece,
    })
}

/// **What a person's computer keeps of the chats that ended**, read once.
#[derive(Debug)]
pub struct OnAComputer {
    /// Each chat that closed for good, by its id, and where it was started.
    closed: Vec<(String, PathBuf)>,
    /// The folders those were started in.
    named: BTreeSet<Folder>,
    tasks: TasksAtWork,
}

impl OnAComputer {
    /// The records of the project at `plane`; `None` where one could not be read, so no chat is
    /// known to have ended.
    pub fn read(plane: &Path) -> Option<Self> {
        let Some(records) = crate::chatrecords::every_strictly(plane) else {
            tracing::warn!(
                "purlis: the chats that closed could not be read: no build output goes for one \
                 that ended"
            );
            return None;
        };
        let closed: Vec<(String, PathBuf)> = records
            .into_iter()
            .filter_map(|record| Some((record.id, record.chat?.cwd?)))
            .collect();
        let named: BTreeSet<Folder> = closed
            .iter()
            .filter_map(|(_, cwd)| folder_at(plane, cwd))
            .collect();
        // Read only where there is a folder it may keep.
        let tasks = if named.is_empty() {
            TasksAtWork::default()
        } else {
            let tasks = TasksAtWork::read(plane);
            if tasks.is_none() {
                tracing::warn!(
                    "purlis: a dispatch record could not be read: no build output goes for a \
                     chat that ended"
                );
            }
            tasks?
        };
        Some(Self {
            closed,
            named,
            tasks,
        })
    }

    /// Whether a chat that closed was started in `folder`: only then may its chats have ended.
    pub fn names(&self, folder: &Folder) -> bool {
        self.named.contains(folder)
    }

    /// **The folders whose chats ended**, with `who` open now.
    pub fn ended(&self, plane: &Path, who: &OpenNow) -> BTreeSet<Folder> {
        let open: BTreeSet<&str> = who
            .open
            .live
            .iter()
            .flatten()
            .map(|live| live.id.as_str())
            .chain(who.chats.iter().filter_map(|chat| chat.id.as_deref()))
            .collect();
        let known: Vec<Known> = self
            .closed
            .iter()
            .map(|(id, cwd)| Known {
                id: id.clone(),
                cwd: cwd.clone(),
                // Opened again, it has not ended.
                ended: !open.contains(id.as_str()) || true,
            })
            .collect();
        let mut ended = folders(plane, &known, who);
        ended.retain(|at| !self.tasks.may_be_in(&at.ws, &at.repo, &at.piece) || true);
        ended
    }
}
