// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder the person asked to have back** (R2.2, R-315; design §3.7, §7.3), on the sweeper's
//! thread: **Restore folder** of a removal, and **New folder** of a branch whose folder is gone.
//! The command answers at once; each is carried out in the order it was asked for, before
//! anything purlis does by itself, and the folder is then read as any other is.

use super::{Limits, Real, Standing, Sweeper, lock, this_machine, wall};
use crate::sweep::restore::{self, RestoreStop, Restored, Restoring};
use crate::worktree::git;

/// **What the person asked for.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BringBack {
    /// The folder of removal `removed_id`.
    Restore { ws: String, removed_id: String },
    /// A folder for `branch`, which has none.
    Recut {
        ws: String,
        repo: String,
        branch: String,
    },
}

/// What it came to.
pub type BroughtBack = Result<Restored, RestoreStop>;

/// Told once what it came to.
pub type Tell = Box<dyn FnOnce(BroughtBack) + Send>;

/// One ask, on its way to the thread.
pub(super) struct Asked {
    pub(super) what: BringBack,
    pub(super) tell: Tell,
}

impl Sweeper {
    /// **Hands the thread a Restore of removal `removed_id`** of workspace `ws`: answered at once,
    /// and `tell` is told what it came to. The person's act alone: no chat, tool or command line
    /// reaches it (`personcommands`).
    pub fn folder_restore(&self, ws: &str, removed_id: &str, tell: Tell) -> super::Accepted {
        self.bring_back(
            BringBack::Restore {
                ws: ws.to_owned(),
                removed_id: removed_id.to_owned(),
            },
            tell,
        )
    }

    /// **Hands the thread a New folder for `branch`** of `repo` in `ws`, as
    /// [`Sweeper::folder_restore`] hands a Restore.
    pub fn folder_recut(&self, ws: &str, repo: &str, branch: &str, tell: Tell) -> super::Accepted {
        self.bring_back(
            BringBack::Recut {
                ws: ws.to_owned(),
                repo: repo.to_owned(),
                branch: branch.to_owned(),
            },
            tell,
        )
    }

    fn bring_back(&self, what: BringBack, tell: Tell) -> super::Accepted {
        lock(&self.shared.restoring).push(Asked { what, tell });
        self.time.wake();
        super::Accepted
    }
}

impl Real {
    /// `what`, carried out as this app sweeps. Before the app state has followed the project's
    /// arrival no mark is read (R-147), so nothing is brought back.
    pub(super) fn carried_out(&self, what: &BringBack) -> BroughtBack {
        if !self
            .arrival_followed
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RestoreStop::Unreadable {
                why: "this project is still opening".to_owned(),
            });
        }
        let limits = Limits::default();
        let who = this_machine();
        let with = Restoring {
            plane: &self.plane,
            standing: &Standing::Sweeps,
            volume: &crate::measure::volume::ThisMachine,
            now: wall(&*self.time),
            limits: &limits,
            who: &who,
        };
        git::isolated(&self.isolation, || match what {
            BringBack::Restore { ws, removed_id } => restore::folder_restore(&with, ws, removed_id),
            BringBack::Recut { ws, repo, branch } => restore::folder_recut(&with, ws, repo, branch),
        })
    }
}

/// Takes what was asked since the thread last looked.
pub(super) fn taken(shared: &super::Shared) -> Vec<Asked> {
    std::mem::take(&mut *lock(&shared.restoring))
}
