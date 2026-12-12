// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The window's accept press** (G12b, #7208): "Accept this gap for this repo" on an open gap of
//! a repo's lock row, and Withdraw on one the person accepted. **The one writer of the person's
//! lock acceptances** (#9434, #9449): this file is the only one of the app that names
//! [`accepted::press`], and its two commands are window-only (`WINDOW_ONLY`), so no chat, link or
//! CLI path reaches them (`lock_acceptances_are_written_by_the_window_alone`). The press itself
//! (`Press`, `pressed`, `pressed_now`) is private to this file (#9506): no other file of the app
//! can write an acceptance by calling it with a key it made.
//!
//! **Withdraw all** (#9507, [`lock_acceptances_withdraw_all`]) takes every acceptance kept for a
//! repo away, those whose gap the lock no longer reads included ([`crate::lockshown::LockRow::kept`]).
//! It only ever reopens: nothing is accepted by it, so it needs no read of the lock first.
//!
//! A press names the gap by the key the row drew ([`crate::lockshown::gap_key`]), and the lock is
//! read again first, as the lock row reads it (the cache while fresh, else the forge): a gap that is no longer open (or no longer accepted),
//! or that changed since it was drawn (another write deploy key, a widened ruleset), has another
//! key, and the press is refused with words that say to look again. An acceptance is bound to the
//! forge's own id of the repo: where that was not read ([`purlis_core::forge::lock::Facts::repo_id`]
//! is none), nothing is accepted.

use jiff::Timestamp;
use purlis_core::forge::lock::{Gap, LockState, accepted};
use serde::Deserialize;
use specta::Type;

use crate::lockshown::{self, LockForge, LockReads, LockRow, OfTheForge, Served, Stores};
use crate::planes::{PlaneId, Planes};

/// **Which gap of which repo a press names**: the repo as its row names it, and the gap's key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct LockGapPressed {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
    pub key: String,
}

/// **Which repo Withdraw all names**: the repo as its row names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct LockRepoPressed {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
}

/// What the person pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Accept,
    Withdraw,
}

/// Said where the forge's id of the repo was not read.
pub(crate) const NO_REPO_ID: &str = "purlis has not read this repo's id from its forge, so it \
     cannot keep an acceptance for it. Read the lock again once the forge answers.";

/// Said where the gap pressed is not one the lock reads now.
pub(crate) const NOT_THE_GAP_NOW: &str = "This gap has changed since the row was drawn, so \
     nothing was changed. Look at the repo's lock again, then choose.";

/// Said where the repo is no longer one a chat of the project is served.
pub(crate) const NOT_SERVED: &str = "No chat of this project acts on this repo through purlis \
     now, so there is nothing to accept for it.";

/// **"Accept this gap for this repo"** (G12b): the person accepts one open gap of a repo's lock.
/// Window-only. Answers every row again, as `lock_shown` does.
#[tauri::command]
#[specta::specta]
pub async fn lock_gap_accept(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    gap: LockGapPressed,
) -> Result<Vec<LockRow>, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let rows = crate::answer(
        "lock_gap_accept",
        "accepting a gap of a repo's lock",
        move || pressed_now(&root, &gap, Press::Accept),
    )
    .await?;
    told_on_the_panes(&held, &rows);
    Ok(rows)
}

/// **Withdraw** (G12b): the person withdraws an acceptance of one gap, which reads open again.
/// Window-only. Answers every row again.
#[tauri::command]
#[specta::specta]
pub async fn lock_gap_withdraw(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    gap: LockGapPressed,
) -> Result<Vec<LockRow>, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let rows = crate::answer(
        "lock_gap_withdraw",
        "withdrawing an acceptance of a repo's lock",
        move || pressed_now(&root, &gap, Press::Withdraw),
    )
    .await?;
    told_on_the_panes(&held, &rows);
    Ok(rows)
}

/// **Withdraw all** (#9507): the person withdraws every acceptance kept for a repo, those whose
/// gap the lock no longer reads included. Window-only. Answers every row again.
#[tauri::command]
#[specta::specta]
pub async fn lock_acceptances_withdraw_all(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    repo: LockRepoPressed,
) -> Result<Vec<LockRow>, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let rows = crate::answer(
        "lock_acceptances_withdraw_all",
        "withdrawing every acceptance of a repo's lock",
        move || {
            let (served, stores) = lockshown::of_the_project(&root)?;
            withdrawn_all(&served, &stores, &repo)?;
            Ok(lockshown::rows(
                &served,
                &stores,
                &OfTheForge,
                Timestamp::now(),
            ))
        },
    )
    .await?;
    told_on_the_panes(&held, &rows);
    Ok(rows)
}

/// **Withdraw all itself**: every acceptance kept for `repo`, one of `served`, taken out of
/// `stores`. Refused where the repo is not served to a chat of the project.
fn withdrawn_all(served: &[Served], stores: &Stores, repo: &LockRepoPressed) -> Result<(), String> {
    let Some(one) = served.iter().find(|one| {
        one.account.is_ok()
            && lockshown::forge_of(one.kind) == repo.forge
            && one.host.eq_ignore_ascii_case(&repo.host)
            && one.path == repo.repo
    }) else {
        return Err(NOT_SERVED.to_owned());
    };
    let place = lockshown::place_of(one)?;
    accepted::press::withdraw_all(&stores.accepted, &place).map_err(|why| {
        format!(
            "purlis could not withdraw your acceptances for this repo: {}.",
            why.to_string().trim_end_matches('.')
        )
    })
}

/// The press on the project at `root`, now, and every row read again after it.
fn pressed_now(
    root: &std::path::Path,
    gap: &LockGapPressed,
    press: Press,
) -> Result<Vec<LockRow>, String> {
    let (served, stores) = lockshown::of_the_project(root)?;
    let now = Timestamp::now();
    pressed(&served, &stores, &OfTheForge, now, gap, press)?;
    Ok(lockshown::rows(&served, &stores, &OfTheForge, now))
}

/// A chat's pane warned of a repo that is now locked, or locked but for gaps accepted, takes the
/// warning down; one with gaps still open shows those.
fn told_on_the_panes(held: &crate::planes::Held, rows: &[LockRow]) {
    for row in rows {
        held.noticed().lock_now(row);
    }
}

/// **The press itself**: the gap `gap` names, of a repo in `served`, accepted or withdrawn in
/// `stores` at `now`, after the lock is read as the row reads it. Refused where the repo is not
/// served, its id was not read, or the gap is not one the lock reads open (to accept) or the
/// person accepted (to withdraw).
fn pressed(
    served: &[Served],
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
    gap: &LockGapPressed,
    press: Press,
) -> Result<(), String> {
    let Some((one, account)) = served.iter().find_map(|one| {
        let account = one.account.as_ref().ok()?;
        (lockshown::forge_of(one.kind) == gap.forge
            && one.host.eq_ignore_ascii_case(&gap.host)
            && one.path == gap.repo)
            .then_some((one, account))
    }) else {
        return Err(NOT_SERVED.to_owned());
    };
    let place = lockshown::place_of(one)?;
    let (last, lock) = lockshown::read_lock(one, account, &place, stores, reads, now);
    let Some(repo_id) = last.facts.repo_id() else {
        return Err(NO_REPO_ID.to_owned());
    };
    let (open, accepted): (&[Gap], &[Gap]) = match &lock.state {
        LockState::NotLocked { open, accepted } => (open, accepted),
        LockState::LockedExcept { accepted } => (&[], accepted),
        LockState::Locked | LockState::CannotRead(_) => (&[], &[]),
    };
    let named = |gaps: &[Gap]| {
        gaps.iter()
            .find(|one| {
                !one.accepted_by_default()
                    && lockshown::gap_key(one).as_deref() == Some(gap.key.as_str())
            })
            .cloned()
    };
    let written = match press {
        Press::Accept => {
            let Some(found) = named(open) else {
                return Err(NOT_THE_GAP_NOW.to_owned());
            };
            accepted::press::accept(&stores.accepted, &place, repo_id, &[found], now)
        }
        Press::Withdraw => {
            let Some(found) = named(accepted) else {
                return Err(NOT_THE_GAP_NOW.to_owned());
            };
            accepted::press::withdraw_gap(&stores.accepted, &place, repo_id, &found)
        }
    };
    written.map_err(|why| {
        format!(
            "purlis could not keep your choice for this repo: {}.",
            why.to_string().trim_end_matches('.')
        )
    })
}

#[cfg(test)]
mod tests;
