// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Work model** (W5, part of #737): what the Work view draws for a workspace, worked out
//! afresh at each ask from what is already kept, and never kept itself.
//!
//! - **Layer 1 is the forge's items** (#736's note): each repo the workspace has a clone of,
//!   as the item cache holds it ([`purlis_core::work::cache`], filled by
//!   [`crate::workcache`]). A repo the cache has not filled yet has no rows.
//! - **The links are laid over them**: the work link log ([`purlis_core::work::log`]) says
//!   which chats work on each item, through its aliases, and whether the workspace holds a link
//!   to it. A chat the link names that this app does not have open is still listed, as not
//!   open, so a link is never silently lost.
//! - **Pure and stateless** ([`model`]): the same inputs give the same model, and building it
//!   writes nothing (#737: "the board rebuilds from scratch to the same state and writes no
//!   file"). The only reads are [`read`]'s: the cache files, the link logs, and each open
//!   chat's branch from its folder's `HEAD`.
//! - **At most [`MOST_ROWS`] rows** (W6's cap): open items first, then the latest changed.
//!   Past the cap the rest are left out, and [`WorkModel::total`] says how many there were, so
//!   the view can say what it does not show.
//! - Requests (pull and merge requests) are not in the item cache, so the model has none yet:
//!   a row is an issue or a GitLab epic.
//!
//! A chat never reaches it: it is a window command, and the sandbox holds the cache's folder.

use std::collections::BTreeSet;
use std::path::Path;

use purlis_core::work::cache::{Cached, Held, ItemCache, Place};
use purlis_core::work::log::Fold;
use purlis_core::work::{State, TrackerKey};

use crate::changes::ForgeKind;
use crate::planes::{PlaneId, Planes};

/// The most rows the model answers (W6's cap).
pub(crate) const MOST_ROWS: usize = 200;

/// **The Work model of a workspace**: its rows, in the order the view draws them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkModel {
    /// At most [`MOST_ROWS`]: open before closed, then the latest changed first.
    pub rows: Vec<WorkRow>,
    /// How many rows there were before the cap: more than `rows` holds when some were left
    /// out.
    pub total: u32,
}

/// **One forge item**, with the chats that work on it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkRow {
    /// Its tracker key, `github:github.com/acme/api#12`.
    pub key: String,
    pub title: String,
    pub state: WorkState,
    pub kind: WorkKind,
    pub forge: ForgeKind,
    /// The repo it is in, as its keys begin: `github:github.com/acme/api`.
    pub repo: String,
    /// Whether everyone can read the repo; `null` until the fill has read the repo.
    pub public: Option<bool>,
    pub labels: Vec<String>,
    pub milestone: Option<WorkMilestone>,
    pub assignees: Vec<String>,
    /// When the forge last changed it, RFC 3339.
    pub updated_at: String,
    /// Its page on the forge.
    pub url: String,
    /// Whether the workspace's link log holds it: a link of its own, or a chat's written there.
    pub linked: bool,
    /// The chats whose work link names it, through its aliases.
    pub chats: Vec<WorkChat>,
}

/// Whether an item is still open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WorkState {
    Open,
    Closed,
}

/// What an item is. Requests are not in the item cache yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WorkKind {
    /// A GitHub issue or a GitLab issue.
    Issue,
    /// A GitLab group's epic.
    Epic,
}

/// An item's milestone: its title and due day (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkMilestone {
    pub title: String,
    pub due: Option<String>,
}

/// **A chat linked to an item.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkChat {
    /// Its ULID, as the link names it.
    pub id: String,
    /// Its name, where this app has it open.
    pub name: Option<String>,
    /// The branch its folder is on, where it has one.
    pub branch: Option<String>,
    /// Whether this app has it open: a link outlives its chat until it is unlinked.
    pub open: bool,
}

/// **A chat this app has open**, as the model is handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenChat {
    pub id: String,
    pub name: String,
    pub branch: Option<String>,
}

/// **The model of workspace `ws`**: each repo's cached items, with `links` laid over them and
/// the `chats` this app has open. Pure: it reads and writes nothing.
pub(crate) fn model(
    ws: &str,
    repos: &[(Place, Held)],
    links: &Fold,
    chats: &[OpenChat],
) -> WorkModel {
    let held: BTreeSet<TrackerKey> = links.items_of(ws).into_iter().collect();
    let mut items: Vec<(&Place, Option<bool>, &Cached)> = repos
        .iter()
        .flat_map(|(place, cached)| {
            cached
                .items()
                .iter()
                .map(move |item| (place, cached.public(), item))
        })
        .collect();
    items.sort_by(|(_, _, a), (_, _, b)| {
        (a.state == State::Closed)
            .cmp(&(b.state == State::Closed))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.key.cmp(&b.key))
    });
    let mut rows: Vec<WorkRow> = items
        .into_iter()
        .filter_map(|(place, public, item)| row(place, public, item))
        .collect();
    let total = u32::try_from(rows.len()).unwrap_or(u32::MAX);
    rows.truncate(MOST_ROWS);
    for row in &mut rows {
        let Ok(key) = TrackerKey::parse(&row.key) else {
            continue;
        };
        row.linked = held.contains(&links.resolve(&key));
        row.chats = links
            .chats_on(&key)
            .into_iter()
            .map(|id| linked_chat(id, chats))
            .collect();
    }
    WorkModel { rows, total }
}

/// The row of `item`, in `place`'s repo; `None` for a key that is no forge's.
fn row(place: &Place, public: Option<bool>, item: &Cached) -> Option<WorkRow> {
    let forge = match item.key.tracker() {
        "github" => ForgeKind::Github,
        "gitlab" => ForgeKind::Gitlab,
        _ => return None,
    };
    let kind = if item.key.locator().contains('&') {
        WorkKind::Epic
    } else {
        WorkKind::Issue
    };
    Some(WorkRow {
        key: item.key.as_str().to_owned(),
        title: item.title.clone(),
        state: match item.state {
            State::Open => WorkState::Open,
            State::Closed => WorkState::Closed,
        },
        kind,
        forge,
        repo: place.as_str().to_owned(),
        public,
        labels: item.labels.clone(),
        milestone: item.milestone.as_ref().map(|m| WorkMilestone {
            title: m.title.clone(),
            due: m.due.map(|day| day.to_string()),
        }),
        assignees: item.assignees.clone(),
        updated_at: item.updated_at.to_string(),
        url: item.url.clone(),
        linked: false,
        chats: Vec::new(),
    })
}

/// Chat `id` as the model lists it: from `open` where this app has it, else as not open.
fn linked_chat(id: String, open: &[OpenChat]) -> WorkChat {
    match open.iter().find(|chat| chat.id == id) {
        Some(chat) => WorkChat {
            id,
            name: Some(chat.name.clone()),
            branch: chat.branch.clone(),
            open: true,
        },
        None => WorkChat {
            id,
            name: None,
            branch: None,
            open: false,
        },
    }
}

/// **What the model of `ws` is built from**, read from `cache` and the project at `root`: each
/// of `places` as the cache holds it, and every workspace's link log, folded. Reads only. A
/// repo whose cache file cannot be read is left out, and logged.
pub(crate) fn read(
    root: &Path,
    cache: &ItemCache,
    places: &BTreeSet<Place>,
) -> (Vec<(Place, Held)>, Fold) {
    let repos = places
        .iter()
        .filter_map(|place| match cache.read(place) {
            Ok(held) => Some((place.clone(), held)),
            Err(why) => {
                tracing::info!("purlis: a repo's items are not in the Work view: {why}");
                None
            }
        })
        .collect();
    (repos, purlis_core::work::log::fold(root))
}

/// **The repos workspace `ws` has a clone of**, as each clone's `origin` names it. A clone with
/// no forge the plane knows is left out.
fn places_of(root: &Path, ws: &str) -> Result<BTreeSet<Place>, String> {
    let clones = purlis_core::repos::clones(root, ws).map_err(|why| why.to_string())?;
    Ok(clones
        .repos
        .iter()
        .filter_map(|clone| purlis_core::finished::repo_of(root, ws, &clone.name).ok())
        .filter_map(|repo| {
            match repo.forge.kind {
                purlis_core::forge::Kind::GitHub => Place::github(&repo.forge.host, &repo.path),
                purlis_core::forge::Kind::GitLab => Place::gitlab(&repo.forge.host, &repo.path),
            }
            .ok()
        })
        .collect())
}

/// The chats this app has open in the project, each with the branch its folder is on.
fn open_chats(chats: &crate::chats::Chats) -> Vec<OpenChat> {
    chats
        .listed(&|_, _, _| Default::default(), &|_| None)
        .into_iter()
        .map(|(session, chat)| OpenChat {
            id: chat.id,
            name: chat.name,
            branch: chats
                .chat_at(session)
                .and_then(|at| at.cwd)
                .map(|cwd| purlis_core::glrefresh::branch_of(&cwd))
                .filter(|branch| branch != "?"),
        })
        .collect()
}

/// **The Work model of `workspace`** (W5): its repos' cached items with the chats linked to
/// each, at most 200 rows, open ones first. Past 200, `total` says how many there were.
/// Nothing is written.
#[tauri::command]
#[specta::specta]
pub async fn work_model(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<WorkModel, String> {
    let held = planes.held(&plane)?;
    crate::answer("work_model", "reading the workspace's work", move || {
        let root = held.root();
        purlis_core::workspaces::Plane::open(root)
            .workspace(&workspace)
            .map_err(|why| why.to_string())?;
        let places = places_of(root, &workspace)?;
        let Some(dir) = purlis_core::work::cache::root(&purlis_core::sandbox::Machine::this())
        else {
            return Ok(WorkModel {
                rows: Vec::new(),
                total: 0,
            });
        };
        let (repos, links) = read(root, &ItemCache::at(dir), &places);
        Ok(model(&workspace, &repos, &links, &open_chats(held.chats())))
    })
    .await
}

#[cfg(test)]
mod tests;
