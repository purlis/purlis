// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A line of commits replayed off to the side** (#5855, #5824 D2): what `git rebase` does, made
//! without touching the work tree, the index or any ref.
//!
//! Each commit is merged onto the one before with `git merge-tree --write-tree`, whose merge base
//! is the commit's own parent, and written with `git commit-tree`, keeping its author, its date
//! and its message, and signed exactly as the plane's saves are. Nothing moves until the whole
//! line is made: the caller then moves the root onto the last commit with one `reset --keep`. A
//! quit, a crash or sleep in the middle leaves objects nothing names, and the root as it was.
//!
//! The commits replayed are the ones `git rebase <onto>` would pick: not merges, and not one whose
//! change `onto` already has (`rev-list --cherry-pick`). A commit with nothing left to change once
//! replayed is dropped, as git's own rebase drops it.
//!
//! **A line that holds a merge is merged, not replayed** (D8.5, #10581). A replay leaves merges
//! out, and in a plane's saves a merge is where a person settled a conflict
//! ([`super::resolvefolder`]): leaving it out would lose what they settled and stop on the same
//! files again. So the whole line and the target become one merge commit, and no commit is
//! written again.
//!
//! Each commit is merged as a save's merge is ([`bringin::plan_between`], #5864): what purlis
//! generates is rebuilt from its sources, never merged by lines, so a replay needs no `merge=union`
//! rule for a memory index. Only a conflict in what a person wrote stops the replay, with nothing
//! made: the caller says it, and the window's Resolve settles it in a resolve folder
//! ([`super::resolvefolder`]), never in a stopped rebase at the root.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{bringin, git, is_object_name, line_of, tail};

/// What the merge that stands in for a replay says ([`merged_whole`]).
const BROUGHT_IN: &str = "Bring the remote's commits into this machine's saves";

/// Why a replay made no line to move onto. Nothing moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Unreplayed {
    /// A commit's change conflicts with what it is replayed onto, in these files.
    Conflict(Vec<String>),
    /// Asked to sign, git could not write a commit: the signer's words.
    Unsigned(String),
    /// Still running at the deadline.
    OutOfTime,
    /// git could not do it, in its words.
    Failed(String),
}

/// **Replay `head`'s own commits onto `onto`**, off to the side, giving up at `deadline`. `head`
/// and `onto` are anything git reads as a commit. `Ok` is the last commit made, to move onto
/// (`onto` itself where none was left). Where the line holds a merge it is one merge commit of
/// `head` and `onto` ([`merged_whole`]).
pub(super) fn replay(
    root: &Path,
    head: &str,
    onto: &str,
    sign: bool,
    deadline: Duration,
) -> Result<String, Unreplayed> {
    let started = Instant::now();
    let Some(onto_id) = commit_id(root, onto) else {
        return Err(Unreplayed::Failed(format!("{onto} is not a commit here")));
    };
    if holds_a_merge(root, head, &onto_id).map_err(Unreplayed::Failed)? {
        return merged_whole(root, head, &onto_id, sign, deadline);
    }
    let picks = picked(root, head, &onto_id).map_err(Unreplayed::Failed)?;
    let mut at = onto_id;
    for pick in picks {
        if started.elapsed() >= deadline {
            return Err(Unreplayed::OutOfTime);
        }
        let parent = match line_of(root, &["rev-parse", "--verify", "-q", &format!("{pick}^")]) {
            Some(parent) => parent,
            None => {
                return Err(Unreplayed::Failed(format!(
                    "{pick} has no parent to replay it from"
                )));
            }
        };
        let tree = match merged(root, &parent, &at, &pick).map_err(Unreplayed::Failed)? {
            Merged::Tree(tree) => tree,
            Merged::Conflict(files) => return Err(Unreplayed::Conflict(files)),
        };
        // Nothing left to change: dropped, as a rebase drops it.
        if line_of(root, &["rev-parse", &format!("{at}^{{tree}}")]).as_deref() == Some(&tree) {
            continue;
        }
        at = written(root, &pick, &tree, &at, sign, deadline)?;
    }
    Ok(at)
}

/// The commit `rev` names, or `None`.
fn commit_id(root: &Path, rev: &str) -> Option<String> {
    line_of(
        root,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )
    .filter(|id| is_object_name(id))
}

/// The commits of `head` a rebase onto `onto` picks, oldest first.
fn picked(root: &Path, head: &str, onto: &str) -> Result<Vec<String>, String> {
    let run = git::run(
        root,
        &[
            "rev-list",
            "--reverse",
            "--no-merges",
            "--right-only",
            "--cherry-pick",
            &format!("{onto}...{head}"),
            "--",
        ],
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(tail(&run));
    }
    Ok(run
        .out
        .lines()
        .map(str::trim)
        .filter(|id| is_object_name(id))
        .map(str::to_owned)
        .collect())
}

/// Whether a merge is among the commits `head` has and `onto` lacks.
fn holds_a_merge(root: &Path, head: &str, onto: &str) -> Result<bool, String> {
    let run = git::run(
        root,
        &[
            "rev-list",
            "--merges",
            "--max-count=1",
            &format!("{onto}..{head}"),
            "--",
        ],
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(tail(&run));
    }
    Ok(!run.out.trim().is_empty())
}

/// `head` and `onto` as one merge commit, made off to the side: every commit of `head` is kept as
/// it is, a settled conflict among them. `head` itself where it has all of `onto` already.
fn merged_whole(
    root: &Path,
    head: &str,
    onto: &str,
    sign: bool,
    deadline: Duration,
) -> Result<String, Unreplayed> {
    let head = commit_id(root, head)
        .ok_or_else(|| Unreplayed::Failed(format!("{head} is not a commit here")))?;
    if super::count(root, &format!("{head}..{onto}")) == Some(0) {
        return Ok(head);
    }
    let plan = bringin::plan_between(root, &head, onto, None, bringin::Remote::Theirs)
        .map_err(Unreplayed::Failed)?;
    if !plan.person.is_empty() {
        return Err(Unreplayed::Conflict(plan.person));
    }
    let tree = bringin::tree_of(root, &plan).map_err(Unreplayed::Failed)?;
    bringin::commit_tree_as(
        root,
        &tree,
        &[&head, onto],
        BROUGHT_IN,
        sign,
        None,
        deadline,
    )
    .map_err(unreplayed)
}

/// A commit that could not be made, as the stop of a replay.
fn unreplayed(unmade: bringin::Unmade) -> Unreplayed {
    match unmade {
        bringin::Unmade::Unsigned(said) => Unreplayed::Unsigned(said),
        bringin::Unmade::OutOfTime => Unreplayed::OutOfTime,
        bringin::Unmade::Failed(said) => Unreplayed::Failed(said),
    }
}

/// What one commit's merge came to.
enum Merged {
    Tree(String),
    Conflict(Vec<String>),
}

/// `pick`'s change from `parent`, merged onto `at`, as a save's merge makes it
/// ([`bringin::plan_between`], #5864): a file purlis generates (a memory store's `MEMORY.md`, a
/// `sessions/index.md`, a workspace's `todos/MEMORY.md`) is rebuilt from the sources the merged
/// tree holds, and the settings file is merged key by key, so only what a person wrote can stop
/// the replay.
fn merged(root: &Path, parent: &str, at: &str, pick: &str) -> Result<Merged, String> {
    let plan = bringin::plan_between(root, at, pick, Some(parent), bringin::Remote::Ours)?;
    if !plan.person.is_empty() {
        return Ok(Merged::Conflict(plan.person));
    }
    bringin::tree_of(root, &plan).map(Merged::Tree)
}

/// `pick` written again as a commit of `tree` on `parent`: its author, date and message kept, and
/// signed exactly when the plane's saves are ([`gpgsign`]).
fn written(
    root: &Path,
    pick: &str,
    tree: &str,
    parent: &str,
    sign: bool,
    deadline: Duration,
) -> Result<String, Unreplayed> {
    let read = git::run(
        root,
        &[
            "log",
            "-1",
            "--date=raw",
            "--format=%an%x00%ae%x00%ad%x00%B",
            pick,
            "--",
        ],
        git::READ,
    )
    .ok()
    .filter(git::Run::ok)
    .ok_or_else(|| Unreplayed::Failed(format!("{pick} could not be read")))?;
    let mut fields = read.out.splitn(4, '\0');
    let (Some(name), Some(email), Some(date), Some(message)) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(Unreplayed::Failed(format!("{pick} could not be read")));
    };
    let author = bringin::Author { name, email, date };
    bringin::commit_tree_as(
        root,
        tree,
        &[parent],
        message.trim_end(),
        sign,
        Some(&author),
        deadline,
    )
    .map_err(unreplayed)
}

#[cfg(test)]
mod tests;
