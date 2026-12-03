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
use purlis_core::forge::budget::VirtualClock;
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
mod a_second_deleter_on_one_mark_exits_at_once;
mod a_set_aside_mark_outlives_its_month_while_its_entry_exists;
mod a_swapped_in_entry_is_set_aside_not_deleted;
mod an_in_place_mark_left_without_emptied_is_finished_by_the_child;
mod bytes_freed_is_the_child_s_count;
mod the_background_wrapper_runs_and_exit_70_runs_plain;
mod the_deleter_chmods_once_stays_on_its_device_and_records_what_it_freed;
mod the_deleter_runs_one_at_a_time_and_faster_at_the_floor;
mod the_deleter_takes_only_what_a_mark_allows;
mod the_deleting_child_acts_only_where_it_may_write_the_record;
mod the_deleting_child_gets_only_its_named_variables;
mod the_deleting_child_starts_from_current_exe_with_a_clean_environment;
mod the_deleting_child_takes_no_path_from_its_caller;
mod the_floor_swaps_to_an_unthrottled_child_and_exit_70_runs_plain;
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
            clock: VirtualClock::new(1_764_000_000_000, 0),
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
        let deleter = HeldWalk::new();
        let path = TrashPath {
            places: self.places(),
            rename: &self.rename,
            deleter: &deleter,
            time: &self.clock,
            queue: Some(&self.handed),
        };
        let how = How {
            trigger: Trigger::You,
            mounts: None,
            trash: Some(&path),
        };
        let records = self.records();
        let before = self.handed.marks().len();
        let (swept, spoken) = swept_as(
            &self.f.plane,
            Scope::Folders(vec![self.folder(piece)]),
            super::removal::you(),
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
            jiff::Timestamp::now(),
        )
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
    jiff::Timestamp::now().to_string()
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
    ) -> std::io::Result<Box<dyn purlis_core::sweep::queue::Running>> {
        use std::sync::atomic::Ordering;
        let words = purlis_core::sweep::queue::words(&command);
        let wrapped = std::env::current_exe()
            .map(|exe| words.first() != Some(&exe.into_os_string()))
            .unwrap_or(true);
        if wrapped && self.refuse_lowered.load(Ordering::SeqCst) {
            return Err(std::io::Error::from(std::io::ErrorKind::NotFound));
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

/// A mark's id no other in the test holds: its time now, its random part a count.
pub fn fresh() -> ulid::Ulid {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let ms = u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap();
    ulid::Ulid::from_parts(
        ms,
        u128::from(COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)),
    )
}
