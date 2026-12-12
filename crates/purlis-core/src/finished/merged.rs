// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A tip inside a merged request's head** (#5439): a branch whose commits are neither on its
//! base nor carried there, because its request got more commits after this tip before it
//! merged, still lost nothing. Its commits are part of what merged.
//!
//! A request that closed without merging holds them too where its head is on a branch of
//! origin (#4500): a request superseded by another branch's leaves its own on origin.
//!
//! Asked of the forge, never assumed: the forge says the newest request whose head is the
//! branch merged or closed, and the tip is an ancestor of that request's head
//! (`git merge-base --is-ancestor <tip> <head>`). Where the clone does not have the head, it is
//! fetched by the request's own ref (`refs/pull/<n>/head` on GitHub,
//! `refs/merge-requests/<n>/head` on GitLab). Offline, or with no forge, nothing can be told
//! and the folder is not finished.

use std::path::Path;

use crate::forge::Caller;
use crate::forge::pr::{Repo, State};
use crate::worktree::{self, git, name};

/// What the forge says of the newest request whose head is a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// It merged: its number, the commit its head was at, and the ref the forge keeps that
    /// head under.
    Merged {
        number: u64,
        head: String,
        head_ref: String,
        /// The branch it merged into, as the forge names it; `None` where it did not.
        base: Option<String>,
    },
    /// It closed without merging: its number, the commit its head was at, and the ref the
    /// forge keeps that head under.
    Closed {
        number: u64,
        head: String,
        head_ref: String,
    },
    /// It is open, and this is its number (R-269), with how it merges and its checks as the
    /// answer said them (M2, R-287): `by_head` reads no checks, so they say nothing, and the
    /// folder's recorded CI stands for them (D28.35). On GitHub, whose list does not say how a
    /// request merges, the merge watch's round reads it for every open request and keeps it
    /// here ([`RequestCache::merging`], #8855).
    Open {
        number: u64,
        mergeable: crate::forge::pr::Mergeable,
        checks: crate::reposmodel::Checks,
        /// The commit its head is at, as the forge last named it, a whole commit id: the
        /// folder's recorded CI stands for its checks only where this is the folder's tip too.
        head: Option<String>,
    },
    /// No request has the branch as its head.
    None,
    /// The forge could not be asked, and why: offline, or no forge for the clone.
    Unasked(Unasked),
}

/// **Why the forge was not asked of a branch** (F2.1, D28.31): each cause the window words
/// apart, every one carrying the clause prune prints, which `Display` gives.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum Unasked {
    /// No forge was asked yet: a sweep that asks none, or a cache that holds no answer.
    NotAskedYet(String),
    /// purlis could not reach the forge.
    Offline(String),
    /// The clone's origin is on no forge purlis knows.
    NoForge(String),
    /// Anything else, in its own words.
    Other(String),
}

impl std::fmt::Display for Unasked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAskedYet(said)
            | Self::Offline(said)
            | Self::NoForge(said)
            | Self::Other(said) => f.write_str(said),
        }
    }
}

impl Request {
    /// **An open request by its number alone**: how it merges unknown and its checks unsaid,
    /// as a caller or a test that has only the number builds it (D28.32).
    pub fn open(number: u64) -> Self {
        Request::Open {
            number,
            mergeable: crate::forge::pr::Mergeable::Unknown,
            checks: crate::reposmodel::Checks::None,
            head: None,
        }
    }
}

impl From<String> for Unasked {
    fn from(said: String) -> Self {
        Self::Other(said)
    }
}

impl From<&str> for Unasked {
    fn from(said: &str) -> Self {
        Self::Other(said.to_owned())
    }
}

/// What [`Forge::none`] says.
pub const NO_FORGE_WAS_ASKED: &str = "no forge was asked";

/// How the forge is asked of a repo's branch: [`Forge::of_the_plane`]'s answer for a real
/// plane, or a test's own. Each folder of a prune is read on a thread of its own, so it is
/// shared between them.
#[derive(Clone, Copy)]
pub struct Forge<'a>(&'a (dyn Fn(&str, &str) -> Request + Sync));

impl std::fmt::Debug for Forge<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Forge")
    }
}

impl<'a> Forge<'a> {
    /// The forge `ask` answers, given a repo of the workspace and a branch of it.
    pub fn asking(ask: &'a (dyn Fn(&str, &str) -> Request + Sync)) -> Self {
        Self(ask)
    }

    /// No forge: every ask is [`Request::Unasked`], so no branch is read inside a merged
    /// request. For a reading that has no forge to ask, a test's above all.
    pub fn none() -> Forge<'static> {
        static NONE: fn(&str, &str) -> Request =
            |_, _| Request::Unasked(Unasked::NotAskedYet(NO_FORGE_WAS_ASKED.to_owned()));
        Forge(&NONE)
    }

    pub(crate) fn ask(&self, repo: &str, branch: &str) -> Request {
        (self.0)(repo, branch)
    }
}

/// How the forge is asked of a branch of any workspace's repo, given the workspace, the repo
/// and the branch: for a reading that spans the workspaces of a project, as the taking away of
/// ended tasks' folders does ([`crate::dispatchplace::tidy_all`]).
#[derive(Clone, Copy)]
pub struct Forges<'a>(Asks<'a>);

/// Where a [`Forges`] takes its answers from.
#[derive(Clone, Copy)]
enum Asks<'a> {
    /// The forge, as this answers it.
    Forge(&'a (dyn Fn(&str, &str, &str) -> Request + Sync)),
    /// Only the RequestCache: no forge is asked.
    Cache(&'a RequestCache),
    /// The RequestCache, and the forge on a miss, whose answer it keeps.
    Cached(
        &'a (dyn Fn(&str, &str, &str) -> Request + Sync),
        &'a RequestCache,
    ),
}

/// How long a negative answer ([`Request::Open`] or [`Request::None`]) is kept at most (R-222,
/// design §4.3, C22): a day, and never past a list change naming its branch.
pub const NEGATIVE_LASTS: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// **Which answer the RequestCache holds** (design §4.3, C22): a forge, by kind and host, a
/// repo's path on it, and a branch, the head ref of its newest request.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CacheKey {
    pub kind: crate::forge::Kind,
    /// The forge's host, lowercased.
    pub host: String,
    pub path: String,
    pub head_ref: String,
}

impl CacheKey {
    pub fn new(kind: crate::forge::Kind, host: &str, path: &str, head_ref: &str) -> Self {
        Self {
            kind,
            host: host.to_ascii_lowercase(),
            path: path.to_owned(),
            head_ref: head_ref.to_owned(),
        }
    }
}

/// **The forge answers a sweep keeps** (R-222, design §4.3, C22): `by_head` answers with when
/// each was read, in memory only, keyed by [`CacheKey`]. A cache-only sweep answers from it alone
/// ([`Forges::cache_only`]), and a fresh one asks the forge on a miss and keeps what it heard
/// ([`Forges::cached`]).
///
/// - **A negative answer** (`Open` or `None`) lasts [`NEGATIVE_LASTS`] at most, and never past
///   [`RequestCache::forget`], which a list change naming the branch calls. After that the branch
///   has no answer, so it reads [`Request::Unasked`] and its folder is kept.
/// - **A positive answer** (`Merged` or `Closed`) lasts until a list change names the branch
///   again. A stale one is harmless: `holding`'s ancestry check reads the local tip.
/// - **`Unasked` is never kept**: it is no answer.
///
/// A sweep asks by workspace and repo; which forge and path each clone is is told to the cache
/// by whoever watches its merges ([`RequestCache::bind`]), so a sweep reads no git to find it. A
/// clone never bound has no answer.
pub struct RequestCache {
    time: std::sync::Arc<dyn crate::forge::budget::Time>,
    kept: std::sync::Mutex<Kept>,
}

#[derive(Debug, Default)]
struct Kept {
    /// Each answer and the wall time it was read, in milliseconds.
    answers: std::collections::BTreeMap<CacheKey, (Request, u64)>,
    /// Each bound clone, by workspace and repo: its forge's kind and host, and its path there.
    clones: std::collections::BTreeMap<(String, String), (crate::forge::Kind, String, String)>,
    /// How many answers have been dropped ([`RequestCache::forget`]): the count a read is
    /// asked at ([`RequestCache::asking`]).
    forgets: u64,
    /// Each key's last drop, as the count of drops then: an answer asked before it is not kept
    /// ([`RequestCache::keep_asked_at`], #9505).
    forgotten: std::collections::BTreeMap<CacheKey, u64>,
}

impl std::fmt::Debug for RequestCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestCache")
            .field("kept", &*self.held())
            .finish_non_exhaustive()
    }
}

impl Default for RequestCache {
    fn default() -> Self {
        Self::empty()
    }
}

impl RequestCache {
    /// A cache with no answer in it, telling the time by `time`.
    pub fn new(time: std::sync::Arc<dyn crate::forge::budget::Time>) -> Self {
        Self {
            time,
            kept: std::sync::Mutex::new(Kept::default()),
        }
    }

    /// A cache with no answer in it, on the system's clock.
    pub fn empty() -> Self {
        Self::new(std::sync::Arc::new(crate::forge::budget::SystemClock::new()))
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Clone `repo` of `ws` is the repo at `path` on `kind`'s forge at `host`.
    pub fn bind(&self, ws: &str, repo: &str, kind: crate::forge::Kind, host: &str, path: &str) {
        self.held().clones.insert(
            (ws.to_owned(), repo.to_owned()),
            (kind, host.to_ascii_lowercase(), path.to_owned()),
        );
    }

    /// Clone `repo` of `ws` is no longer known: its branches have no answer.
    pub fn unbind(&self, ws: &str, repo: &str) {
        self.held().clones.remove(&(ws.to_owned(), repo.to_owned()));
    }

    /// The key of `branch` of clone `repo` of `ws`, where the clone is bound.
    pub fn key_of(&self, ws: &str, repo: &str, branch: &str) -> Option<CacheKey> {
        let held = self.held();
        let (kind, host, path) = held.clones.get(&(ws.to_owned(), repo.to_owned()))?;
        Some(CacheKey::new(*kind, host, path, branch))
    }

    /// Keep `answer` for `key`, read now. [`Request::Unasked`] is no answer and is not kept.
    pub fn keep(&self, key: CacheKey, answer: Request) {
        if matches!(answer, Request::Unasked(_)) {
            return;
        }
        let now = self.time.wall();
        self.held().answers.insert(key, (answer, now));
    }

    /// **A list change named `key`'s branch** (C3.1): its answer, whatever it was, is dropped.
    pub fn forget(&self, key: &CacheKey) {
        let mut held = self.held();
        held.forgets = held.forgets.saturating_add(1);
        let at = held.forgets;
        held.forgotten.insert(key.clone(), at);
        held.answers.remove(key);
    }

    /// **Where a read of the forge starts** (#9505): handed back to
    /// [`RequestCache::keep_asked_at`] with its answer, so a read that was out while its branch's
    /// answer was dropped (a push, a list change naming it) does not keep what it read before.
    pub fn asking(&self) -> u64 {
        self.held().forgets
    }

    /// [`RequestCache::keep`], unless `key`'s answer was dropped since the read started at
    /// `asked` ([`RequestCache::asking`]): that read may say what was so before the drop.
    pub fn keep_asked_at(&self, key: CacheKey, asked: u64, answer: Request) {
        if matches!(answer, Request::Unasked(_)) {
            return;
        }
        let now = self.time.wall();
        let mut held = self.held();
        if held.forgotten.get(&key).is_some_and(|at| *at > asked) {
            return;
        }
        held.answers.insert(key, (answer, now));
    }

    /// The answer kept for `key`, if one is and it still holds.
    pub fn answer(&self, key: &CacheKey) -> Option<Request> {
        let now = self.time.wall();
        let mut held = self.held();
        let (answer, read_at) = held.answers.get(key)?;
        let negative = matches!(answer, Request::Open { .. } | Request::None);
        if negative && !holds(now, *read_at) {
            held.answers.remove(key);
            return None;
        }
        Some(answer.clone())
    }

    /// The answer kept for `branch` of `repo` in `ws`, if one is.
    fn answered(&self, ws: &str, repo: &str, branch: &str) -> Option<Request> {
        self.answer(&self.key_of(ws, repo, branch)?)
    }

    /// **The open requests kept for clone `repo` of `ws`'s repo** (#8855): each one's number and
    /// how it merges, as last said, for every [`Request::Open`] answer that still holds. None
    /// where the clone is not bound.
    pub fn opens(&self, ws: &str, repo: &str) -> Vec<(u64, crate::forge::pr::Mergeable)> {
        let now = self.time.wall();
        let held = self.held();
        let Some(bound) = held.clones.get(&(ws.to_owned(), repo.to_owned())) else {
            return Vec::new();
        };
        held.answers
            .iter()
            .filter(|(key, (_, read_at))| same_repo(key, bound) && holds(now, *read_at))
            .filter_map(|(_, (answer, _))| match answer {
                Request::Open {
                    number, mergeable, ..
                } => Some((*number, *mergeable)),
                _ => None,
            })
            .collect()
    }

    /// **How the open requests of clone `repo` of `ws`'s repo merge, as one read of the forge
    /// said** (#8855, R-287): each [`Request::Open`] answer kept for the clone's repo takes the
    /// word `said` gives its number, and the commit it names as its head, and one `said` names
    /// nothing for is
    /// [`Mergeable::Unknown`](crate::forge::pr::Mergeable::Unknown), never Clean: a read that
    /// failed is an empty `said`. When each answer was read is left as it was, so a negative
    /// answer still lasts [`NEGATIVE_LASTS`] from its `by_head`.
    pub fn merging(
        &self,
        ws: &str,
        repo: &str,
        said: &std::collections::BTreeMap<u64, crate::forge::pr::Merging>,
    ) {
        let mut held = self.held();
        let Some(bound) = held.clones.get(&(ws.to_owned(), repo.to_owned())).cloned() else {
            return;
        };
        for (key, (answer, _)) in &mut held.answers {
            if !same_repo(key, &bound) {
                continue;
            }
            if let Request::Open {
                number,
                mergeable,
                head,
                ..
            } = answer
            {
                match said.get(number) {
                    Some(read) => {
                        *mergeable = read.mergeable;
                        *head = read.head.clone();
                    }
                    // Not listed: how it merges is not known, and its head is as it was.
                    None => *mergeable = crate::forge::pr::Mergeable::Unknown,
                }
            }
        }
    }
}

/// Whether `key` is an answer of the repo a clone is bound to: its forge's kind and host, and
/// its path there.
fn same_repo(key: &CacheKey, bound: &(crate::forge::Kind, String, String)) -> bool {
    let (kind, host, path) = bound;
    key.kind == *kind && key.host == *host && key.path == *path
}

/// Whether a negative answer read at `read_at` still holds at `now`: [`NEGATIVE_LASTS`], as
/// [`RequestCache::answer`] ages it.
fn holds(now: u64, read_at: u64) -> bool {
    let lasts = u64::try_from(NEGATIVE_LASTS.as_millis()).unwrap_or(u64::MAX);
    now.saturating_sub(read_at) < lasts
}

impl std::fmt::Debug for Forges<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Forges")
    }
}

impl<'a> Forges<'a> {
    /// The forges `ask` answers, given a workspace, a repo of it and a branch of that.
    pub fn asking(ask: &'a (dyn Fn(&str, &str, &str) -> Request + Sync)) -> Self {
        Self(Asks::Forge(ask))
    }

    /// No forge: every ask is [`Request::Unasked`], as [`Forge::none`].
    pub fn none() -> Forges<'static> {
        Forges(Asks::Forge(Self::unasked()))
    }

    /// The ask of no forge: [`Request::Unasked`] for every branch.
    pub fn unasked() -> &'static (dyn Fn(&str, &str, &str) -> Request + Sync) {
        static NONE: fn(&str, &str, &str) -> Request =
            |_, _, _| Request::Unasked(Unasked::NotAskedYet(NO_FORGE_WAS_ASKED.to_owned()));
        &NONE
    }

    /// **A forge that asks nothing** (R-087, D7.6): it answers only from `cache`, and sends no
    /// forge API request. A branch the cache has no answer for is [`Request::Unasked`], so its
    /// folder is kept. git may still fetch the head of a request the cache names.
    pub fn cache_only(cache: &'a RequestCache) -> Self {
        Self(Asks::Cache(cache))
    }

    /// **A fresh sweep's forge** (R-222): it answers from `cache`, and asks `ask` only on a
    /// miss, keeping what it answered.
    pub fn cached(
        ask: &'a (dyn Fn(&str, &str, &str) -> Request + Sync),
        cache: &'a RequestCache,
    ) -> Self {
        Self(Asks::Cached(ask, cache))
    }

    /// What the forge says of `branch` of `repo` in `ws`.
    pub fn ask(&self, ws: &str, repo: &str, branch: &str) -> Request {
        match self.0 {
            Asks::Forge(ask) => ask(ws, repo, branch),
            Asks::Cache(cache) => cache.answered(ws, repo, branch).unwrap_or_else(|| {
                Request::Unasked(Unasked::NotAskedYet(
                    "this sweep asks the forge nothing, and no answer for the branch is kept"
                        .to_owned(),
                ))
            }),
            Asks::Cached(ask, cache) => {
                if let Some(answer) = cache.answered(ws, repo, branch) {
                    return answer;
                }
                // A drop while the read is out wins: what it read may be from before (#9505).
                let asked = cache.asking();
                let answer = ask(ws, repo, branch);
                if let Some(key) = cache.key_of(ws, repo, branch) {
                    cache.keep_asked_at(key, asked, answer.clone());
                }
                answer
            }
        }
    }
}

/// **The repo clone `repo` of `ws` is on its forge**, as its `origin` names it and the plane
/// declares it: what the merge watch keys a clone's closed list by (C2).
pub fn repo_of(plane: &Path, ws: &str, repo: &str) -> Result<Repo, String> {
    let clone = worktree::clone_dir(plane, ws, repo).map_err(|why| why.to_string())?;
    Repo::of_clone(plane, &clone)
}

/// **Fetches the base's remote of clone `repo` of `ws`** (C3.1, R-217; design §4.2 step 3):
/// `origin`, the remote the merge watch reads the closed list of, whole and once, with
/// [`crate::repocmd::sync::fetch_remote`], so the base's upstream moves and the finished test
/// sees the merge commit. Never a ref at a time: `fetch_ref` fetches the one ref it names. It
/// prunes too, so once the forge deletes a merged head its `origin/<branch>` goes, and a judge
/// that reads the branch's upstream finds none, which keeps the folder.
pub fn fetch_the_base(plane: &Path, ws: &str, repo: &str) -> Result<(), String> {
    let clone = worktree::clone_dir(plane, ws, repo).map_err(|why| why.to_string())?;
    crate::repocmd::sync::fetch_remote(plane, &clone, "origin", None)
}

/// The forge of each clone of every workspace of the plane, as [`of_the_plane`] asks it.
pub fn of_every_workspace<'a>(
    plane: &'a Path,
    caller: &'a Caller,
) -> impl Fn(&str, &str, &str) -> Request + Sync + 'a {
    move |ws, repo, branch| of_the_plane(plane, ws, caller)(repo, branch)
}

/// The forge of each clone of `ws`, as its `origin` names it and the plane declares it,
/// asked as `caller`.
pub fn of_the_plane<'a>(
    plane: &'a Path,
    ws: &'a str,
    caller: &'a Caller,
) -> impl Fn(&str, &str) -> Request + Sync + 'a {
    move |repo, branch| {
        let clone = match worktree::clone_dir(plane, ws, repo) {
            Ok(clone) => clone,
            Err(why) => return Request::Unasked(Unasked::Other(why.to_string())),
        };
        let found = match Repo::of_clone(plane, &clone) {
            Ok(found) => found,
            Err(why) => return Request::Unasked(Unasked::NoForge(why)),
        };
        answered(
            found.forge.kind,
            found.forge.backend().by_head(caller, &found.path, branch),
        )
    }
}

/// **What a forge of `kind` answered of a branch's newest request**, as a [`Request`]: its
/// state, with the number and the head a merged or closed one carries. An error is
/// [`Request::Unasked`]: no answer.
pub fn answered(
    kind: crate::forge::Kind,
    answered: Result<Option<crate::forge::pr::Request>, crate::forge::ForgeError>,
) -> Request {
    match answered {
        Ok(Some(request)) => match request.state {
            State::Merged { .. } => Request::Merged {
                number: request.number,
                head_ref: head_ref(kind, request.number),
                head: request.head,
                base: request.base,
            },
            State::Closed => Request::Closed {
                number: request.number,
                head_ref: head_ref(kind, request.number),
                head: request.head,
            },
            State::Open => Request::Open {
                number: request.number,
                mergeable: request.mergeable,
                checks: crate::reposmodel::Checks::None,
                head: crate::forge::pr::whole_commit(&request.head),
            },
        },
        Ok(None) => Request::None,
        // charter could not ask: no network, no CLI, a deadline.
        Err(why) if matches!(why.failure(), crate::forge::Failure::Transport) => {
            Request::Unasked(Unasked::Offline(why.to_string()))
        }
        Err(why) => Request::Unasked(Unasked::Other(why.to_string())),
    }
}

/// The ref a forge of `kind` keeps the head of request `number` under, whatever became of it.
fn head_ref(kind: crate::forge::Kind, number: u64) -> String {
    match kind {
        crate::forge::Kind::GitHub => format!("refs/pull/{number}/head"),
        crate::forge::Kind::GitLab => format!("refs/merge-requests/{number}/head"),
    }
}

/// What the forge's newest request from a branch says of the branch's tip (#5439, #4500).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// The tip is inside the head of request `n`, which merged: by a merge, a squash or the
    /// merge queue, its commits are part of what merged.
    Merged(u64),
    /// The tip is inside the head of request `n`, which merged into another base than the one
    /// recorded for the branch, or into one the forge or the clone did not name (R-065).
    MergedElsewhere(u64),
    /// The tip is inside the head of request `n`, which closed without merging, and that head
    /// is on a branch origin has now: nothing is lost with the folder.
    ClosedOnOrigin(u64),
    /// The tip is inside the head of request `n`, which closed without merging, and that head
    /// is on no branch of origin: its commits may be nowhere else.
    ClosedNotOnOrigin(u64),
    /// No request the forge names holds the tip.
    Nothing,
}

/// **What the newest request from `branch` of `repo` says of its tip** ([`Found`]): `Err`
/// where that could not be told, saying why.
///
/// Where the clone does not have the request's head, it is fetched by the request's own ref.
/// A closed request's head is "on origin" where a branch of origin holds it **as origin answers
/// now**: the clone's remote-tracking branches name which to ask, and each is asked of origin
/// (`git ls-remote`), since one deleted there outlives it in the clone until a fetch prunes it.
pub fn holding(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    forge: Forge<'_>,
) -> Result<Found, Unasked> {
    holding_said(plane, ws, repo, branch, forge)
}

/// [`holding`]'s reading: why it could not be told, as a [`Unasked`]; any failure of its own
/// git is [`Unasked::Other`].
fn holding_said(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    forge: Forge<'_>,
) -> Result<Found, Unasked> {
    holding_read(plane, ws, repo, branch, forge).map_err(|why| match why {
        Said::Unasked(why) => why,
        Said::Other(why) => Unasked::Other(why),
    })
}

/// Why [`holding_read`] could not tell.
enum Said {
    Unasked(Unasked),
    Other(String),
}

impl From<String> for Said {
    fn from(why: String) -> Self {
        Self::Other(why)
    }
}

fn holding_read(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    forge: Forge<'_>,
) -> Result<Found, Said> {
    if name::branch_name_ok(branch).is_err() {
        return Ok(Found::Nothing);
    }
    let (number, head, head_ref, merged) = match forge.ask(repo, branch) {
        Request::Merged {
            number,
            head,
            head_ref,
            base,
        } => (number, head, head_ref, Some(base)),
        Request::Closed {
            number,
            head,
            head_ref,
        } => (number, head, head_ref, None),
        Request::Open { .. } | Request::None => return Ok(Found::Nothing),
        Request::Unasked(why) => return Err(Said::Unasked(why)),
    };
    // A head is a whole commit id, SHA-1 or SHA-256, and nothing else is passed to git as one:
    // a shorter one would be looked up as a prefix.
    if !whole_commit(&head) {
        return Err(Said::Other(format!(
            "the forge named '{}' as the head",
            crate::shown::short(&head)
        )));
    }
    let clone = worktree::clone_dir(plane, ws, repo).map_err(|why| why.to_string())?;
    if !has(&clone, &head) {
        crate::repocmd::sync::fetch_ref(plane, &clone, "origin", &head_ref, None)?;
        if !has(&clone, &head) {
            return Err(Said::Other(format!(
                "the head of request {number} ({}) is not in the clone after fetching {head_ref}",
                crate::shown::short(&head)
            )));
        }
    }
    let inside = |tip: &str| -> Result<bool, String> {
        let run = git::run(
            &clone,
            &["merge-base", "--is-ancestor", tip, &head],
            git::READ,
        )
        .map_err(|why| why.to_string())?;
        match run.code {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(format!(
                "git did not say whether {branch} is inside request {number}: {}",
                run.err.lines().next().unwrap_or("").trim()
            )),
        }
    };
    if !inside(&name::as_ref(branch))? {
        return Ok(Found::Nothing);
    }
    if let Some(base) = merged {
        // Into its own base, as the clone records it; any other, or one either side cannot
        // name, keeps the branch (R-065). A base recorded as a remote-tracking branch
        // (`origin/x`, #8365) is the forge's branch `x`.
        let own =
            worktree::recorded_base(&clone, branch).map(|own| worktree::base_branch(&clone, &own));
        return Ok(match (base, own) {
            (Some(into), Some(own)) if into == own => Found::Merged(number),
            _ => Found::MergedElsewhere(number),
        });
    }
    Ok(if on_origin(plane, &clone, branch, &head)? {
        Found::ClosedOnOrigin(number)
    } else {
        Found::ClosedNotOnOrigin(number)
    })
}

/// The most remote-tracking branches holding a head that are asked of origin.
const MOST_ASKED: usize = 5;

/// Whether a branch origin has now holds `head`: the request's own `branch` first, then each
/// of the clone's remote-tracking branches of origin that holds it, asked of origin, until one
/// origin still has at a commit that holds it. A branch origin has moved on is fetched to be
/// read.
fn on_origin(plane: &Path, clone: &Path, branch: &str, head: &str) -> Result<bool, String> {
    let listed = git::run(
        clone,
        &[
            "for-each-ref",
            &format!("--count={}", MOST_ASKED + 1),
            "--format=%(refname)",
            "--contains",
            head,
            "refs/remotes/origin/",
        ],
        git::READ,
    )
    .map_err(|why| why.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git did not say which branches of origin hold {}: {}",
            crate::shown::short(head),
            listed.err.lines().next().unwrap_or("").trim()
        ));
    }
    let mut names: Vec<&str> = vec![branch];
    names.extend(
        listed
            .out
            .lines()
            .filter_map(|line| line.trim().strip_prefix("refs/remotes/origin/"))
            .filter(|name| *name != "HEAD" && *name != branch && name::branch_name_ok(name).is_ok())
            .take(MOST_ASKED),
    );
    for name in names {
        let Some(at) = crate::repocmd::sync::remote_branch(plane, clone, "origin", name)? else {
            continue;
        };
        if !whole_commit(&at) {
            continue;
        }
        if !has(clone, &at) {
            crate::repocmd::sync::fetch_ref(
                plane,
                clone,
                "origin",
                &format!("refs/heads/{name}"),
                None,
            )?;
        }
        let holds = git::run(
            clone,
            &["merge-base", "--is-ancestor", head, &at],
            git::READ,
        )
        .is_ok_and(|run| run.ok());
        if holds {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `commit` is a whole commit id, SHA-1 or SHA-256.
pub(crate) fn whole_commit(commit: &str) -> bool {
    matches!(commit.len(), 40 | 64) && commit.chars().all(|c| c.is_ascii_hexdigit())
}

/// Whether the clone at `clone` has the commit `commit`.
fn has(clone: &Path, commit: &str) -> bool {
    git::run(
        clone,
        &["cat-file", "-e", &format!("{commit}^{{commit}}")],
        git::READ,
    )
    .is_ok_and(|run| run.ok())
}

#[cfg(test)]
mod tests;
