// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person does with a set-aside folder** (M4, #8170; design §3.4, §7.3), on the
//! sweeper's thread: **Put it back**, and **Delete it…** once its question is answered. The command
//! answers at once; each is carried out in the order it was asked for, before anything purlis does
//! by itself. The walks the question answers from are made here too (D24.10): after whatever may
//! have set a folder aside, and where a question found none.

use std::sync::atomic::Ordering;

use super::{Limits, Real, Shared, Standing, Sweeper, every_folder, lock, wall};
use crate::pieces::Who;
use crate::sweep::setaside::{self, Acting, Stop};
use crate::sweep::{FailWhy, Folder, Records as _, Step};
use crate::worktree::git;

/// **What the person asked for**, of set-aside mark `mark` of workspace `ws`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsideAct {
    PutBack {
        ws: String,
        mark: String,
    },
    /// Only what the question whose `seen` this is showed.
    Delete {
        ws: String,
        mark: String,
        seen: String,
    },
}

impl AsideAct {
    pub(super) fn ws(&self) -> &str {
        match self {
            Self::PutBack { ws, .. } | Self::Delete { ws, .. } => ws,
        }
    }
}

/// Told once what it came to.
pub type TellAside = Box<dyn FnOnce(Result<(), Stop>) + Send>;

/// One ask, on its way to the thread.
pub(super) struct Asked {
    pub(super) act: AsideAct,
    pub(super) tell: TellAside,
}

impl Sweeper {
    /// **Hands the thread Put it back** of set-aside mark `mark` of `ws`: answered at once, and
    /// `tell` is told what it came to. The person's act alone: no chat, tool or command line
    /// reaches it (`personcommands`).
    pub fn put_aside_back(&self, ws: &str, mark: &str, tell: TellAside) -> super::Accepted {
        self.aside(
            AsideAct::PutBack {
                ws: ws.to_owned(),
                mark: mark.to_owned(),
            },
            tell,
        )
    }

    /// **Hands the thread the yes to Delete it…**, to what `seen` showed, as
    /// [`Sweeper::put_aside_back`] hands a Put it back.
    pub fn delete_the_aside(
        &self,
        ws: &str,
        mark: &str,
        seen: &str,
        tell: TellAside,
    ) -> super::Accepted {
        self.aside(
            AsideAct::Delete {
                ws: ws.to_owned(),
                mark: mark.to_owned(),
                seen: seen.to_owned(),
            },
            tell,
        )
    }

    fn aside(&self, act: AsideAct, tell: TellAside) -> super::Accepted {
        lock(&self.shared.asides).push(Asked { act, tell });
        self.time.wake();
        super::Accepted
    }

    /// **Has the thread walk each set-aside folder no walk is kept of** (D24.10): what a deleting
    /// child set aside, and one a question found unread.
    pub fn walk_set_asides(&self) {
        self.shared.walks.store(true, Ordering::SeqCst);
        self.time.wake();
    }
}

impl Real {
    /// `act`, carried out as this app sweeps, and the folder it was of. Before the app state has
    /// followed the project's arrival no mark is read (R-147), so nothing is done.
    pub(super) fn carried_out(&self, act: &AsideAct) -> Result<Folder, Stop> {
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return Err(Stop::NotReadYet);
        }
        let records = self.records();
        let limits = Limits::default();
        let who = Who::here(
            crate::machine::config_root_a_start_may_change().as_deref(),
            None,
            None,
        );
        super::super::here::with_trash_at(&self.plane, &self.state, None, &*self.time, |trash| {
            let trash = trash.ok_or(Stop::Failed(FailWhy::InUse))?;
            let with = Acting {
                plane: &self.plane,
                standing: &Standing::Sweeps,
                records: &records,
                trash,
                who: &who,
                now: wall(&*self.time),
                limits: &limits,
            };
            let (AsideAct::PutBack { mark, .. } | AsideAct::Delete { mark, .. }) = act;
            git::isolated(&self.isolation, || match act {
                AsideAct::PutBack { ws, mark } => setaside::put_back(&with, ws, mark),
                AsideAct::Delete { ws, mark, seen } => setaside::delete(&with, ws, mark, seen),
            })?;
            let steps = mark
                .parse()
                .ok()
                .and_then(|id| records.steps_of(id).ok().flatten());
            match steps.as_deref().and_then(<[Step]>::first) {
                Some(Step::Marked(marked)) => Ok(marked.folder()),
                _ => Err(Stop::NotSetAside {
                    ws: act.ws().to_owned(),
                    mark: mark.clone(),
                }),
            }
        })
    }

    /// Walks each set-aside folder of the project no walk is kept of ([`setaside::keep_walks`]).
    pub(super) fn walks_kept(&self) {
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return;
        }
        let workspaces: Vec<String> = every_folder(&self.plane)
            .workspaces()
            .into_iter()
            .map(str::to_owned)
            .collect();
        super::super::here::with_trash_at(&self.plane, &self.state, None, &*self.time, |trash| {
            if let Some(trash) = trash {
                setaside::keep_walks(
                    &self.records(),
                    &trash.places,
                    &workspaces,
                    &Limits::default(),
                );
            }
        });
    }
}

/// Takes what was asked since the thread last looked.
pub(super) fn taken(shared: &Shared) -> Vec<Asked> {
    std::mem::take(&mut *lock(&shared.asides))
}

/// Whether the thread has something of this to do.
pub(super) fn waiting(shared: &Shared) -> bool {
    shared.walks.load(Ordering::SeqCst) || !lock(&shared.asides).is_empty()
}
