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
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub ws: &'a str,
    /// Only this repo's folders; every repo's where `None`. Links are read across them all.
    pub repo: Option<&'a str>,
    pub dry_run: bool,
    pub keep_branches: bool,
    /// The forge a branch neither on its base nor carried is asked of: its tip may be inside a
    /// merged request's head (#5439).
    pub forge: finished::Forge<'a>,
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
    let records = crate::sweep::Counting::default();
    // A dry run says each folder's kept size (R-157): read from the cache, never measured.
    let sizes = asked
        .dry_run
        .then(|| crate::appstate::data_home(plane))
        .flatten()
        .map(|data| crate::measure::sizes::Sizes::load(&data, plane));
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
            records: &records,
            limits: &limits,
            trigger: crate::sweep::Trigger::Prune,
            sizes: sizes.as_ref(),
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
