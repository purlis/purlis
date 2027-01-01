// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's reading** (V1.2, #8129, design §3.1): `sweep::run` in `Mode::Propose` and
//! `Mode::Prune { dry_run: true }` reads every folder in its scope, removes nothing, and
//! answers a `Swept`; `purlis worktree prune --dry-run` prints from it. Every test here is
//! named for the sweep, so the no-sleep lint reads it (R-606).

use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::Forges;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::pieces::Who;
use purlis_core::repocmd::Say;
use purlis_core::sweep::{
    self, Asked, Asker, BranchPolicy, Counting, Folder, Limits, Mode, Scope, Timestamp, Trigger,
};
use purlis_core::worktree::git::Isolated;

use super::support::{self, git};

mod a_cache_only_sweep_sends_no_forge_request_and_keeps_an_unasked_branch;
mod a_cached_merged_answer_off_the_local_tip_finishes_nothing;
mod a_finished_folder_an_open_chat_claims_is_listed_held_by_its_title;
mod a_held_finished_folder_is_heard_as_held;
mod a_listed_folder_carries_its_branchs_last_commit;
mod a_merge_folded_into_the_shown_timer_s_sweep_asks_the_forge_nothing;
mod a_negative_answer_lasts_a_day_and_a_positive_one_until_the_list_names_it;
mod a_newer_v_closes_automatic_removal_and_proposes_with_newer_version;
mod a_propose_run_removes_nothing_and_lists_every_finished_folder;
mod a_run_of_some_workspaces_does_not_put_the_timer_off;
mod a_run_over_three_repos_lists_each_repo_once;
mod a_timer_merged_with_the_open_sweep_is_not_timer_only;
mod an_old_reader_reads_an_unknown_removed_variant_without_error;
mod as_poll_secs_is_the_one_conversion_to_the_poller;
#[cfg(unix)]
mod caches;
#[cfg(unix)]
mod clearing;
#[cfg(unix)]
mod deleting;
mod each_open_and_timer_trigger_yields_its_scope_delay_and_forge;
#[cfg(unix)]
pub(crate) mod expiry;
mod fetching_the_base_moves_origin_s_branches;
mod five_triggers_during_a_run_yield_one_follow_up_with_the_joined_scope_and_the_first_trigger;
mod forge_data_cannot_finish_a_folder;
#[cfg(unix)]
pub(crate) mod intent;
#[cfg(unix)]
mod manifest;
mod one_fresh_trigger_does_not_make_a_cache_only_sweep_ask_the_forge;
mod prune_dry_run_prints_every_kept_folder;
mod prune_dry_run_prints_from_swept;
#[cfg(unix)]
mod removal;
mod removed;
#[cfg(unix)]
mod runner;
#[cfg(unix)]
mod setaside;
mod sweeper;
mod the_follow_up_names_the_trigger_due_first;
mod the_open_read_starts_at_most_k_processes_per_folder;
mod the_open_sweep_asks_the_forge_nothing;
mod the_schedule_answers_each_trigger_on_a_virtual_clock;
#[cfg(unix)]
mod trash;
#[cfg(unix)]
mod trash_path;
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
    swept_asking(plane, scope, mode, records, open, Forges::none())
}

/// A propose run over `scope`, with no chat open, recording nothing, asking `forge`.
pub fn swept_by(plane: &Path, scope: Scope, forge: Forges<'_>) -> sweep::Swept {
    let records = Counting::default();
    swept_asking(
        plane,
        scope,
        Mode::Propose,
        &records,
        &OpenChats::nobody,
        forge,
    )
    .0
}

/// [`swept_with`], and what the run told as it went ([`sweep::run_heard`]).
pub fn heard_with(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    open: &(dyn Fn() -> OpenChats + Sync),
) -> (sweep::Swept, Vec<sweep::Heard>) {
    let mut heard = Vec::new();
    let (swept, _) = swept_hearing(
        plane,
        scope,
        mode,
        &Counting::default(),
        open,
        Forges::none(),
        &mut |one| heard.push(one),
    );
    (swept, heard)
}

/// [`swept_with`], asking `forge`.
fn swept_asking(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
    open: &(dyn Fn() -> OpenChats + Sync),
    forge: Forges<'_>,
) -> (sweep::Swept, Vec<String>) {
    swept_hearing(plane, scope, mode, records, open, forge, &mut |_| {})
}

/// [`swept_asking`], telling `heard` what the run hears.
fn swept_hearing(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
    open: &(dyn Fn() -> OpenChats + Sync),
    forge: Forges<'_>,
    heard: &mut dyn FnMut(sweep::Heard),
) -> (sweep::Swept, Vec<String>) {
    let how = How {
        trigger: Trigger::ProjectOpened,
        mounts: None,
        trash: None,
    };
    swept_how(plane, scope, mode, records, open, forge, heard, &how)
}

/// The time every run here is made at, in seconds since the epoch: never the clock's.
pub const RUN_AT: i64 = 1_764_000_000;

/// What else a run is asked with: its trigger, and what is mounted in a folder.
pub struct How<'a> {
    pub trigger: Trigger,
    pub mounts: Option<&'a (dyn sweep::mounts::Mounts + Sync)>,
    /// The trash path the run removes through (A3b.2); `None` for today's guarded removal.
    pub trash: Option<&'a sweep::TrashPath<'a>>,
}

/// [`swept_with`], asked with `how`.
pub fn swept_as(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
    open: &(dyn Fn() -> OpenChats + Sync),
    how: &How<'_>,
) -> (sweep::Swept, Vec<String>) {
    swept_how(
        plane,
        scope,
        mode,
        records,
        open,
        Forges::none(),
        &mut |_| {},
        how,
    )
}

/// The run itself.
#[allow(clippy::too_many_arguments)]
fn swept_how(
    plane: &Path,
    scope: Scope,
    mode: Mode,
    records: &dyn sweep::Records,
    open: &(dyn Fn() -> OpenChats + Sync),
    forge: Forges<'_>,
    heard: &mut dyn FnMut(sweep::Heard),
    how: &How<'_>,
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
        forge,
        records,
        limits: &limits,
        trigger: how.trigger,
        sizes: None,
        mounts: how.mounts,
        agreed: None,
        trash: how.trash,
    };
    let mut said = Vec::new();
    let answer = sweep::run_heard(
        plane,
        &asked,
        jiff::Timestamp::from_second(RUN_AT).unwrap(),
        &mut |line: Say| said.push(support::folders::spoken(&line)),
        heard,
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

/// A folder [`cut`] as `name`, with one commit its base does not have: ahead.
pub fn ahead(plane: &Path, ws: &str, repo: &str, name: &str) -> PathBuf {
    let folder = cut(plane, ws, repo, name);
    // A change of its own: an empty commit's tree is its base's, which reads as carried.
    std::fs::write(folder.join("README.md"), format!("{name}\n")).unwrap();
    git(&folder, &["commit", "-q", "-a", "-m", name]);
    folder
}

/// The schedule's time `ms` milliseconds into a monotonic clock, read off T1's `VirtualClock`.
pub fn at(ms: u64) -> Timestamp {
    Timestamp::read(&VirtualClock::new(0, ms))
}

/// Every folder of the workspaces `ws`.
pub fn every(ws: &[&str]) -> Scope {
    Scope::Every {
        ws: ws.iter().map(|w| (*w).to_owned()).collect(),
    }
}

/// These folders, each as `(ws, repo, piece)`.
pub fn folders(each: &[(&str, &str, &str)]) -> Scope {
    Scope::Folders(
        each.iter()
            .map(|(ws, repo, piece)| Folder {
                ws: (*ws).to_owned(),
                repo: (*repo).to_owned(),
                piece: (*piece).to_owned(),
            })
            .collect(),
    )
}
