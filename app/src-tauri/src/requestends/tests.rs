// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How the requests tasks wait on are read** (#10650), on the virtual clock: what the reader
//! makes of each list and confirmation, and the merge watch, its consumer and the reader over
//! GitHub's fake (`crates/fake-forge`), asked in-process, with every request it was sent
//! counted. What the end does to a task is `planes::tests::request_ends`.

use std::path::Path;
use std::time::Duration;

use fake_forge::FakeForge;
use purlis_core::forge::budget::{Time, Usage, VirtualClock};
use purlis_core::forge::pr::Asking;
use purlis_core::forge::{Account, Caller, Forge, Kind, poll};
use serde_json::json;

use super::*;
use crate::mergeholds::journey::OverTheFake;
use crate::mergeseen::{Heads, MergesSeen};
use crate::mergewatch::{Lists, MergeWatches, Parts, Read};

const PLANE: &str = "/plane";

/// A project's waiting tasks, and each it was told ended, in order. One that ended waits no more.
#[derive(Default)]
struct Tasks {
    waiting: Mutex<Vec<Waits>>,
    ended: Mutex<Vec<(u32, How)>>,
    /// Those told that their request is open.
    open: Mutex<Vec<u32>>,
    /// Whether they waited before the app started.
    restored: std::sync::atomic::AtomicBool,
}

impl Tasks {
    /// A task on each of `requests`, numbered from 1.
    fn on(requests: &[u64]) -> Arc<Tasks> {
        let tasks = Arc::<Tasks>::default();
        for request in requests {
            tasks.starts(*request);
        }
        tasks
    }

    fn starts(&self, request: u64) {
        let mut waiting = lock(&self.waiting);
        let task = u32::try_from(waiting.len()).unwrap() + 1;
        waiting.push(Waits {
            ws: "alpha".into(),
            repo: "app".into(),
            task,
            request,
        });
    }

    fn ended(&self) -> Vec<(u32, How)> {
        lock(&self.ended).clone()
    }
}

impl Waiting for Tasks {
    fn waiting(&self) -> Vec<Waits> {
        lock(&self.waiting).clone()
    }

    fn ended(&self, one: &Waits, path: &str, how: How) {
        assert_eq!(path, "acme/app");
        lock(&self.waiting).retain(|it| it != one);
        lock(&self.ended).push((one.task, how));
    }

    fn still_open(&self, one: &Waits) {
        lock(&self.open).push(one.task);
    }

    fn waited_before(&self, _one: &Waits) -> bool {
        self.restored.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn app_on_github() -> WatchKey {
    WatchKey {
        account: Account {
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
        },
        path: "acme/app".into(),
    }
}

/// A list naming `closed`, each from the branch `lane`.
fn naming(closed: &[u64]) -> Polled<Vec<Closed>> {
    Polled::Changed(
        closed
            .iter()
            .map(|number| Closed {
                number: *number,
                head_ref: "lane".into(),
                own: true,
                updated_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            })
            .collect(),
    )
}

/// `reader` hears `polled`, each confirmation answered by `state`: how many it left to ask of,
/// and the requests it asked of.
fn hears(
    reader: &Reader,
    tasks: &Arc<Tasks>,
    polled: &Polled<Vec<Closed>>,
    state: impl Fn(u64) -> Result<State, ForgeError>,
) -> (u32, Vec<u64>) {
    let asked = Mutex::new(Vec::new());
    let waiting = tasks
        .waiting()
        .into_iter()
        .map(|one| (Arc::clone(tasks) as Arc<dyn Waiting>, one))
        .collect();
    let left = reader.heard(&app_on_github(), polled, waiting, &|number| {
        lock(&asked).push(number);
        state(number)
    });
    (left, asked.into_inner().unwrap())
}

fn merged(_: u64) -> Result<State, ForgeError> {
    Ok(State::Merged { commit: None })
}

#[test]
fn a_request_the_list_names_is_confirmed_once_and_ends_every_task_that_waits_on_it() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7, 7, 8]));

    let (left, asked) = hears(&reader, &tasks, &naming(&[7, 9]), merged);

    assert_eq!((left, asked), (0, vec![7]), "nobody waits on 9");
    assert_eq!(tasks.ended(), [(1, How::Merged), (2, How::Merged)]);
}

#[test]
fn a_request_closed_without_merging_ends_its_task_too() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7]));
    hears(&reader, &tasks, &naming(&[7]), |_| Ok(State::Closed));
    assert_eq!(tasks.ended(), [(1, How::Closed)]);
}

/// Two requests from one branch, the newer closed: only the task on the closed one ends, and the
/// older request's is not asked of.
#[test]
fn a_newer_closed_request_from_the_same_branch_ends_no_task_on_the_older_open_one() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7, 8]));
    let (_, asked) = hears(&reader, &tasks, &naming(&[8]), |_| Ok(State::Closed));
    assert_eq!(asked, [8]);
    assert_eq!(tasks.ended(), [(2, How::Closed)]);
}

#[test]
fn an_answer_that_was_not_read_keeps_the_task_waiting_and_is_asked_for_again() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7]));
    let unread = |_| Err(ForgeError::new("the forge did not answer".to_owned()));

    assert_eq!(hears(&reader, &tasks, &naming(&[7]), unread), (1, vec![7]));
    assert_eq!(tasks.ended(), []);
    assert_eq!(reader.unsettled(&app_on_github()), 1);

    // A later list may have moved past it.
    assert_eq!(hears(&reader, &tasks, &naming(&[40]), merged), (0, vec![7]));
    assert_eq!(tasks.ended(), [(1, How::Merged)]);
    assert_eq!(reader.unsettled(&app_on_github()), 0);
}

#[test]
fn a_request_the_forge_says_is_open_keeps_its_task_waiting() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7]));
    let (left, asked) = hears(&reader, &tasks, &naming(&[7]), |_| Ok(State::Open));
    assert_eq!((left, asked), (0, vec![7]));
    assert_eq!(tasks.ended(), []);
}

/// #11059: what was heard of it before is not so any more.
#[test]
fn every_task_on_a_request_the_forge_says_is_open_is_told_so() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7, 8, 7]));
    hears(&reader, &tasks, &naming(&[7, 8]), |number| {
        Ok(if number == 7 {
            State::Open
        } else {
            State::Closed
        })
    });
    assert_eq!(*lock(&tasks.open), [1, 3]);
    assert_eq!(tasks.ended(), [(2, How::Closed)]);
}

/// A stale "open", or an end the task could not take yet (#10653): a later list has moved past
/// the request, and it is asked of again until no task waits on it.
#[test]
fn a_request_a_list_named_once_is_asked_of_until_its_task_ends_though_later_lists_drop_it() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7]));
    hears(&reader, &tasks, &naming(&[7]), |_| Ok(State::Open));

    let (_, asked) = hears(&reader, &tasks, &naming(&[40]), merged);
    assert_eq!(asked, [7]);
    assert_eq!(tasks.ended(), [(1, How::Merged)]);

    let (_, asked) = hears(&reader, &tasks, &Polled::Unchanged, merged);
    assert_eq!(asked, Vec::<u64>::new(), "no task waits on it any more");
}

#[test]
fn a_task_that_starts_to_wait_after_its_request_was_listed_ends_at_an_unchanged_read() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[]));
    assert_eq!(
        hears(&reader, &tasks, &naming(&[7]), merged).1,
        Vec::<u64>::new()
    );
    tasks.starts(7);
    hears(&reader, &tasks, &Polled::Unchanged, merged);
    assert_eq!(tasks.ended(), [(1, How::Merged)]);
}

/// The fake forge, as the watch lists it and the consumer asks it.
struct OnTheFake(Arc<OverTheFake>);

impl OnTheFake {
    fn backend(&self, key: &WatchKey) -> Box<dyn purlis_core::forge::backend::ForgeBackend> {
        let forge = Forge {
            kind: key.account.kind,
            host: key.account.host.clone(),
        };
        forge.backend_over(self.0.clone())
    }
}

impl Lists for OnTheFake {
    fn closed(&self, key: &WatchKey, caller: &Caller, asking: Asking) -> Read {
        self.backend(key).recently_closed(caller, &key.path, asking)
    }

    fn usage(&self, _account: &Account) -> Usage {
        Usage::default()
    }
}

impl Heads for OnTheFake {
    fn newest(
        &self,
        key: &WatchKey,
        caller: &Caller,
        branch: &str,
    ) -> Result<Option<purlis_core::forge::pr::Request>, ForgeError> {
        self.backend(key).by_head(caller, &key.path, branch)
    }

    fn mergeability(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<Vec<purlis_core::forge::pr::Merging>, ForgeError> {
        self.backend(key).open_mergeability(caller, &key.path)
    }

    fn state(&self, key: &WatchKey, caller: &Caller, number: u64) -> Result<State, ForgeError> {
        self.backend(key)
            .state(caller, &key.path, &by_number(number))
    }
}

const BACKGROUND_MS: u64 = 15 * 60 * 1_000;

/// **The watch over the fake, with no window shown**: a project whose clone `app` has no folder
/// listed, and whose tasks wait on requests of `acme/app`.
struct Hidden {
    _dir: tempfile::TempDir,
    fake: Arc<FakeForge>,
    over: Arc<OverTheFake>,
    clock: Arc<VirtualClock>,
    watches: Arc<MergeWatches>,
    _seen: Arc<MergesSeen>,
    tasks: Arc<Tasks>,
    token: u64,
}

impl Hidden {
    fn new() -> Hidden {
        let dir = tempfile::tempdir().unwrap();
        let fake = FakeForge::new(&std::fs::canonicalize(dir.path()).unwrap());
        let over = Arc::new(OverTheFake(fake.clone()));
        let clock = Arc::new(VirtualClock::new(1_800_000_000_000, 0));
        let seen = MergesSeen::reading(
            Arc::new(OnTheFake(over.clone())),
            Arc::new(|_: &CloneAt| Ok(())),
            Arc::new(|_: &CloneAt, _: &[&str]| BTreeMap::new()),
            Arc::clone(&clock) as Arc<dyn Time>,
            purlis_core::sweep::Limits::default(),
        );
        let watches = MergeWatches::new(Parts {
            time: Arc::clone(&clock) as Arc<dyn Time>,
            lists: Arc::new(OnTheFake(over.clone())),
            hears: seen.hears(),
            resolves: Arc::new(|_: &CloneAt| Some(app_on_github())),
            shown: Arc::new(|| false),
            floor: Duration::from_secs(60),
            counts: None,
        });
        seen.attach(&watches);
        let plane = Path::new(PLANE);
        let token = watches.holding(plane);
        let registered = seen.handing(plane, Arc::new(|_, _| {}), watches.cache(plane));
        let tasks = Arc::<Tasks>::default();
        seen.waited_by(plane, registered, Arc::clone(&tasks) as Arc<dyn Waiting>);
        Hidden {
            _dir: dir,
            fake,
            over,
            clock,
            watches,
            _seen: seen,
            tasks,
            token,
        }
    }

    /// An open request into main from a branch of its own.
    fn a_request(&self) -> u64 {
        self.fake
            .push_from_elsewhere("lane", "lane.rs", "fn lane() {}\n");
        let body = json!({"head": "lane", "base": "main", "title": "Add the lane"});
        let url = "https://api.github.com/repos/acme/app/pulls";
        let (status, out) = self.over.ask("POST", url, Some(&body));
        assert_eq!(status, 201, "{out}");
        let made: serde_json::Value = serde_json::from_str(&out).unwrap();
        let number = made["number"].as_u64().unwrap();
        // The fake works out that it merges at the first read after its clock moves.
        self.over.ask("GET", &format!("{url}/{number}"), None);
        self.fake.clock().advance(Duration::from_secs(1));
        self.over.ask("GET", &format!("{url}/{number}"), None);
        number
    }

    fn merges(&self, number: u64) {
        let url = format!("https://api.github.com/repos/acme/app/pulls/{number}/merge");
        let (status, out) = self.over.ask("PUT", &url, Some(&json!({})));
        assert_eq!(status, 200, "{out}");
    }

    /// `tasks` tasks wait on request `number`, the watch is told, and it has made its first read.
    fn waits_on(&self, number: u64, tasks: usize) {
        for _ in 0..tasks {
            self.tasks.starts(number);
        }
        self.fake.seen().clear();
        let clone = CloneAt {
            plane: PLANE.into(),
            ws: "alpha".into(),
            repo: "app".into(),
        };
        self.watches
            .waiting(Path::new(PLANE), self.token, BTreeSet::from([clone]));
        self.until_due_at(BACKGROUND_MS);
    }

    /// Holds the test until the watch waits for `at` and nothing else: what it read is done with.
    fn until_due_at(&self, at: u64) {
        loop {
            let begun = self.clock.waits_begun();
            if self.clock.waiting_for() == [at] {
                break;
            }
            self.clock.until_waiting(begun + 1);
        }
    }

    /// One [`poll::BACKGROUND`] passes, and the watch has made its read.
    fn an_interval_passes(&self) {
        assert_eq!(poll::BACKGROUND, Duration::from_millis(BACKGROUND_MS));
        self.clock.advance(BACKGROUND_MS);
        self.until_due_at(self.clock.monotonic() + BACKGROUND_MS);
    }

    /// What the forge was sent: its closed lists, and everything else.
    fn sent(&self) -> (usize, Vec<String>) {
        let seen = self.fake.seen();
        let (lists, others): (Vec<_>, Vec<_>) = seen
            .iter()
            .map(|one| format!("{} {}", one.method, one.url))
            .partition(|one| one.contains("/pulls?") && one.contains("state=closed"));
        (lists.len(), others)
    }
}

#[test]
fn a_request_merged_while_no_window_is_shown_ends_its_task_within_one_background_interval() {
    purlis_core::unsteered!();
    let hidden = Hidden::new();
    let number = hidden.a_request();
    hidden.waits_on(number, 1);
    assert_eq!(hidden.tasks.ended(), [], "it is open");
    hidden.merges(number);

    hidden.an_interval_passes();

    assert_eq!(hidden.tasks.ended(), [(1, How::Merged)]);
}

/// R-207: a list an interval and a confirmation a closed request, whatever number of tasks wait.
#[test]
fn the_forge_is_asked_as_often_for_sixteen_waiting_tasks_as_for_one() {
    purlis_core::unsteered!();
    for tasks in [1, 16] {
        let hidden = Hidden::new();
        let number = hidden.a_request();
        hidden.waits_on(number, tasks);
        hidden.an_interval_passes();
        assert_eq!(hidden.sent(), (2, vec![]), "{tasks} waiting: lists alone");

        hidden.merges(number);
        hidden.fake.seen().clear();
        hidden.an_interval_passes();
        hidden.an_interval_passes();

        let confirmed = format!("GET https://api.github.com/repos/acme/app/pulls/{number}");
        assert_eq!(
            hidden.sent(),
            (2, vec![confirmed]),
            "{tasks} waiting: one confirmation"
        );
        assert_eq!(hidden.tasks.ended().len(), tasks);
    }
}

/// R-153, R-209: neither a request put in its merge queue nor one that left it ends its task,
/// and the merge the queue makes does.
#[test]
fn only_the_merge_a_queue_makes_ends_a_task_and_not_entering_or_leaving_it() {
    purlis_core::unsteered!();
    let hidden = Hidden::new();
    hidden.fake.merge_queue().require("main");
    let number = hidden.a_request();
    hidden.waits_on(number, 1);

    hidden.fake.merge_queue().enqueue(number).expect("queued");
    hidden.an_interval_passes();
    assert_eq!(hidden.tasks.ended(), [], "queued");

    hidden.fake.merge_queue().dequeue(number).expect("it left");
    hidden.an_interval_passes();
    assert_eq!(hidden.tasks.ended(), [], "it left the queue");

    hidden.fake.merge_queue().enqueue(number).expect("queued");
    for _ in 0..4 {
        hidden.fake.clock().advance(Duration::from_secs(60));
        let _ = hidden.fake.merge_queue().entries("main");
    }
    hidden.an_interval_passes();
    assert_eq!(hidden.tasks.ended(), [(1, How::Merged)]);
}

/// A merge made through purlis prompts the repo's read (`mergeholds`' press calls
/// [`MergeWatches::prompt_repo`]): the task ends then, not an interval later.
#[test]
fn a_merge_made_through_purlis_ends_the_task_at_the_prompted_read() {
    purlis_core::unsteered!();
    let hidden = Hidden::new();
    let number = hidden.a_request();
    hidden.waits_on(number, 1);
    hidden.merges(number);
    hidden.clock.advance(61_000);

    hidden.watches.prompt_repo("acme/app");

    hidden.until_due_at(61_000 + BACKGROUND_MS);
    assert_eq!(hidden.tasks.ended(), [(1, How::Merged)]);
}

/// Asked of for the launch alone, which no list ever named: "open" settles it, and only a list that
/// names it has it asked of again (Q-M14). A read that failed settles nothing.
#[test]
fn a_restored_tasks_open_request_is_read_once_and_again_only_once_a_list_names_it() {
    let (reader, tasks) = (Reader::default(), Tasks::on(&[7]));
    tasks
        .restored
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let open = |_| Ok(State::Open);

    let failed = |_| Err(ForgeError::new("the forge did not answer".to_owned()));
    assert_eq!(hears(&reader, &tasks, &naming(&[]), failed), (1, vec![7]));
    assert_eq!(hears(&reader, &tasks, &naming(&[]), open), (0, vec![7]));
    for polled in [naming(&[]), Polled::Unchanged, naming(&[40])] {
        assert_eq!(hears(&reader, &tasks, &polled, open), (0, vec![]));
    }

    // A stale "open" of one a list named is asked of again, as any other.
    assert_eq!(hears(&reader, &tasks, &naming(&[7]), open), (0, vec![7]));
    assert_eq!(hears(&reader, &tasks, &naming(&[40]), merged).1, [7]);
    assert_eq!(tasks.ended(), [(1, How::Merged)]);
}
