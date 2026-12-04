// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a changed list makes due** (C3.1, #8166): the merge watch's consumer, told a repo's
//! read as the watch tells it, over merge watches on T1's `VirtualClock` that read nothing
//! themselves, a fake `by_head` and a fake fetch. Nothing here reaches a forge or a remote.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use purlis_core::finished::{CacheKey, Request};
use purlis_core::forge::backend::Priority;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::{Closed, Polled};
use purlis_core::forge::{Account, Caller, ForgeError, Kind};
use purlis_core::sweep::sweeper::Listing;
use purlis_core::sweep::{Folder, Limits, ListedFolder, Scope, Trigger};

use super::{Fetches, Heads, MergesSeen};
use crate::mergewatch::{CloneAt, MergeWatches};

const PLANE: &str = "/p/one";

/// One `by_head` the fake forge was sent: the branch and the caller's priority.
pub(crate) type Asked = Arc<Mutex<Vec<(String, Priority)>>>;

/// **A fake `by_head`**: every branch has no request, and each ask is counted.
pub(crate) struct NoRequest(pub(crate) Asked);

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
                folder: folder(branch),
                branch: Some((*branch).to_owned()),
                path: PathBuf::from(format!("{PLANE}/alpha/api/{branch}")),
                gone: false,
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
}

impl Bench {
    fn over(branches: &[&str], fetch_ok: bool) -> Bench {
        let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
        let watches = crate::mergewatch::tests::every_clone_as_octocat(&clock);
        let fetched = Fetched::default();
        let ok = Arc::new(Mutex::new(fetch_ok));
        let asked = Asked::default();
        let seen = MergesSeen::new(
            Arc::new(NoRequest(Arc::clone(&asked))),
            fetching(&fetched, &ok),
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
        self.cache
            .keep(Self::cache_key(branch), Request::Open { number: 1 });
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
            Some(Request::Open { number: 1 }),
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
        folder: Folder {
            ws: "alpha".into(),
            repo: "web".into(),
            piece: "side".into(),
        },
        branch: Some("side".to_owned()),
        path: PathBuf::from(format!("{PLANE}/alpha/web/side")),
        gone: false,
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
