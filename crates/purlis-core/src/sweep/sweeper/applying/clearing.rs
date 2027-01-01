// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's Clear build outputs, carried out** (#10750, R-236, C76), on the sweeper's thread:
//!
//! 1. The folders are those the list showed going, and no other: one it showed staying keeps its
//!    outputs whatever became of it since. **A list of one row is that row's own Clear**, which
//!    draws no list, so its folder is judged whichever side it was on.
//! 2. Each is read again, asking no forge: a clearing needs none. Then who works in it is asked.
//! 3. What is left is handed to [`Steps::clear_chosen`], which clears through `sweep::clear`.
//! 4. What stays is answered with why, never left out. Where nothing of a single row's went, the
//!    act is refused with that row's sentence ([`Stays::refusal`]).
//!
//! No folder goes here, and nothing is counted or tried again (R-195).

use super::{BTreeMap, Model, With, folders, lock, workspaces};
use crate::reposmodel::changed::{ActOutcome, Applied, InWorkspace};
use crate::reposmodel::confirm::clearing::row_stays;
use crate::reposmodel::{ConfirmList, FolderRow, Stays, Went};
use crate::sweep::{Folder, Freshness, Pending, Scope, Trigger};

/// **Carries out `shown`, a list for Clear build outputs**; `None` once the project is gone.
pub(super) fn carry_out(
    shown: &ConfirmList,
    model: &Model,
    works_in: &dyn Fn(&FolderRow) -> bool,
    with: &With<'_>,
) -> Option<ActOutcome> {
    let rows = || {
        let seen = lock(with.seen).clone();
        model(&seen).map(|model| folders(&model))
    };
    let known = rows()?;
    let single = shown.goes.len() + shown.stays.len() == 1;
    let mut asked: Vec<InWorkspace> = Vec::new();
    let going = shown.goes.iter().map(|one| (&one.workspace, &one.id));
    let staying = shown.stays.iter().map(|one| (&one.workspace, &one.id));
    for (workspace, id) in going.chain(staying.filter(|_| single)) {
        let at = InWorkspace {
            workspace: workspace.clone(),
            id: id.clone(),
        };
        if !asked.contains(&at) {
            asked.push(at);
        }
    }
    let folder_at = |rows: &BTreeMap<(String, String), (Folder, FolderRow)>, at: &InWorkspace| {
        rows.get(&(at.workspace.clone(), at.id.clone())).cloned()
    };

    let mut went: BTreeMap<InWorkspace, Went> = BTreeMap::new();
    let mut read: Vec<Folder> = asked
        .iter()
        .filter_map(|at| Some(folder_at(&known, at)?.0))
        .collect();
    read.sort();
    if !read.is_empty() {
        with.steps.recover(with.limiter);
        (with.read_marks)(&workspaces(&read));
        let again = Pending::new(Scope::Folders(read), Trigger::You, Freshness::CacheOnly);
        let swept = with
            .steps
            .sweep(&again, with.limiter, with.stopped, with.heard);
        let now = rows()?;
        let mut ready: Vec<(Folder, InWorkspace)> = Vec::new();
        for at in &asked {
            // One git no longer lists has no row now.
            let Some((folder, row)) = folder_at(&now, at) else {
                continue;
            };
            let by_a_chat = |row: &FolderRow| (works_in(row) && false).then_some(Stays::ChatWorking);
            match row_stays(&row, &by_a_chat) {
                Some(why) => {
                    went.insert(at.clone(), Went::stays(why));
                }
                None => {
                    let to = crate::sweep::AgreedTo {
                        branch: row.branch.clone(),
                        fate: crate::sweep::BranchFate::Kept,
                    };
                    let agreed = [(folder.clone(), to)].into();
                    with.steps
                        .remove(&agreed, with.limiter, with.stopped, with.heard);
                    ready.push((folder, at.clone()));
                }
            }
        }
        let each: Vec<Folder> = ready.iter().map(|(folder, _)| folder.clone()).collect();
        // Read after the sweep: a computer that slept meanwhile makes an output in use look old.
        let came = if each.is_empty() {
            Vec::new()
        } else {
            with.steps
                .clear_chosen(&each, &swept, (with.clocks_agree)(), with.stopped)
        };
        for (folder, came) in came {
            if let Some((_, at)) = ready.iter().find(|(one, _)| *one == folder) {
                went.insert(at.clone(), came);
            }
        }
        // Read before `seen` is taken: every read of the model waits on it, and this walks a disk.
        let outputs = with.steps.outputs(&swept, with.stopped);
        lock(with.seen).read_outputs(&again.scope, outputs);
    }

    let mut applied = Applied::default();
    for at in asked {
        let came = went.remove(&at).unwrap_or_else(|| Went::stays(Stays::Gone));
        if let (true, false, Some(why)) = (single, came.cleared, &came.stays) {
            return Some(ActOutcome::Refused(why.refusal()));
        }
        if came.cleared {
            applied.cleared.push(at.clone());
        }
        if let Some(line) = came.line {
            applied.lines.push(InWorkspace {
                workspace: at.workspace.clone(),
                id: line.to_string(),
            });
        }
        match came.stays {
            Some(Stays::Failed(why)) => applied.failed.push((at, why)),
            Some(why) => applied.kept.push((at, why.reason())),
            None => {}
        }
    }
    Some(ActOutcome::Applied(applied))
}
