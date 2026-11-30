// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's reading** (V1.2, #8129, design §3.1): `sweep::run` in `Mode::Propose` and
//! `Mode::Prune { dry_run: true }` reads every folder in its scope, removes nothing, and
//! answers a `Swept`; `purlis worktree prune --dry-run` prints from it. Every test here is
//! named for the sweep, so the no-sleep lint reads it (R-606).

use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::Forges;
use purlis_core::pieces::Who;
use purlis_core::repocmd::Say;
use purlis_core::sweep::{
    self, Asked, Asker, BranchPolicy, Counting, Limits, Mode, Scope, Trigger,
};
use purlis_core::worktree::git::Isolated;

use super::support::{self, git};

mod a_newer_v_closes_automatic_removal_and_proposes_with_newer_version;
mod a_propose_run_removes_nothing_and_lists_every_finished_folder;
mod a_run_over_three_repos_lists_each_repo_once;
mod an_old_reader_reads_an_unknown_removed_variant_without_error;
mod prune_dry_run_prints_from_swept;
mod sweeper;
mod the_open_read_starts_at_most_k_processes_per_folder;
mod while_who_is_open_is_unknown_every_folder_is_held;

/// A second clone, `repo` in workspace `ws` of `f`'s plane, one commit on `main`.
pub fn another_clone(f: &support::Fixture, ws: &str, repo: &str) -> PathBuf {
    let clone = f.plane.join("workspaces").join(ws).join(repo);
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q", "-b", "main", "."]);
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    git(&clone, &["add", "README.md"]);
    git(&clone, &["commit", "-q", "-m", "one"]);
    clone
}

/// A plain folder `name` of `repo` in `ws`, cut from the clone's HEAD as the terminal cuts one.
pub fn cut(plane: &Path, ws: &str, repo: &str, name: &str) -> PathBuf {
    let code = purlis_core::piececmd::add(
        plane,
        ws,
        repo,
        name,
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "{ws}/{repo} · {name} was not cut");
    plane
        .join("workspaces")
        .join(ws)
        .join(".worktrees")
        .join(repo)
        .join(name)
}

/// A run of `mode` over `scope`, asked by the person with no chat open and no forge, through
/// `records`; its answer and what it said.
pub fn swept(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
) -> (sweep::Swept, Vec<String>) {
    swept_with(plane, scope, mode, records, &OpenChats::nobody)
}

/// [`swept`], with the chats `open` says are open.
pub fn swept_with(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
    open: &(dyn Fn() -> OpenChats + Sync),
) -> (sweep::Swept, Vec<String>) {
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let asked = Asked {
        scope,
        mode,
        branches: BranchPolicy::DeleteReached,
        open,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records,
        limits: &limits,
        trigger: Trigger::ProjectOpened,
    };
    let mut said = Vec::new();
    let answer = sweep::run(
        plane,
        &asked,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |line: Say| said.push(support::folders::spoken(&line)),
    );
    (answer, said)
}

/// A propose run over every folder of `ws`, recording nothing.
pub fn proposed(plane: &Path, ws: &[&str]) -> sweep::Swept {
    let records = Counting::default();
    let (answer, _) = swept(
        plane,
        Scope::Every {
            ws: ws.iter().map(|w| (*w).to_owned()).collect(),
        },
        Mode::Propose,
        &records,
    );
    answer
}
