// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A deleting child deletes only what a mark allows, by identity, one at a time and at
//! background priority** (A4.1, #8159, design §3.5 *Deletion* 1-7, ruling D28.34). A real
//! removal through the trash runs on real git with one clone and the real intent records in a
//! data home of the test's own; the core hands the mark on to a queue that records it, and lets
//! go of the lock. The child is then run as the subcommand runs it, given only the mark's id
//! and the data home it would find, over [`HeldWalk`]. Every test here is named for the sweep,
//! so the no-sleep lint reads it (R-606): every wait is on T1's `VirtualClock`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::{SystemClock, Time as _, VirtualClock};
use purlis_core::sweep::child::{self, Outcome};
use purlis_core::sweep::deleter::{Deleter, HeldWalk};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::queue::Later;
use purlis_core::sweep::trash::Places;
use purlis_core::sweep::{
    Folder, Limits, Records, Scope, Step, StepKind, Swept, TrashPath, Trigger,
};

use super::super::support::{self, Fixture};
use super::trash_path::Scripted;
use super::{How, swept_as};

mod a_changed_entry_is_set_aside_and_a_half_deleted_one_is_finished;
mod a_child_that_outlives_its_app_still_finishes;
mod a_cleared_entry_that_cannot_be_read_is_never_recorded_deleted;
mod a_prune_that_does_not_wait_leaves_its_entries_for_the_app;
mod a_second_deleter_on_one_mark_exits_at_once;
mod a_set_aside_mark_outlives_its_month_while_its_entry_exists;
mod a_swapped_in_entry_is_set_aside_not_deleted;
mod a_terminal_prune_that_ends_set_aside_says_where;
mod a_terminal_prune_with_no_app_deletes_through_the_child;
mod an_in_place_folder_is_deleted_only_as_it_was_judged;
mod an_in_place_mark_left_without_emptied_is_finished_by_the_child;
mod bytes_freed_is_the_child_s_count;
mod leftovers_are_each_listed_whatever_one_of_them_holds;
mod only_the_held_walk_deletes_outside_tests;
mod the_background_wrapper_runs_and_exit_70_runs_plain;
mod the_deleter_chmods_once_stays_on_its_device_and_records_what_it_freed;
mod the_deleter_runs_one_at_a_time_and_faster_at_the_floor;
mod the_deleter_takes_only_what_a_mark_allows;
mod the_deleting_child_acts_only_where_it_may_write_the_record;
mod the_deleting_child_gets_only_its_named_variables;
mod the_deleting_child_refuses_a_chat;
mod the_deleting_child_starts_from_current_exe_with_a_clean_environment;
mod the_deleting_child_takes_no_path_from_its_caller;
mod the_floor_swaps_to_an_unthrottled_child_and_exit_70_runs_plain;
mod the_queue_bounds_each_child_and_keeps_what_it_said;
mod the_queue_records_why_it_ran_plain_and_which_children_refused;
mod the_terminal_and_the_app_retry_a_held_lock_on_the_clock;
mod the_trash_deletes_only_its_own;
mod the_trash_keeps_only_what_retention_allows;
mod the_window_between_the_core_and_the_child_keeps_the_files;

/// **What the core handed on** (the queue's `Later`): each mark's id, in order.
#[derive(Debug, Default)]
pub struct Handed(Mutex<Vec<ulid::Ulid>>);

impl Later for Handed {
    fn later(&self, mark: ulid::Ulid) {
        self.0.lock().unwrap().push(mark);
    }
}

impl Handed {
    pub fn marks(&self) -> Vec<ulid::Ulid> {
        self.0.lock().unwrap().clone()
    }
}

/// **The child's bench**: a plane with one clone, a data home of the test's own holding the
/// clone's app state (its `root` and `owner` as purlis makes them), the project's state folder,
/// T1's clock, and the queue the core hands removed marks to.
pub struct Bench {
    _dir: tempfile::TempDir,
    pub f: Fixture,
    pub data: PathBuf,
    pub plane: PathBuf,
    pub state: PathBuf,
    pub project_state: PathBuf,
    pub clock: VirtualClock,
    pub rename: Scripted,
    pub handed: Handed,
    pub limits: Limits,
}

impl Bench {
    /// A bench over a fresh plane whose clone is `api`, with finished folders `pieces`.
    pub fn new(pieces: &[&str]) -> Self {
        Self::with(pieces, &[], |_| {})
    }

    /// [`Bench::new`], the clone holding `files` (path and text, committed) before the folders
    /// are cut, and `shape` run on each folder after, before anything is judged: a change to
    /// what git tracks, never an untracked file, which would keep the folder.
    pub fn with(pieces: &[&str], files: &[(&str, &str)], shape: impl Fn(&Path)) -> Self {
        let f = support::plane_with_clone("api");
        for (path, text) in files {
            let at = f.clone.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, text).unwrap();
            support::git(&f.clone, &["add", path]);
        }
        if !files.is_empty() {
            support::git(&f.clone, &["commit", "-q", "-m", "the shape"]);
        }
        for piece in pieces {
            let done = super::cut(&f.plane, &f.ws, &f.repo, piece);
            shape(&done);
        }
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().canonicalize().unwrap().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let plane = f.plane.canonicalize().unwrap();
        let state = purlis_core::appstate::made_in_for_tests(&data, &plane).unwrap();
        let project_state = purlis_core::names::state(&plane);
        std::fs::create_dir_all(&project_state).unwrap();
        Self {
            _dir: dir,
            f,
            data,
            plane,
            state,
            project_state,
            clock: VirtualClock::new(START, 0),
            rename: Scripted::default(),
            handed: Handed::default(),
            limits: Limits::default(),
        }
    }

    /// The intent records of the clone's state, as the child reads them.
    pub fn records(&self) -> StateRecords {
        StateRecords::at(&self.state)
            .with_project(&self.project_state)
            .with_plane(&self.plane)
    }

    /// The trash places.
    pub fn places(&self) -> Places<'_> {
        Places {
            plane: &self.plane,
            state: &self.state,
            project_state: &self.project_state,
        }
    }

    /// The person's Remove of `piece` through the trash, the core handing the mark on: what
    /// the run answered, and the mark's id.
    pub fn remove(&self, piece: &str) -> (Swept, ulid::Ulid) {
        self.remove_as(piece, super::removal::you(), Trigger::You)
    }

    /// [`Bench::remove`], as `mode` and `trigger` remove it.
    pub fn remove_as(
        &self,
        piece: &str,
        mode: purlis_core::sweep::Mode,
        trigger: Trigger,
    ) -> (Swept, ulid::Ulid) {
        let deleter = HeldWalk::new();
        let path = TrashPath {
            places: self.places(),
            rename: &self.rename,
            deleter: &deleter,
            time: &self.clock,
            queue: Some(&self.handed),
        };
        let how = How {
            trigger,
            mounts: None,
            trash: Some(&path),
        };
        let records = self.records();
        let before = self.handed.marks().len();
        let (swept, spoken) = swept_as(
            &self.f.plane,
            Scope::Folders(vec![self.folder(piece)]),
            mode,
            &records,
            &OpenChats::nobody,
            &how,
        );
        let handed = self.handed.marks();
        assert_eq!(
            handed.len(),
            before + 1,
            "the core hands one mark on: {spoken:?}\n{swept:?}"
        );
        (swept, *handed.last().unwrap())
    }

    /// `piece`, as the sweep names it.
    pub fn folder(&self, piece: &str) -> Folder {
        Folder {
            ws: self.f.ws.clone(),
            repo: self.f.repo.clone(),
            piece: piece.to_owned(),
        }
    }

    /// The child run on `mark` as the queue starts it, over the real deleter.
    pub fn child(&self, mark: ulid::Ulid) -> Outcome {
        self.child_with(mark, &HeldWalk::new())
    }

    /// The child run on `mark`, deleting through `deleter`.
    pub fn child_with(&self, mark: ulid::Ulid, deleter: &dyn Deleter) -> Outcome {
        child::run(
            Some(&self.data),
            &[OsString::from(mark.to_string())],
            deleter,
            &self.limits,
            self.now(),
        )
    }

    /// Now on the bench's clock.
    pub fn now(&self) -> jiff::Timestamp {
        at(self.clock.wall())
    }

    /// The kinds of `mark`'s lines.
    pub fn kinds(&self, mark: ulid::Ulid) -> Vec<StepKind> {
        self.steps(mark).iter().map(Step::kind).collect()
    }

    /// `mark`'s lines.
    pub fn steps(&self, mark: ulid::Ulid) -> Vec<Step> {
        self.records().steps_of(mark).unwrap().unwrap()
    }

    /// One more line of `mark`'s, as another process would append it.
    pub fn append(&self, mark: ulid::Ulid, step: Step) {
        let id = purlis_core::sweep::Mark {
            id: mark,
            folder: self.folder("done"),
        };
        self.records().step(&id, step).unwrap();
    }

    /// `mark`'s trash entry of `piece`, in the app state's place.
    pub fn entry(&self, mark: ulid::Ulid, piece: &str) -> PathBuf {
        self.state.join("trash").join(mark.to_string()).join(piece)
    }
}

/// A timestamp's text for a line appended by hand.
pub fn ts() -> String {
    at(START).to_string()
}

/// Where every bench's clock starts, in milliseconds since the epoch.
pub const START: u64 = 1_764_000_000_000;

/// The time `ms` milliseconds after the epoch.
pub fn at(ms: u64) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(i64::try_from(ms).unwrap()).unwrap()
}

/// **A spawn spy** (the queue's `Spawner` seam): it records each command and answers it with
/// the next scripted exit, after the number of polls scripted with it; it counts the children
/// running at once, and those stopped.
#[derive(Default)]
pub struct Spy {
    pub commands: Mutex<Vec<(Vec<OsString>, bool)>>,
    script: Mutex<std::collections::VecDeque<(usize, Option<i32>)>>,
    running: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub most: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub stopped: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Starts refused, as a wrapper that cannot be found is.
    pub refuse_lowered: std::sync::atomic::AtomicBool,
    /// Plain starts refused.
    pub refuse_plain: std::sync::atomic::AtomicBool,
    /// This many next starts refused, of either kind.
    pub refuse_next: std::sync::atomic::AtomicUsize,
    /// Every start asked for, refused ones too.
    pub tried: std::sync::atomic::AtomicUsize,
    /// Set by a test that finds its work spinning: the next start panics, ending the work.
    pub poisoned: std::sync::atomic::AtomicBool,
    /// Run on each child's mark as it starts, as the child's own work would: a test's way to
    /// write the line a real child writes.
    #[allow(clippy::type_complexity)]
    pub on_start: Mutex<Option<Box<dyn FnMut(ulid::Ulid) + Send>>>,
}

impl Spy {
    /// The children answer, in order: each `(polls before its exit, exit)`; past the script,
    /// at once and 0.
    pub fn scripted(script: &[(usize, Option<i32>)]) -> Self {
        let spy = Self::default();
        spy.script.lock().unwrap().extend(script.iter().copied());
        spy
    }

    /// The commands started, as words, and whether each was wrapped.
    pub fn started(&self) -> Vec<(Vec<OsString>, bool)> {
        self.commands.lock().unwrap().clone()
    }
}

struct Pretend {
    polls: usize,
    exit: Option<i32>,
    running: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stopped: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    done: bool,
}

impl Pretend {
    fn end(&mut self) {
        if !self.done {
            self.done = true;
            self.running
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl purlis_core::sweep::queue::Running for Pretend {
    fn exited(&mut self) -> std::io::Result<Option<Option<i32>>> {
        if self.polls > 0 {
            self.polls -= 1;
            return Ok(None);
        }
        self.end();
        Ok(Some(self.exit))
    }

    fn stop(&mut self) -> std::io::Result<()> {
        self.stopped
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.end();
        Ok(())
    }
}

impl purlis_core::sweep::queue::Spawner for Spy {
    fn start(
        &self,
        command: std::process::Command,
        _said_most: usize,
    ) -> std::io::Result<Box<dyn purlis_core::sweep::queue::Running>> {
        use std::sync::atomic::Ordering;
        let tried = self.tried.fetch_add(1, Ordering::SeqCst) + 1;
        assert!(
            !self.poisoned.load(Ordering::SeqCst),
            "the work spun: {tried} starts asked for with the clock standing still"
        );
        if self
            .refuse_next
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(std::io::Error::from(std::io::ErrorKind::WouldBlock));
        }
        let words = purlis_core::sweep::queue::words(&command);
        let wrapped = std::env::current_exe()
            .map(|exe| words.first() != Some(&exe.into_os_string()))
            .unwrap_or(true);
        if wrapped && self.refuse_lowered.load(Ordering::SeqCst) {
            return Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        }
        if !wrapped && self.refuse_plain.load(Ordering::SeqCst) {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        if let Some(mark) = words
            .last()
            .and_then(|word| word.to_str())
            .and_then(|word| ulid::Ulid::from_string(word).ok())
            && let Some(on_start) = self.on_start.lock().unwrap().as_mut()
        {
            on_start(mark);
        }
        self.commands.lock().unwrap().push((words, wrapped));
        let (polls, exit) = self
            .script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or((0, Some(0)));
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        Ok(Box::new(Pretend {
            polls,
            exit,
            running: self.running.clone(),
            stopped: self.stopped.clone(),
            done: false,
        }))
    }
}

/// A mark's id no other in the test holds: its time the clocks' start, its random part a count.
pub fn fresh() -> ulid::Ulid {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    ulid::Ulid::from_parts(
        START,
        u128::from(COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)),
    )
}

/// **One pass of `q`, driven on `clock`** with no sleep: each time the pass waits, the clock
/// moves on one poll. Bounded: past `most` waits it moves on past a child's whole time
/// (`Limits::deleter_runs_at_most`), so the queue stops what runs and the pass ends, and the
/// test's own assert on the count fails it rather than hanging. What the pass came to, and how
/// many waits it took.
pub fn driven(
    q: &purlis_core::sweep::queue::Queue<'_>,
    clock: &VirtualClock,
    limits: &Limits,
    most: usize,
) -> (purlis_core::sweep::queue::Passed, usize) {
    let poll = u64::try_from(limits.deleter_poll.as_millis()).unwrap();
    let beyond = u64::try_from(limits.deleter_runs_at_most.as_millis()).unwrap() + 1;
    std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        let mut waits = 0;
        while !pass.is_finished() {
            if pending(clock) {
                waits += 1;
                clock.advance(if waits > most { beyond } else { poll });
            }
            std::thread::yield_now();
        }
        (pass.join().unwrap(), waits)
    })
}

/// Whether a wait on `clock` is still ahead of it: one the last move already reached is about
/// to end, and is not counted again.
pub fn pending(clock: &VirtualClock) -> bool {
    use purlis_core::forge::budget::Time as _;
    let now = clock.monotonic();
    clock.waiting_for().iter().any(|until| *until > now)
}

/// **One pass of `q` with real children, driven on `clock`**: each time the pass waits, the
/// clock moves on one poll and a millisecond of real time goes by, so a real child has time to
/// end. Bounded by `wall`: past it the clock moves on past a child's whole time
/// (`Limits::deleter_runs_at_most`), so the queue stops what still runs and the pass ends, and
/// the test's own asserts fail it rather than hanging.
pub fn driven_for(
    q: &purlis_core::sweep::queue::Queue<'_>,
    clock: &VirtualClock,
    limits: &Limits,
    wall: std::time::Duration,
) -> purlis_core::sweep::queue::Passed {
    let poll = u64::try_from(limits.deleter_poll.as_millis()).unwrap();
    let beyond = u64::try_from(limits.deleter_runs_at_most.as_millis()).unwrap() + 1;
    let real = SystemClock::new();
    let wall = u64::try_from(wall.as_millis()).unwrap();
    let began = real.monotonic();
    std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        while !pass.is_finished() {
            if pending(clock) {
                if real.monotonic() - began > wall {
                    clock.advance(beyond);
                } else {
                    real.wait_until(real.monotonic() + 1);
                    clock.advance(poll);
                }
            }
            std::thread::yield_now();
        }
        pass.join().unwrap()
    })
}
