// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner clears its chats' build outputs by itself** (#10748, `docs/disk.md`): the look
//! `purlis serve` gives its host, over real git in a project copy where a runner keeps one, its
//! real records, trash and event log in a data home of the test's own, and nobody linked. **The
//! clock is the run's own**, counted from the outputs' own times on the disk, so no test sleeps
//! or reads the real clock (R-606). The disk and `du` are the test's: each output is as large as
//! the test says, and what goes comes free.

use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use purlis_core::eventlog::{self, Log, Recorder};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::hookchannel::EventLog;
use purlis_core::measure::{Measure, Mount, Volume};
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::runner::{Looked, OnARunner, With};
use purlis_core::sweep::{CLEARED_KIND, Limits, RemovedWhy};
use purlis_host::{ChatsHere, Clears, KnownChat, NobodyHere, OpenHere};

use super::cut;
use crate::support::git;

mod a_chat_idle_for_longer_than_the_event_log_is_kept_counts_as_idle;
mod a_chat_that_did_not_end_keeps_its_build_outputs_while_there_is_room;
mod a_chat_that_starts_as_its_folder_is_cleared_keeps_its_build_outputs;
mod a_clearing_says_the_size_of_all_that_went;
mod a_clearing_the_last_host_left_half_done_is_settled_at_the_first_look;
mod a_folder_claimed_by_a_chat_this_host_never_knew_keeps_its_build_outputs;
mod a_low_disk_clears_the_longest_unused_first_and_stops_one_step_past_the_threshold;
mod a_runner_clears_a_low_disk_with_no_yes_given;
mod a_runner_clears_an_ended_chats_outputs_at_any_free_space;
mod a_runner_still_building_in_the_background_keeps_the_outputs;
mod a_stopped_home_is_cleared_in_one_look_that_says_what_it_left;
mod a_stopped_home_with_something_it_cannot_read_keeps_its_build_outputs;
mod a_target_whose_last_build_wrote_only_deep_in_it_is_not_offered;
mod an_ended_chats_build_outputs_go_an_hour_after_their_last_use;
mod an_idle_projects_caches_go_once_no_build_output_is_left;
mod fetched;
mod nothing_outside_the_runners_own_project_copies_is_read_or_cleared;
mod room_is_made_for_a_send_or_a_start_by_the_looks_own_rule;
mod what_holds_the_disk_is_measured_by_kind_and_what_was_not_is_left_out;

pub const GB: u64 = 1_000_000_000;
pub const PROJECT: &str = "01J9PRJCT00000000000000000";
/// The chat the tests put in a folder.
pub const CHAT: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VC";
const WS: &str = "work";
const REPO: &str = "api";
/// What the clone ignores: what builds write, and a task's own `results/`.
const IGNORED: &str = "target/\nnode_modules/\nresults/\n";

/// **The runner's disk**: `size` bytes, `free` of them free while every output is there, and
/// each output's own once it is gone. It notes every path it was asked to measure.
pub struct Disk {
    size: u64,
    free: u64,
    /// Whether how much is free cannot be read.
    pub unreadable: AtomicBool,
    outputs: Mutex<Vec<(PathBuf, u64)>>,
    pub measured: Mutex<Vec<PathBuf>>,
    /// Held by a test, it keeps every measurement under way from ending.
    pub gate: Mutex<()>,
}

/// The disk, as the look reads and measures it.
struct Seen(Arc<Disk>);

impl Volume for Seen {
    fn free(&self, _: &Path) -> io::Result<(u64, u64)> {
        if self.0.unreadable.load(Ordering::Relaxed) {
            return Err(io::Error::other("the mount does not answer"));
        }
        let gone: u64 = self
            .0
            .outputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, _)| !path.exists())
            .map(|(_, bytes)| bytes)
            .sum();
        Ok((self.0.free + gone, self.0.size))
    }

    fn mount(&self, _: &Path) -> io::Result<Mount> {
        Ok(Mount {
            device: 1,
            name: "/".into(),
        })
    }
}

impl Measure for Seen {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        self.0.measured.lock().unwrap().extend_from_slice(paths);
        let _gate = self.0.gate.lock();
        let outputs = self.0.outputs.lock().unwrap();
        paths
            .iter()
            .map(|path| {
                outputs
                    .iter()
                    .find(|(output, _)| output == path)
                    .map(|(_, bytes)| bytes / 1024)
            })
            .collect()
    }
}

/// What a test sets of its host, which the runner may read from any thread.
#[derive(Default)]
pub struct Set<T>(Mutex<T>);

impl<T> Set<T> {
    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap()
    }

    pub fn borrow_mut(&self) -> MutexGuard<'_, T> {
        self.borrow()
    }

    pub fn set(&self, to: T) {
        *self.borrow() = to;
    }
}

/// **The host a look asks**: the chats a test says, and what it does as a folder is held.
pub struct Host {
    projects: PathBuf,
    pub known: Set<Vec<KnownChat>>,
    pub open: Set<Vec<OpenHere>>,
    /// The chats closed whose programs have not gone.
    pub leaving: Set<Vec<OpenHere>>,
    /// Whether a chat is starting, so no folder can be held.
    pub starting: Set<bool>,
    /// A chat that opens in the moment before a folder is held.
    pub opens_first: Set<Option<OpenHere>>,
    /// How many holds are out now, and were ever.
    pub held: Arc<Mutex<(usize, usize)>>,
}

struct Holding(Arc<Mutex<(usize, usize)>>);

impl Drop for Holding {
    fn drop(&mut self) {
        self.0.lock().unwrap().0 -= 1;
    }
}

impl ChatsHere for Host {
    fn projects(&self) -> Option<PathBuf> {
        Some(self.projects.clone())
    }

    fn known(&self) -> Vec<KnownChat> {
        self.known.borrow().clone()
    }

    fn open(&self, _: &Path) -> Vec<OpenHere> {
        self.open.borrow().clone()
    }

    fn leaving(&self, _: &Path) -> Vec<OpenHere> {
        self.leaving.borrow().clone()
    }

    fn hold(&self, _: &Path) -> Option<Box<dyn Send>> {
        if *self.starting.borrow() {
            return None;
        }
        let first = self.opens_first.borrow_mut().take();
        self.open.borrow_mut().extend(first);
        let mut held = self.held.lock().unwrap();
        *held = (held.0 + 1, held.1 + 1);
        Some(Box::new(Holding(Arc::clone(&self.held))))
    }
}

/// **The bench**: a runner's data home with one project copy, its clone `api`, and the folders a
/// test cuts.
pub struct Bench {
    dir: tempfile::TempDir,
    pub root: PathBuf,
    pub plane: PathBuf,
    pub state: PathBuf,
    pub disk: Arc<Disk>,
    pub clock: Arc<VirtualClock>,
    pub host: Host,
    pub runner: OnARunner,
}

impl Bench {
    /// A runner with a disk of `size` GB, `free` of them free.
    pub fn new(free: u64, size: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (data, config) = (root.join("data"), root.join("config"));
        let projects = data.join("projects");
        let plane = a_project(&projects.join(PROJECT));
        std::fs::create_dir_all(&config).unwrap();
        let state = purlis_core::appstate::made_in_for_tests(&data, &plane).unwrap();
        let disk = Arc::new(Disk {
            size: size * GB,
            free: free * GB,
            unreadable: AtomicBool::new(false),
            outputs: Mutex::default(),
            measured: Mutex::default(),
            gate: Mutex::default(),
        });
        let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
        let runner = OnARunner::with(With {
            config: config.clone(),
            data: Some(data.clone()),
            log: {
                let (config, data) = (config, data.clone());
                EventLog::opening(move || Recorder::open_in(&config, &data))
            },
            time: Arc::clone(&clock) as _,
            volume: Arc::new(Seen(Arc::clone(&disk))),
            measure: Arc::new(Seen(Arc::clone(&disk))),
            state_of: Box::new(move |plane| purlis_core::appstate::made_in_for_tests(&data, plane)),
        });
        Self {
            dir,
            root,
            plane,
            state,
            disk,
            clock,
            host: Host {
                projects,
                known: Set::default(),
                open: Set::default(),
                leaving: Set::default(),
                starting: Set::default(),
                opens_first: Set::default(),
                held: Arc::default(),
            },
            runner,
        }
    }

    /// A branch folder `piece` with a `target/` of `gb` in it, built after every one before it.
    pub fn built(&self, piece: &str, gb: u64) -> PathBuf {
        let at = cut(&self.plane, WS, REPO, piece);
        self.output(&at.join("target"), gb);
        at
    }

    /// A build output at `path`, `gb` large.
    pub fn output(&self, path: &Path, gb: u64) {
        std::fs::create_dir_all(path.join("debug/deps")).unwrap();
        std::fs::write(path.join("made.txt"), "1234").unwrap();
        self.disk
            .outputs
            .lock()
            .unwrap()
            .push((path.to_owned(), gb * GB));
    }

    /// The chat `id` was started in `at`, and `ended` or not.
    pub fn knows(&self, id: &str, at: &Path, ended: bool) {
        self.host.known.borrow_mut().push(KnownChat {
            chat: id.to_owned(),
            project_path: self.plane.clone(),
            cwd: at.to_owned(),
            ended,
        });
    }

    /// [`CHAT`], open in `at` for two days.
    pub fn open_in(&self, at: &Path) -> OpenHere {
        OpenHere {
            id: Some(CHAT.to_owned()),
            number: 7,
            cwd: Some(at.to_owned()),
            builds: false,
            open_for: Duration::from_secs(2 * 24 * 60 * 60),
        }
    }

    /// One turn of [`CHAT`] in the runner's event log, over by now. Before the first look, which
    /// opens the log.
    pub fn worked(&self) {
        let device = purlis_core::machine::device_id(&self.root.join("config")).unwrap();
        let dir = self.root.join("data").join("events").join(&device);
        let mut log = Log::open(&dir, &device).unwrap();
        for kind in ["hook.userpromptsubmit", "hook.stop"] {
            log.append(Some(CHAT), Some("run"), None, kind, serde_json::json!({}))
                .unwrap();
        }
    }

    /// A look `minutes` after the last of the outputs was used, and after every turn there was.
    pub fn look(&self, minutes: u64) -> Duration {
        self.look_at(self.used() + minutes * 60_000)
    }

    /// Room made for `needs` GB, `minutes` after the last of the outputs was used.
    pub fn makes_room(&self, needs: u64, minutes: u64) {
        self.clock.set_wall(self.used() + minutes * 60_000);
        self.runner
            .make_room(&self.host, needs * GB, Duration::from_secs(20));
        assert_eq!(self.host.held.lock().unwrap().0, 0, "every hold is let go");
    }

    /// The disk short of room for `needs` GB: what is free, in GB, and whether that is below its
    /// floor.
    pub fn short(&self, needs: u64) -> Option<(u64, bool)> {
        self.runner
            .short(&self.host.projects, needs * GB)
            .map(|short| (short.free / GB, short.below_floor))
    }

    /// The one look of a home whose host is stopped, `minutes` after the last of the outputs was
    /// used, of what that home's own records say: its chats as its host kept them in `chats`.
    pub fn look_once(&self, minutes: u64, chats: &str) -> Looked {
        self.clock.set_wall(self.used() + minutes * 60_000);
        let host = self.root.join("config").join("purlisd");
        std::fs::create_dir_all(&host).unwrap();
        purlis_same_user::PrivateDirectory::open(&host)
            .unwrap()
            .replace_file("chats.jsonl", chats.as_bytes())
            .unwrap();
        let nobody = NobodyHere::in_a_home(Some(self.host.projects.clone()), Some(&[host]));
        self.runner.look_once(&nobody)
    }

    /// The chats a test says this runner knew, as its host keeps them.
    pub fn chats_kept(&self) -> String {
        self.host
            .known
            .borrow()
            .iter()
            .map(|chat| format!("{}\n", serde_json::to_string(chat).unwrap()))
            .collect()
    }

    /// When the last of the outputs still there was used, in milliseconds since the epoch.
    pub fn used(&self) -> u64 {
        let latest = self
            .disk
            .outputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, _)| path.exists())
            .flat_map(|(path, _)| {
                std::fs::read_dir(path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .chain([path.clone()])
                    .collect::<Vec<_>>()
            })
            .map(|path| {
                let meta = path.symlink_metadata().unwrap();
                let ms = |s: i64, ns: i64| s * 1_000 + ns / 1_000_000 + 1;
                ms(meta.ctime(), meta.ctime_nsec()).max(ms(meta.mtime(), meta.mtime_nsec()))
            })
            .max()
            .expect("an output is there");
        u64::try_from(latest).unwrap()
    }

    /// A look at `wall`, in milliseconds since the epoch.
    pub fn look_at(&self, wall: u64) -> Duration {
        self.clock.set_wall(wall);
        let next = self.runner.look(&self.host);
        assert_eq!(self.host.held.lock().unwrap().0, 0, "every hold is let go");
        next
    }

    /// The clearings in the runner's event log: each one's folder, why, and bytes.
    pub fn logged(&self) -> Vec<(String, String, u64)> {
        let device = purlis_core::machine::device_id(&self.root.join("config")).unwrap();
        eventlog::read(&self.root.join("data").join("events").join(device))
            .unwrap()
            .into_iter()
            .filter(|event| event.kind == CLEARED_KIND)
            .map(|event| {
                assert_eq!(event.body["project"], PROJECT);
                assert_eq!(event.body["folder"]["ws"], WS);
                assert_eq!(event.body["folder"]["repo"], REPO);
                (
                    event.body["folder"]["piece"].as_str().unwrap().to_owned(),
                    event.body["why"].as_str().unwrap().to_owned(),
                    event.body["bytes"].as_u64().unwrap(),
                )
            })
            .collect()
    }

    /// Why each Removed line of the project says its build outputs went.
    pub fn removed(&self) -> Vec<RemovedWhy> {
        let now = i64::try_from(purlis_core::forge::budget::Time::wall(&*self.clock)).unwrap();
        Removed::at(&self.state)
            .read(
                WS,
                jiff::Timestamp::from_millisecond(now).unwrap(),
                Limits::default().keep_for,
            )
            .unwrap()
            .entries
            .into_iter()
            .map(|entry| entry.why)
            .collect()
    }

    /// A folder of the machine's own, outside the runner's data home.
    pub fn elsewhere(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join("home")
    }
}

/// A project copy at `at`, with a clone that builds with Cargo and npm.
pub fn a_project(at: &Path) -> PathBuf {
    let clone = at.join("workspaces").join(WS).join(REPO);
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(at.join("charter.toml"), "schema = 1\n").unwrap();
    git(&clone, &["init", "-q", "-b", "main", "."]);
    std::fs::write(clone.join(".gitignore"), IGNORED).unwrap();
    std::fs::write(clone.join("Cargo.toml"), "[workspace]\n").unwrap();
    std::fs::write(clone.join("package.json"), "{}\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-q", "-m", "it builds"]);
    at.canonicalize().unwrap()
}

/// Whether the `target/` of the folder `at` is there whole.
pub fn has_its_target(at: &Path) -> bool {
    at.join("target/made.txt").is_file()
}
