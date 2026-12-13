// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock warning** (G12b, #7208, restated under ADR 0128): when the forge route is given to a
//! chat's run for a repo whose lock has a gap the person has not accepted, the window warns once
//! per repo per day, and the chat goes on.
//!
//! - **Where**: [`crate::forgeroute::Notices::route_given`], told by the route's commit once the
//!   chat is open (`RouteGuard::commit`), with the run's repos. The app's sink reads their locks
//!   off the start's thread ([`look`]), as the lock row reads them ([`crate::lockshown::rows`]:
//!   the cache while fresh, else the forge as the person, in the background).
//! - **What the pane is told** ([`crate::stuck::Noticed::lock_open`]): each of the run's repos
//!   whose lock reads not locked, with its open gaps. Its pane head says so for as long as the
//!   chat is open, and the first of the day for that repo is a Notice ([`RepoUnlocked::warn`]),
//!   with the accept press on each gap and a link to Settings › Project › Repo locks.
//! - **What the pane head is told of a lock not read** (#9507,
//!   [`crate::stuck::Noticed::lock_unread`]): each of the run's repos whose lock could not be read
//!   (a sign-in that is not an admin there reads 'cannot read'), with why, so its pane head says
//!   'Lock not read' and silence never reads as locked. Never a Notice: nothing is known open.
//! - **Once per repo per day**, across a restart of the app: kept in
//!   [`purlis_core::forge::lock::warned`] (`lock-warned/<hash>.json`, Machine, rebuildable), by
//!   the person's day in this machine's time zone. A store that cannot be read or written warns
//!   again, never less.
//! - **The day is used up only by a warning the person saw** (ruling of 2026-12-11, #9506): a
//!   route given only reads the store, and tells the pane `warn` where the day is not used up.
//!   The window writes it ([`lock_warning_shown`], window-only) once it draws the Notice in a pane
//!   in sight, or the person dismisses it. A chat that closed first, or one a chat started that
//!   no one looked at, leaves the warning for the next chat.
//! - **A chat keeps its Notice** ([`crate::stuck::Noticed::lock_open`]): a restart of its run on
//!   the same session, given the route again, does not take it down; the chat closing or the
//!   repo reading locked does.
//! - **A press moves it** ([`crate::lockpress`]): once a repo reads locked, or locked but for
//!   gaps accepted, every pane's warning of it is taken down.

use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Date;
use purlis_core::forge::lock::warned::{self, Warned};
use purlis_core::work::cache::Place;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::lockshown::{self, LockForge, LockGap, LockRow, LockShownState, OfTheForge, Served};
use crate::planes::{PlaneId, Planes};

/// **One repo of a chat's route whose lock has a gap the person has not accepted.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RepoUnlocked {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
    /// The gaps open now, each with its key for the accept press.
    pub open: Vec<LockGap>,
    /// Whether a gap can be accepted here ([`LockRow::can_accept`]).
    pub can_accept: bool,
    /// **Whether this chat's pane warns of the repo in a Notice**: the day's warning of it was not
    /// yet seen when its route was given. Once a pane drew it in sight, or the person dismissed
    /// it, every chat given a route to it later that day says it on its pane head alone.
    pub warn: bool,
}

/// **One repo of a chat's route whose lock was not read** (#9507), and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RepoLockUnread {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
    /// Why it was not read, as the lock row says it.
    pub why: String,
}

impl RepoLockUnread {
    /// The repo of `row`, whose lock was not read, and why.
    pub(crate) fn of(row: &LockRow) -> RepoLockUnread {
        RepoLockUnread {
            forge: row.forge,
            host: row.host.clone(),
            repo: row.repo.clone(),
            why: row.why.clone().unwrap_or_default(),
        }
    }

    pub(crate) fn key(&self) -> String {
        key_of(self.forge, &self.host, &self.repo)
    }
}

/// **What a run's repos' locks told its chat**: the repos open, and the ones not read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Looked {
    pub unlocked: Vec<RepoUnlocked>,
    pub unread: Vec<RepoLockUnread>,
}

/// The key a chat's warnings are kept by: one per repo.
pub(crate) fn key_of(forge: LockForge, host: &str, repo: &str) -> String {
    format!("{forge:?}:{}/{repo}", host.to_ascii_lowercase())
}

impl RepoUnlocked {
    pub(crate) fn key(&self) -> String {
        key_of(self.forge, &self.host, &self.repo)
    }
}

/// `host` without its port, in lower case: the route names a repo's host bare, a row with its
/// port where it has one.
fn bare(host: &str) -> String {
    host.split(':').next().unwrap_or(host).to_ascii_lowercase()
}

/// Whether `served` is one of `given`, the route's `(host, path)`.
fn given_to_the_run(served: &Served, given: &[(String, String)]) -> bool {
    given.iter().any(|(host, path)| {
        bare(host) == bare(&served.host) && path.eq_ignore_ascii_case(&served.path)
    })
}

/// The place a repo is kept by.
fn place_of_repo(forge: LockForge, host: &str, repo: &str) -> Option<Place> {
    match forge {
        LockForge::GitHub => Place::github(host, repo),
        LockForge::GitLab => Place::gitlab(host, repo),
    }
    .ok()
}

/// **What a chat given `rows`' repos is told**: each that reads not locked, warned of where
/// `warned` has not kept a warning of it seen on `today`. It only reads: the window keeps the
/// warning once the person saw it ([`lock_warning_shown`]).
pub(crate) fn unlocked_of(
    rows: &[LockRow],
    warned: Option<&Warned>,
    today: Date,
) -> Vec<RepoUnlocked> {
    rows.iter()
        .filter(|row| row.state == LockShownState::NotLocked)
        .map(|row| {
            let warn = match (warned, place_of_repo(row.forge, &row.host, &row.repo)) {
                (Some(warned), Some(place)) => !warned.warned_on(&place, today),
                _ => true,
            };
            RepoUnlocked {
                forge: row.forge,
                host: row.host.clone(),
                repo: row.repo.clone(),
                open: row
                    .gaps
                    .iter()
                    .filter(|gap| !gap.accepted)
                    .cloned()
                    .collect(),
                can_accept: row.can_accept,
                warn,
            }
        })
        .collect()
}

/// **The repos of `rows` whose lock was not read**: it could not be read, or purlis does not read
/// it, each with why.
pub(crate) fn unread_of(rows: &[LockRow]) -> Vec<RepoLockUnread> {
    rows.iter()
        .filter(|row| {
            matches!(
                row.state,
                LockShownState::CannotRead | LockShownState::NotRead
            )
        })
        .map(RepoLockUnread::of)
        .collect()
}

/// **The locks of `given`, the repos of a run of the project at `root`**, read as the row reads
/// them, and what its chat is told of them on `today`.
pub(crate) fn look(root: &Path, given: &[(String, String)], today: Date) -> Looked {
    let (served, stores) = match lockshown::of_the_project(root) {
        Ok(found) => found,
        Err(why) => {
            tracing::info!("purlis: a chat's repos' locks were not read: {why}");
            return Looked::default();
        }
    };
    let served: Vec<Served> = served
        .into_iter()
        .filter(|one| given_to_the_run(one, given))
        .collect();
    if served.is_empty() {
        return Looked::default();
    }
    let rows = lockshown::rows(&served, &stores, &OfTheForge, Timestamp::now());
    let warned = warned::root(&purlis_core::sandbox::Machine::this()).map(Warned::at);
    Looked {
        unlocked: unlocked_of(&rows, warned.as_ref(), today),
        unread: unread_of(&rows),
    }
}

/// The person's day now, in this machine's time zone.
pub(crate) fn today() -> Date {
    jiff::Zoned::now().date()
}

/// **Which repo's warning the window drew or the person dismissed**: the repo as the Notice
/// names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct LockWarningSeen {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
}

/// **The day's warning of a repo was seen** (ruling of 2026-12-11, #9506): the window drew its
/// Notice in a pane in sight, or the person dismissed it, so the rest of the day's chats on the
/// repo say it on their pane head alone. Window-only: a chat that could say so could keep the
/// person from being warned.
#[tauri::command]
#[specta::specta]
pub async fn lock_warning_shown(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    seen: LockWarningSeen,
) -> Result<(), String> {
    planes.held(&plane)?;
    crate::answer(
        "lock_warning_shown",
        "keeping that a repo's lock warning was seen",
        move || {
            let warned = warned::root(&purlis_core::sandbox::Machine::this()).map(Warned::at);
            kept_seen(warned.as_ref(), &seen, today())
        },
    )
    .await
}

/// `seen` kept in `warned` as seen on `today`.
pub(crate) fn kept_seen(
    warned: Option<&Warned>,
    seen: &LockWarningSeen,
    today: Date,
) -> Result<(), String> {
    let place = place_of_repo(seen.forge, &seen.host, &seen.repo)
        .ok_or_else(|| format!("purlis does not know the repo {}.", seen.repo))?;
    let warned =
        warned.ok_or_else(|| "purlis has no data folder to keep the warning in.".to_owned())?;
    warned
        .shown(&place, today)
        .map_err(|why| format!("purlis could not keep that the warning was seen: {why}"))
}

#[cfg(test)]
mod tests;
