// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a changed list makes due** (C3.1, #8166): the merge watch's consumer, told a repo's
//! read as the watch tells it, over merge watches on T1's `VirtualClock` that read nothing
//! themselves, a fake `by_head` and a fake fetch. Nothing here reaches a forge or a remote.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use purlis_core::finished::{CacheKey, Request};
use purlis_core::forge::backend::Priority;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::{Closed, Mergeable, Polled};
use purlis_core::forge::{Account, Caller, ForgeError, Kind};
use purlis_core::sweep::sweeper::Listing;
use purlis_core::sweep::{Folder, Limits, ListedFolder, Scope, Trigger};

use super::{Fetches, Heads, MergesSeen};
use crate::mergewatch::{CloneAt, MergeWatches};

const PLANE: &str = "/p/one";

/// One `by_head` the fake forge was sent: the branch and the caller's priority.
pub(crate) type Asked = Arc<Mutex<Vec<(String, Priority)>>>;

/// **A fake `by_head`**: every branch has no request, and each ask is counted. Its
/// mergeability read answers what its [`Merging`] says, each read counted too.
pub(crate) struct NoRequest(pub(crate) Asked, pub(crate) Merging);

/// What the fake mergeability read answers: each open request's word, or why it failed.
type Said = Result<Vec<purlis_core::forge::pr::Merging>, String>;

/// What the fake mergeability read answers, and each read it was sent: the repo and the
/// caller's priority.
#[derive(Clone)]
pub(crate) struct Merging {
    pub(crate) answer: Arc<Mutex<Said>>,
    pub(crate) sent: Arc<Mutex<Vec<(String, Priority)>>>,
    /// The commit each branch is at in each workspace's clone, as the fake reads it: none where
    /// not set.
    pub(crate) tips: Arc<Mutex<BTreeMap<(String, String), String>>>,
}

impl Default for Merging {
    fn default() -> Self {
        Merging {
            answer: Arc::new(Mutex::new(Ok(Vec::new()))),
            sent: Arc::default(),
            tips: Arc::default(),
        }
    }
}

impl Merging {
    /// The read answers `answer` from now on, naming no head.
    pub(crate) fn says(&self, answer: Result<Vec<(u64, Mergeable)>, &str>) {
        *self.answer.lock().unwrap() = answer
            .map(|said| {
                said.into_iter()
                    .map(|(number, mergeable)| purlis_core::forge::pr::Merging {
                        number,
                        mergeable,
                        head: None,
                    })
                    .collect()
            })
            .map_err(str::to_owned);
    }

    /// The read answers `answer` from now on: each request's word and the commit its head is at.
    pub(crate) fn says_at(&self, answer: &[(u64, Mergeable, &str)]) {
        *self.answer.lock().unwrap() = Ok(answer
            .iter()
            .map(
                |(number, mergeable, head)| purlis_core::forge::pr::Merging {
                    number: *number,
                    mergeable: *mergeable,
                    head: Some((*head).to_owned()),
                },
            )
            .collect());
    }

    /// `branch` is at `tip` in workspace `alpha`'s clone from now on.
    pub(crate) fn tip(&self, branch: &str, tip: &str) {
        self.tip_in("alpha", branch, tip);
    }

    /// `branch` is at `tip` in workspace `ws`'s clone from now on.
    pub(crate) fn tip_in(&self, ws: &str, branch: &str, tip: &str) {
        self.tips
            .lock()
            .unwrap()
            .insert((ws.to_owned(), branch.to_owned()), tip.to_owned());
    }

    /// The tips the fake reads: each branch asked of clone `at` that is set for its workspace.
    pub(crate) fn reading(&self) -> crate::mergeseen::Tips {
        let tips = Arc::clone(&self.tips);
        Arc::new(move |at: &CloneAt, branches: &[&str]| {
            let tips = tips.lock().unwrap();
            branches
                .iter()
                .filter_map(|branch| {
                    let tip = tips.get(&(at.ws.clone(), (*branch).to_owned()))?;
                    Some(((*branch).to_owned(), tip.clone()))
                })
                .collect()
        })
    }

    /// The reads sent so far.
    pub(crate) fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

impl NoRequest {
    pub(crate) fn counting(asked: &Asked) -> NoRequest {
        NoRequest(Arc::clone(asked), Merging::default())
    }
}

impl Heads for NoRequest {
    fn newest(
        &self,
        _key: &WatchKey,
        caller: &Caller,
        branch: &str,
    ) -> Result<Option<purlis_core::forge::pr::Request>, ForgeError> {
        self.0
            .lock()
            .unwrap()
            .push((branch.to_owned(), caller.priority()));
        Ok(None)
    }

    fn mergeability(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<Vec<purlis_core::forge::pr::Merging>, ForgeError> {
        self.1
            .sent
            .lock()
            .unwrap()
            .push((key.path.clone(), caller.priority()));
        self.1
            .answer
            .lock()
            .unwrap()
            .clone()
            .map_err(ForgeError::new)
    }

    fn state(
        &self,
        _key: &WatchKey,
        _caller: &Caller,
        number: u64,
    ) -> Result<purlis_core::forge::pr::State, ForgeError> {
        Err(ForgeError::new(format!("nobody waits on request {number}")))
    }
}

/// Each fetch made, by clone.
type Fetched = Arc<Mutex<Vec<CloneAt>>>;

/// A fetch that counts each clone it fetches and answers as `ok` says at the time.
fn fetching(fetched: &Fetched, ok: &Arc<Mutex<bool>>) -> Fetches {
    let (fetched, ok) = (Arc::clone(fetched), Arc::clone(ok));
    Arc::new(move |at: &CloneAt| {
        fetched.lock().unwrap().push(at.clone());
        if *ok.lock().unwrap() {
            Ok(())
        } else {
            Err("origin did not answer".to_owned())
        }
    })
}

/// Each trigger handed to the project's sweeper.
type Handed = Arc<Mutex<Vec<(Trigger, Scope)>>>;

fn octocat_api() -> WatchKey {
    WatchKey {
        account: Account {
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
        },
        path: "acme/api".into(),
    }
}

fn folder(piece: &str) -> Folder {
    Folder {
        ws: "alpha".into(),
        repo: "api".into(),
        piece: piece.into(),
    }
}

/// Workspace `alpha`'s listing: clone `api`, a folder on each branch of `branches`.
fn listing(branches: &[&str]) -> Listing {
    Listing {
        at: "2026-12-01T10:00:00Z".parse().unwrap(),
        repos: vec!["api".into()],
        folders: branches
            .iter()
            .map(|branch| ListedFolder {
                borrows_objects: false,
                folder: folder(branch),
                branch: Some((*branch).to_owned()),
                path: PathBuf::from(format!("{PLANE}/alpha/api/{branch}")),
                gone: false,
                last_commit: None,
            })
            .collect(),
    }
}

fn closed(number: u64, branch: &str, own: bool, at: &str) -> Closed {
    Closed {
        number,
        head_ref: branch.into(),
        own,
        updated_at: at.parse().unwrap(),
    }
}

/// The consumer under test, attached to merge watches holding project `PLANE` with a folder on
/// each of `branches`, its sweeper's triggers recorded and its `by_head` asks counted.
struct Bench {
    clock: Arc<VirtualClock>,
    seen: Arc<MergesSeen>,
    watches: Arc<MergeWatches>,
    fetched: Fetched,
    /// Whether the fake fetch succeeds.
    ok: Arc<Mutex<bool>>,
    handed: Handed,
    asked: Asked,
    /// The sweeper's hold of `PLANE` in the watches, and its registration with the consumer.
    held: (u64, u64),
    /// The RequestCache the sweeper's runs read.
    cache: Arc<purlis_core::finished::RequestCache>,
    /// What the fake mergeability read answers, and each read sent.
    merging: Merging,
}

impl Bench {
    fn over(branches: &[&str], fetch_ok: bool) -> Bench {
        Self::over_as(branches, fetch_ok, octocat_api().account)
    }

    /// [`Bench::over`], every clone read as `account`.
    fn over_as(branches: &[&str], fetch_ok: bool, account: Account) -> Bench {
        let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
        let watches = crate::mergewatch::tests::every_clone_as(&clock, account);
        let fetched = Fetched::default();
        let ok = Arc::new(Mutex::new(fetch_ok));
        let asked = Asked::default();
        let merging = Merging::default();
        let seen = MergesSeen::reading(
            Arc::new(NoRequest(Arc::clone(&asked), merging.clone())),
            fetching(&fetched, &ok),
            merging.reading(),
            Arc::clone(&clock) as Arc<dyn purlis_core::forge::budget::Time>,
            Limits::default(),
        );
        seen.attach(&watches);
        let handed = Handed::default();
        let (held, cache) = Self::hold(&watches, &seen, &handed);
        watches.listed(Path::new(PLANE), "alpha", &listing(branches));
        Bench {
            clock,
            seen,
            watches,
            fetched,
            ok,
            handed,
            asked,
            held,
            cache,
            merging,
        }
    }

    /// `PLANE` held by a sweeper, as `sweeper.rs` holds it: in the watches first, then its
    /// cache taken and registered with the consumer, its triggers told to `handed`.
    fn hold(
        watches: &Arc<MergeWatches>,
        seen: &Arc<MergesSeen>,
        handed: &Handed,
    ) -> ((u64, u64), Arc<purlis_core::finished::RequestCache>) {
        let holding = watches.holding(Path::new(PLANE));
        let cache = watches.cache(Path::new(PLANE));
        let handed = Arc::clone(handed);
        let registered = seen.handing(
            Path::new(PLANE),
            Arc::new(move |trigger, scope| handed.lock().unwrap().push((trigger, scope))),
            Arc::clone(&cache),
        );
        ((holding, registered), cache)
    }

    /// A fresh run of every handed folder not yet run, as the sweeper runs it: from `cache`,
    /// asking `by_head` on a miss through the consumer, keeping what it heard.
    fn run(&self, cache: &purlis_core::finished::RequestCache, from: usize) {
        let ask = self.seen.asks(PathBuf::from(PLANE));
        let forges = purlis_core::finished::Forges::cached(&*ask, cache);
        let handed = self.handed.lock().unwrap().clone();
        for (_, scope) in handed.into_iter().skip(from) {
            if let Scope::Folders(folders) = scope {
                for folder in folders {
                    forges.ask(&folder.ws, &folder.repo, &folder.piece);
                }
            }
        }
    }

    fn hear(&self, list: Vec<Closed>) {
        self.seen.heard(&octocat_api(), &Ok(Polled::Changed(list)));
    }

    fn cache_key(branch: &str) -> CacheKey {
        CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch)
    }

    fn keep(&self, branch: &str) {
        self.cache.keep(Self::cache_key(branch), Request::open(1));
    }

    fn answer(&self, branch: &str) -> Option<Request> {
        self.cache.answer(&Self::cache_key(branch))
    }

    /// The folders each trigger handed was scoped to, and its trigger.
    fn handed(&self) -> Vec<(Trigger, Vec<Folder>)> {
        self.handed
            .lock()
            .unwrap()
            .iter()
            .map(|(trigger, scope)| match scope {
                Scope::Folders(folders) => (*trigger, folders.clone()),
                Scope::Every { ws } => panic!("a merge was handed every folder of {ws:?}"),
            })
            .collect()
    }

    fn fetches(&self) -> usize {
        self.fetched.lock().unwrap().len()
    }
}

#[test]
fn only_a_new_own_entry_makes_its_folder_due() {
    // R-216 (design §4.2 steps 1-2; D6.3, D6.4, C22, C58).
    let bench = Bench::over(
        &[
            "first",
            "old",
            "forked",
            "new",
            "lane",
            "same-second",
            "queued",
        ],
        true,
    );
    for branch in ["old", "forked", "new"] {
        bench.keep(branch);
    }
    // The first list sets the watermark: its one own entry is new.
    bench.hear(vec![closed(1, "first", true, "2026-12-01T10:00:00Z")]);
    assert_eq!(
        bench.handed(),
        [(Trigger::PrMergeSeen(1), vec![folder("first")])],
        "the positive control: a new own entry makes its folder due"
    );

    // Its fresh run answered it, so it is no longer due.
    bench.keep("first");

    // An entry not newer than the watermark, a fork's entry with a folder's branch as its head
    // ref, a prefix of a folder's branch, and one new own entry.
    bench.hear(vec![
        closed(2, "old", true, "2026-12-01T09:00:00Z"),
        closed(1, "first", true, "2026-12-01T10:00:00Z"),
        closed(3, "forked", false, "2026-12-01T11:00:00Z"),
        closed(4, "la", true, "2026-12-01T11:00:00Z"),
        closed(6, "Lane", true, "2026-12-01T11:00:00Z"),
        closed(5, "new", true, "2026-12-01T11:00:00Z"),
    ]);
    assert_eq!(
        bench.handed()[1..],
        [(Trigger::PrMergeSeen(5), vec![folder("new")])],
        "only the new own entry's folder is due"
    );
    assert_eq!(bench.answer("new"), None, "its cache entry is emptied");
    for kept in ["old", "forked"] {
        assert_eq!(
            bench.answer(kept),
            Some(Request::open(1)),
            "{kept}'s cache entry is not touched"
        );
    }
    for branch in ["new", "la", "lane"] {
        assert_eq!(
            bench.answer(branch),
            None,
            "no list entry is kept as {branch}'s answer"
        );
    }

    // The same page heard again, once a fresh run answered `new`, makes nothing due.
    bench.keep("new");
    bench.hear(vec![closed(5, "new", true, "2026-12-01T11:00:00Z")]);
    assert_eq!(bench.handed().len(), 2, "{:?}", bench.handed());

    // A merge queue closed another request in the watermark's own second, and a later read
    // names it: it is new, and only it.
    bench.hear(vec![
        closed(8, "same-second", true, "2026-12-01T11:00:00Z"),
        closed(5, "new", true, "2026-12-01T11:00:00Z"),
    ]);
    assert_eq!(
        bench.handed()[2..],
        [(Trigger::PrMergeSeen(8), vec![folder("same-second")])],
        "a request closed in the watermark's second is new"
    );
    bench.keep("same-second");
    bench.hear(vec![
        closed(8, "same-second", true, "2026-12-01T11:00:00Z"),
        closed(5, "new", true, "2026-12-01T11:00:00Z"),
    ]);
    assert_eq!(bench.handed().len(), 3, "{:?}", bench.handed());
}

#[test]
fn one_match_or_three_fetch_the_base_once() {
    // R-217 (design §4.2 step 3; D6.20).
    let three = || {
        vec![
            closed(1, "one", true, "2026-12-01T10:00:00Z"),
            closed(2, "two", true, "2026-12-01T10:01:00Z"),
            closed(3, "three", true, "2026-12-01T10:02:00Z"),
        ]
    };
    let bench = Bench::over(&["one", "two", "three"], true);
    bench.hear(three());
    assert_eq!(
        bench.fetches(),
        1,
        "three matched branches fetch the repo once"
    );
    assert_eq!(bench.handed().len(), 1, "and hand one trigger");
    assert!(bench.seen.due().is_empty(), "handed on, none is left due");
    // That the fetch is the remote's, whole, and never a ref's: core's
    // `fetching_the_base_moves_origin_s_branches`, over a bare origin.

    // A failing fetch is counted, and all three stay due, handed nowhere.
    let failing = Bench::over(&["one", "two", "three"], false);
    failing.hear(three());
    assert_eq!(failing.fetches(), 1);
    assert_eq!(failing.seen.fetch_failures(), 1, "the failure is counted");
    let mut due = failing.seen.due();
    due.sort();
    assert_eq!(due, [folder("one"), folder("three"), folder("two")]);
    assert!(failing.handed().is_empty(), "{:?}", failing.handed());

    // Reads inside the backoff fetch nothing; the first read after it fetches again, and its
    // failure doubles the wait.
    let unchanged = || failing.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
    let retry = u64::try_from(Limits::default().merge_fetch_retry.as_millis()).unwrap();
    for _ in 0..3 {
        unchanged();
    }
    assert_eq!(failing.fetches(), 1, "no fetch inside the backoff");
    failing.clock.advance(retry);
    unchanged();
    assert_eq!(
        failing.fetches(),
        2,
        "the first read after it fetches again"
    );
    assert_eq!(failing.seen.fetch_failures(), 2);
    assert_eq!(failing.seen.due().len(), 3, "and they stay due");
    failing.clock.advance(retry);
    unchanged();
    assert_eq!(failing.fetches(), 2, "the wait doubled");
    failing.clock.advance(retry);
    unchanged();
    assert_eq!(failing.fetches(), 3);
    assert!(failing.handed().is_empty(), "{:?}", failing.handed());

    // The wait stops doubling at the cap: past it, one read inside a cap fetches nothing and
    // the first read after a cap fetches again, however many failures came before.
    let cap = u64::try_from(Limits::default().merge_fetch_retry_cap.as_millis()).unwrap();
    for _ in 0..8 {
        failing.clock.advance(cap);
        unchanged();
    }
    let at_cap = failing.fetches();
    failing.clock.advance(cap - 1);
    unchanged();
    assert_eq!(failing.fetches(), at_cap, "no fetch inside the cap");
    failing.clock.advance(1);
    unchanged();
    assert_eq!(
        failing.fetches(),
        at_cap + 1,
        "the wait is the cap, no longer"
    );

    // A fetch that succeeds clears the backoff: the next failure waits the first step again.
    let ok = Arc::clone(&failing.ok);
    *ok.lock().unwrap() = true;
    failing.clock.advance(cap);
    unchanged();
    assert!(
        failing.seen.due().is_empty(),
        "the fetch made hands them on"
    );
    *ok.lock().unwrap() = false;
    failing.hear(vec![closed(20, "one", true, "2026-12-01T12:00:00Z")]);
    let failed_again = failing.fetches();
    failing.clock.advance(retry);
    unchanged();
    assert_eq!(
        failing.fetches(),
        failed_again + 1,
        "after a success, the first step again"
    );
}

#[test]
fn a_folder_handed_on_stays_due_until_a_fresh_run_keeps_an_answer() {
    // Design §4.2 step 5's retry, as far as C3.1 goes: a `PrMergeSeen` merged into a cache-only
    // run (the schedule's "cache only wins") asks the forge nothing, so the folder it named is
    // handed on again at the repo's next read, unfetched, until its branch has an answer.
    let bench = Bench::over(&["lane", "other"], true);
    bench.hear(vec![closed(7, "lane", true, "2026-12-01T10:00:00Z")]);
    assert_eq!(bench.fetches(), 1);
    assert_eq!(
        bench.handed(),
        [(Trigger::PrMergeSeen(7), vec![folder("lane")])]
    );

    // No fresh run answered it: the next read, unchanged, hands it on again, fetching nothing.
    bench.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
    assert_eq!(bench.fetches(), 1, "it was fetched already");
    assert_eq!(
        bench.handed()[1..],
        [(Trigger::PrMergeSeen(7), vec![folder("lane")])],
        "handed on again"
    );

    // A fresh run kept an answer: it is no longer due, and nothing more is handed.
    bench.keep("lane");
    bench.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
    assert_eq!(bench.handed().len(), 2, "{:?}", bench.handed());
    // A failed read says nothing, and hands nothing.
    bench
        .seen
        .heard(&octocat_api(), &Err(ForgeError::new("offline".to_owned())));
    assert_eq!(bench.handed().len(), 2);
}

#[test]
fn a_project_held_again_asks_by_head_once_for_a_merge() {
    // Review of #8868, finding 1: a project closed and held again before its old sweeper ended.
    // The old sweeper's end lets go of its own hold and registration only, so the new sweeper's
    // cache is the one a match forgets in and its runs keep answers in: one merge, then two
    // unchanged reads, ask `by_head` once and hand one trigger.
    let bench = Bench::over(&["lane"], true);
    let old = bench.held;
    let again = Handed::default();
    let (_, cache) = Bench::hold(&bench.watches, &bench.seen, &again);
    // The old sweeper ends, as `TellsTheWatches` lets go.
    bench.watches.let_go(Path::new(PLANE), old.0);
    bench.seen.let_go(Path::new(PLANE), old.1);
    // Its end let go of nothing the new sweeper holds (review of #8868, round 2): the watches
    // still hand out the new sweeper's cache, and its clone is still watched.
    assert!(
        Arc::ptr_eq(&bench.watches.cache(Path::new(PLANE)), &cache),
        "the stale end removed the cache the new sweeper reads"
    );
    let api = CloneAt {
        plane: PathBuf::from(PLANE),
        ws: "alpha".into(),
        repo: "api".into(),
    };
    assert!(
        bench.watches.key_of(&api).is_some(),
        "the stale end unwatched the new sweeper's clone"
    );
    // The new sweeper's next listing, with a repo first listed after the stale end.
    let mut both = listing(&["lane"]);
    both.repos.push("web".into());
    both.folders.push(ListedFolder {
        borrows_objects: false,
        folder: Folder {
            ws: "alpha".into(),
            repo: "web".into(),
            piece: "side".into(),
        },
        branch: Some("side".to_owned()),
        path: PathBuf::from(format!("{PLANE}/alpha/web/side")),
        gone: false,
        last_commit: None,
    });
    bench.watches.listed(Path::new(PLANE), "alpha", &both);

    let run_again = |from: usize| {
        let handed = again.lock().unwrap().clone();
        *bench.handed.lock().unwrap() = handed;
        bench.run(&cache, from);
    };
    bench.hear(vec![closed(7, "lane", true, "2026-12-01T10:00:00Z")]);
    run_again(0);
    for _ in 0..2 {
        let before = again.lock().unwrap().len();
        bench.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
        run_again(before);
    }
    let (handed, asked) = (
        again.lock().unwrap().clone(),
        bench.asked.lock().unwrap().clone(),
    );
    assert_eq!(handed.len(), 1, "one trigger: {handed:?}");
    assert_eq!(asked.len(), 1, "one by_head: {asked:?}");

    // A merge on the repo first listed after the stale end: its clone binds into the new
    // sweeper's cache, so its answer is kept where the next reads look, and it is asked once.
    let web = WatchKey {
        path: "acme/web".into(),
        ..octocat_api()
    };
    let before = again.lock().unwrap().len();
    bench.seen.heard(
        &web,
        &Ok(Polled::Changed(vec![closed(
            9,
            "side",
            true,
            "2026-12-01T11:00:00Z",
        )])),
    );
    run_again(before);
    for _ in 0..2 {
        let before = again.lock().unwrap().len();
        bench.seen.heard(&web, &Ok(Polled::Unchanged));
        run_again(before);
    }
    let asked = bench.asked.lock().unwrap().clone();
    let side = asked.iter().filter(|(branch, _)| branch == "side").count();
    assert_eq!(side, 1, "one by_head for the later repo's merge: {asked:?}");
}

// ---------------------------------------------------------------------------------------------
// #8855: GitHub's open requests read their mergeability within the merge watch's budget.

impl Bench {
    /// GitHub's open answers for `requests` (branch, number), as `by_head` keeps them: how each
    /// merges unknown, its checks unsaid.
    fn keep_open(&self, requests: &[(&str, u64)]) {
        for (branch, number) in requests {
            self.cache
                .keep(Self::cache_key(branch), Request::open(*number));
        }
    }

    /// How the open request kept for `branch` merges, as the sweeper's status reads it.
    fn merges(&self, branch: &str) -> Option<Mergeable> {
        purlis_core::reposmodel::open_request(&self.cache, "alpha", "api", branch)
            .map(|open| open.mergeable)
    }

    /// The fake mergeability read answers `answer` from now on, naming no head.
    fn says(&self, answer: Result<Vec<(u64, Mergeable)>, &str>) {
        self.merging.says(answer);
    }

    /// The mergeability reads sent so far.
    fn reads(&self) -> Vec<(String, Priority)> {
        self.merging.sent.lock().unwrap().clone()
    }

    fn unchanged(&self) {
        self.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
    }
}

/// **A GitHub open request shows Conflict, or MergeWaiting, from one read** (#8855, R-287): the
/// merge watch's round reads how the repo's open requests merge, and the RequestCache's open
/// answer the sweeper's status reads carries it, so a conflicting one is a Conflict, and a clean
/// one whose recorded CI passed waits on a merge.
#[test]
fn a_github_open_request_shows_conflict_or_merge_waiting_from_one_read() {
    use purlis_core::reposmodel::{FolderNeedsYou, RecordedCi, Sources, needs_you};
    let bench = Bench::over(&["lane", "fix"], true);
    bench.keep_open(&[("lane", 7), ("fix", 8)]);
    bench.says(Ok(vec![(7, Mergeable::Conflicts), (8, Mergeable::Clean)]));

    bench.hear(Vec::new());

    assert_eq!(bench.reads().len(), 1, "one read for both requests");
    let sources = |branch: &str, ci: Option<RecordedCi>| Sources {
        request: purlis_core::reposmodel::open_request(&bench.cache, "alpha", "api", branch),
        ci,
        behind: None,
        changed: None,
        chat_in_it: false,
        plane_layers: Vec::new(),
        folder_layers: Vec::new(),
        tip: Some(TIP.to_owned()),
    };
    assert_eq!(
        needs_you(&sources("lane", None)),
        [FolderNeedsYou::Conflict { request: 7 }]
    );
    let passed = RecordedCi {
        state: Some("success".to_owned()),
        request: Some(8),
        at: "2026-12-01T10:00:00Z".parse().unwrap(),
        head: Some(TIP.to_owned()),
    };
    assert_eq!(
        needs_you(&sources("fix", Some(passed))),
        [FolderNeedsYou::MergeWaiting { request: 8 }]
    );
}

/// The commit a folder is at, in the cases whose recorded CI is about it.
const TIP: &str = "1111111111111111111111111111111111111111";

/// **The mergeability read is one request a round, whatever its open requests** (#8855, R-533,
/// R-229): five folders with open requests over twelve rounds of a list changing every round
/// send one read a round, background, and no `by_head`; a round whose list is unchanged and
/// whose requests all merge cleanly, a round whose read failed, and a repo with no open request
/// send none. One still unsettled is read again on its backoff, not every round
/// ([`a_standing_conflict_or_unknown_is_read_again_on_a_backoff_not_every_round`]).
#[test]
fn the_mergeability_read_is_one_request_a_round_whatever_its_open_requests() {
    let branches = ["a", "b", "c", "d", "e"];
    let bench = Bench::over(&branches, true);
    bench.keep_open(&[("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5)]);
    bench.says(Ok((1..=5).map(|n| (n, Mergeable::Clean)).collect()));

    for _ in 0..12 {
        bench.hear(Vec::new());
    }
    let reads = bench.reads();
    assert_eq!(reads.len(), 12, "one read a changed round: {reads:?}");
    assert!(
        reads
            .iter()
            .all(|(path, priority)| path == "acme/api" && *priority == Priority::Background),
        "every read is the repo's, and background: {reads:?}"
    );
    assert_eq!(bench.asked.lock().unwrap().len(), 0, "no by_head is sent");

    bench.unchanged();
    assert_eq!(
        bench.reads().len(),
        12,
        "an unchanged list with every request clean"
    );
    bench
        .seen
        .heard(&octocat_api(), &Err(ForgeError::new("offline".to_owned())));
    assert_eq!(bench.reads().len(), 12, "a read of the list that failed");

    let none = Bench::over(&branches, true);
    none.hear(Vec::new());
    none.unchanged();
    assert_eq!(none.reads(), [], "a repo with no open request kept");
}

/// **A missing or failed answer reads Unknown, never Clean** (#8855): a request the read does
/// not name, and every request after a read that failed, is Unknown, so its row shows neither
/// Conflict nor MergeWaiting.
#[test]
fn a_missing_or_failed_answer_reads_unknown_never_clean() {
    let bench = Bench::over(&["lane", "fix"], true);
    bench.keep_open(&[("lane", 7), ("fix", 8)]);
    bench.says(Ok(vec![(7, Mergeable::Clean), (8, Mergeable::Conflicts)]));
    bench.hear(Vec::new());
    assert_eq!(
        (bench.merges("lane"), bench.merges("fix")),
        (Some(Mergeable::Clean), Some(Mergeable::Conflicts))
    );

    bench.says(Ok(vec![(8, Mergeable::Conflicts)]));
    bench.hear(Vec::new());
    assert_eq!(
        bench.merges("lane"),
        Some(Mergeable::Unknown),
        "a request the answer does not name"
    );

    bench.says(Err("GitHub did not answer"));
    bench.hear(Vec::new());
    assert_eq!(
        (bench.merges("lane"), bench.merges("fix")),
        (Some(Mergeable::Unknown), Some(Mergeable::Unknown)),
        "a read that failed"
    );
}

/// **A GitLab repo's requests are not read again** (#8855, D28.32): GitLab's list of merge
/// requests already says how each merges, so its round sends no mergeability read and leaves
/// what `by_head` kept.
#[test]
fn a_gitlab_repo_s_requests_are_not_read_again() {
    let account = Account {
        kind: Kind::GitLab,
        host: "gitlab.com".into(),
        login: "octocat".into(),
    };
    let bench = Bench::over_as(&["lane"], true, account.clone());
    let key = CacheKey::new(Kind::GitLab, "gitlab.com", "acme/api", "lane");
    let kept = Request::Open {
        number: 7,
        mergeable: Mergeable::Clean,
        checks: purlis_core::reposmodel::Checks::None,
        head: None,
    };
    bench.cache.keep(key.clone(), kept.clone());
    let gitlab = WatchKey {
        account,
        path: "acme/api".into(),
    };

    bench.seen.heard(&gitlab, &Ok(Polled::Changed(Vec::new())));

    assert_eq!(bench.reads(), []);
    assert_eq!(bench.cache.answer(&key), Some(kept));
}

/// One unchanged round of `bench`'s repo, `minutes` after the last on its clock: what its merge
/// watch tells at a Work view's pace.
fn a_round_later(bench: &Bench, minutes: u64) -> u32 {
    bench.clock.advance(minutes * 60_000);
    bench.seen.heard(&octocat_api(), &Ok(Polled::Unchanged))
}

/// **A standing Conflict or Unknown is read again on a backoff, not every round** (#8855, the
/// #8988 review, R-533): after a read that leaves a request listed in Conflict, or not worked
/// out, the repo's unchanged rounds read it again only once `Limits::mergeability_retry` is
/// out, the wait doubling at each read that leaves one so, up to
/// `Limits::mergeability_retry_cap`. A changed list reads at once whatever the wait, and a read
/// that settles them all ends the backoff. Each round answers that its next may make one read.
#[test]
fn a_standing_conflict_or_unknown_is_read_again_on_a_backoff_not_every_round() {
    let limits = Limits::default();
    let bench = Bench::over(&["lane", "fix", "done"], true);
    bench.keep_open(&[("lane", 7), ("fix", 8), ("done", 9)]);
    bench.says(Ok(vec![
        (7, Mergeable::Conflicts),
        (8, Mergeable::Unknown),
        (9, Mergeable::Clean),
    ]));
    bench.hear(Vec::new());
    assert_eq!(bench.reads().len(), 1);

    // An hour of unchanged rounds, one a minute: reads at each backoff's end only.
    let mut read_at = Vec::new();
    let mut counted = Vec::new();
    for minute in 1..=60 {
        let before = bench.reads().len();
        counted.push(a_round_later(&bench, 1));
        if bench.reads().len() > before {
            read_at.push(minute);
        }
    }
    let mut expected = Vec::new();
    let (mut wait, mut at) = (limits.mergeability_retry, 0);
    loop {
        at += wait.as_secs() / 60;
        if at > 60 {
            break;
        }
        expected.push(at);
        wait = (wait * 2).min(limits.mergeability_retry_cap);
    }
    assert_eq!(read_at, expected, "read again on the backoff");
    assert!(
        read_at.len() < 10,
        "far fewer than a read a round: {read_at:?}"
    );
    assert!(
        counted.iter().all(|reads| *reads == 1),
        "each round may read, and says so: {counted:?}"
    );

    // A changed list reads at once.
    let before = bench.reads().len();
    bench.hear(Vec::new());
    assert_eq!(
        bench.reads().len(),
        before + 1,
        "a changed list reads at once"
    );

    // Settled: no read on an unchanged round, however long, and none counted.
    bench.says(Ok(vec![
        (7, Mergeable::Clean),
        (8, Mergeable::Clean),
        (9, Mergeable::Clean),
    ]));
    bench.hear(Vec::new());
    let settled = bench.reads().len();
    for _ in 0..30 {
        a_round_later(&bench, 1);
    }
    assert_eq!(
        bench.reads().len(),
        settled,
        "nothing unsettled is read again"
    );
}

/// **A request the read does not list is not unsettled** (#8855, the #8988 review): GitHub's
/// read lists at most `pr::OPEN_MERGEABILITY_LISTED` open requests, and one past them is
/// Unknown, never Clean, but is not read again for it until the list changes. A request the
/// last read never saw, as a new `by_head` keeps, is read at the next round.
#[test]
fn a_request_the_read_does_not_list_is_not_unsettled() {
    let bench = Bench::over(&["lane", "fix", "far", "new"], true);
    bench.keep_open(&[("lane", 7), ("fix", 8), ("far", 9)]);
    bench.says(Ok(vec![(7, Mergeable::Clean), (8, Mergeable::Clean)]));
    bench.hear(Vec::new());
    assert_eq!(bench.reads().len(), 1);
    assert_eq!(bench.merges("far"), Some(Mergeable::Unknown), "never Clean");
    for _ in 0..60 {
        a_round_later(&bench, 1);
    }
    assert_eq!(
        bench.reads().len(),
        1,
        "an unlisted request is not read for"
    );

    bench.keep_open(&[("new", 10)]);
    a_round_later(&bench, 1);
    assert_eq!(
        bench.reads().len(),
        2,
        "a request no read has seen is read for"
    );
    a_round_later(&bench, 1);
    assert_eq!(
        bench.reads().len(),
        2,
        "and then not again, as listed nowhere"
    );
}

/// **A round with nothing it may read answers none** (#8855): a repo with no open request, and
/// a GitLab repo, add nothing to the merge watch's pace.
#[test]
fn a_round_that_may_read_nothing_counts_nothing() {
    let bench = Bench::over(&["lane"], true);
    assert_eq!(a_round_later(&bench, 1), 0, "no open request");
    bench.keep_open(&[("lane", 7)]);
    bench.says(Ok(vec![(7, Mergeable::Clean)]));
    assert_eq!(
        a_round_later(&bench, 1),
        1,
        "an open request it may read for"
    );
}

/// **A Clean request whose head is not its branch's tip is read again on the backoff** (#9071,
/// the #8988 review): once the branch moves in its clone (a push the closed list does not
/// show), the Clean the last read gave is about another commit, so an unchanged round reads
/// again, and keeps reading on `Limits::mergeability_retry`'s backoff while the read names a
/// head that is not the tip. A read that names the tip settles it.
#[test]
fn a_clean_request_whose_head_is_not_its_branch_s_tip_is_read_again_on_the_backoff() {
    const PUSHED: &str = "2222222222222222222222222222222222222222";
    let bench = Bench::over(&["lane"], true);
    bench.keep_open(&[("lane", 7)]);
    bench.merging.tip("lane", TIP);
    bench.merging.says_at(&[(7, Mergeable::Clean, TIP)]);
    bench.hear(Vec::new());
    assert_eq!(bench.reads().len(), 1);
    for _ in 0..30 {
        a_round_later(&bench, 1);
    }
    assert_eq!(bench.reads().len(), 1, "Clean at the tip is not read again");

    // The branch moves on: the next round reads, and the forge has not seen it yet.
    bench.merging.tip("lane", PUSHED);
    a_round_later(&bench, 1);
    assert_eq!(
        bench.reads().len(),
        2,
        "Clean at a head that is not the tip"
    );
    a_round_later(&bench, 1);
    assert_eq!(
        bench.reads().len(),
        3,
        "read again once the first wait is out"
    );
    a_round_later(&bench, 1);
    assert_eq!(bench.reads().len(), 3, "and the wait doubles");

    // The forge names the tip: settled, and not read again.
    bench.merging.says_at(&[(7, Mergeable::Clean, PUSHED)]);
    a_round_later(&bench, 1);
    assert_eq!(bench.reads().len(), 4);
    for _ in 0..30 {
        a_round_later(&bench, 1);
    }
    assert_eq!(bench.reads().len(), 4, "Clean at the tip again");
}

/// **Two clones of one repo on different tips keep the backoff** (#9071, the #9109 review):
/// one GitHub repo cloned in two workspaces, its branch at the forge's head in one and ahead of
/// it in the other. The forge's Clean at that head is about another commit for the clone ahead,
/// so the repo is read again, but on `Limits::mergeability_retry`'s backoff, never every round,
/// whichever clone is ahead: the clones reach the round in their order, so both are tried.
#[test]
fn two_clones_of_one_repo_on_different_tips_keep_the_backoff() {
    for ahead in ["alpha", "beta"] {
        assert_eq!(
            reads_with_one_clone_ahead(ahead),
            on_the_backoff(30),
            "the {ahead} clone ahead: read again on the backoff, not every round"
        );
    }
}

/// The minutes, over `minutes` unchanged rounds a minute apart, at which a repo whose last
/// read left one unsettled is read again: the ends of its backoff.
fn on_the_backoff(minutes: u64) -> Vec<u64> {
    let limits = Limits::default();
    let mut expected = Vec::new();
    let (mut wait, mut at) = (limits.mergeability_retry, 0);
    loop {
        at += wait.as_secs() / 60;
        if at > minutes {
            return expected;
        }
        expected.push(at);
        wait = (wait * 2).min(limits.mergeability_retry_cap);
    }
}

/// Repo `api` cloned in `alpha` and `beta`, branch `lane` at the forge's head in one and ahead
/// in `ahead`, read once Clean at that head: the minutes of 30 unchanged rounds that read it.
fn reads_with_one_clone_ahead(ahead: &str) -> Vec<u64> {
    const AHEAD: &str = "2222222222222222222222222222222222222222";
    let bench = Bench::over(&["lane"], true);
    let mut beta = listing(&["lane"]);
    for listed in &mut beta.folders {
        listed.folder.ws = "beta".into();
        listed.path = PathBuf::from(format!("{PLANE}/beta/api/lane"));
    }
    bench.watches.listed(Path::new(PLANE), "beta", &beta);
    bench.keep_open(&[("lane", 7)]);
    for ws in ["alpha", "beta"] {
        bench
            .merging
            .tip_in(ws, "lane", if ws == ahead { AHEAD } else { TIP });
    }
    bench.merging.says_at(&[(7, Mergeable::Clean, TIP)]);
    bench.hear(Vec::new());
    assert_eq!(bench.reads().len(), 1);
    let mut read_at = Vec::new();
    for minute in 1..=30 {
        let before = bench.reads().len();
        a_round_later(&bench, 1);
        if bench.reads().len() > before {
            read_at.push(minute);
        }
    }
    read_at
}
