// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One work item, read and changed from the Work view's detail pane** (W12, #738; FI8,
//! FI14).
//!
//! - **The read** ([`work_item`]) asks the forge for the issue as it stands, with its
//!   description (W11's `WorkItems::read`), and, where the person may move it between
//!   milestones, the repo's open milestones to choose from (`milestone_progress`). The item
//!   cache holds no description, so the pane never draws one from it.
//! - **The change** ([`save_work_item`]) sends the fields the person changed, and nothing else,
//!   through W11's `WorkItems::update`, as the window's caller: only when they press Save. It
//!   passes the forge seam like every backend write, so the forge-write log (W9, #741) lists it
//!   with its outcome. The public-repo refusal there is a trigger's (W9): the person's own press
//!   on a public repo is not refused.
//! - **Rights**: the change is checked against the same rule that hides the pane's controls
//!   ([`crate::workmodel::may`]), from the rights the fill last read, before anything is sent: a
//!   label sent by someone the forge said may not triage is refused here, not left to the forge.
//! - **Only an item of a repo the workspace has a clone of**, as the Work model lists them.
//!
//! The window's alone (`ui::WINDOW_ONLY`): the item's text is a private repo's, and the change is
//! the person's press.

use std::path::Path;

use purlis_core::forge::backend::{ForgeBackend, ItemChange};
use purlis_core::forge::pr::Repo;
use purlis_core::forge::{Caller, Kind};
use purlis_core::work::cache::{ItemCache, Place};
use purlis_core::work::{TrackerKey, WorkItem};

use crate::changes::ForgeKind;
use crate::planes::{PlaneId, Planes};
use crate::workmodel::{WorkKind, WorkMay};

/// **An item as the pane draws it**: its own fields as the forge last answered them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkItemFields {
    pub title: String,
    /// Its description, as Markdown: empty where it has none.
    pub body: String,
    pub labels: Vec<String>,
    /// Its milestone's title, where it is in one.
    pub milestone: Option<String>,
    pub assignees: Vec<String>,
    pub url: String,
}

impl WorkItemFields {
    fn of(item: &WorkItem) -> WorkItemFields {
        WorkItemFields {
            title: item.title.clone(),
            body: item.body.clone(),
            labels: item.labels.clone(),
            milestone: item.milestone.as_ref().map(|m| m.title.clone()),
            assignees: item.assignees.clone(),
            url: item.url.clone(),
        }
    }
}

/// **What the pane is drawn from** ([`work_item`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkItemDetail {
    pub item: WorkItemFields,
    /// The repo's open milestones, in the forge's order: read only where the person may move
    /// the item between them, else empty.
    pub milestones: Vec<WorkMilestoneChoice>,
    /// Why the milestones could not be read, where they could not: the rest of the pane still
    /// draws, and the milestone control is not offered.
    pub milestones_trouble: Option<String>,
}

/// One milestone the item can be moved into: the number the seam's change names it by.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkMilestoneChoice {
    #[specta(type = u32)]
    pub number: u64,
    pub title: String,
}

/// **A change the person asked for** ([`save_work_item`]): each field that is set is sent, and
/// one left out is left as it is on the forge.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub(crate) struct WorkItemChange {
    /// The whole description afterwards.
    #[serde(default)]
    pub body: Option<String>,
    /// Every label it carries afterwards; an empty list takes them all off.
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    /// The milestone it is in afterwards.
    #[serde(default)]
    pub milestone: Option<WorkMilestoneSet>,
}

/// The milestone an item is put in: `number` as [`WorkMilestoneChoice::number`] names it, or
/// none to take it out of its milestone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub(crate) struct WorkMilestoneSet {
    #[specta(type = Option<u32>)]
    pub number: Option<u64>,
}

/// **The item `key` names, as the pane reaches it**: its repo, its number and where the cache
/// keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub repo: Repo,
    pub number: u64,
    pub place: Place,
    pub forge: ForgeKind,
    pub kind: WorkKind,
}

/// **Item `key` of a repo in `places`**, the repos the workspace has a clone of: refused for a
/// key that is no forge's issue or epic, or of a repo the workspace has no clone of.
pub(crate) fn target(
    key: &str,
    places: &std::collections::BTreeSet<Place>,
) -> Result<Target, String> {
    let key = TrackerKey::parse(key)?;
    let not_an_item = || format!("{key} is not an item on GitHub or GitLab");
    let place = Place::of(&key).ok_or_else(not_an_item)?;
    if !places.contains(&place) {
        return Err(format!(
            "{key} is in {}, which this workspace has no clone of",
            place.as_str()
        ));
    }
    let (kind, forge, gate) = match key.tracker() {
        "github" => (Kind::GitHub, ForgeKind::Github, '#'),
        "gitlab" if key.locator().contains('&') => (Kind::GitLab, ForgeKind::Gitlab, '&'),
        "gitlab" => (Kind::GitLab, ForgeKind::Gitlab, '#'),
        _ => return Err(not_an_item()),
    };
    let (at, number) = key.locator().rsplit_once(gate).ok_or_else(not_an_item)?;
    let number = number.parse().map_err(|_| not_an_item())?;
    let (host, path) = at.split_once('/').ok_or_else(not_an_item)?;
    Ok(Target {
        repo: Repo {
            forge: purlis_core::forge::Forge {
                kind,
                host: host.to_owned(),
            },
            path: path.to_owned(),
        },
        number,
        place,
        forge,
        kind: if gate == '&' {
            WorkKind::Epic
        } else {
            WorkKind::Issue
        },
    })
}

/// What the person may change of `target`, from the rights the item cache `cache` last read of
/// its repo: none where this machine has no cache, or the cache cannot be read.
pub(crate) fn may_on(cache: Option<&ItemCache>, target: &Target) -> WorkMay {
    let rights = cache
        .and_then(|cache| cache.read(&target.place).ok())
        .and_then(|held| held.rights());
    crate::workmodel::may(rights, target.forge, target.kind)
}

/// **Why `change` is refused before it is sent**, where the person `may` not make it, or it
/// changes nothing; `None` where it may go.
pub(crate) fn refusal(may: WorkMay, change: &WorkItemChange) -> Option<String> {
    let refused = |what: &str| {
        Some(format!(
            "The forge said you may not change this item's {what}, so nothing was sent"
        ))
    };
    if change.body.is_some() && !may.body {
        return refused("description");
    }
    if change.labels.is_some() && !may.labels {
        return refused("labels");
    }
    if change.milestone.is_some() && !may.milestone {
        return refused("milestone");
    }
    if change.body.is_none() && change.labels.is_none() && change.milestone.is_none() {
        return Some("Nothing was changed, so nothing was sent".to_owned());
    }
    None
}

/// `change` in the seam's words: labels trimmed, each once, none empty.
fn item_change(change: &WorkItemChange) -> ItemChange {
    ItemChange {
        body: change.body.clone(),
        labels: change.labels.as_ref().map(|labels| {
            let mut kept: Vec<String> = Vec::new();
            for label in labels.iter().map(|label| label.trim()) {
                if !label.is_empty() && !kept.iter().any(|k| k == label) {
                    kept.push(label.to_owned());
                }
            }
            kept
        }),
        milestone: change.milestone.as_ref().map(|set| set.number),
        ..ItemChange::default()
    }
}

/// **The pane's read of `target`** through `backend`, as `caller`: the item, and the repo's open
/// milestones where the person `may` move it between them.
pub(crate) fn detail(
    backend: &dyn ForgeBackend,
    caller: &Caller,
    target: &Target,
    may: WorkMay,
) -> Result<WorkItemDetail, String> {
    let path = &target.repo.path;
    let item = backend
        .read(caller, path, target.number)
        .map_err(|why| format!("The item could not be read from the forge: {why}"))?;
    let (milestones, milestones_trouble) = if may.milestone {
        match backend.milestone_progress(caller, path, false) {
            Ok(listed) => (
                listed
                    .listed
                    .into_iter()
                    .map(|m| WorkMilestoneChoice {
                        number: m.number,
                        title: m.title,
                    })
                    .collect(),
                None,
            ),
            Err(why) => (
                Vec::new(),
                Some(format!("The repo's milestones could not be read: {why}")),
            ),
        }
    } else {
        (Vec::new(), None)
    };
    Ok(WorkItemDetail {
        item: WorkItemFields::of(&item),
        milestones,
        milestones_trouble,
    })
}

/// **The person's change to `target`**, sent through `backend` as `caller` where
/// [`refusal`] lets it go: the item as the forge's write answered it.
pub(crate) fn save(
    backend: &dyn ForgeBackend,
    caller: &Caller,
    target: &Target,
    may: WorkMay,
    change: &WorkItemChange,
) -> Result<WorkItemFields, String> {
    if let Some(refused) = refusal(may, change) {
        return Err(refused);
    }
    backend
        .update(
            caller,
            &target.repo.path,
            target.number,
            &item_change(change),
        )
        .map(|item| WorkItemFields::of(&item))
        .map_err(|why| format!("The change was not saved: {why}"))
}

/// The item `key` of workspace `ws` in the project at `root`, and what the person may change of
/// it by this machine's item cache.
fn reached(root: &Path, ws: &str, key: &str) -> Result<(Target, WorkMay), String> {
    purlis_core::workspaces::Plane::open(root)
        .workspace(ws)
        .map_err(|why| why.to_string())?;
    let target = target(key, &crate::workmodel::places_of(root, ws)?)?;
    let cache =
        purlis_core::work::cache::root(&purlis_core::sandbox::Machine::this()).map(ItemCache::at);
    let may = may_on(cache.as_ref(), &target);
    Ok((target, may))
}

/// **One item of the Work view, for its detail pane** (W12, #738): the issue `key` names as the
/// forge holds it now, with its description, and the repo's open milestones where the person
/// may move it between them. Only an item of a repo `workspace` has a clone of. Nothing is
/// written.
#[tauri::command]
#[specta::specta]
pub async fn work_item(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    key: String,
) -> Result<WorkItemDetail, String> {
    let held = planes.held(&plane)?;
    crate::answer("work_item", "reading the item from its forge", move || {
        let (target, may) = reached(held.root(), &workspace, &key)?;
        detail(&*target.repo.backend(), &Caller::window(), &target, may)
    })
    .await
}

/// **Save the detail pane's change to an item** (W12, #738): its description, labels or
/// milestone, each only where it is set, through the forge seam as the window's caller, so the
/// forge-write log lists it (W9). Refused before anything is sent where the rights the item cache
/// last read do not allow it. The answer is the item as the forge's write answered it.
#[tauri::command]
#[specta::specta]
pub async fn save_work_item(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    key: String,
    change: WorkItemChange,
) -> Result<WorkItemFields, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "save_work_item",
        "saving the item on its forge",
        move || {
            let (target, may) = reached(held.root(), &workspace, &key)?;
            save(
                &*target.repo.backend(),
                &Caller::window(),
                &target,
                may,
                &change,
            )
        },
    )
    .await
}

#[cfg(test)]
mod tests;
