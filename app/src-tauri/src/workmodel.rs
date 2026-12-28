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
//!   file"). The reads are [`answer`]'s: three git starts per clone of the workspace, to name
//!   the repo its `origin` is of; the cache files and the link logs ([`read`]); and each open
//!   chat's branch from its folder's `HEAD`.
//! - **At most [`MOST_ROWS`] open rows and [`MOST_ROWS`] closed ones** (W6's cap), each the
//!   latest changed first, so many open items never starve the closed list. Past the cap the
//!   rest are left out, and [`WorkModel::open_total`] and [`WorkModel::closed_total`] say how
//!   many there were, so the view can say "200 of N".
//! - **Who can read a repo is a display hint** ([`WorkRow::visibility`]), read once per run;
//!   never a gate (see [`purlis_core::work::cache::Held::visibility`]).
//! - Requests (pull and merge requests) are not in the item cache, so the model has none yet:
//!   a row is an issue or a GitLab epic.
//!
//! - **Each linked chat's live state** (W15, #739): running, needs you, its request open and its
//!   CI red, from what the app already holds and nothing asked anew ([`live`]): the board's
//!   glance and its needs-you queue for the chat, and the sweeper's last reading of the folder
//!   the chat works in (the RequestCache's open request of its branch, and the CI the forge
//!   cache recorded for it), as the Repos view reads them. No poll of its own.
//! - **What the person may change of each item** (W12, #738; [`may`]): from the rights the fill's
//!   read of the repo answered ([`purlis_core::work::cache::Rights`]), so the detail pane hides a
//!   control the person has no rights for rather than greying it. Rights not yet read are no
//!   rights: nothing is offered on a guess.
//!
//! - **Grouped by one field** (W7, [`board`]): the board (by state) and the milestones view (by
//!   milestone, with its progress) are both [`board::group`] over the same items.
//!
//! A chat never reaches it: it is a window command, and the sandbox holds the cache's folder.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use purlis_core::forge::backend::Visibility;
use purlis_core::reposmodel::{Checks, NeedsRead};
use purlis_core::sweep::ListedFolder;
use purlis_core::work::cache::{Cached, Held, ItemCache, Place, Rights};
use purlis_core::work::log::Fold;
use purlis_core::work::{State, TrackerKey};

use crate::changes::ForgeKind;
use crate::planes::{PlaneId, Planes};

pub(crate) mod board;

use board::WorkGroups;

/// The most rows of each state the model answers (W6's cap): this many open, and this many
/// closed.
pub(crate) const MOST_ROWS: usize = 200;

/// **The Work model of a workspace**: its rows, in the order the view draws them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkModel {
    /// The open rows, then the closed ones, each the latest changed first: at most
    /// [`MOST_ROWS`] of each.
    pub rows: Vec<WorkRow>,
    /// How many open rows there were before the cap: more than `rows` holds when some were
    /// left out.
    pub open_total: u32,
    /// How many closed rows there were before the cap.
    pub closed_total: u32,
    /// **The repos the forge has not answered for yet** (W6), as their keys begin
    /// (`github:github.com/acme/api`): a clone of the workspace whose items the fill has never
    /// taken, or whose cache file cannot be read. Their items are not "none": the view says they
    /// have not been read, so an empty list is never mistaken for an empty tracker. Every repo,
    /// where this machine has no item cache at all.
    pub unread: Vec<String>,
    /// **The items grouped by state and by milestone** (W7): what the board and the milestones
    /// view draw, each group's counts over every item, the capped ones included.
    pub groups: WorkGroups,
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
    /// Who can read the repo, as the fill's read of it said once this run; `null` until it has
    /// read the repo. **A display hint, never a gate**: `null` and `private` are never safe to
    /// write by, and nothing decides from it what may be sent to the forge.
    pub visibility: Option<WorkVisibility>,
    pub labels: Vec<String>,
    pub milestone: Option<WorkMilestone>,
    pub assignees: Vec<String>,
    /// When the forge last changed it, RFC 3339.
    pub updated_at: String,
    /// Its page on the forge.
    pub url: String,
    /// Whether **this workspace's** link log holds it: a link of its own, or a chat's written
    /// there.
    pub linked: bool,
    /// The chats whose work link names it, through its aliases, **from every workspace's log**:
    /// a chat of another workspace working on the item is listed too.
    pub chats: Vec<WorkChat>,
    /// What the signed-in person may change of it from the detail pane (W12, [`may`]).
    pub may: WorkMay,
}

/// **What the signed-in person may change of an item** (W12, #738): each control of the detail
/// pane is drawn only where it is `true`. A display rule, from the rights the fill last read:
/// the forge still judges every write.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkMay {
    /// Its description.
    pub body: bool,
    /// Its labels.
    pub labels: bool,
    /// Its milestone.
    pub milestone: bool,
}

/// **What the person may change of a `kind` item on `forge`, with `rights` on its repo** (W12):
///
/// - **labels and milestone** take triage rights: GitHub's Triage role and above, GitLab's
///   Reporter and above (`Rights::triage`). Push rights carry them on both forges.
/// - **the description** takes GitHub's Write role (`Rights::push`): its Triage role edits no
///   one's issue but its own author's, which the cache does not know. On GitLab a Reporter edits
///   an issue's description, so triage rights carry it there.
/// - **An epic is changed by nothing here**: the seam's update is an issue's.
/// - **Rights not read yet, or not said, are none** (`None`): a control offered on a guess is
///   one a person may press and be refused.
pub(crate) fn may(rights: Option<Rights>, forge: ForgeKind, kind: WorkKind) -> WorkMay {
    let Some(rights) = rights.filter(|_| kind == WorkKind::Issue) else {
        return WorkMay::default();
    };
    let push = rights.push == Some(true);
    let triage = push || rights.triage == Some(true);
    WorkMay {
        body: match forge {
            ForgeKind::Github => push,
            ForgeKind::Gitlab => triage,
        },
        labels: triage,
        milestone: triage,
    }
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

/// Who can read a repo, in the forge's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WorkVisibility {
    /// Everyone.
    Public,
    /// Everyone signed in to the instance: GitLab's `internal`.
    Internal,
    /// Only those given access.
    Private,
}

impl From<Visibility> for WorkVisibility {
    fn from(visibility: Visibility) -> Self {
        match visibility {
            Visibility::Public => WorkVisibility::Public,
            Visibility::Internal => WorkVisibility::Internal,
            Visibility::Private => WorkVisibility::Private,
        }
    }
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
    /// The branch its folder is on, where it is on one: `null` for a detached HEAD.
    pub branch: Option<String>,
    /// Whether this app has it open: a link outlives its chat until it is unlinked.
    pub open: bool,
    /// Its session in this run, which the window shows it by (W6); `null` where it is not open.
    pub session: Option<u32>,
    /// A turn of it is in flight (W15). `false` where it is not open.
    pub running: bool,
    /// It is in the needs-you queue: an ask of it waits on the person, or a notice does.
    pub needs_you: bool,
    /// The open request of the branch its folder is on, by its number, as the RequestCache last
    /// heard it; `null` where it has none, or none is known.
    #[specta(type = Option<u32>)]
    pub request: Option<u64>,
    /// Its CI is failing ([`live`]): its open request's checks fail, or, where it has no open
    /// request, the run the forge cache last recorded failed at the commit its folder is at and
    /// names no request. A failed run of a request since closed says nothing.
    pub ci_red: bool,
}

/// **What the app knows of an open chat's work now** (W15): a [`WorkChat`]'s live state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChatLive {
    pub running: bool,
    pub needs_you: bool,
    pub request: Option<u64>,
    pub ci_red: bool,
}

/// **A chat this app has open**, as the model is handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenChat {
    /// Its session in this run.
    pub session: u32,
    pub id: String,
    pub name: String,
    pub branch: Option<String>,
    /// The folder it works in, where the app knows it: what the window's Push reads the repo
    /// of, before it hands the chat's closing (`workstart::closings`).
    pub folder: Option<PathBuf>,
    /// What the app knows of its work now ([`live`]).
    pub live: ChatLive,
}

/// **An open chat's live state**, from what the app holds of it: whether a turn of it is
/// `running` (the board's glance), whether it `needs_you` (the needs-you queue), and the
/// sweeper's last reading of its `folder`, where it works in a listed one.
///
/// - **Its request is open** where the RequestCache holds an open request of the folder's branch.
/// - **Its CI is red** where that request's checks fail, read by the Repos view's one rule
///   ([`purlis_core::reposmodel::checks_of`]): the request's own checks, or, where it carries
///   none, the CI the forge cache recorded for it at the folder's own tip. With no open request,
///   where the recorded CI failed at the folder's tip and names no request: a run of a request
///   the RequestCache does not hold open is a closed request's, and the card has no request
///   badge to set it beside. A record of a commit the branch has left says nothing.
pub(crate) fn live(running: bool, needs_you: bool, folder: Option<&NeedsRead>) -> ChatLive {
    let request = folder.and_then(|folder| folder.request.as_ref());
    let ci_red = folder.is_some_and(|folder| match request {
        Some(request) => {
            purlis_core::reposmodel::checks_of(request, folder.ci.as_ref(), folder.tip.as_deref())
                == Checks::Failing
        }
        None => folder.ci.as_ref().is_some_and(|ci| {
            Checks::of_ci(ci.state.as_deref()) == Checks::Failing
                && ci.request.is_none()
                && ci.head.is_some()
                && ci.head == folder.tip
        }),
    });
    ChatLive {
        running,
        needs_you,
        request: request.map(|request| request.number),
        ci_red,
    }
}

/// The listed folder a chat working in `cwd` is in: the one whose path `cwd` is, or is under.
fn folder_of<'a>(
    cwd: &Path,
    folders: impl Iterator<Item = &'a ListedFolder>,
) -> Option<&'a ListedFolder> {
    folders
        .filter(|listed| !listed.gone && cwd.starts_with(&listed.path))
        .max_by_key(|listed| listed.path.components().count())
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
    let mut items: Vec<(&Place, &Held, &Cached, ForgeKind)> = repos
        .iter()
        .flat_map(|(place, cached)| {
            cached
                .items()
                .iter()
                .filter_map(move |item| Some((place, cached, item, forge_of(&item.key)?)))
        })
        .collect();
    items.sort_by(|(_, _, a, _), (_, _, b, _)| drawn_before(a, b));
    let all: Vec<(&Place, &Cached)> = items
        .iter()
        .map(|(place, _, item, _)| (*place, *item))
        .collect();
    let counts: board::Counts<'_> = repos
        .iter()
        .flat_map(|(place, held)| {
            held.milestones()
                .iter()
                .map(move |m| ((place, m.title.as_str()), (m.open, m.closed)))
        })
        .collect();
    let (mut open_total, mut closed_total) = (0_u32, 0_u32);
    let mut rows = Vec::new();
    for (place, cached, item, forge) in items {
        let total = match item.state {
            State::Open => &mut open_total,
            State::Closed => &mut closed_total,
        };
        *total = total.saturating_add(1);
        if usize::try_from(*total).is_ok_and(|n| n <= MOST_ROWS) {
            let mut row = row(place, cached.visibility(), item, forge);
            row.may = may(cached.rights(), forge, row.kind);
            row.linked = held.contains(&links.resolve(&item.key));
            row.chats = links
                .chats_on(&item.key)
                .into_iter()
                .map(|id| linked_chat(id, chats))
                .collect();
            rows.push(row);
        }
    }
    WorkModel {
        open_total,
        closed_total,
        unread: repos
            .iter()
            .filter(|(_, held)| never_read(held))
            .map(|(place, _)| place.as_str().to_owned())
            .collect(),
        groups: board::groups(
            &all,
            &counts,
            &rows.iter().map(|row| row.key.as_str()).collect(),
        ),
        rows,
    }
}

/// Whether the forge has never answered for the repo `held` is of: no fill has taken a page of
/// it, and it holds no item.
fn never_read(held: &Held) -> bool {
    held.read_at().is_none() && held.items().is_empty()
}

/// The view's order: open before closed, then the latest changed first, then by repo and by
/// number (`#13` before `#100`), so ties fall the same way at every ask.
fn drawn_before(a: &Cached, b: &Cached) -> Ordering {
    (a.state == State::Closed)
        .cmp(&(b.state == State::Closed))
        .then_with(|| b.updated_at.cmp(&a.updated_at))
        .then_with(|| numbered(&a.key).cmp(&numbered(&b.key)))
}

/// `key` as its repo and its number, for an order by number; a key with no number sorts by
/// its text before those of its repo with one (`None` orders before `Some`).
fn numbered(key: &TrackerKey) -> (&str, Option<u64>, &str) {
    let text = key.as_str();
    match text.rsplit_once(['#', '&']) {
        Some((repo, number)) => match number.parse() {
            Ok(n) => (repo, Some(n), ""),
            Err(_) => (repo, None, number),
        },
        None => (text, None, ""),
    }
}

/// The forge `key`'s item is on; `None` for a key that is no forge's.
fn forge_of(key: &TrackerKey) -> Option<ForgeKind> {
    match key.tracker() {
        "github" => Some(ForgeKind::Github),
        "gitlab" => Some(ForgeKind::Gitlab),
        _ => None,
    }
}

/// The row of `item`, in `place`'s repo on `forge`, with no link laid over it yet.
fn row(place: &Place, visibility: Option<Visibility>, item: &Cached, forge: ForgeKind) -> WorkRow {
    let kind = if item.key.locator().contains('&') {
        WorkKind::Epic
    } else {
        WorkKind::Issue
    };
    WorkRow {
        key: item.key.as_str().to_owned(),
        title: item.title.clone(),
        state: match item.state {
            State::Open => WorkState::Open,
            State::Closed => WorkState::Closed,
        },
        kind,
        forge,
        repo: place.as_str().to_owned(),
        visibility: visibility.map(WorkVisibility::from),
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
        may: WorkMay::default(),
    }
}

/// Chat `id` as the model lists it: from `open` where this app has it, else as not open.
fn linked_chat(id: String, open: &[OpenChat]) -> WorkChat {
    match open.iter().find(|chat| chat.id == id) {
        Some(chat) => WorkChat {
            id,
            name: Some(chat.name.clone()),
            branch: chat.branch.clone(),
            open: true,
            session: Some(chat.session),
            running: chat.live.running,
            needs_you: chat.live.needs_you,
            request: chat.live.request,
            ci_red: chat.live.ci_red,
        },
        None => WorkChat {
            id,
            name: None,
            branch: None,
            open: false,
            session: None,
            running: false,
            needs_you: false,
            request: None,
            ci_red: false,
        },
    }
}

/// **What the model of `ws` is built from**, read from `cache` and the project at `root`: each
/// of `places` as the cache holds it, and every workspace's link log, folded. Reads only. A
/// repo whose cache file cannot be read is held as never filled, and logged: the view names it
/// unread rather than leaving it out, so its tracker is never said to list nothing.
pub(crate) fn read(
    root: &Path,
    cache: &ItemCache,
    places: &BTreeSet<Place>,
) -> (Vec<(Place, Held)>, Fold) {
    let repos = places
        .iter()
        .map(|place| match cache.read(place) {
            Ok(held) => (place.clone(), held),
            Err(why) => {
                tracing::info!("purlis: a repo's items are not in the Work view: {why}");
                (place.clone(), Held::default())
            }
        })
        .collect();
    (repos, purlis_core::work::log::fold(root))
}

/// **The repos workspace `ws` has a clone of**, as each clone's `origin` names it: three git
/// starts per clone. A clone with no forge the plane knows is left out.
pub(crate) fn places_of(root: &Path, ws: &str) -> Result<BTreeSet<Place>, String> {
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

/// The chats this app has open in the project, each with the branch its folder is on and its
/// live state ([`live`]): the board's glance and needs-you queue, and the sweeper's last reading
/// of the folder it works in. Read from what the app holds: nothing is asked of git or the forge
/// beyond the branch its folder's `HEAD` names.
pub(crate) fn open_chats(held: &crate::planes::Held) -> Vec<OpenChat> {
    let chats = held.chats();
    let board = held.board();
    let seen = held.sweeper_seen();
    chats
        .facts()
        .into_iter()
        .map(|chat| {
            let session = chat.chat;
            let cwd = chats.chat_at(session).and_then(|at| at.cwd);
            let folder = seen.as_ref().zip(cwd.as_deref()).and_then(|(seen, cwd)| {
                let listed = folder_of(
                    cwd,
                    seen.listings.values().flat_map(|listing| &listing.folders),
                )?;
                seen.needs.get(&listed.folder)
            });
            OpenChat {
                session,
                id: purlis_core::decider::listed_id(session, chat.id.as_ref()),
                name: chat.name,
                branch: cwd.as_deref().and_then(purlis_core::glrefresh::branch_on),
                folder: cwd.clone(),
                live: live(
                    board.glance(session).state == purlis_core::state::State::Running,
                    board.now(session).needs_you,
                    folder,
                ),
            }
        })
        .collect()
}

/// **The Work model of `workspace`** in the project at `root`, from the item cache `cache`
/// (none where this machine has no data folder) with the `chats` this app has open: what
/// [`work_model`] answers, off the window's thread. It starts git three times per clone of the
/// workspace, for the repo its `origin` names; nothing is written.
pub(crate) fn answer(
    root: &Path,
    workspace: &str,
    cache: Option<&ItemCache>,
    chats: &[OpenChat],
) -> Result<WorkModel, String> {
    purlis_core::workspaces::Plane::open(root)
        .workspace(workspace)
        .map_err(|why| why.to_string())?;
    let places = places_of(root, workspace)?;
    let Some(cache) = cache else {
        return Ok(WorkModel {
            rows: Vec::new(),
            open_total: 0,
            closed_total: 0,
            unread: places
                .iter()
                .map(|place| place.as_str().to_owned())
                .collect(),
            groups: board::groups(&[], &board::Counts::new(), &BTreeSet::new()),
        });
    };
    let (repos, links) = read(root, cache, &places);
    Ok(model(workspace, &repos, &links, chats))
}

/// **The Work model of `workspace`** (W5): its repos' cached items with the chats linked to
/// each, at most 200 open rows and 200 closed ones, open ones first; `open_total` and
/// `closed_total` say how many there were. Nothing is written.
#[tauri::command]
#[specta::specta]
pub async fn work_model(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
) -> Result<WorkModel, String> {
    let held = planes.held(&plane)?;
    crate::answer("work_model", "reading the workspace's work", move || {
        let cache = purlis_core::work::cache::root(&purlis_core::sandbox::Machine::this())
            .map(ItemCache::at);
        answer(held.root(), &workspace, cache.as_ref(), &open_chats(&held))
    })
    .await
}

#[cfg(test)]
mod tests;
