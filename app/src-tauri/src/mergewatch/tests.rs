// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge watch** (C2, #8155): one thread per forge account, on T1's `VirtualClock`, reading
//! a fake forge's closed lists, counted in a scope the test hands it. No test here sleeps: each
//! waits for the watch to reach its wait (`VirtualClock::until_waiting`) and moves the clock.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_core::forge::backend::Priority;
use purlis_core::forge::budget::{self, HOURLY_ALLOWANCE, Meter, Time, Usage, VirtualClock};
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::{Asking, Closed, Polled};
use purlis_core::forge::{Account, Caller, ForgeError, Kind};
use purlis_core::forklock::counting::{self, Carried};
use purlis_core::sweep::sweeper::Listing;
use purlis_core::sweep::{Folder, ListedFolder};

use super::{CloneAt, Hears, Lists, MergeFocus, MergeWatches, Parts, Read};

/// The wall clock's start, in milliseconds since the epoch.
const START: u64 = 1_800_000_000_000;
const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

fn account(login: &str) -> Account {
    Account {
        kind: Kind::GitHub,
        host: "github.com".into(),
        login: login.into(),
    }
}

fn key(login: &str, path: &str) -> WatchKey {
    WatchKey {
        account: account(login),
        path: path.into(),
    }
}

/// One read the fake forge was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    path: String,
    priority: Priority,
    asking: Asking,
}

/// How the fake answers a repo's closed list.
type Answers = Box<dyn FnMut(&WatchKey) -> Read + Send>;

/// **A fake forge at the `Requests` level**: each closed list it answers by `answer`, counting
/// what it was sent, and an account's hour from `meter` where one is given.
struct Fake {
    sent: Mutex<Vec<Sent>>,
    answer: Mutex<Answers>,
    meter: Option<Arc<Meter>>,
}

impl Fake {
    fn answering(answer: impl FnMut(&WatchKey) -> Read + Send + 'static) -> Arc<Fake> {
        Arc::new(Fake {
            sent: Mutex::default(),
            answer: Mutex::new(Box::new(answer)),
            meter: None,
        })
    }

    /// A forge whose every list is one merged request of the repo itself.
    fn merging() -> Arc<Fake> {
        Self::answering(|_| Ok(Polled::Changed(vec![merged(7, "lane")])))
    }

    fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

impl Lists for Fake {
    fn closed(&self, key: &WatchKey, caller: &Caller, asking: Asking) -> Read {
        if let Some(meter) = &self.meter {
            // As the resolver's `Metered` admits it: a background read is held once the hour is
            // spent, and is then never sent.
            if let Err(held) = meter.admit(budget::admission(caller)) {
                return Err(ForgeError::new(held.said().to_string()));
            }
            meter.record(None);
        }
        self.sent.lock().unwrap().push(Sent {
            path: key.path.clone(),
            priority: caller.priority(),
            asking,
        });
        (self.answer.lock().unwrap())(key)
    }

    fn usage(&self, _account: &Account) -> Usage {
        self.meter.as_ref().map(|m| m.usage()).unwrap_or_default()
    }
}

fn merged(number: u64, branch: &str) -> Closed {
    Closed {
        number,
        head_ref: branch.into(),
        own: true,
        updated_at: "2026-12-01T10:00:00Z".parse().unwrap(),
    }
}

/// What the consumer heard: each repo and its read, said in a word.
type Heard = Arc<Mutex<Vec<(WatchKey, String)>>>;

fn said(read: &Read) -> String {
    match read {
        Ok(Polled::Changed(list)) => format!(
            "changed {}",
            list.iter()
                .map(|c| format!("#{} {}", c.number, c.head_ref))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Ok(Polled::Unchanged) => "unchanged".into(),
        Err(why) => format!("failed: {why}"),
    }
}

/// The watches under test, on a virtual clock, with every window shown.
struct Bench {
    clock: Arc<VirtualClock>,
    fake: Arc<Fake>,
    heard: Heard,
    shown: Arc<AtomicBool>,
    watches: Arc<MergeWatches>,
    scope: Carried,
}

/// Each clone resolves to its repo on its workspace's account: `alpha` and `beta` are octocat's,
/// `gamma` hubot's; the repo's path is `acme/<repo>`.
fn resolve(at: &CloneAt) -> Option<WatchKey> {
    let login = match at.ws.as_str() {
        "gamma" => "hubot",
        "nowhere" => return None,
        _ => "octocat",
    };
    Some(key(login, &format!("acme/{}", at.repo)))
}

impl Bench {
    fn over(fake: Arc<Fake>) -> Bench {
        Self::built(fake, Duration::from_secs(60))
    }

    fn built(fake: Arc<Fake>, floor: Duration) -> Bench {
        let clock = Arc::new(VirtualClock::new(START, 0));
        let heard: Heard = Arc::default();
        let shown = Arc::new(AtomicBool::new(true));
        let scope = counting::counted(counting::carried).0;
        let hears: Hears = {
            let heard = Arc::clone(&heard);
            Arc::new(move |key: &WatchKey, read: &Read| {
                heard.lock().unwrap().push((key.clone(), said(read)));
                0
            })
        };
        let watches = MergeWatches::new(Parts {
            time: Arc::clone(&clock) as Arc<dyn Time>,
            lists: Arc::clone(&fake) as Arc<dyn Lists>,
            hears,
            resolves: Arc::new(resolve),
            shown: {
                let shown = Arc::clone(&shown);
                Arc::new(move || shown.load(Ordering::SeqCst))
            },
            floor,
            counts: Some(scope.clone()),
        });
        Bench {
            clock,
            fake,
            heard,
            shown,
            watches,
            scope,
        }
    }

    fn clone_at(plane: &str, ws: &str, repo: &str) -> CloneAt {
        CloneAt {
            plane: PathBuf::from(plane),
            ws: ws.into(),
            repo: repo.into(),
        }
    }

    /// Waits until the watches' threads have begun `n` waits in all.
    fn waits(&self, n: usize) {
        self.clock.until_waiting(n);
    }

    /// Moves the clock `ms` on, and waits for the one watch to wait again.
    fn step(&self, ms: u64) {
        let begun = self.clock.waits_begun();
        self.clock.advance(ms);
        self.waits(begun + 1);
    }
}

/// A listing of workspace `ws` with `folders` folders in each of `repos`.
fn listing(ws: &str, repos: &[&str], folders: usize) -> Listing {
    Listing {
        at: "2026-12-01T10:00:00Z".parse().unwrap(),
        repos: repos.iter().map(|r| (*r).to_owned()).collect(),
        folders: repos
            .iter()
            .flat_map(|repo| {
                (0..folders).map(move |n| ListedFolder {
                    borrows_objects: false,
                    folder: Folder {
                        ws: ws.into(),
                        repo: (*repo).into(),
                        piece: format!("lane-{n}"),
                    },
                    branch: Some(format!("lane-{n}")),
                    path: PathBuf::from(format!("/p/{ws}/{repo}/lane-{n}")),
                    gone: false,
                    last_commit: None,
                })
            })
            .collect(),
    }
}

#[test]
fn two_projects_on_one_account_share_one_merge_watch() {
    // R-209: two held projects on one account, one MergeWatch, one Poller; a page naming a merged
    // request reaches the consumer with no prune run; another account gets its own.
    let bench = Bench::over(Fake::merging());
    bench.watches.focus(MergeFocus::Work);
    bench
        .watches
        .listed(Path::new("/one"), "alpha", &listing("alpha", &["api"], 2));
    bench.watches.listed(
        Path::new("/two"),
        "beta",
        &listing("beta", &["api", "site"], 1),
    );
    assert_eq!(
        bench.watches.watched(),
        BTreeMap::from([(
            account("octocat"),
            vec!["acme/api".to_owned(), "acme/site".to_owned()]
        )]),
        "one watch for the account, one read for the repo both projects have"
    );
    bench.waits(1);
    let heard = bench.heard.lock().unwrap().clone();
    assert!(
        heard.contains(&(key("octocat", "acme/api"), "changed #7 lane".into())),
        "the merged request reached the consumer: {heard:?}"
    );

    bench
        .watches
        .listed(Path::new("/three"), "gamma", &listing("gamma", &["api"], 1));
    assert_eq!(
        bench.watches.watched().len(),
        2,
        "a second account gets a watch of its own"
    );
}

#[test]
fn adding_and_forgetting_clones_adds_and_removes_watches() {
    // R-210's app side: a clone gains a watch with its first folder and loses it with its last;
    // a repo two projects read stays while either does; a project let go of reads nothing.
    let bench = Bench::over(Fake::merging());
    let watched = |b: &Bench| -> Vec<String> {
        b.watches
            .watched()
            .into_values()
            .flatten()
            .collect::<Vec<_>>()
    };
    bench.watches.listed(
        Path::new("/one"),
        "alpha",
        &listing("alpha", &["api", "site"], 1),
    );
    bench
        .watches
        .listed(Path::new("/two"), "beta", &listing("beta", &["api"], 1));
    assert_eq!(watched(&bench), ["acme/api", "acme/site"]);
    // site's last folder goes.
    let mut fewer = listing("alpha", &["api", "site"], 1);
    fewer.folders.retain(|one| one.folder.repo == "api");
    bench.watches.listed(Path::new("/one"), "alpha", &fewer);
    assert_eq!(watched(&bench), ["acme/api"]);
    bench.watches.let_go(Path::new("/one"), 0);
    assert_eq!(
        watched(&bench),
        ["acme/api"],
        "the other project still reads it"
    );
    bench.watches.let_go(Path::new("/two"), 0);
    assert!(bench.watches.watched().is_empty(), "no watch is left");
    bench
        .watches
        .listed(Path::new("/x"), "nowhere", &listing("nowhere", &["api"], 1));
    assert!(
        bench.watches.watched().is_empty(),
        "a clone with no account signed in on its forge is not watched"
    );
}

#[test]
fn the_merge_watch_wakes_only_at_next_due() {
    // R-213: an hour at a Work view's 60 s, on the virtual clock. Each wait waits for the next
    // due and no earlier; T6's wakeups equal the waits that came, one per next_due.
    let bench = Bench::over(Fake::merging());
    bench.watches.focus(MergeFocus::Work);
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    let first = bench.scope.snapshot();
    assert_eq!(bench.fake.count(), 1, "the first read is at once");
    for n in 1..=60u64 {
        assert_eq!(
            bench.clock.waiting_for(),
            [n * MINUTE],
            "the wait is for the next due, a minute after the last read"
        );
        bench.step(MINUTE);
        if n == 1 {
            // The positive control, in the same scope: one wake so far.
            assert_eq!(bench.scope.snapshot().since(&first).wakeups, 1);
        }
    }
    let tally = bench.scope.snapshot().since(&first);
    assert_eq!(bench.fake.count(), 61, "one read a minute for the hour");
    assert_eq!(tally.wakeups, 60, "a wake per next_due, and no other");
    assert_eq!(
        bench.clock.waits_begun(),
        61,
        "every wait begun but the one under way woke at its due"
    );
}

#[test]
fn each_prompt_source_makes_the_next_read_immediate() {
    // R-214: at 15 min a read is far off; the window shown, a Work view opening, a project opening
    // and a task's merge each read now. A push calls nothing, so it leaves next_due as it was.
    let bench = Bench::over(Fake::merging());
    bench.watches.focus(MergeFocus::Elsewhere);
    let api = Bench::clone_at("/one", "alpha", "api");
    bench.watches.watch_clone(api.clone());
    bench.waits(1);
    assert_eq!(bench.fake.count(), 1);
    let due = bench.clock.waiting_for();
    assert_eq!(due, [15 * MINUTE]);

    // A push: nothing in the merge watch hears of it.
    bench.clock.advance(2 * MINUTE);
    assert_eq!(bench.fake.count(), 1);
    assert_eq!(bench.clock.waiting_for(), due, "a push leaves the schedule");

    let sources: [(&str, &dyn Fn()); 5] = [
        ("the window shown", &|| {
            bench.shown.store(false, Ordering::SeqCst);
            bench.watches.window_focused();
            bench.shown.store(true, Ordering::SeqCst);
            bench.watches.window_focused();
        }),
        ("a Work view opening", &|| {
            bench.watches.focus(MergeFocus::Work);
            bench.watches.focus(MergeFocus::Elsewhere);
        }),
        ("a project opening", &|| {
            bench
                .watches
                .watch_clone(Bench::clone_at("/two", "beta", "api"))
        }),
        ("a task's merge", &|| bench.watches.prompt(&api)),
        ("a merge made on the forge", &|| {
            bench.watches.prompt_repo("acme/api")
        }),
    ];
    for (n, (source, prompt)) in sources.iter().enumerate() {
        // Past the prompt floor since the last.
        bench.clock.advance(MINUTE + SECOND);
        let before = bench.fake.count();
        let begun = bench.clock.waits_begun();
        prompt();
        bench.waits(begun + 1);
        assert_eq!(
            bench.fake.count(),
            before + 1,
            "{source} (#{n}) makes the next read immediate"
        );
    }
}

#[test]
fn focus_moving_while_a_window_is_shown_reads_nothing() {
    // R-214's other side: focus moving between windows, or back from another app, is not a
    // window shown again, and a focus told again is no change; only the tier's pace reads. With
    // no prompt floor, so a prompt made here would be a read.
    let bench = Bench::built(Fake::merging(), Duration::ZERO);
    bench.watches.focus(MergeFocus::Elsewhere);
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    let told = |what: &dyn Fn()| {
        let begun = bench.clock.waits_begun();
        what();
        bench.waits(begun + 1);
    };
    for _ in 0..3 {
        // A focus that prompts nothing wakes nothing, so the focus told after it is what ends
        // the loop's wait: a prompt made by either is read then.
        bench.watches.window_focused();
        told(&|| bench.watches.focus(MergeFocus::Elsewhere));
    }
    assert_eq!(bench.fake.count(), 1, "only the first read");
    told(&|| bench.watches.focus(MergeFocus::Work));
    assert_eq!(
        bench.fake.count(),
        2,
        "the control: a Work view opening reads"
    );
    told(&|| bench.watches.focus(MergeFocus::Work));
    assert_eq!(
        bench.fake.count(),
        2,
        "a Work view told again reads nothing"
    );
}

#[test]
fn a_hundred_prompts_in_a_minute_send_one_request() {
    // R-215: the first read at 0 s; a hundred prompts from 60 s to 119 s send one request, and a
    // prompt at 121 s, 61 s after the honoured one, sends a second.
    let bench = Bench::over(Fake::merging());
    bench.watches.focus(MergeFocus::Elsewhere);
    let api = Bench::clone_at("/one", "alpha", "api");
    bench.watches.watch_clone(api.clone());
    bench.waits(1);
    bench.clock.advance(MINUTE);
    let before = bench.fake.count();
    for n in 0..100u64 {
        let begun = bench.clock.waits_begun();
        bench.watches.prompt(&api);
        bench.waits(begun + 1);
        if n % 2 == 1 {
            bench.clock.advance(1_180);
        }
    }
    assert_eq!(
        bench.fake.count() - before,
        1,
        "one request for a hundred prompts"
    );
    bench.clock.advance(121 * SECOND - bench.clock.monotonic());
    let begun = bench.clock.waits_begun();
    bench.watches.prompt(&api);
    bench.waits(begun + 1);
    assert_eq!(
        bench.fake.count() - before,
        2,
        "a prompt a minute on sends a second"
    );
}

#[test]
fn the_merge_watch_sends_nothing_for_a_page_it_has_seen() {
    // R-533's prompt case, over the 60 s floor (C3.2 adds the page, cap and error cases): a
    // hundred prompts in a minute send one request, and that one asks if the page changed.
    let bench = Bench::over(Fake::answering(|_| Ok(Polled::Unchanged)));
    bench.watches.focus(MergeFocus::Elsewhere);
    let api = Bench::clone_at("/one", "alpha", "api");
    bench.watches.watch_clone(api.clone());
    bench.waits(1);
    bench.clock.advance(MINUTE);
    for _ in 0..100 {
        let begun = bench.clock.waits_begun();
        bench.watches.prompt(&api);
        bench.waits(begun + 1);
    }
    let sent = bench.fake.sent();
    assert_eq!(sent.len(), 2, "the first read and one prompted: {sent:?}");
    assert_eq!(
        sent.iter().map(|s| s.asking).collect::<Vec<_>>(),
        [Asking::Whole, Asking::IfChanged],
        "only the first in the watch's life asks for the whole page"
    );
}

#[test]
fn the_poll_interval_follows_the_focus_tier() {
    // R-227: an hour per tier, and the 4× stretch under the forge's floor.
    let in_an_hour = |focus: MergeFocus, below_floor: bool| -> usize {
        let clock_meter = Arc::new(VirtualClock::new(START, 0));
        let fake = if below_floor {
            let meter = Arc::new(Meter::new(&account("octocat"), clock_meter as _));
            meter.record(Some(&purlis_core::forge::transport::Reply {
                code: 0,
                out: String::new(),
                err: String::new(),
                status: Some(200),
                headers: vec![
                    ("x-ratelimit-limit".into(), "5000".into()),
                    ("x-ratelimit-remaining".into(), "900".into()),
                    ("x-ratelimit-resource".into(), "core".into()),
                ],
            }));
            Arc::new(Fake {
                sent: Mutex::default(),
                answer: Mutex::new(Box::new(|_| Ok(Polled::Unchanged))),
                meter: Some(meter),
            })
        } else {
            Fake::answering(|_| Ok(Polled::Unchanged))
        };
        let bench = Bench::over(fake);
        bench.watches.focus(focus);
        bench
            .watches
            .watch_clone(Bench::clone_at("/one", "alpha", "api"));
        bench.waits(1);
        while bench.clock.monotonic() < HOUR {
            match bench.clock.waiting_for().first() {
                Some(&at) if at < HOUR => bench.step(at - bench.clock.monotonic()),
                _ => break,
            }
        }
        bench.fake.count()
    };
    assert_eq!(in_an_hour(MergeFocus::Work, false), 60);
    assert_eq!(in_an_hour(MergeFocus::Workspace, false), 12);
    assert_eq!(in_an_hour(MergeFocus::Elsewhere, false), 4);
    assert_eq!(
        in_an_hour(MergeFocus::Hidden, false),
        0,
        "no read while hidden"
    );
    assert_eq!(
        in_an_hour(MergeFocus::Work, true),
        15,
        "under the forge's floor, each interval is four times as long"
    );
}

/// W3b (#735's fourth box): each focus the window can say is the poll's own, so a Work view
/// open, a workspace visible, any window shown and every window hidden each poll at their tier,
/// the last not at all.
#[test]
fn each_focus_the_window_says_is_its_poll_focus() {
    use purlis_core::forge::poll::Focus;
    assert_eq!(
        [
            MergeFocus::Work,
            MergeFocus::Workspace,
            MergeFocus::Elsewhere,
            MergeFocus::Hidden,
        ]
        .map(MergeFocus::poll),
        [
            Focus::WorkView,
            Focus::Visible,
            Focus::Background,
            Focus::Hidden,
        ]
    );
    assert_eq!(
        MergeFocus::Hidden.poll().base(),
        None,
        "hidden polls nothing"
    );
}

#[test]
fn merge_watch_focus_takes_effect_at_once() {
    // R-228, through the command: hidden ends reads from that moment; workspace prompts one.
    let bench = Bench::over(Fake::merging());
    let app = tauri::test::mock_builder()
        .manage(Arc::clone(&bench.watches))
        .build(tauri_context!(test = true))
        .expect("the app builds");
    let told = |focus| {
        tauri::async_runtime::block_on(super::merge_watch_focus(
            tauri::Manager::state(app.handle()),
            focus,
        ))
        .unwrap();
    };
    told(MergeFocus::Work);
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    bench.step(MINUTE);
    assert_eq!(bench.fake.count(), 2);
    let begun = bench.clock.waits_begun();
    told(MergeFocus::Hidden);
    bench.waits(begun + 1);
    assert_eq!(
        bench.clock.waiting_for(),
        [u64::MAX],
        "nothing is due while hidden"
    );
    // Two minutes a Work view would have read twice in.
    bench.clock.advance(2 * MINUTE);
    assert_eq!(bench.fake.count(), 2, "hiding ends reads at once");
    let begun = bench.clock.waits_begun();
    told(MergeFocus::Workspace);
    bench.waits(begun + 1);
    assert_eq!(
        bench.fake.count(),
        3,
        "showing the workspace reads at once, not 5 min after the last read"
    );
}

#[test]
fn a_merge_watch_is_hidden_until_a_window_says_otherwise() {
    // R-228, I-6: no focus sent, no read in an hour; after a Work view, the last window hidden
    // stops reads at once with no `hidden` sent.
    let bench = Bench::over(Fake::merging());
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    bench.clock.advance(HOUR);
    assert_eq!(bench.fake.count(), 0, "a new watch is hidden");

    let begun = bench.clock.waits_begun();
    bench.watches.focus(MergeFocus::Work);
    bench.waits(begun + 1);
    assert_eq!(bench.fake.count(), 1, "told a Work view, it reads");
    bench.shown.store(false, Ordering::SeqCst);
    for _ in 0..60 {
        let at = bench.clock.waiting_for()[0];
        if at == u64::MAX {
            break;
        }
        bench.step(at - bench.clock.monotonic());
    }
    assert_eq!(
        bench.fake.count(),
        1,
        "with every window hidden nothing is read, whatever the last focus said"
    );
}

#[test]
fn two_hundred_branches_send_one_request_and_a_spent_hour_holds_only_the_poll() {
    // R-229: 200 folders in one repo are one read per interval; once the hour is spent the poll
    // waits, and a person's by_head through the same meter is admitted. Every poll is background.
    let meter_clock = Arc::new(VirtualClock::new(START, 0));
    let meter = Arc::new(Meter::new(&account("octocat"), meter_clock.clone() as _));
    let fake = Arc::new(Fake {
        sent: Mutex::default(),
        answer: Mutex::new(Box::new(|_| Ok(Polled::Unchanged))),
        meter: Some(Arc::clone(&meter)),
    });
    let bench = Bench::over(fake);
    bench.watches.focus(MergeFocus::Work);
    bench
        .watches
        .listed(Path::new("/one"), "alpha", &listing("alpha", &["api"], 200));
    bench.waits(1);
    bench.step(MINUTE);
    bench.step(MINUTE);
    assert_eq!(
        bench.fake.count(),
        3,
        "one request a minute for 200 branches"
    );
    assert!(
        bench
            .fake
            .sent()
            .iter()
            .all(|s| s.priority == Priority::Background),
        "every poll is background"
    );

    for _ in 0..HOURLY_ALLOWANCE {
        meter.record(None);
    }
    assert!(meter.usage().spent());
    bench.step(MINUTE);
    assert_eq!(bench.fake.count(), 3, "a spent hour holds the poll");
    let waiting = bench.clock.waiting_for()[0];
    assert!(
        waiting >= HOUR - 2 * MINUTE,
        "the poll waits for the hour to turn: {waiting}"
    );
    let person = Caller::window().as_account(account("octocat"));
    assert!(
        meter.admit(budget::admission(&person)).is_ok(),
        "a person's by_head is admitted"
    );
    assert!(
        meter
            .admit(budget::admission(&person.clone().background()))
            .is_err(),
        "the poll's own is held"
    );
}

#[test]
fn an_unchanged_list_is_heard_as_unchanged_never_as_a_list_or_an_error() {
    // R-211's watch side: what C-17 says a forge with no closed list answers, Unchanged, reaches
    // the consumer as just that, never as an empty list (nothing merged) and never as an error.
    let bench = Bench::over(Fake::answering(|_| Ok(Polled::Unchanged)));
    bench.watches.focus(MergeFocus::Work);
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    bench.step(MINUTE);
    assert_eq!(
        bench.heard.lock().unwrap().clone(),
        [
            (key("octocat", "acme/api"), "unchanged".to_owned()),
            (key("octocat", "acme/api"), "unchanged".to_owned()),
        ]
    );
    assert_eq!(
        bench
            .fake
            .sent()
            .iter()
            .map(|s| s.asking)
            .collect::<Vec<_>>(),
        [Asking::Whole, Asking::IfChanged],
        "the first read asks whole, and the one after an Unchanged asks if it changed"
    );
}

#[test]
fn a_failed_read_is_handed_on_as_an_error_and_the_next_asks_whole() {
    // Fail closed: an error is never "nothing merged", and the read after it asks for the whole
    // page again, as the first in a watch's life does after a restart.
    let mut reads = 0;
    let bench = Bench::over(Fake::answering(move |_| {
        reads += 1;
        match reads {
            2 => Err(ForgeError::new("the forge did not answer".to_owned())),
            _ => Ok(Polled::Changed(vec![])),
        }
    }));
    bench.watches.focus(MergeFocus::Work);
    bench
        .watches
        .watch_clone(Bench::clone_at("/one", "alpha", "api"));
    bench.waits(1);
    bench.step(MINUTE);
    bench.step(MINUTE);
    bench.step(MINUTE);
    assert_eq!(
        bench
            .fake
            .sent()
            .iter()
            .map(|s| s.asking)
            .collect::<Vec<_>>(),
        [
            Asking::Whole,
            Asking::IfChanged,
            Asking::Whole,
            Asking::IfChanged
        ]
    );
    let heard = bench.heard.lock().unwrap().clone();
    assert_eq!(heard[1].1, "failed: the forge did not answer", "{heard:?}");
}

#[test]
fn the_merge_watch_uses_no_search_webhook_or_per_branch_poll() {
    // R-230 (review + grep): the merge watch's module asks the forge one thing, a repo's closed
    // list, and names no search endpoint, webhook relay or per-branch read; nothing that pushes
    // prompts it.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let watch = std::fs::read_to_string(root.join("mergewatch.rs")).unwrap();
    assert!(
        watch.contains(".recently_closed("),
        "the positive control: the closed list is what it reads"
    );
    let code: String = watch
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for banned in [
        "search/",
        "search_",
        "webhook",
        "hooks",
        "by_head",
        "fetch_remote",
        "pulls/",
        "graphql",
    ] {
        assert!(
            !code.to_ascii_lowercase().contains(banned),
            "the merge watch names {banned:?}"
        );
    }
    let calls = code.matches(".backend()").count();
    assert_eq!(calls, 1, "one forge call in the merge watch");
    for pushes in ["chatpush.rs", "pushes.rs"] {
        let Ok(text) = std::fs::read_to_string(root.join(pushes)) else {
            continue;
        };
        assert!(
            !text.contains("mergewatch"),
            "{pushes} prompts the merge watch"
        );
    }
}

/// **A test's merge watches** for a mock app that manages them: hidden, on a virtual clock, over
/// a forge that answers nothing changed.
pub(crate) fn for_a_test() -> Arc<MergeWatches> {
    Bench::over(Fake::answering(|_| Ok(Polled::Unchanged))).watches
}

/// **Merge watches for a sweeper's test** on `clock`: every clone is octocat's `acme/<repo>`,
/// read from a forge that answers nothing changed, and no focus is told, so nothing is read.
pub(crate) fn every_clone_as_octocat(clock: &Arc<VirtualClock>) -> Arc<MergeWatches> {
    every_clone_as(clock, account("octocat"))
}

/// [`every_clone_as_octocat`], every clone read as `account` on its forge.
pub(crate) fn every_clone_as(clock: &Arc<VirtualClock>, account: Account) -> Arc<MergeWatches> {
    MergeWatches::new(Parts {
        time: Arc::clone(clock) as Arc<dyn Time>,
        lists: Fake::answering(|_| Ok(Polled::Unchanged)),
        hears: Arc::new(|_: &WatchKey, _: &Read| 0),
        resolves: Arc::new(move |at: &CloneAt| {
            Some(WatchKey {
                account: account.clone(),
                path: format!("acme/{}", at.repo),
            })
        }),
        shown: Arc::new(|| true),
        floor: Duration::from_secs(60),
        counts: None,
    })
}

/// **An hour of GitHub rounds stays within the paced hour, mergeability reads and all**
/// (#8855, the #8988 review, R-533, R-229): thirty repos on one account at a Work view's pace,
/// each with 150 open requests kept, of which GitHub's read lists 100, one in Conflict and one
/// it has not worked out, and a closed list that changes every round, so each round reads how
/// its requests merge: the worst case. The watch paces each repo's possible read as a read of
/// its own, so its lists and the mergeability reads together send no more than
/// [`purlis_core::forge::poll::PACED`] in the hour, and no `by_head`.
#[test]
fn an_hour_of_github_rounds_stays_within_the_paced_hour_mergeability_reads_and_all() {
    use crate::mergeseen::MergesSeen;
    use crate::mergeseen::tests::{Asked, Merging, NoRequest};
    use purlis_core::finished::{CacheKey, Request};
    use purlis_core::forge::pr::Mergeable;
    const REPOS: usize = 30;
    const OPEN: usize = 150;
    const HOUR: u64 = 60 * MINUTE;

    let clock = Arc::new(VirtualClock::new(START, 0));
    let fake = Fake::merging();
    let merging = Merging::default();
    merging.says(Ok((1..=100)
        .map(|n| {
            let said = match n {
                1 => Mergeable::Conflicts,
                2 => Mergeable::Unknown,
                _ => Mergeable::Clean,
            };
            (n, said)
        })
        .collect()));
    let asked = Asked::default();
    let seen = MergesSeen::new(
        Arc::new(NoRequest(Arc::clone(&asked), merging.clone())),
        Arc::new(|_: &CloneAt| Ok(())),
        Arc::clone(&clock) as Arc<dyn Time>,
        purlis_core::sweep::Limits::default(),
    );
    let watches = MergeWatches::new(Parts {
        time: Arc::clone(&clock) as Arc<dyn Time>,
        lists: Arc::clone(&fake) as Arc<dyn Lists>,
        hears: seen.hears(),
        resolves: Arc::new(resolve),
        shown: Arc::new(|| true),
        floor: Duration::from_secs(60),
        counts: None,
    });
    seen.attach(&watches);
    let plane = Path::new("/p");
    let token = watches.holding(plane);
    let cache = watches.cache(plane);
    seen.handing(plane, Arc::new(|_, _| {}), Arc::clone(&cache));
    let repos: Vec<String> = (0..REPOS).map(|n| format!("r{n}")).collect();
    let names: Vec<&str> = repos.iter().map(String::as_str).collect();
    watches.listed(plane, "alpha", &listing("alpha", &names, OPEN));
    for repo in &repos {
        for n in 0..OPEN {
            cache.keep(
                CacheKey::new(
                    Kind::GitHub,
                    "github.com",
                    &format!("acme/{repo}"),
                    &format!("lane-{n}"),
                ),
                Request::open(n as u64 + 1),
            );
        }
    }

    // Hidden until told: its first wait is for nothing, and the focus ends it.
    clock.until_waiting(1);
    let begun = clock.waits_begun();
    watches.focus(MergeFocus::Work);
    clock.until_waiting(begun + 1);
    loop {
        let next = clock.waiting_for()[0];
        if next >= HOUR {
            break;
        }
        let begun = clock.waits_begun();
        clock.advance(next - clock.monotonic());
        clock.until_waiting(begun + 1);
    }

    let (lists, reads) = (fake.count(), merging.count());
    assert!(reads > 0, "the mergeability reads were made");
    assert!(
        lists + reads <= usize::try_from(purlis_core::forge::poll::PACED).unwrap(),
        "{lists} lists and {reads} mergeability reads in the hour"
    );
    assert_eq!(asked.lock().unwrap().len(), 0, "no by_head is sent");
    watches.let_go(plane, token);
}

/// **A Push's fresh read names the folders on the pushed branch** (#9505): those the project's
/// last listing has on it in that clone, and none that is gone or in another workspace.
#[test]
fn the_folders_on_a_pushed_branch_are_the_listings_on_that_branch() {
    let bench = Bench::over(Fake::merging());
    let mut listed = listing("alpha", &["api"], 2);
    listed.folders[1].gone = true;
    listed.folders[1].branch = Some("lane-0".into());
    bench.watches.listed(Path::new("/one"), "alpha", &listed);
    assert_eq!(
        bench
            .watches
            .folders_on(Path::new("/one"), "alpha", "api", "lane-0"),
        vec![Folder {
            ws: "alpha".into(),
            repo: "api".into(),
            piece: "lane-0".into(),
        }]
    );
    assert_eq!(
        bench
            .watches
            .folders_on(Path::new("/one"), "beta", "api", "lane-0"),
        Vec::new()
    );
}

/// #10650: with no window shown, only the repo a task waits on a request of is read, though no
/// folder of it is listed, and none is once nobody waits or the project is let go of.
#[test]
fn while_hidden_only_a_repo_a_task_waits_on_is_read_at_the_background_pace() {
    let bench = Bench::over(Fake::merging());
    let plane = Path::new("/one");
    let token = bench.watches.holding(plane);
    bench
        .watches
        .listed(plane, "alpha", &listing("alpha", &["api"], 1));
    let waits = |repos: &[&str]| {
        let clones = repos
            .iter()
            .map(|repo| Bench::clone_at("/one", "alpha", repo));
        bench.watches.waiting(plane, token, clones.collect());
    };
    bench.shown.store(false, Ordering::SeqCst);
    bench.watches.focus(MergeFocus::Hidden);
    let until_due = |at: u64| {
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while bench.clock.waiting_for() != [at] {
            assert!(
                std::time::Instant::now() < until,
                "{:?}",
                bench.clock.waiting_for()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    until_due(u64::MAX);
    assert_eq!(bench.fake.count(), 0, "nothing is read while hidden");

    waits(&["site"]);
    // Its first read comes within an interval, and then one an interval.
    bench.clock.advance(15 * MINUTE);
    let read = || -> Vec<String> { bench.fake.sent().into_iter().map(|s| s.path).collect() };
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while read().is_empty() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!read().is_empty() && read().iter().all(|path| path == "acme/site"));

    waits(&[]);
    until_due(u64::MAX);
    assert_eq!(
        bench
            .watches
            .watched()
            .into_values()
            .flatten()
            .collect::<Vec<_>>(),
        ["acme/api"],
        "the clone with no folder is watched no more"
    );

    waits(&["site"]);
    bench.watches.let_go(plane, token);
    assert!(bench.watches.watched().is_empty(), "let go of");
    waits(&["site"]);
    assert!(bench.watches.watched().is_empty(), "and told too late");
}
