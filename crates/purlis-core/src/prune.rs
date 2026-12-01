// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune`** (ADR 0110, #5168): every finished folder of a workspace
//! removed, task folders and plain ones, in every repo or one.
//!
//! **A front end over [`crate::sweep::run`] in `Mode::Prune`** (D7.3, R-059): the sweep reads,
//! judges and removes, and says each line between prune's header and its summary; prune counts
//! its summary from the `Swept` the run answers. A folder is taken only where it is finished
//! ([`crate::finished`]), a folder that links into another goes before it, and a removed
//! folder's branch is deleted only where its commits reached its base (D9.1), unless the
//! branches are to be kept. A dry run says what would go and why each other folder stays, and
//! removes nothing.
//!
//! Folders are read several at once, and the work says it is alive after each folder read, each
//! folder's links read and each removal (#5439): a chat's wait on the app bounds a silence, never the whole prune.

use std::path::Path;

use jiff::Timestamp;

use crate::counts::counted;
use crate::finished;
use crate::piececlaim;
use crate::repocmd::Say;
use crate::worktree;

/// What a prune was asked.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub ws: &'a str,
    /// Only this repo's folders; every repo's where `None`. Links are read across them all.
    pub repo: Option<&'a str>,
    pub dry_run: bool,
    pub keep_branches: bool,
    /// The forge a branch neither on its base nor carried is asked of: its tip may be inside a
    /// merged request's head (#5439).
    pub forge: finished::Forge<'a>,
    /// The intent record and Removed, or why nothing is recorded ([`records_for`]).
    pub records: &'a dyn crate::sweep::Records,
}

/// **The records a prune writes** (R-061, R-135, B-11, R-107), for the project at `root`, at
/// `now`: the terminal's, and the app's brokered one.
///
/// - With no data home at all (`appstate::kept_here` false), nothing is recorded, for a chat
///   and the person alike, and a dry run proposes with that reason.
/// - A chat's that no app brokered (`a_chat`) records nothing: the app is not open to broker it.
/// - Otherwise the project's app state is made where it is not yet ([`crate::appstate::made`], as
///   today; a state folder not made yet is never read as no data home), the reserve is made, and
///   recovery's first jobs run ([`crate::sweep::intent::recover`]): `open/` rebuilt and a mark
///   left at `marked` released, each only under its lock. A dry run writes nothing, so it only
///   reads.
///
/// `Err` with why where the state cannot be made, written or recovered: the prune is refused,
/// `StateUnwritable`, and never falls to the unrecorded path. A full disk is not that: the
/// records are answered, and each mark the run tries fails as `DiskFull` (R-134).
pub fn records_for(
    root: &Path,
    a_chat: bool,
    dry_run: bool,
    now: Timestamp,
) -> Result<Box<dyn crate::sweep::Records>, String> {
    use crate::sweep::{NotRecorded, Unrecorded};
    if !crate::appstate::kept_here(root) {
        return Ok(Box::new(NotRecorded(Unrecorded::NoDataHome)));
    }
    if dry_run {
        #[cfg(unix)]
        if let Some(state) = crate::appstate::dir(root) {
            return Ok(Box::new(crate::sweep::intent::StateRecords::at(&state)));
        }
        return Ok(Box::new(crate::sweep::Counting::default()));
    }
    if a_chat {
        return Ok(Box::new(NotRecorded(Unrecorded::NoApp)));
    }
    #[cfg(unix)]
    {
        let state = crate::appstate::made(root)?;
        let records =
            crate::sweep::intent::StateRecords::at(&state).with_project(&crate::names::state(root));
        let full = |why: &std::io::Error| why.kind() == std::io::ErrorKind::StorageFull;
        match records.ready() {
            Err(why) if !full(&why) => return Err(why.to_string()),
            _ => {}
        }
        crate::sweep::intent::recover(&records, &now.to_string()).map_err(|why| why.to_string())?;
        Ok(Box::new(records))
    }
    // Windows records no removal yet (D27.2): it removes as A1 did.
    #[cfg(not(unix))]
    {
        let _ = now;
        Ok(Box::new(crate::sweep::Counting::default()))
    }
}

/// What a prune or remove refused for its records says: [`crate::sweep::said::state_unwritable`],
/// and that nothing was removed.
pub fn refused_for_records(why: &str) -> String {
    format!(
        "{} Nothing was removed.",
        crate::sweep::said::state_unwritable(why)
    )
}

/// Who asks, as an open chat's hold on a folder is judged: the sweep's, which prune shares.
pub use crate::sweep::Asker;

/// **Prunes `asked.ws`**, saying what went and what stayed. `0` where every finished folder
/// went (or would, in a dry run), `1` where a removal failed or anything could not be read.
pub fn prune(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
) -> u8 {
    let ws = asked.ws;
    say(Say::Info(format!("workspace: {ws}").into()));
    let repos = match crate::repos::clones(plane, ws) {
        Ok(clones) => clones
            .repos
            .into_iter()
            .map(|repo| repo.name)
            .collect::<Vec<_>>(),
        Err(why) => {
            say(Say::Fail(why.to_string().into()));
            return 1;
        }
    };
    if let Some(repo) = asked.repo
        && !repos.iter().any(|name| name == repo)
    {
        say(Say::Fail(
            format!("'{repo}' is not a repo of workspace '{ws}'. Nothing was removed.").into(),
        ));
        return 1;
    }
    let failed = std::cell::Cell::new(false);
    let mut said = |line: Say| {
        failed.set(failed.get() || matches!(line, Say::Fail(_)));
        say(line);
    };
    let live = asker.live.map(<[piececlaim::Live]>::to_vec);
    let open = move || crate::dispatchplace::OpenChats {
        live: live.clone(),
        stand_at: Vec::new(),
        unnamed: false,
        unknown: false,
    };
    let ask = |_: &str, repo: &str, branch: &str| asked.forge.ask(repo, branch);
    let isolation = worktree::git::isolation().unwrap_or_default();
    let limits = crate::sweep::Limits::default();
    let swept = crate::sweep::run(
        plane,
        &crate::sweep::Asked {
            scope: crate::sweep::Scope::Every {
                ws: vec![ws.to_owned()],
            },
            mode: crate::sweep::Mode::Prune {
                dry_run: asked.dry_run,
                keep_branches: asked.keep_branches,
                repo: asked.repo.map(str::to_owned),
            },
            branches: if asked.keep_branches {
                crate::sweep::BranchPolicy::KeepAll
            } else {
                crate::sweep::BranchPolicy::DeleteReached
            },
            open: &open,
            asker: *asker,
            who: asker.who,
            isolation: &isolation,
            forge: finished::Forges::asking(&ask),
            records: asked.records,
            limits: &limits,
            trigger: crate::sweep::Trigger::Prune,
        },
        now,
        &mut said,
    );
    said(Say::Info(
        if asked.dry_run {
            format!(
                "Would remove {} and keep {}. Nothing was removed.",
                counted(swept.proposed.len(), "finished folder", "finished folders"),
                swept.kept.len()
            )
        } else {
            format!(
                "Removed {}, kept {}.",
                counted(swept.removed.len(), "finished folder", "finished folders"),
                swept.kept.len()
            )
        }
        .into(),
    ));
    u8::from(failed.get() || !swept.failed.is_empty())
}

#[cfg(test)]
mod tests;
