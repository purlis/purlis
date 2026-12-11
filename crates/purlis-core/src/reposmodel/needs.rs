// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What needs the person, and the one count of it** (M2, #8168; design §7.1, D4.9, D4.12,
//! D8.4, D8.5, D11.4).
//!
//! [`needs_you`] makes a folder's [`FolderNeedsYou`] facts from what each source says of it,
//! in urgency order, and the app passes them into [`super::state`] as `Facts::needs_you`.
//! [`badge`] is the one place the Repos badge is counted: every caller reads it, and none
//! counts again (R-293).
//!
//! Nothing here asks git, the forge or the disk. Each source is read by whoever holds it:
//!
//! - `Conflict` and `MergeWaiting`: the RequestCache's open request of the folder's branch,
//!   with its mergeability and checks ([`OpenRequest`]);
//! - `CheckFailed`: the forge cache's last recorded state for the folder, as Changes reads it
//!   through `panels::repo_states`' `ci` ([`RecordedCi`]), never the StateCache, which carries
//!   no pipeline;
//! - `BehindDirty`: the sweep's own reading, so the badge needs no StateCache ask;
//! - `Unwired`: the plane's layers against the folder's.

use jiff::Timestamp;

use super::{Checks, CloneState, FolderNeedsYou, ReposModel, WorkspaceRepos};

/// **Whether an open request can merge as it stands**, as the forge's answer said.
pub use crate::forge::pr::Mergeable;

/// **An open request of a folder's branch**, as the RequestCache keeps it (design §4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRequest {
    pub number: u64,
    pub mergeable: Mergeable,
    pub checks: Checks,
    /// The commit the forge last said its head is at, where its mergeability read named one
    /// (#8855): the checks stand for the folder only where this is its tip too.
    pub head: Option<String>,
}

/// **The forge cache's last recorded state for a folder** (`glrefresh`'s entry for its path):
/// the CI word, the request it names and when it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCi {
    /// One of the CI words the cache knows ([`crate::cistate::CI_STATES`]).
    pub state: Option<String>,
    pub request: Option<u64>,
    pub at: Timestamp,
    /// The commit the CI word is about, as the refresh recorded it (#8855); `None` where it
    /// recorded none, as every entry the Python charter wrote.
    pub head: Option<String>,
}

/// **What the sweeper read of a folder's wiring and pipeline** (R-287, R-288): asked on its
/// thread after every run, the Repos view open or closed (D28.35), from files and memory only,
/// so the badge counts while the view is closed and the reading starts no process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NeedsRead {
    /// The RequestCache's open request of its branch ([`open_request`]).
    pub request: Option<OpenRequest>,
    /// The forge cache's last recorded state for the folder.
    pub ci: Option<RecordedCi>,
    /// The layers the plane carries.
    pub plane_layers: Vec<String>,
    /// The layers wired into the folder.
    pub folder_layers: Vec<String>,
    /// The commit its listed branch is at in the repo's clone, read from git's files alone
    /// ([`crate::glrefresh::tip_of`]); `None` where they are not read for certain.
    pub tip: Option<String>,
}

/// **What each source says of one folder** (R-287).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    /// The RequestCache's open request of its branch, where it has one.
    pub request: Option<OpenRequest>,
    /// The forge cache's last recorded state for it.
    pub ci: Option<RecordedCi>,
    /// Commits its base has that it lacks, as the sweep read them.
    pub behind: Option<u32>,
    /// Its uncommitted files, as the sweep read them.
    pub changed: Option<u32>,
    /// A chat works in it, which can finish what is uncommitted there.
    pub chat_in_it: bool,
    /// The layers the plane carries.
    pub plane_layers: Vec<String>,
    /// The layers wired into the folder.
    pub folder_layers: Vec<String>,
    /// The commit its branch is at, as the folder's own git files say (#8855).
    pub tip: Option<String>,
}

/// **The open request of `branch` of clone `repo` of `ws`, as the RequestCache keeps it**
/// (R-287, design §4.3): its number, how it merges and its checks. `None` where the cache holds
/// no answer for it, or one that is not an open request. An in-memory read: no forge is asked.
pub fn open_request(
    cache: &crate::finished::RequestCache,
    ws: &str,
    repo: &str,
    branch: &str,
) -> Option<OpenRequest> {
    match cache.answer(&cache.key_of(ws, repo, branch)?)? {
        crate::finished::Request::Open {
            number,
            mergeable,
            checks,
            head,
        } => Some(OpenRequest {
            number,
            mergeable,
            checks,
            head,
        }),
        _ => None,
    }
}

/// **What needs the person in one folder**, in urgency order (R-287, R-288):
///
/// - `Conflict` where its open request conflicts with its base;
/// - `CheckFailed` where the forge cache last recorded its pipeline failed, for the request it
///   names (one naming none has nothing to open);
/// - `BehindDirty` where it is behind its base with uncommitted files, and no chat is in it to
///   finish them;
/// - `Unwired`, once per layer the plane carries and the folder lacks; a folder wired as the
///   plane is, or with more, shows nothing (D8.5);
/// - `MergeWaiting` where its open request merges cleanly and passed every check: its own, or
///   where it carries none, the CI recorded for that same request at the folder's own tip
///   ([`checks_of`], D28.35, #8855). A
///   request whose checks are running, failing or none, or whose mergeability is not known,
///   waits on nothing the person can do.
pub fn needs_you(sources: &Sources) -> Vec<FolderNeedsYou> {
    let mut needs = Vec::new();
    if let Some(request) = &sources.request {
        match (
            request.mergeable,
            checks_of(request, sources.ci.as_ref(), sources.tip.as_deref()),
        ) {
            (Mergeable::Conflicts, _) => needs.push(FolderNeedsYou::Conflict {
                request: request.number,
            }),
            (Mergeable::Clean, Checks::Passing) => needs.push(FolderNeedsYou::MergeWaiting {
                request: request.number,
            }),
            _ => {}
        }
    }
    if let Some(ci) = &sources.ci
        && ci.state.as_deref() == Some("failed")
        && let Some(request) = ci.request
    {
        // The cache records the pipeline's state, not which check failed: the words say
        // "a check" for an empty name (M1).
        needs.push(FolderNeedsYou::CheckFailed {
            request,
            check: String::new(),
            at: ci.at,
        });
    }
    if let (Some(behind), Some(changed)) = (sources.behind, sources.changed)
        && behind > 0
        && changed > 0
        && !sources.chat_in_it
    {
        needs.push(FolderNeedsYou::BehindDirty { behind, changed });
    }
    for layer in &sources.plane_layers {
        if !sources.folder_layers.contains(layer) {
            needs.push(FolderNeedsYou::Unwired {
                layer: layer.clone(),
            });
        }
    }
    in_urgency_order(&mut needs);
    needs
}

/// **An open request's checks** (#8855, D28.35): what the request carries, and where it says
/// nothing, as `by_head` never does, the folder's recorded CI, but only where that record names
/// this same request **and is about the folder's own tip**: the commit the record names is
/// `tip`, and so is the request's head where the forge named one. A record of another request
/// or another commit, a push or force-push since, a local commit not yet pushed, or a record or
/// a folder whose commit is not known, says nothing.
pub fn checks_of(request: &OpenRequest, ci: Option<&RecordedCi>, tip: Option<&str>) -> Checks {
    match (request.checks, ci, tip) {
        (Checks::None, Some(ci), Some(tip))
            if ci.request == Some(request.number)
                && ci.head.as_deref() == Some(tip)
                && request.head.as_deref().is_none_or(|head| head == tip) =>
        {
            Checks::of_ci(ci.state.as_deref())
        }
        (Checks::None, _, _) => Checks::None,
        (checks, _, _) => checks,
    }
}

/// **Puts needs-you facts in urgency order** (D4.9): Conflict, CheckFailed, BehindDirty,
/// Unwired, MergeWaiting. Facts of one kind keep the order they came in.
pub fn in_urgency_order(needs: &mut [FolderNeedsYou]) {
    needs.sort_by_key(urgency);
}

/// A kind's place in the urgency order, most urgent first (design §2.2). Ordinals, not limits;
/// `FolderNeedsYou` declares its kinds in this order too: a new kind goes in both, in step.
fn urgency(need: &FolderNeedsYou) -> u8 {
    match need {
        FolderNeedsYou::Conflict { .. } => 0,
        FolderNeedsYou::CheckFailed { .. } => 1,
        FolderNeedsYou::BehindDirty { .. } => 2,
        FolderNeedsYou::Unwired { .. } => 3,
        FolderNeedsYou::MergeWaiting { .. } => 4,
    }
}

/// **A row's act, on a branch that belongs to `change`** (R-611, D21.1): where the row's act is
/// Merge and its branch is a member of a `purlis change`, it carries "Land the change…" in its
/// place, which lands the change's branches in order. A row in no change, or whose act is not
/// Merge, is left as it is. `change` is `provenance::change_of_branch`'s answer, the reading
/// every merge carrier's refusal reads too, so the row and the refusal cannot disagree.
pub fn in_change(words: &mut super::RowWords, row_id: &str, change: Option<&str>) {
    use super::{Act, NeedsAct};
    if change.is_none() {
        return;
    }
    let merge = Act::Offer(NeedsAct::MergeWorktree.offer(row_id));
    if words.act.as_ref() == Some(&merge) {
        words.act = Some(Act::Offer(NeedsAct::LandChange.offer(row_id)));
    }
}

/// **The Repos badge of one workspace** (R-293, D8.4, D11.4): its needs-you rows and its failed
/// clones. The one place the count is made; a set-aside row is in no needs-you count, so it
/// adds nothing (R-120).
pub fn badge(ws: &WorkspaceRepos) -> u32 {
    let failed = ws
        .repos
        .iter()
        .filter(|repo| matches!(repo.clone, CloneState::Failed(_)))
        .count();
    ws.counts
        .needs_you
        .saturating_add(u32::try_from(failed).unwrap_or(u32::MAX))
}

/// **The Repos badge of the whole model**: each workspace's [`badge`], added up.
pub fn badge_of(model: &ReposModel) -> u32 {
    model
        .workspaces
        .iter()
        .map(badge)
        .fold(0, u32::saturating_add)
}

#[cfg(test)]
mod tests;
