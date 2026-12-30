// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The window's side of a runner that makes room** (#10752): a send and a start say it is made
//! while it is, one refused says what holds the disk in the words of the pool's one Notice, and
//! the Notice goes once there is room. What the runner's host does is `purlis_host::makingroom`'s
//! own tests'.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};

use purlis_core::poolroom::{NoRoom, found_now};
use purlis_host::{ChatsHere, Clears, Compose, Short, ToCompose};
use purlis_session_protocol::session::{CodeRef, Holder, HolderKind, Refusal};
use purlis_session_protocol::steps::{StartId, starting, under_way_for};

use super::*;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const REPO: &str = "workspaces/app/web";
const GB: u64 = 1_000_000_000;

/// A runner's disk with `free` bytes free and a floor of 2 GB, whose clearing waits while `shut`
/// and then leaves `leaves` free.
struct RunnersDisk {
    free: AtomicU64,
    leaves: AtomicU64,
    shut: AtomicBool,
}

#[derive(Clone)]
struct Runner(Arc<RunnersDisk>);

impl Runner {
    fn with(free: u64, leaves: u64) -> Runner {
        Runner(Arc::new(RunnersDisk {
            free: AtomicU64::new(free),
            leaves: AtomicU64::new(leaves),
            shut: AtomicBool::new(false),
        }))
    }
}

impl Clears for Runner {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn short(&self, _: &Path, needs: u64) -> Option<Short> {
        let free = self.0.free.load(Ordering::SeqCst);
        let below_floor = free < 2 * GB;
        (below_floor || needs > free).then_some(Short { free, below_floor })
    }

    fn make_room(&self, _: &dyn ChatsHere, _: u64, _: Duration) {
        let until = Instant::now() + PATIENCE;
        while self.0.shut.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let leaves = self.0.leaves.load(Ordering::SeqCst);
        self.0.free.store(leaves, Ordering::SeqCst);
    }

    fn holders(&self, _: &Path) -> Option<Vec<Holder>> {
        let of = |kind, gb: u64| Holder {
            kind,
            bytes: gb * GB,
        };
        Some(vec![
            of(HolderKind::Caches, 12),
            of(HolderKind::BranchFolders, 310),
        ])
    }
}

/// It composes a program for every start, whatever it names.
struct StartsAnything;

impl Compose for StartsAnything {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<purlis_core::session::Spec, String> {
        Ok(purlis_core::session::Spec::new("/bin/true", starting.size))
    }
}

/// It takes whatever it is sent.
struct Takes;

impl purlis_host::Code for Takes {
    fn take(
        &self,
        _: &Path,
        _: &str,
        _: Option<&Path>,
        refs: &[CodeRef],
        _: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }

    fn give(
        &self,
        _: &Path,
        _: &str,
        _: &[String],
        _: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

struct Linked {
    link: Arc<HostLink>,
    bundle: PathBuf,
    _home: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
}

/// A link to the runner of pool `builds`, on `disk`, holding the project.
fn linked(disk: &Runner) -> Linked {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let home = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(home.path()).unwrap();
    let projects = top.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let hosting = Hosting::running_with(StartsAnything, StandIns::default())
        .keeping_projects_in(projects)
        .moving_code_with(Takes)
        .clearing_with(disk.clone());
    let link = runtime
        .block_on(a_link_to(hosting, || {}))
        .expect("the window speaks to the host")
        .reaching(Some("builds"));
    link.call(Command::HoldProject {
        project: PROJECT.into(),
        project_path: String::new(),
    })
    .expect("held where the host keeps it");
    let bundle = top.join("code.bundle");
    std::fs::write(&bundle, b"four").unwrap();
    Linked {
        link: Arc::new(link),
        bundle,
        _home: home,
        _runtime: runtime,
    }
}

impl Linked {
    fn sends(&self) -> Result<(), String> {
        self.link
            .send_code(PROJECT, REPO, Vec::new(), None, Some(&self.bundle))
            .map(drop)
            .map_err(String::from)
    }

    fn starts(&self) -> Result<(), Refusal> {
        self.link
            .call_start(StartProgram::of(PROJECT, ProgramKind::Harness), |_, _| {})
            .map(drop)
    }
}

const SAID: &str = "No room on builds: 1 GB free. Branch folders hold 310 GB, caches 12 GB.";

fn said_now() -> Vec<String> {
    found_now()
        .into_iter()
        .map(|NoRoom { said, .. }| said)
        .collect()
}

#[test]
fn a_send_and_a_start_with_no_room_say_what_holds_the_disk_once_for_the_pool() {
    let disk = Runner::with(GB, GB);
    let runner = linked(&disk);

    assert_eq!(runner.sends().unwrap_err(), SAID);
    assert_eq!(said_now(), [SAID]);
    let refused = runner.starts().unwrap_err();
    assert_eq!(
        (refused.code.as_str(), &*refused.why),
        (session::NO_ROOM, SAID)
    );
    assert_eq!(said_now(), [SAID], "one Notice, not one for each try");

    disk.0.leaves.store(9 * GB, Ordering::SeqCst);
    runner.sends().expect("room is made for it");
    assert!(said_now().is_empty(), "there is room now");
}

#[test]
fn a_start_that_had_room_puts_the_notice_away() {
    let disk = Runner::with(GB, GB);
    let runner = linked(&disk);
    runner.starts().unwrap_err();
    assert_eq!(said_now(), [SAID]);
    disk.0.leaves.store(9 * GB, Ordering::SeqCst);
    runner.starts().expect("it starts");
    assert!(said_now().is_empty());
}

#[test]
fn a_send_and_a_start_say_that_room_is_made_while_it_is() {
    type Asks = fn(&Linked) -> Result<(), String>;
    let asks: [Asks; 2] = [Linked::sends, |runner| {
        runner.starts().map_err(|refused| refused.why)
    }];
    for ask in asks {
        let disk = Runner::with(GB, 9 * GB);
        disk.0.shut.store(true, Ordering::SeqCst);
        let runner = linked(&disk);
        let start = StartId::mint();
        std::thread::scope(|scope| {
            let asked = scope.spawn(|| {
                let _named = starting(start.clone());
                ask(&runner)
            });
            until("it says room is made", || {
                under_way_for(&start) == Some("making_room")
            });
            disk.0.shut.store(false, Ordering::SeqCst);
            asked.join().unwrap().expect("there is room now");
        });
        assert_ne!(under_way_for(&start), Some("making_room"));
    }
}

#[test]
fn a_starts_wait_does_not_run_out_while_the_runner_makes_room_and_is_bounded_all_the_same() {
    let pause = Duration::from_millis(60);
    let mut waits = Patience::new(Duration::from_millis(50));
    std::thread::sleep(pause);
    waits.looks(true);
    assert!(!waits.ran_out(), "the runner was making room");
    std::thread::sleep(pause);
    waits.looks(false);
    assert!(waits.ran_out(), "it said nothing of room this time");

    let mut waits = Patience {
        for_room: Duration::from_millis(20),
        ..Patience::new(Duration::from_millis(30))
    };
    std::thread::sleep(pause);
    waits.looks(true);
    assert!(
        waits.ran_out(),
        "a runner that makes room for ever is not waited for"
    );
}

#[test]
fn a_start_refused_for_want_of_room_started_nothing() {
    assert!(says_nothing_started(session::NO_ROOM));
}

#[test]
fn a_refusal_that_is_not_about_room_keeps_its_own_words() {
    let disk = Runner::with(9 * GB, 9 * GB);
    let runner = linked(&disk);
    let elsewhere = "01J9PRJCT00000000000000009";
    let refused = runner
        .link
        .call_start(StartProgram::of(elsewhere, ProgramKind::Harness), |_, _| {})
        .unwrap_err();
    assert!(!refused.why.contains("No room"), "{}", refused.why);
    assert!(said_now().is_empty());
}
