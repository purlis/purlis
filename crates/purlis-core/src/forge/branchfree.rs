// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Freeing an ended task's branch for the task it is to be given to** (#10674): git checks a branch
//! out in one folder at a time, so a dispatch onto a branch an ended task's folder still holds takes
//! that folder off it first. Nothing else of the folder changes: its files and every commit stay, and
//! the branch stays where it was.
//!
//! **Fail closed**: [`freed`] refuses unless every condition of the ruling holds, and says whose folder
//! it is. Freeing gives nobody the right to push: [`super::branchgive`] does.
//!
//! **Tier** (ADR 0069): nothing is stored here.

use std::path::Path;

use crate::dispatchplace::{self, Repo, Tree};
use crate::dispatchrecord::{self, ABOVE_MAX_HOPS, Dispatches, Record};
use crate::enforcement::{self, LoggedFreeing};
use crate::forge::confirmed;
use crate::forge::createdbranches;
use crate::forge::mergeending::quoted;
use crate::forge::proxy::{LONGEST_NAME, chat_named};
use crate::reopen::Chat;
use crate::worktree::{self, git};

/// Holds off a chat's push from a commit, named by its forge's host and port, its repo's path and its
/// id, until what it answers is dropped. `None` where one is on its way.
pub type NoPush<'a> =
    &'a dyn Fn(&str, u16, &str, &str) -> Option<Box<dyn std::any::Any + Send + Sync>>;

/// The dispatch that wants the branch.
pub struct Wanted<'a> {
    pub root: &'a Path,
    pub config_root: &'a Path,
    /// The asking chat, by its lasting id.
    pub asker: Option<&'a str>,
    pub repo: &'a Repo,
    /// The project's open chats, hibernated ones too; `None` where their record does not read.
    pub open: Option<&'a [Chat]>,
    pub no_push: NoPush<'a>,
    pub isolation: &'a git::Isolated,
}

/// A branch that was freed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freed {
    /// What the task whose folder had it is called, where purlis knows.
    pub holder: Option<String>,
}

impl Freed {
    fn holder(&self) -> String {
        chat_named(self.holder.as_deref(), "the task that had it")
    }

    /// What the chat that wanted `branch` is told beside why its task did not start.
    pub fn left_off(&self, branch: &str) -> String {
        format!(
            "The folder of {} is off {} now. The folder and its commits are kept.",
            self.holder(),
            quoted(branch, LONGEST_NAME)
        )
    }

    /// The Update the person sees of it: `asker` is what the chat that wanted it is called, of chat
    /// `session`, at `at`, and `cut` whether the new task got its folder. Where it did not, the first
    /// folder is not put back on the branch.
    pub fn update(
        &self,
        (branch, repo): (&str, &str),
        cut: bool,
        asker: Option<&str>,
        session: Option<u32>,
        at: u64,
    ) -> crate::inboxupdates::Update {
        let (asker_named, on) = (
            chat_named(asker, "A chat"),
            format!(
                "{} of {}",
                quoted(branch, LONGEST_NAME),
                quoted(repo, LONGEST_NAME)
            ),
        );
        let key = format!("branch-freed:{at}:{repo}:{branch}");
        crate::inboxupdates::Update {
            key: key.chars().take(crate::inboxupdates::MOST_KEY).collect(),
            kind: crate::inboxupdates::Kind::BranchFreed,
            at,
            session,
            chain: asker.iter().map(|name| (*name).to_owned()).collect(),
            says: if cut {
                format!(
                    "{asker_named} starts a new task on {on}, so the folder of {} is off that \
                     branch now. The folder and its commits are kept.",
                    self.holder()
                )
            } else {
                format!(
                    "{asker_named} asked for a new task on {on}, and it did not start. The folder \
                     of {} was taken off that branch for it, and stays off. The folder and its \
                     commits are kept.",
                    self.holder()
                )
            },
            read: false,
            dismissed: false,
            baselined: false,
        }
    }
}

/// **Takes the folder `tree`, which has branch `branch` checked out, off it**, where every condition
/// holds: a task's own folder, that task and every other dispatch of its chat ended and the chat not
/// open, the asking chat above it at any distance, `[merge_lineage]` in force, nothing uncommitted in
/// the folder, no open chat in it, and no push from `forge_at`, where the remote was just read to have
/// the branch, or from the commit purlis recorded. Else the sentence that says whose folder it is and
/// what is in the way; empty for a folder that is no task's.
///
/// **It is in the asking chat's enforcement log first**, on the disk, and then how it ended: where that
/// line can't be written, the folder stays on its branch.
pub fn freed(
    wanted: &Wanted<'_>,
    tree: &Path,
    branch: &str,
    forge_at: &str,
) -> Result<Freed, String> {
    let root = wanted.root;
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = real(tree);
    let of_it = |record: &Record| {
        let its = Tree::of(record)?;
        let is_it = its.workspace == wanted.repo.workspace
            && its.repo == wanted.repo.repo
            && its.folder(root).is_some_and(|at| real(&at) == folder);
        is_it.then_some(its)
    };
    let Some((record, its)) = dispatchrecord::list(root)
        .into_iter()
        .find_map(|record| of_it(&record).map(|its| (record, its)))
    else {
        return Err(String::new());
    };
    let dispatches = Dispatches::of(root);
    let holder_id = record.worker.chat.id.clone();
    let lineage = holder_id
        .as_deref()
        .map(|id| dispatches.lineage(id, ABOVE_MAX_HOPS));
    let named = Some(record.worker.chat.name.clone()).filter(|name| !name.trim().is_empty());
    let refused = |why: &str| {
        Err(format!(
            "It is the folder of {}{why}",
            chat_named(named.as_deref(), "another task")
        ))
    };

    if !enforcement::merge_lineage_in_force(root) {
        return refused(
            ", and this project doesn't let chats give branches. See Settings › Project › Policy",
        );
    }
    let (Some(holder), Some(lineage), Some(asker)) = (&holder_id, &lineage, wanted.asker) else {
        return refused(", and purlis can't tell which chat started it");
    };
    if !lineage.reads() {
        return refused(", and a dispatch record on the way to it can't be read");
    }
    if !lineage.above(asker) {
        return refused("; this chat didn't start it, nor did a task it started");
    }
    let Some(worked) = lineage.worked() else {
        return refused(", and a dispatch record of it can't be read");
    };
    let Some(open) = wanted.open else {
        return refused(", and purlis can't read which chats are open");
    };
    let is_open = |one: &Chat| one.identity.id.as_deref() == Some(holder);
    if record.running() || worked.iter().any(|one| one.running()) || open.iter().any(is_open) {
        return refused(", which hasn't ended. Close it first, then dispatch again");
    }
    let stands_there = |one: &Chat| {
        one.cwd
            .as_deref()
            .is_some_and(|at| real(at).starts_with(&folder))
    };
    if open.iter().any(stands_there) {
        return refused(", and another open chat works in it");
    }
    match dispatchplace::at_risk(root, &its, wanted.isolation) {
        Ok(Some(risk)) if risk.changes.as_ref().is_some_and(Vec::is_empty) => {}
        Ok(Some(worktree::standing::AtRisk {
            changes: Some(_), ..
        })) => {
            return refused(
                ", and it holds uncommitted changes. Once they are committed or discarded there, \
                 dispatch again",
            );
        }
        _ => return refused(", and purlis can't tell whether it holds uncommitted changes"),
    }
    // Held until the folder is off the branch.
    let (on, _no_push) = {
        let clone = worktree::clone_dir(root, &its.workspace, &its.repo).ok();
        let on = clone.and_then(|clone| confirmed::repo_of_clone_now(wanted.config_root, &clone));
        let Some(on) = on else {
            return refused(", and purlis can't tell which repo on the forge it is of");
        };
        let (host, port) = confirmed::address_of(&on.host);
        let Ok(owner) =
            createdbranches::owner_line_read(wanted.config_root, &host, on.repo_id, branch)
        else {
            return refused(", and purlis can't read its record of who pushed the branch");
        };
        let mut from = vec![forge_at.to_ascii_lowercase()];
        from.extend(owner.map(|owner| owner.tip.to_ascii_lowercase()));
        from.dedup();
        let held: Option<Vec<_>> = from
            .iter()
            .map(|oid| (wanted.no_push)(&host, port, &on.path, oid))
            .collect();
        let Some(held) = held else {
            return refused(
                ", and a push to the branch is still running. Dispatch again when it has finished",
            );
        };
        ((format!("{host}/{}", on.path), on.repo_id), held)
    };
    let tip = forge_at.to_ascii_lowercase();
    let in_repo = format!("{}/{}", its.repo, its.piece);
    let logged = LoggedFreeing {
        repo: &on.0,
        repo_id: on.1,
        branch,
        tip: &tip,
        folder: &in_repo,
        holder,
    };
    if let Err(why) = enforcement::write_freeing(root, asker, &logged) {
        tracing::warn!("purlis: a folder stays on its branch: its line was not written ({why:?})");
        return refused(", and purlis can't write its enforcement log");
    }
    let (ws, repo, piece) = (&its.workspace, &its.repo, &its.piece);
    let off =
        crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, wanted.isolation, || {
            git::run(
                &folder_of(root, &its, tree),
                &["switch", "--quiet", "--detach"],
                git::READ,
            )
        });
    let is_off = matches!(off, Ok(Ok(said)) if said.ok());
    if let Err(why) = enforcement::write_freeing_ending(root, asker, &logged, is_off) {
        tracing::warn!("purlis: how a folder's leaving its branch ended was not written ({why:?})");
    }
    if is_off {
        Ok(Freed { holder: named })
    } else {
        refused(", and git could not take it off the branch")
    }
}

/// The folder as the records spell it, which is how the brokered route pins it.
fn folder_of(root: &Path, its: &Tree, tree: &Path) -> std::path::PathBuf {
    its.folder(root).unwrap_or_else(|| tree.to_path_buf())
}

/// **Whether a new task on `branch` of `repo` can't push it until it is given to it** (R-155): the
/// project lets chats give branches, and a chat is the head owner now, or the record does not say.
pub fn waits_for_a_give(
    root: &Path,
    config_root: Option<&Path>,
    repo: &Repo,
    branch: &str,
) -> bool {
    let owned = || {
        let config_root = config_root?;
        let clone = worktree::clone_dir(root, &repo.workspace, &repo.repo).ok()?;
        let on = confirmed::repo_of_clone_now(config_root, &clone)?;
        let (host, _) = confirmed::address_of(&on.host);
        let owner = createdbranches::owner_line_read(config_root, &host, on.repo_id, branch);
        Some(owner.map_or(true, |owner| {
            owner.is_some_and(|owner| owner.is_head_owner())
        }))
    };
    enforcement::merge_lineage_in_force(root) && owned().unwrap_or(false)
}
