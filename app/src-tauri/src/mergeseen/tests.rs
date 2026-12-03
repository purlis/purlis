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
use purlis_core::sweep::{Folder, ListedFolder, Scope, Trigger};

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

/// A fetch that counts each clone it fetches and answers `ok`.
fn fetching(fetched: &Fetched, ok: bool) -> Fetches {
    let fetched = Arc::clone(fetched);
    Arc::new(move |at: &CloneAt| {
        fetched.lock().unwrap().push(at.clone());
        if ok {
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
/// each of `branches`, its sweeper's triggers recorded.
struct Bench {
    seen: Arc<MergesSeen>,
    watches: Arc<MergeWatches>,
    fetched: Fetched,
    handed: Handed,
}

impl Bench {
    fn over(branches: &[&str], fetch_ok: bool) -> Bench {
        let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
        let watches = crate::mergewatch::tests::every_clone_as_octocat(&clock);
        let fetched = Fetched::default();
        let seen = MergesSeen::new(
            Arc::new(NoRequest(Asked::default())),
            fetching(&fetched, fetch_ok),
        );
        seen.attach(&watches);
        let handed = Handed::default();
        {
            let handed = Arc::clone(&handed);
            seen.handing(
                Path::new(PLANE),
                Arc::new(move |trigger, scope| handed.lock().unwrap().push((trigger, scope))),
            );
        }
        watches.listed(Path::new(PLANE), "alpha", &listing(branches));
        Bench {
            seen,
            watches,
            fetched,
            handed,
        }
    }

    fn hear(&self, list: Vec<Closed>) {
        self.seen.heard(&octocat_api(), &Ok(Polled::Changed(list)));
    }

    fn cache_key(branch: &str) -> CacheKey {
        CacheKey::new(Kind::GitHub, "github.com", "acme/api", branch)
    }

    fn keep(&self, branch: &str) {
        self.watches
            .cache(Path::new(PLANE))
            .keep(Self::cache_key(branch), Request::Open { number: 1 });
    }

    fn answer(&self, branch: &str) -> Option<Request> {
        self.watches
            .cache(Path::new(PLANE))
            .answer(&Self::cache_key(branch))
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
    let bench = Bench::over(&["first", "old", "forked", "new", "lane"], true);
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

    // An entry not newer than the watermark, a fork's entry with a folder's branch as its head
    // ref, a prefix of a folder's branch, and one new own entry.
    bench.hear(vec![
        closed(2, "old", true, "2026-12-01T09:00:00Z"),
        closed(1, "first", true, "2026-12-01T10:00:00Z"),
        closed(3, "forked", false, "2026-12-01T11:00:00Z"),
        closed(4, "la", true, "2026-12-01T11:00:00Z"),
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
    for branch in ["first", "new", "la", "lane"] {
        assert_eq!(
            bench.answer(branch),
            None,
            "no list entry is kept as {branch}'s answer"
        );
    }

    // The same page heard again makes nothing due.
    bench.hear(vec![closed(5, "new", true, "2026-12-01T11:00:00Z")]);
    assert_eq!(bench.handed().len(), 2, "{:?}", bench.handed());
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
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mergeseen.rs"))
            .unwrap();
    assert!(
        !source.contains("fetch_ref"),
        "a merge is fetched by the remote, never by a ref"
    );

    // A failing fetch is counted, and all three stay due, handed nowhere.
    let failing = Bench::over(&["one", "two", "three"], false);
    failing.hear(three());
    assert_eq!(failing.fetches(), 1);
    assert_eq!(failing.seen.fetch_failures(), 1, "the failure is counted");
    let mut due = failing.seen.due();
    due.sort();
    assert_eq!(due, [folder("one"), folder("three"), folder("two")]);
    assert!(failing.handed().is_empty(), "{:?}", failing.handed());

    // The repo's next read, though nothing changed, fetches for them again.
    failing.seen.heard(&octocat_api(), &Ok(Polled::Unchanged));
    assert_eq!(failing.fetches(), 2, "the next read fetches again");
    assert_eq!(failing.seen.fetch_failures(), 2);
    assert_eq!(failing.seen.due().len(), 3, "and they stay due");
}
