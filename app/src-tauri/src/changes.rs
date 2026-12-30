// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A cross-repo change's Push and Land, as the changes view's buttons run them (#474, ADR 0060).
//!
//! **No second implementation.** Each button is two commands, and both call the core the
//! `charter change push` and `charter change land` verbs call:
//!
//! - the **question** ([`change_push_question`], [`change_land_question`]) reads what would
//!   happen and does none of it: `change::push::destinations` names each repo, branch and
//!   destination; `change::land::verify` runs every gate of a landing and names the request, the
//!   head its checks passed at, and whether it merges now or goes into the forge's queue;
//! - the **act** ([`change_push`], [`change_land`]) hands back exactly what the operator was
//!   shown, and the core refuses, before anything is pushed or merged, when that is no longer
//!   what would happen (`push_confirmed`, `land_verified`). Every gate, the head pinning and
//!   the pending landing are the core's, and so is every refusal's wording.
//!
//! **Landing is attended only, and this is the attended path.** These commands are reached
//! only through the window's IPC (ADR 0052), which only the window's own script can call. No
//! hook, chat or extension reaches them: a chat's way to land is the `charter` binary, which
//! `floorguard::PUBLISH_FORGE` refuses unattended, and nothing in the palette's catalogue or an
//! extension's actions names these commands.
//!
//! **Off the main thread, one at a time.** Each runs on a blocking thread (GL-1's
//! `spawn_blocking`), and an act of a change is refused while another act of the same change
//! is running ([`Busy`]), so a second click cannot start a second push or landing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::change::land::{self, How, Through, Verified};
use purlis_core::change::push::{self, Closing, Destination};
use purlis_core::forge::pr::Repo;
use purlis_core::forge::{ForgeBackend, Kind};
use purlis_core::pressing::{On, waits, watched};
use purlis_core::repocmd::Say;
use tauri::ipc::Channel;

use crate::planes::{PlaneId, Planes};

/// Which changes have a push or a landing running, by plane, workspace and change.
#[derive(Default)]
pub(crate) struct Busy(Arc<Mutex<BTreeSet<(PathBuf, String, String)>>>);

/// A running push or landing; the change is free again when it is dropped.
pub(crate) struct Running {
    of: Arc<Mutex<BTreeSet<(PathBuf, String, String)>>>,
    key: (PathBuf, String, String),
}

impl Drop for Running {
    fn drop(&mut self) {
        self.of
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

impl Busy {
    /// The change `slug` of `ws`, claimed for one act, or why not.
    pub(crate) fn claim(&self, root: &Path, ws: &str, slug: &str) -> Result<Running, String> {
        let key = (root.to_path_buf(), ws.to_owned(), slug.to_owned());
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !running.insert(key.clone()) {
            return Err(format!(
                "purlis is already pushing or landing {slug} in {ws}. Wait for it to finish."
            ));
        }
        Ok(Running {
            of: Arc::clone(&self.0),
            key,
        })
    }
}

/// Where a change's forges and remotes are reached: the real ones, or a test's.
pub(crate) struct Reach<'a> {
    pub backend_of: &'a dyn Fn(&Repo) -> Box<dyn ForgeBackend>,
    /// The URL git is handed for each destination printed (`push::push_with`'s route).
    pub route: &'a dyn Fn(&str) -> String,
    /// The device the landing log is filed under ([`purlis_core::machine::log_name`]).
    pub device: &'a str,
}

/// One member's destination, as the question names it and the yes hands it back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct PushDestination {
    pub repo: String,
    pub branch: String,
    /// The commit the branch is at in its clone: what the push sends.
    pub head: String,
    /// Its first twelve characters, as the core's lines show a commit.
    pub head_short: String,
    /// The HTTPS URL the branch is pushed to.
    pub to: String,
    /// The branch a request opened for it goes into, when charter can tell.
    pub base: Option<String>,
    pub forge: ForgeKind,
    /// What its forge calls a request: `pull request` or `merge request`.
    pub request: String,
    /// The line its request's block will say to close the issue a chat on this branch was
    /// started on (`Closes #12`, W15), named before the person confirms; `null` for none.
    pub closes: Option<String>,
}

impl From<Destination> for PushDestination {
    fn from(d: Destination) -> Self {
        Self {
            closes: None,
            head_short: push::short(&d.head),
            repo: d.repo,
            branch: d.branch,
            head: d.head,
            to: d.to,
            base: d.base,
            forge: d.kind.into(),
            request: d.kind.request_noun().to_owned(),
        }
    }
}

impl From<PushDestination> for Destination {
    /// What the operator confirmed, as the core compares it: whole, so a destination edited on
    /// its way back is a refusal, never a different push.
    fn from(d: PushDestination) -> Self {
        Self {
            kind: d.forge.into(),
            repo: d.repo,
            branch: d.branch,
            head: d.head,
            to: d.to,
            base: d.base,
        }
    }
}

/// What a Push would do, before it does any of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct PushQuestion {
    pub destinations: Vec<PushDestination>,
    /// Each member that would not be pushed, in the core's words.
    pub not_pushed: Vec<String>,
}

/// A forge, as the window is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ForgeKind {
    Github,
    Gitlab,
}

impl From<Kind> for ForgeKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::GitHub => Self::Github,
            Kind::GitLab => Self::Gitlab,
        }
    }
}

impl From<ForgeKind> for Kind {
    fn from(kind: ForgeKind) -> Self {
        match kind {
            ForgeKind::Github => Kind::GitHub,
            ForgeKind::Gitlab => Kind::GitLab,
        }
    }
}

/// How a verified landing goes (`land::Through`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LandThrough {
    /// Charter merges it now.
    Merge,
    /// Into the forge's merge queue or merge train.
    Queue,
    /// It has merged at a head charter started landing, and is only recorded.
    Record,
}

impl From<Through> for LandThrough {
    fn from(through: Through) -> Self {
        match through {
            Through::Merge => Self::Merge,
            Through::Queue => Self::Queue,
            Through::Record => Self::Record,
        }
    }
}

impl From<LandThrough> for Through {
    fn from(through: LandThrough) -> Self {
        match through {
            LandThrough::Merge => Through::Merge,
            LandThrough::Queue => Through::Queue,
            LandThrough::Record => Through::Record,
        }
    }
}

/// What a Land would do, before it does any of it: the request, the head its checks passed at,
/// and how it lands. Handed back whole by the yes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct LandQuestion {
    pub repo: String,
    pub number: u32,
    pub url: String,
    /// The full head commit.
    pub head: String,
    /// Its first twelve characters, as the core's lines show a commit.
    pub head_short: String,
    pub through: LandThrough,
    pub forge: ForgeKind,
    /// What the forge calls a request: `pull request` or `merge request`.
    pub request: String,
    /// `#` or `!`.
    pub sigil: String,
    /// What the forge calls its queue: `merge queue` or `merge train`.
    pub queue: String,
    /// How it lands, in the core's sentence (`Verified::how`).
    pub how: String,
    /// Whether squashing is charter's to ask for here (`Verified::squash_is_charters`): never
    /// offered where it would do nothing.
    pub squash: bool,
    /// What the gates said on the way, such as the checks that passed, in the core's words.
    pub said: Vec<String>,
}

impl LandQuestion {
    fn of(v: Verified, said: Vec<String>) -> Result<Self, String> {
        Ok(Self {
            number: u32::try_from(v.number)
                .map_err(|_| format!("request {} is not a number purlis can show", v.number))?,
            head_short: v.head_short(),
            how: v.how(),
            squash: v.squash_is_charters(),
            through: v.through.into(),
            forge: v.kind.into(),
            request: v.kind.request_noun().to_owned(),
            sigil: v.kind.change_sigil().to_owned(),
            queue: v.kind.queue_noun().to_owned(),
            repo: v.repo,
            url: v.url,
            head: v.head,
            said,
        })
    }

    /// The landing the operator confirmed, as the core compares it. Anything the window could
    /// have changed is compared whole by `land_verified`, so a question edited on its way back
    /// is a refusal, never a different landing.
    fn verified(&self) -> Verified {
        Verified {
            repo: self.repo.clone(),
            number: u64::from(self.number),
            url: self.url.clone(),
            head: self.head.clone(),
            through: self.through.into(),
            kind: self.forge.into(),
        }
    }
}

/// Where one change's member list is in a changes view, sent with its blocks
/// (`change::view::ChangeAt`): what Push and Land act on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct ChangeList {
    /// The index of its member list among the view's blocks.
    pub at: u32,
    pub change: String,
    pub members: Vec<ChangeMember>,
}

/// One member row of a [`ChangeList`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct ChangeMember {
    /// The row's key.
    pub key: String,
    pub repo: String,
}

impl From<purlis_core::change::view::ChangeAt> for ChangeList {
    fn from(c: purlis_core::change::view::ChangeAt) -> Self {
        Self {
            at: u32::try_from(c.at).unwrap_or(u32::MAX),
            change: c.change,
            members: c
                .members
                .into_iter()
                .map(|m| ChangeMember {
                    key: m.key,
                    repo: m.repo,
                })
                .collect(),
        }
    }
}

/// The lines a question said that were not refusals, and the refusals, apart.
fn parted(said: Vec<Say>) -> (Vec<String>, Vec<String>) {
    let mut fine = Vec::new();
    let mut refused = Vec::new();
    for line in said {
        match line {
            Say::Fail(text) | Say::Plain(text) => refused.push(text.to_string()),
            other => fine.push(other.to_string()),
        }
    }
    (fine, refused)
}

/// A workspace name the core would read, or the refusal.
fn workspace_ok(ws: &str) -> Result<(), String> {
    if purlis_core::contain::workspace_name_ok(ws) {
        Ok(())
    } else {
        Err(format!("{ws:?} is not a workspace name purlis would read"))
    }
}

/// [`change_push_question`], without a runtime: each destination names the line of the
/// `closing` its repo and branch would write (W15), as [`push_in`] hands them to the push.
pub(crate) fn push_question_in(
    root: &Path,
    ws: &str,
    slug: &str,
    closing: &[Closing],
    reach: &Reach,
) -> Result<PushQuestion, String> {
    workspace_ok(ws)?;
    let mut said = Vec::new();
    let found = push::destinations_with(root, ws, slug, reach.route, &mut |l| said.push(l));
    match found {
        Ok(found) => Ok(PushQuestion {
            destinations: found
                .into_iter()
                .map(|d| {
                    let closes = closes(root, ws, &d, closing);
                    PushDestination {
                        closes,
                        ..PushDestination::from(d)
                    }
                })
                .collect(),
            not_pushed: parted(said).1,
        }),
        Err(code) => Err(refusal(code, said)),
    }
}

/// The line of the closing in `closing` that destination `d` of workspace `ws` would write:
/// matched as the push matches it ([`Closing::of`]), by the forge repo the member's clone's
/// `origin` names and the branch pushed.
fn closes(root: &Path, ws: &str, d: &Destination, closing: &[Closing]) -> Option<String> {
    if closing.is_empty() {
        return None;
    }
    let repo = purlis_core::finished::repo_of(root, ws, &d.repo).ok()?;
    closing
        .iter()
        .find(|c| c.of(&repo, &d.branch))
        .map(|c| c.line.clone())
}

/// **The closings the window's Push hands**, for the chats `held` has open (W15,
/// `workstart::closings`): the question names them, and the push writes them.
fn closings_of(
    root: &Path,
    ws: &str,
    slug: &str,
    held: &crate::planes::Held,
    reach: &Reach,
) -> Vec<Closing> {
    closings_for(
        root,
        ws,
        slug,
        &purlis_core::work::log::fold(root),
        crate::workmodel::open_chats(held),
        reach,
    )
}

/// [`closings_of`], of `chats` and the work link log's `links`. **Only of the chats on a branch
/// `slug` pushes** (#10977): each other one would start a git to hand a closing no request takes.
/// A change that cannot be read hands none, and the push says why it is refused.
fn closings_for(
    root: &Path,
    ws: &str,
    slug: &str,
    links: &purlis_core::work::log::Fold,
    mut chats: Vec<crate::workmodel::OpenChat>,
    reach: &Reach,
) -> Vec<Closing> {
    let Ok(change) = purlis_core::change::store::read(root, ws, slug) else {
        return Vec::new();
    };
    chats.retain(|chat| {
        change
            .members
            .iter()
            .any(|member| chat.branch.as_deref() == Some(member.branch.as_str()))
    });
    waits(On::Git, "reading what it closes", || {
        crate::workstart::closings(root, links, &chats, reach.backend_of)
    })
}

/// A refused question's words: the core's, as `workspaces::ran` hands any refusal back.
fn refusal(code: u8, said: Vec<Say>) -> String {
    crate::workspaces::ran(code.max(1), said)
        .err()
        .unwrap_or_default()
}

/// [`change_push`], without a runtime: each member whose repo and branch a `closing` names gets
/// its line in its request's block (W14, W15).
pub(crate) fn push_in(
    root: &Path,
    ws: &str,
    slug: &str,
    confirmed: Vec<PushDestination>,
    closing: &[Closing],
    reach: &Reach,
) -> Result<Vec<String>, String> {
    workspace_ok(ws)?;
    let confirmed: Vec<Destination> = confirmed.into_iter().map(Destination::from).collect();
    let mut said = Vec::new();
    let code = crate::forgeaccounts::window_git(|| {
        push::push_confirmed_closing_with(
            root,
            ws,
            slug,
            &confirmed,
            closing,
            reach.backend_of,
            reach.route,
            &mut |l| said.push(l),
        )
    });
    crate::workspaces::ran(code, said)
}

/// **Each branch a Push sent is asked about again** (W16, #739): its answer in the project's
/// RequestCache is dropped, as a list change naming it drops it, so the next fresh read asks
/// the forge for its request. Without this, a branch read before its first push kept "no
/// request" for up to a day ([`purlis_core::finished::NEGATIVE_LASTS`]), and the Work view's
/// card showed no open request after the Push had opened one. Dropped whatever the push
/// answered: a push that failed part way may still have opened a request, and an answer asked
/// again costs one read.
///
/// **An open request is kept** (#9505): a push leaves it open, and only its head moves, which
/// the merge watch's mergeability round reads (#9071). Dropped, every cache-only run until the
/// next fresh one would read the branch as not asked, and the card's badge and the request's
/// mergeability would lapse.
pub(crate) fn asked_again(
    requests: &purlis_core::finished::RequestCache,
    ws: &str,
    pushed: &[PushDestination],
) {
    for destination in pushed {
        if let Some(key) = requests.key_of(ws, &destination.repo, &destination.branch) {
            if matches!(
                requests.answer(&key),
                Some(purlis_core::finished::Request::Open { .. })
            ) {
                continue;
            }
            requests.forget(&key);
        }
    }
}

/// **What a Push leaves for the sweeper** (#9505): each pushed branch asked about again
/// ([`asked_again`]), then one fresh read handed (`hand`, the project's sweeper) of the folders
/// on those branches, as `folders_on` names them by repo and branch, the way the merge watch
/// hands a list change's folders on. So the request a first push opened shows at once, not at
/// the next fresh timer (up to [`purlis_core::sweep::Limits::timer`], and only while a window is
/// shown). The read is the person's, a [`purlis_core::sweep::Trigger::You`], and asks the forge
/// only of those folders; a push whose branches no folder is on hands none, never a read of the
/// whole workspace. A read already out when the push dropped an answer keeps nothing it read
/// ([`purlis_core::finished::RequestCache::keep_asked_at`]).
pub(crate) fn read_after_push(
    requests: &purlis_core::finished::RequestCache,
    ws: &str,
    pushed: &[PushDestination],
    folders_on: impl Fn(&str, &str) -> Vec<purlis_core::sweep::Folder>,
    hand: impl FnOnce(purlis_core::sweep::Trigger, purlis_core::sweep::Scope),
) {
    asked_again(requests, ws, pushed);
    let mut folders: Vec<purlis_core::sweep::Folder> = Vec::new();
    for destination in pushed {
        for folder in folders_on(&destination.repo, &destination.branch) {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    if !folders.is_empty() {
        hand(
            purlis_core::sweep::Trigger::You,
            purlis_core::sweep::Scope::Folders(folders),
        );
    }
}

/// [`change_land_question`], without a runtime.
pub(crate) fn land_question_in(
    root: &Path,
    ws: &str,
    slug: &str,
    repo: &str,
    reach: &Reach,
) -> Result<LandQuestion, String> {
    workspace_ok(ws)?;
    let mut said = Vec::new();
    let found = land::verify_with(
        root,
        ws,
        slug,
        repo,
        reach.backend_of,
        reach.device,
        jiff::Timestamp::now(),
        &mut |l| said.push(l),
    );
    match found {
        Ok(v) => LandQuestion::of(v, parted(said).0),
        Err(code) => Err(refusal(code, said)),
    }
}

/// [`change_land`], without a runtime.
pub(crate) fn land_in(
    root: &Path,
    ws: &str,
    slug: &str,
    confirmed: &LandQuestion,
    squash: bool,
    reach: &Reach,
) -> Result<Vec<String>, String> {
    workspace_ok(ws)?;
    // Squash is asked for only where it is charter's to ask: the question offered it nowhere
    // else, and a box the window could not have shown changes nothing.
    let how = if squash && confirmed.squash {
        How::Squash
    } else {
        How::Merge
    };
    let confirmed = confirmed.verified();
    let mut said = Vec::new();
    let code = land::land_verified_with(
        root,
        ws,
        slug,
        &confirmed,
        how,
        reach.backend_of,
        reach.device,
        jiff::Timestamp::now(),
        &mut |l| said.push(l),
    );
    crate::workspaces::ran(code, said)
}

/// The real forges and remotes, logged under this device's id from the store at `config`
/// (FD-25).
fn real<T>(config: Option<&Path>, then: impl FnOnce(&Reach) -> T) -> T {
    let device = purlis_core::machine::log_name(config, &purlis_core::dispatch::host());
    then(&Reach {
        backend_of: &|repo: &Repo| {
            // A scenario run's served forge answers the push's request too (#9501).
            #[cfg(feature = "e2e")]
            if let Some(served) = crate::e2eforge::served_backend(repo) {
                return served;
            }
            repo.backend()
        },
        route: &|https: &str| {
            // A scenario run's served forge takes the push (#9501); every other build pushes
            // to the URL as printed.
            #[cfg(feature = "e2e")]
            if let Some(served) = crate::e2eforge::push_route(https) {
                return served;
            }
            https.to_owned()
        },
        device: &device,
    })
}

/// What Push would do to `change`: each member's repo, branch and destination, the line its
/// request will say to close the issue a chat on its branch was started on (W15), and each member
/// that would not be pushed. Pushes nothing.
///
/// On a blocking thread: it asks git in every member's clone.
#[tauri::command]
#[specta::specta]
pub(crate) async fn change_push_question(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    change: String,
) -> Result<PushQuestion, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    let by_phase = crate::ByPhase::of("changePushQuestion", &held);
    crate::answer(
        "change_push_question",
        "reading where the push goes",
        move || {
            by_phase.time(|| {
                real(config.as_deref(), |reach| {
                    let closing = closings_of(&root, &workspace, &change, &held, reach);
                    push_question_in(&root, &workspace, &change, &closing, reach)
                })
            })
        },
    )
    .await
}

/// What a running press waits for now (#10977), as the window says it: "Waiting for git…".
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct PressWaits {
    /// `git`, or the forge by its name.
    pub on: String,
}

/// Tells `waiting`'s window what each step of a press waits for. A window that has gone has
/// nobody to tell; the press goes on.
fn telling(waiting: Channel<PressWaits>) -> impl Fn(On) + 'static {
    move |on| {
        let _ = waiting.send(PressWaits {
            on: on.name().to_owned(),
        });
    }
}

/// Push `change` as the operator confirmed it: `charter change push`, refused when what it would
/// push is no longer `confirmed`.
///
/// **A chat started on an issue closes it** (W14, W15): each open chat the work link log links
/// to an issue hands its closing for the branch its folder is on (`workstart::closings`), so the
/// request from that branch says `Closes #12` in its block, once.
///
/// On a blocking thread: it pushes, and opens or updates each member's request. `waiting` is told
/// what each step waits for (#10977): on a busy machine or a slow network one can take minutes.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[specta::specta]
pub(crate) async fn change_push(
    planes: tauri::State<'_, Planes>,
    busy: tauri::State<'_, Busy>,
    watches: tauri::State<'_, Arc<crate::mergewatch::MergeWatches>>,
    plane: PlaneId,
    workspace: String,
    change: String,
    confirmed: Vec<PushDestination>,
    waiting: Channel<PressWaits>,
) -> Result<Vec<String>, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    let running = busy.claim(&root, &workspace, &change)?;
    let requests = watches.cache(&root);
    let watches = Arc::clone(&watches);
    let by_phase = crate::ByPhase::of("changePush", &held);
    crate::answer("change_push", "the push", move || {
        let _running = running;
        let pushed = confirmed.clone();
        let answer = by_phase.time(|| {
            watched(telling(waiting), || {
                real(config.as_deref(), |reach| {
                    let closing = closings_of(&root, &workspace, &change, &held, reach);
                    push_in(&root, &workspace, &change, confirmed, &closing, reach)
                })
            })
        });
        read_after_push(
            &requests,
            &workspace,
            &pushed,
            |repo, branch| watches.folders_on(&root, &workspace, repo, branch),
            |trigger, scope| {
                held.hand_to_sweeper(trigger, scope);
            },
        );
        answer
    })
    .await
}

/// What Land would do to `repo` of `change`: every gate taken, and the request, the head its
/// checks passed at and how it lands named, or the gate's refusal. Merges nothing.
///
/// On a blocking thread: it asks the forge.
#[tauri::command]
#[specta::specta]
pub(crate) async fn change_land_question(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    change: String,
    repo: String,
) -> Result<LandQuestion, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    let by_phase = crate::ByPhase::of("changeLandQuestion", &held);
    crate::answer("change_land_question", "checking the landing", move || {
        by_phase.time(|| {
            real(config.as_deref(), |reach| {
                land_question_in(&root, &workspace, &change, &repo, reach)
            })
        })
    })
    .await
}

/// Land the landing the operator confirmed: `charter change land`, refused when the request, its
/// head or how it lands is no longer `confirmed`.
///
/// On a blocking thread: it asks the forge to merge. `waiting` is told what each step waits for
/// (#11020), as [`change_push`]'s is.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[specta::specta]
pub(crate) async fn change_land(
    planes: tauri::State<'_, Planes>,
    busy: tauri::State<'_, Busy>,
    plane: PlaneId,
    workspace: String,
    change: String,
    confirmed: LandQuestion,
    squash: bool,
    waiting: Channel<PressWaits>,
) -> Result<Vec<String>, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let config = planes.config().map(Path::to_path_buf);
    let running = busy.claim(&root, &workspace, &change)?;
    let by_phase = crate::ByPhase::of("changeLand", &held);
    crate::answer("change_land", "the landing", move || {
        let _running = running;
        by_phase.time(|| {
            watched(telling(waiting), || {
                real(config.as_deref(), |reach| {
                    land_in(&root, &workspace, &change, &confirmed, squash, reach)
                })
            })
        })
    })
    .await
}

#[cfg(test)]
mod tests;
