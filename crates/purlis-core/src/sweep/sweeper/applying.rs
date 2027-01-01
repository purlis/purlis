// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's list, carried out** (F2.2, R-191, R-195, R-314; design §3.8, §7.3), on the
//! sweeper's thread:
//!
//! 1. An app that cannot remove here is refused, with why (R-074).
//! 2. Every folder of the list is read again. Where something would go that the list did not
//!    show going, the whole list is refused, with the new one, and nothing is touched.
//! 3. What still goes is removed by a run of its own, which judges each folder once more by the
//!    full protocol, and is handed what the person agreed to ([`Agreed`]): a folder that is not
//!    as they saw it is kept, and so is a branch they were shown as kept.
//! 4. What did not go is answered with its reason, never left out.
//!
//! **A list does only what it is for** ([`ConfirmList::action`]): one for Clear build outputs
//! removes no folder ([`clearing`]), and one for an act not built yet
//! (phase 4 of #7990) is refused.
//!
//! Nothing here is counted or tried again: a failure of the person's own act is a failure at
//! once (R-195), so the schedule is not told of these runs.

use std::collections::{BTreeMap, BTreeSet};

use super::{Limiter, Seen, Standing, Steps, Sweeper, lock};
use crate::reposmodel::changed::{ActOutcome, Applied, InWorkspace};
use crate::reposmodel::confirm::{folder_of, why_it_stays};
use crate::reposmodel::{
    ConfirmAction, ConfirmList, FolderRow, FolderState, Reason, ReasonKind, ReposModel,
};
use crate::sweep::{
    Agreed, AgreedTo, Because, Folder, Freshness, Heard, Pending, Removal, Scope, Trigger,
};

mod clearing;

/// Whether a chat is mid-turn in a row's folder now: the host's answer.
pub type WorksIn = Box<dyn Fn(&FolderRow) -> bool + Send>;

/// The model over what the sweeper has seen; `None` once the project is gone.
pub type Model = Box<dyn Fn(&Seen) -> Option<ReposModel> + Send>;

/// **A list the person said yes to**, on its way to the sweeper's thread.
pub struct Applying {
    /// What they were shown.
    pub shown: ConfirmList,
    /// The model over what the sweeper has seen: the app's, which knows the sizes. `None` once
    /// the project is gone.
    pub model: Model,
    /// Where chats work, which the list was made with too: a clearing asks it again.
    pub works_in: WorksIn,
    /// Told once what it came to.
    pub tell: Box<dyn FnOnce(ActOutcome) + Send>,
}

impl Sweeper {
    /// **Hands the sweeper's thread the list a person said yes to** (R-191): answered at once,
    /// and what it came to is told by [`Applying::tell`]. The person's act alone: no chat, tool
    /// or command line reaches it (`personcommands`).
    pub fn apply_the_list(&self, act: Applying) -> super::Accepted {
        lock(&self.shared.applying).push(act);
        self.time.wake();
        super::Accepted
    }
}

/// What the thread carries a list out with.
pub(super) struct With<'a> {
    pub(super) steps: &'a dyn Steps,
    pub(super) limiter: &'a Limiter,
    pub(super) stopped: &'a (dyn Fn() -> bool + Sync),
    pub(super) heard: &'a (dyn Fn(Heard) + Sync),
    pub(super) seen: &'a std::sync::Mutex<Seen>,
    /// Reads these workspaces' open marks again.
    pub(super) read_marks: &'a dyn Fn(&[String]),
    /// Whether an age can be told now ([`crate::sweep::clocks`]).
    pub(super) clocks_agree: &'a dyn Fn() -> bool,
}

/// The sentence of a refusal for `because`.
pub(super) fn refused(because: &Because) -> ActOutcome {
    ActOutcome::Refused(Reason {
        kind: ReasonKind::Proposed,
        in_window: because.in_window(),
        next_step: None,
        act: None,
    })
}

/// Why this app, standing so, may not remove here; `None` where it may.
pub(super) fn may_not(standing: &Standing) -> Option<ActOutcome> {
    let because = standing.because(false);
    because.stops_the_person().then(|| refused(&because))
}

/// What the window is told of a list carried out, beside each row's own reason.
mod said {
    /// A row that no other reason keeps: its removal ended before it reached it.
    pub(super) const NOT_REMOVED: &str = "purlis did not remove this folder.";
    /// A branch with no folder: nothing deletes one before phase 3's B1.4.
    pub(super) const BRANCH_LEFT: &str = "It has no folder. purlis leaves its branch as it is.";
    /// A refused list: the window draws the new one over it.
    pub(super) const CHANGED: &str = "This list changed since it opened.";
}

fn kept(kind: ReasonKind, in_window: &str) -> Reason {
    Reason {
        kind,
        in_window: in_window.to_owned(),
        next_step: None,
        act: None,
    }
}

/// The rows of `model` that are folders, by workspace and id.
fn folders(model: &ReposModel) -> BTreeMap<(String, String), (Folder, FolderRow)> {
    let mut each = BTreeMap::new();
    for ws in &model.workspaces {
        for row in ws.repos.iter().flat_map(|repo| &repo.folders) {
            if let Some(folder) = folder_of(&ws.workspace, row) {
                each.insert(
                    (ws.workspace.clone(), row.id.clone()),
                    (folder, row.clone()),
                );
            }
        }
    }
    each
}

/// The workspaces of `folders`, each once.
fn workspaces(folders: &[Folder]) -> Vec<String> {
    let scope = Scope::Folders(folders.to_vec());
    scope.workspaces().into_iter().map(str::to_owned).collect()
}

/// **Carries `act`'s list out** and answers what it came to; `None` once the project is gone.
pub(super) fn carry_out(act: &Applying, with: &With<'_>) -> Option<ActOutcome> {
    let (shown, model) = (&act.shown, &act.model);
    if let Some(why) = shown.action.not_built().filter(|_| false) {
        return Some(ActOutcome::Refused(kept(ReasonKind::Unread, &why)));
    }
    if shown.action == ConfirmAction::ClearBuildOutputs {
        return clearing::carry_out(shown, model, &*act.works_in, with);
    }
    let now = || {
        let seen = lock(with.seen).clone();
        model(&seen).map(|model| (seen, model))
    };
    // Every folder of the list, those shown staying too: one of them may go now.
    let (_, before) = now()?;
    let known = folders(&before);
    let mut read: Vec<Folder> = shown
        .goes
        .iter()
        .map(|one| (&one.workspace, &one.id))
        .chain(shown.stays.iter().map(|one| (&one.workspace, &one.id)))
        .filter_map(|(ws, id)| known.get(&(ws.clone(), id.clone())))
        .map(|(folder, _)| folder.clone())
        .collect();
    read.sort();
    read.dedup();
    let mut proposed = Vec::new();
    if !read.is_empty() {
        with.steps.recover(with.limiter);
        (with.read_marks)(&workspaces(&read));
        let again = Pending::new(Scope::Folders(read), Trigger::You, Freshness::Fresh);
        proposed = with
            .steps
            .sweep(&again, with.limiter, with.stopped, with.heard)
            .proposed;
    }
    // What stops the run stops the act, before anything is touched.
    if let Some(because) = proposed.iter().find_map(|(_, removal)| match removal {
        Removal::Proposed(because) if because.stops_the_person() => Some(because),
        _ => None,
    }) {
        return Some(refused(because));
    }

    let (seen, model_now) = now()?;
    let list = shown.again(&model_now, &seen);
    if shown.hides(&list) {
        return Some(ActOutcome::Refused(Reason {
            kind: ReasonKind::ListChanged(list),
            in_window: said::CHANGED.to_owned(),
            next_step: None,
            act: None,
        }));
    }

    // Only what this very reading found finished: an answer kept from before is no answer.
    let known = folders(&model_now);
    let mut going: BTreeMap<Folder, (String, AgreedTo)> = BTreeMap::new();
    for one in &list.goes {
        let Some((folder, row)) = known.get(&(one.workspace.clone(), one.id.clone())) else {
            continue;
        };
        let read_now = proposed
            .iter()
            .any(|(read, removal)| read == folder && removal.goes_now());
        if read_now {
            let to = AgreedTo {
                branch: row.branch.clone(),
                fate: one.branch,
            };
            going.insert(folder.clone(), (one.id.clone(), to));
        }
    }

    let mut applied = Applied::default();
    // The rows that went or failed.
    let mut ended: BTreeSet<InWorkspace> = BTreeSet::new();
    let each: Vec<Folder> = going.keys().cloned().collect();
    for ws in workspaces(&each) {
        let of_ws = |id: String| InWorkspace {
            workspace: ws.clone(),
            id,
        };
        let agreed: Agreed = going
            .iter()
            .filter(|(folder, _)| folder.ws == ws)
            .map(|(folder, (_, to))| (folder.clone(), to.clone()))
            .collect();
        lock(with.seen)
            .failures
            .retain(|folder, _| !agreed.contains_key(folder));
        let swept = with
            .steps
            .remove(&agreed, with.limiter, with.stopped, with.heard);
        let mut seen = lock(with.seen);
        for line in swept.removed {
            let folder = Folder {
                ws: ws.clone(),
                repo: line.repo.clone(),
                piece: line.piece.clone(),
            };
            applied.lines.push(of_ws(line.id.to_string()));
            if let Some((id, _)) = going.get(&folder) {
                applied.removed.push(of_ws(id.clone()));
                ended.insert(of_ws(id.clone()));
            }
            seen.removed(&folder);
        }
        for (folder, failure) in swept.failed {
            if let Some((id, _)) = going.get(&folder) {
                applied
                    .failed
                    .push((of_ws(id.clone()), failure.why.clone()));
                ended.insert(of_ws(id.clone()));
            }
            seen.failures.insert(folder, failure.why);
        }
    }
    let _ = with.steps.clear_chosen(
        &each,
        &crate::sweep::Swept::default(),
        true,
        with.stopped,
    );
    if !each.is_empty() {
        (with.read_marks)(&workspaces(&each));
    }

    // Every other row the person saw going says why it is still there.
    let (seen, after) = now()?;
    let known = folders(&after);
    let last = shown.again(&after, &seen);
    for one in &shown.goes {
        let at = InWorkspace {
            workspace: one.workspace.clone(),
            id: one.id.clone(),
        };
        if ended.contains(&at) {
            continue;
        }
        let row = known.get(&(one.workspace.clone(), one.id.clone()));
        let reason = match row {
            Some((_, row)) => why_it_stays(row).unwrap_or_else(|| match &row.state {
                // Its removal could not be recorded, so nothing of it was touched.
                FolderState::Finished(Removal::Proposed(because)) if because.stops_the_person() => {
                    kept(ReasonKind::Proposed, &because.in_window())
                }
                _ => kept(ReasonKind::Unread, said::NOT_REMOVED),
            }),
            None => last
                .stays
                .iter()
                .find(|stays| stays.workspace == one.workspace && stays.id == one.id)
                .map_or_else(
                    || kept(ReasonKind::Gone, said::BRANCH_LEFT),
                    |stays| stays.reason.clone(),
                ),
        };
        applied.kept.push((at, reason));
    }
    Some(ActOutcome::Applied(applied))
}
