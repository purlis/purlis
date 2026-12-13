// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The item cache's fill** (W3a, #735): each round over a fake backend that answers what a
//! test scripts and keeps what it was asked, into an item cache in a temporary folder.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use purlis_core::forge::backend::{
    About, Issues, ItemPage, LIST_PAGES, MILESTONE_PAGES, MilestoneProgress, Milestones, Priority,
    PushProtection, Since, Visibility,
};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::Polled;
use purlis_core::forge::{Account, Caller, ForgeError, Kind};
use purlis_core::work::State;
use purlis_core::work::TrackerKey;
use purlis_core::work::cache::{Cached, ItemCache, MilestoneCount, Place, Rights};

use super::{Fill, Reads};
use crate::mergewatch::Hears;

/// The wall clock, in milliseconds since the epoch: 2027-01-15T08:00:00Z.
const START: u64 = 1_800_000_000_000;

fn key(kind: Kind, host: &str, path: &str) -> WatchKey {
    WatchKey {
        account: Account {
            kind,
            host: host.into(),
            login: "octocat".into(),
        },
        path: path.into(),
    }
}

fn api() -> WatchKey {
    key(Kind::GitHub, "github.com", "acme/api")
}

fn place() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

fn issue(number: u64, state: State, at: &str) -> Cached {
    Cached {
        key: TrackerKey::github("github.com", "acme/api", number).unwrap(),
        title: format!("#{number}"),
        state,
        labels: Vec::new(),
        milestone: None,
        assignees: Vec::new(),
        updated_at: at.parse().unwrap(),
        url: format!("https://github.com/acme/api/issues/{number}"),
    }
}

fn page(items: Vec<Cached>, cursor: &str, more: bool, skipped: usize) -> ItemPage {
    ItemPage {
        items,
        cursor: cursor.into(),
        more,
        skipped,
    }
}

fn about(push: bool, triage: bool) -> About {
    About {
        visibility: Visibility::Private,
        issues: Issues::Open,
        push_protection: PushProtection::Unknown,
        can_push: Some(push),
        can_triage: Some(triage),
        uploads_need_sign_in: None,
    }
}

/// What a round asked the fake: which read, of which repo, from where, as whom.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    About {
        path: String,
        account: Option<Account>,
        priority: Priority,
    },
    List {
        path: String,
        since: String,
        account: Option<Account>,
        priority: Priority,
    },
}

/// **A fake backend**: each listing answers the next of `pages` (a refusal once they run out),
/// each repo read `rights`, or a refusal where there are none, and each milestone read
/// `milestones` (none at first), or a refusal where it is `None`, counted in `milestone_reads`.
struct Fake {
    pages: Mutex<VecDeque<Result<ItemPage, ForgeError>>>,
    rights: Option<About>,
    milestones: Mutex<Option<Milestones>>,
    milestone_reads: Mutex<u32>,
    asked: Mutex<Vec<Asked>>,
    _turn: Turn,
}

/// **One fake at a time in this module**: each test's fill logs through the same line, and a
/// test that reads what was logged (`logged`) can miss it while another test's thread meets
/// that line with no subscriber (tokio-rs/tracing#2874). A fake holds the turn while it lives.
struct Turn;

static TAKEN: Mutex<bool> = Mutex::new(false);
static FREED: std::sync::Condvar = std::sync::Condvar::new();

impl Turn {
    fn take() -> Turn {
        let mut taken = TAKEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *taken {
            taken = FREED
                .wait(taken)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *taken = true;
        Turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *TAKEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
        FREED.notify_one();
    }
}

impl Fake {
    fn new(rights: Option<About>, pages: Vec<Result<ItemPage, ForgeError>>) -> Arc<Fake> {
        Arc::new(Fake {
            pages: Mutex::new(pages.into()),
            rights,
            milestones: Mutex::new(Some(Milestones {
                listed: Vec::new(),
                cut: false,
            })),
            milestone_reads: Mutex::default(),
            asked: Mutex::default(),
            _turn: Turn::take(),
        })
    }

    fn asked(&self) -> Vec<Asked> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

impl Reads for Fake {
    fn about(&self, key: &WatchKey, caller: &Caller) -> Result<About, ForgeError> {
        self.asked.lock().unwrap().push(Asked::About {
            path: key.path.clone(),
            account: caller.account().cloned(),
            priority: caller.priority(),
        });
        self.rights
            .ok_or_else(|| ForgeError::new("the fake reads no repo".to_owned()))
    }

    fn list(
        &self,
        key: &WatchKey,
        caller: &Caller,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        let since = match since {
            Since::First { now } => format!("first {now}"),
            Since::Cursor(cursor) => cursor.to_owned(),
        };
        self.asked.lock().unwrap().push(Asked::List {
            path: key.path.clone(),
            since,
            account: caller.account().cloned(),
            priority: caller.priority(),
        });
        self.pages.lock().unwrap().pop_front().unwrap_or_else(|| {
            Err(ForgeError::new(format!(
                "purlis does not list the items of {} on this forge yet",
                key.path
            )))
        })
    }

    fn milestones(&self, _key: &WatchKey, _caller: &Caller) -> Result<Milestones, ForgeError> {
        *self.milestone_reads.lock().unwrap() += 1;
        self.milestones
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| ForgeError::new("the fake reads no milestone".to_owned()))
    }
}

fn fill_over(fake: &Arc<Fake>) -> (tempfile::TempDir, Arc<Fill>) {
    let dir = tempfile::tempdir().unwrap();
    let fill = Fill::new(
        ItemCache::at(dir.path()),
        Arc::clone(fake) as Arc<dyn Reads>,
        Arc::new(VirtualClock::new(START, 0)),
    );
    (dir, fill)
}

fn held(dir: &tempfile::TempDir, place: &Place) -> purlis_core::work::cache::Held {
    ItemCache::at(dir.path()).read(place).unwrap()
}

fn numbers(held: &purlis_core::work::cache::Held) -> Vec<String> {
    held.items()
        .iter()
        .map(|item| item.key.as_str().to_owned())
        .collect()
}

/// Ruling P5: a repo's first round is the bounded first fill, from the clock's own now, and
/// every later round reads only from the cursor the cache keeps.
#[test]
fn a_repos_first_round_is_the_first_fill_and_each_later_one_reads_from_its_cursor() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(
                vec![
                    issue(1, State::Open, "2026-01-01T00:00:00Z"),
                    issue(2, State::Closed, "2026-12-01T00:00:00Z"),
                ],
                "2026-12-01T00:00:00Z",
                false,
                0,
            )),
            Ok(page(
                vec![issue(2, State::Open, "2027-01-15T07:00:00Z")],
                "2027-01-15T07:00:00Z",
                false,
                0,
            )),
        ],
    );
    let (dir, fill) = fill_over(&fake);

    assert_eq!(
        fill.round(&api()),
        1 + milestone_pages(),
        "a page of changes is the next round's read, and its milestones' counts"
    );
    let me = Some(api().account);
    assert_eq!(
        fake.asked(),
        [
            Asked::About {
                path: "acme/api".into(),
                account: me.clone(),
                priority: Priority::Background,
            },
            Asked::List {
                path: "acme/api".into(),
                since: "first 2027-01-15T08:00:00Z".into(),
                account: me.clone(),
                priority: Priority::Background,
            },
        ],
        "the repo read and the first fill, each as the person, in the background"
    );
    let first = held(&dir, &place());
    assert_eq!(first.cursor(), Some("2026-12-01T00:00:00Z"));
    assert_eq!(
        numbers(&first),
        [
            "github:github.com/acme/api#1",
            "github:github.com/acme/api#2"
        ]
    );

    assert_eq!(fill.round(&api()), 1 + milestone_pages());
    assert_eq!(
        fake.asked(),
        [Asked::List {
            path: "acme/api".into(),
            since: "2026-12-01T00:00:00Z".into(),
            account: me,
            priority: Priority::Background,
        }],
        "the rights are read once a run, and the items from the cursor"
    );
    let later = held(&dir, &place());
    assert_eq!(later.cursor(), Some("2027-01-15T07:00:00Z"));
    assert_eq!(later.items().len(), 2, "a later page keeps the rest");
    assert_eq!(
        later.items()[1].state,
        State::Open,
        "and updates what it names"
    );
}

/// c9, c12: the repo read the fill makes keeps the person's rights beside the items, for the
/// Work view's controls (#738).
#[test]
fn the_repo_read_keeps_the_persons_rights_beside_its_items() {
    let fake = Fake::new(
        Some(about(false, true)),
        vec![Ok(page(Vec::new(), "2026-10-17T08:00:00Z", false, 0))],
    );
    let (dir, fill) = fill_over(&fake);
    fill.round(&api());
    assert_eq!(
        held(&dir, &place()).rights(),
        Some(Rights {
            push: Some(false),
            triage: Some(true),
        })
    );
    assert_eq!(
        held(&dir, &place()).visibility(),
        Some(Visibility::Private),
        "the same read keeps who can read the repo (`set_about`, not `set_rights`)"
    );
}

/// What the fill logs while `f` runs.
fn logged(f: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let kept = Kept::default();
    let writer = kept.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        // Another test's thread may have met the fill's log lines first, with no subscriber,
        // and cached them as never wanted (tokio-rs/tracing#2874): ask again, now this one is in.
        tracing::callsite::rebuild_interest_cache();
        f();
    });
    String::from_utf8(kept.0.lock().unwrap().clone()).unwrap()
}

/// A repo read that fails keeps no rights, and is asked again at the next round, which counts
/// it among its reads. Its failure is told once across the rounds, though each round's listing
/// succeeds between them (#9398's review).
#[test]
fn rights_not_read_are_asked_again_at_the_next_round() {
    let fake = Fake::new(
        None,
        vec![
            Ok(page(Vec::new(), "c1", false, 0)),
            Ok(page(Vec::new(), "c2", false, 0)),
            Ok(page(Vec::new(), "c3", false, 0)),
        ],
    );
    let (dir, fill) = fill_over(&fake);
    let said = logged(|| {
        assert_eq!(fill.round(&api()), 2, "a page and the repo read again");
        assert_eq!(held(&dir, &place()).rights(), None);
        fill.round(&api());
        fill.round(&api());
    });
    assert_eq!(
        said.matches("its rights were not read").count(),
        1,
        "told once: {said}"
    );
    let asked = fake.asked();
    let reads_of_the_repo = asked
        .iter()
        .filter(|one| matches!(one, Asked::About { .. }))
        .count();
    assert_eq!(reads_of_the_repo, 3);
}

/// #9327's review: the rows a listing left out are counted in the cache, which `purlis doctor`
/// names, beside the items it kept.
#[test]
fn rows_the_listing_left_out_are_counted_beside_the_items() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(
                vec![issue(1, State::Open, "2026-12-01T00:00:00Z")],
                "c1",
                false,
                2,
            )),
            Ok(page(Vec::new(), "c2", false, 1)),
        ],
    );
    let (dir, fill) = fill_over(&fake);
    fill.round(&api());
    fill.round(&api());
    let held = held(&dir, &place());
    assert_eq!(held.skipped(), 3);
    assert_eq!(held.items().len(), 1);
}

/// A first fill that needs more than a round's pages goes on from its cursor at the next round,
/// which the watch paces as that many pages.
#[test]
fn a_fill_with_more_to_read_paces_its_next_round_as_a_rounds_pages() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(Vec::new(), "open - 2026-10-17T08:00:00Z p2", true, 0)),
            Ok(page(Vec::new(), "2026-10-17T08:00:00Z", false, 0)),
        ],
    );
    let (dir, fill) = fill_over(&fake);
    assert_eq!(fill.round(&api()), u32::try_from(LIST_PAGES).unwrap());
    assert_eq!(fill.round(&api()), 1);
    fake.asked();
    assert_eq!(held(&dir, &place()).cursor(), Some("2026-10-17T08:00:00Z"));
}

/// A forge whose listing refuses (as GitLab's did before W2b) leaves its repo unfilled, with
/// its rights still kept and the refusal told once, not at each round.
#[test]
fn a_forge_that_does_not_list_yet_leaves_its_repo_unfilled() {
    let fake = Fake::new(Some(about(true, true)), Vec::new());
    let (dir, fill) = fill_over(&fake);
    let project = key(Kind::GitLab, "gitlab.com", "acme/api");
    let place = Place::gitlab("gitlab.com", "acme/api").unwrap();
    for _ in 0..3 {
        assert_eq!(fill.round(&project), 1);
    }
    let held = held(&dir, &place);
    assert_eq!((held.items().len(), held.cursor()), (0, None));
    assert!(held.rights().is_some(), "the repo read is GitLab's already");
    assert_eq!(
        super::lock(&fill.state).told.len(),
        1,
        "told once, and kept until it changes"
    );
    // Each round asked again from the first fill: no cursor was kept.
    let lists: Vec<Asked> = fake
        .asked()
        .into_iter()
        .filter(|one| matches!(one, Asked::List { .. }))
        .collect();
    assert_eq!(lists.len(), 3);
    assert!(
        lists
            .iter()
            .all(|one| matches!(one, Asked::List { since, .. } if since.starts_with("first "))),
        "{lists:?}"
    );
}

/// A failed page keeps the cursor held, so the next round asks the same again, and a page that
/// is kept after it clears what was told.
#[test]
fn a_failed_page_keeps_the_cursor_and_the_next_round_asks_it_again() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(Vec::new(), "c1", false, 0)),
            Err(ForgeError::new("the forge answered 502".to_owned())),
            Ok(page(Vec::new(), "c2", false, 0)),
        ],
    );
    let (dir, fill) = fill_over(&fake);
    fill.round(&api());
    fill.round(&api());
    assert_eq!(held(&dir, &place()).cursor(), Some("c1"));
    assert_eq!(super::lock(&fill.state).told.len(), 1);
    fill.round(&api());
    assert_eq!(held(&dir, &place()).cursor(), Some("c2"));
    assert!(super::lock(&fill.state).told.is_empty());
    let sinces: Vec<String> = fake
        .asked()
        .into_iter()
        .filter_map(|one| match one {
            Asked::List { since, .. } => Some(since),
            Asked::About { .. } => None,
        })
        .collect();
    assert_eq!(sinces[1..], ["c1".to_owned(), "c1".to_owned()]);
}

/// **Offline, the item cache still answers** (W3b, #735's second box): once a round has filled
/// the repo, a forge that cannot be reached, by its rights read or its listing, leaves every item
/// and the cursor as they were, and the time of the last page the forge answered, which the Work
/// view says its items are as of. Reading the cache asks no forge, so no reader sees an error.
#[test]
fn offline_the_item_cache_still_answers_as_of_its_last_read() {
    let unreachable = || {
        Err(ForgeError::transport(
            "could not reach github.com: no network",
        ))
    };
    let fake = Fake::new(
        None,
        vec![
            Ok(page(
                vec![
                    issue(1, State::Open, "2026-12-01T00:00:00Z"),
                    issue(2, State::Closed, "2026-12-02T00:00:00Z"),
                ],
                "2026-12-02T00:00:00Z",
                false,
                0,
            )),
            unreachable(),
            unreachable(),
        ],
    );
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(START, 0));
    let fill = Fill::new(
        ItemCache::at(dir.path()),
        Arc::clone(&fake) as Arc<dyn Reads>,
        Arc::clone(&clock) as Arc<dyn purlis_core::forge::budget::Time>,
    );
    let filled_at: jiff::Timestamp = "2027-01-15T08:00:00Z".parse().unwrap();

    fill.round(&api());
    let online = held(&dir, &place());
    assert_eq!(online.read_at(), Some(filled_at));

    // The network goes: two more rounds, each refused, an hour apart.
    for hour in 1..=2 {
        clock.set_wall(START + hour * 3_600_000);
        fill.round(&api());
    }
    let offline = ItemCache::at(dir.path())
        .read(&place())
        .expect("the cache answers with no forge to ask");
    assert_eq!(
        offline, online,
        "every item, the cursor and when the forge last answered, as the last page left them"
    );
    assert_eq!(
        numbers(&offline),
        [
            "github:github.com/acme/api#1",
            "github:github.com/acme/api#2"
        ]
    );
    assert_eq!(
        offline.read_at(),
        Some(filled_at),
        "two hours old, and saying so"
    );
    use purlis_core::work::Tracker as _;
    assert_eq!(
        offline
            .item(&TrackerKey::github("github.com", "acme/api", 2).unwrap())
            .map(|item| item.title),
        Some("#2".to_owned()),
        "the Work view's reader answers from it"
    );
}

/// The pages a forge answers a repo's first fill with, in two rounds.
fn two_pages() -> Vec<Result<ItemPage, ForgeError>> {
    vec![
        Ok(page(
            vec![
                issue(1, State::Open, "2026-11-01T00:00:00Z"),
                issue(2, State::Closed, "2026-11-02T00:00:00Z"),
            ],
            "2026-11-02T00:00:00Z",
            true,
            1,
        )),
        Ok(page(
            vec![issue(3, State::Open, "2026-11-03T00:00:00Z")],
            "2026-11-03T00:00:00Z",
            false,
            0,
        )),
    ]
}

/// **#735's first box**: the cache is derived and rebuildable. Filled, deleted whole, and filled
/// again by a new run from the same forge, it holds the same state: the items, the cursor, the
/// person's rights, the rows left out and when the forge answered.
#[test]
fn deleting_the_item_cache_rebuilds_the_same_state() {
    let fill_from_the_forge = |dir: &std::path::Path| {
        let fake = Fake::new(Some(about(true, false)), two_pages());
        let fill = Fill::new(
            ItemCache::at(dir),
            Arc::clone(&fake) as Arc<dyn Reads>,
            Arc::new(VirtualClock::new(START, 0)),
        );
        fill.round(&api());
        fill.round(&api());
    };
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("item-cache");
    fill_from_the_forge(&cache);
    let before = ItemCache::at(&cache).read(&place()).unwrap();
    assert_eq!(before.items().len(), 3, "{before:?}");

    std::fs::remove_dir_all(&cache).unwrap();
    assert_eq!(
        ItemCache::at(&cache).read(&place()).unwrap(),
        purlis_core::work::cache::Held::default(),
        "deleted, it holds nothing"
    );
    fill_from_the_forge(&cache);

    assert_eq!(ItemCache::at(&cache).read(&place()).unwrap(), before);
}

/// **#735's third box**: what the fill reads of a forge is kept in purlis's data home on the
/// machine, never under a plane, since a private repo's issues must not reach git. A plane on
/// the same machine is left byte for byte as it was.
#[test]
fn nothing_the_fill_reads_of_a_forge_is_written_under_a_plane() {
    fn every_file(under: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut all = Vec::new();
        for entry in std::fs::read_dir(under).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all.extend(every_file(&path));
            } else {
                let bytes = std::fs::read(&path).unwrap();
                all.push((path, bytes));
            }
        }
        all.sort();
        all
    }
    let machine_home = tempfile::tempdir().unwrap();
    let plane = machine_home.path().join("Projects/acme");
    std::fs::create_dir_all(plane.join(".purlis")).unwrap();
    std::fs::write(plane.join("purlis.toml"), "schema = 1\n").unwrap();
    let machine = purlis_core::sandbox::Machine {
        env: purlis_core::secrets::Env::of(&[]),
        home: Some(machine_home.path().to_path_buf()),
        os: purlis_core::sandbox::Os::MacOs,
    };
    let root = purlis_core::work::cache::root(&machine).expect("a data home");
    let before = every_file(&plane);

    let fake = Fake::new(Some(about(true, true)), two_pages());
    let fill = Fill::new(
        ItemCache::at(&root),
        Arc::clone(&fake) as Arc<dyn Reads>,
        Arc::new(VirtualClock::new(START, 0)),
    );
    fill.round(&api());
    fill.round(&api());

    assert_eq!(
        ItemCache::at(&root).read(&place()).unwrap().items().len(),
        3
    );
    assert!(
        root.starts_with(machine_home.path().join("Library/Application Support")),
        "kept in the data home: {}",
        root.display()
    );
    assert!(!root.starts_with(&plane));
    assert_eq!(every_file(&plane), before, "the plane is as it was");
}

/// **Hooked where the merge watch polls**: the fill hears each read after the watch's own
/// consumer, and the further reads both may make are paced together.
#[test]
fn the_fill_runs_after_the_merge_watchs_own_consumer_and_adds_its_reads() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![Ok(page(Vec::new(), "c1", true, 0))],
    );
    let (dir, fill) = fill_over(&fake);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let consumer: Hears = {
        let heard = Arc::clone(&heard);
        Arc::new(move |key: &WatchKey, _read: &crate::mergewatch::Read| {
            heard.lock().unwrap().push(key.path.clone());
            1
        })
    };
    let hears = fill.after(consumer);
    let also = hears(&api(), &Ok(Polled::Unchanged));
    assert_eq!(*heard.lock().unwrap(), ["acme/api"]);
    assert_eq!(also, 1 + u32::try_from(LIST_PAGES).unwrap());
    assert_eq!(held(&dir, &place()).cursor(), Some("c1"));
}

fn milestone_pages() -> u32 {
    u32::try_from(MILESTONE_PAGES).unwrap()
}

fn progress(title: &str, open: u64, closed: u64) -> MilestoneProgress {
    MilestoneProgress {
        number: 1,
        title: title.to_owned(),
        description: String::new(),
        due_on: None,
        state: "open".to_owned(),
        open_issues: Some(open),
        closed_issues: Some(closed),
        url: String::new(),
        updated_at: String::new(),
    }
}

/// #9510: **a repo's milestone counts are read from the forge** in its first round of a run and
/// kept beside its items; a round whose page changed nothing reads them no more, and one whose
/// page changed an item has the next round read them again, which it paces as a milestone
/// read's pages.
#[test]
fn a_repos_milestone_counts_are_read_once_a_run_and_again_after_a_page_changes_an_item() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(Vec::new(), "c1", false, 0)),
            Ok(page(
                vec![issue(1, State::Closed, "2026-12-01T00:00:00Z")],
                "c2",
                false,
                0,
            )),
            Ok(page(Vec::new(), "c3", false, 0)),
            Ok(page(Vec::new(), "c4", false, 0)),
        ],
    );
    *fake.milestones.lock().unwrap() = Some(Milestones {
        listed: vec![progress("1.0", 4, 380)],
        cut: false,
    });
    let (dir, fill) = fill_over(&fake);
    let reads = || *fake.milestone_reads.lock().unwrap();

    assert_eq!(
        fill.round(&api()),
        1,
        "nothing changed: no milestone read due"
    );
    assert_eq!(reads(), 1, "the first round of a run reads them");
    assert_eq!(
        held(&dir, &place()).milestones(),
        [MilestoneCount {
            title: "1.0".to_owned(),
            open: 4,
            closed: 380,
        }],
        "kept beside the items"
    );

    *fake.milestones.lock().unwrap() = Some(Milestones {
        listed: vec![progress("1.0", 3, 381)],
        cut: false,
    });
    assert_eq!(
        fill.round(&api()),
        1 + milestone_pages(),
        "a page that changed an item has the next round read the milestones"
    );
    assert_eq!(reads(), 1, "not in the round that changed it");
    assert_eq!(fill.round(&api()), 1);
    assert_eq!(reads(), 2, "the next round read them");
    assert_eq!(held(&dir, &place()).milestones()[0].open, 3);
    assert_eq!(fill.round(&api()), 1);
    assert_eq!(reads(), 2, "and a quiet round no more");
}

/// #9553's review: **a fill that reads on (`more`) does not read the milestones between its
/// pages**: only the round after the page that finishes it does, once, however many of its
/// pages changed items.
#[test]
fn a_fill_that_reads_on_reads_the_milestones_again_only_once_it_is_done() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(
                vec![issue(1, State::Open, "2026-12-01T00:00:00Z")],
                "c1",
                true,
                0,
            )),
            Ok(page(
                vec![issue(2, State::Open, "2026-12-02T00:00:00Z")],
                "c2",
                true,
                0,
            )),
            Ok(page(Vec::new(), "c3", false, 0)),
            Ok(page(Vec::new(), "c4", false, 0)),
        ],
    );
    let (_dir, fill) = fill_over(&fake);
    let reads = || *fake.milestone_reads.lock().unwrap();
    let more = u32::try_from(LIST_PAGES).unwrap();

    assert_eq!(
        fill.round(&api()),
        more,
        "reads on, with no milestone read due"
    );
    assert_eq!(fill.round(&api()), more);
    assert_eq!(reads(), 1, "only the run's first round read them");
    assert_eq!(
        fill.round(&api()),
        1 + milestone_pages(),
        "the page that finishes the fill has the next round read them"
    );
    assert_eq!(fill.round(&api()), 1);
    assert_eq!(reads(), 2, "once");
}

/// #9553's review: **a GitLab repo's milestone read is paced for its every call**: its pages,
/// and one count for each of the active milestones it counts.
#[test]
fn a_gitlab_repos_milestone_read_is_paced_for_its_counts_too() {
    use purlis_core::forge::backend::{MILESTONE_COUNTS, milestone_calls};
    let fake = Fake::new(
        Some(about(true, true)),
        vec![Ok(page(
            vec![issue(1, State::Open, "2026-12-01T00:00:00Z")],
            "c1",
            false,
            0,
        ))],
    );
    *fake.milestones.lock().unwrap() = None;
    let (_dir, fill) = fill_over(&fake);
    let gitlab = key(Kind::GitLab, "gitlab.com", "acme/api");
    let calls = u32::try_from(milestone_calls(Kind::GitLab)).unwrap();
    assert_eq!(
        calls,
        milestone_pages() + u32::try_from(MILESTONE_COUNTS).unwrap()
    );
    assert_eq!(fill.round(&gitlab), 1 + calls);
}

/// A milestone read that fails keeps the counts held, is told once, and is asked again at the
/// next round, which counts its pages.
#[test]
fn a_failed_milestone_read_is_asked_again_at_the_next_round() {
    let fake = Fake::new(
        Some(about(true, true)),
        vec![
            Ok(page(Vec::new(), "c1", false, 0)),
            Ok(page(Vec::new(), "c2", false, 0)),
        ],
    );
    *fake.milestones.lock().unwrap() = None;
    let (dir, fill) = fill_over(&fake);
    let said = logged(|| {
        assert_eq!(fill.round(&api()), 1 + milestone_pages());
        assert_eq!(fill.round(&api()), 1 + milestone_pages());
    });
    assert_eq!(*fake.milestone_reads.lock().unwrap(), 2);
    assert!(held(&dir, &place()).milestones().is_empty());
    assert_eq!(
        said.matches("its milestones' counts were not read").count(),
        1,
        "told once: {said}"
    );
}
