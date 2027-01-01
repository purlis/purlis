// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Steps 10 and 11 move the folder into the trash, and a folder that changed or crosses a disk
//! is set aside or left for the person** (A3b.2, #8158, design §3.4 *Move*, *Every step has a
//! direction*, *A roll-forward that keeps failing*, *Set aside*; §3.5 *Where* 3; §3.9). The
//! trash path runs here, over the `Deleter` fake and a scripted rename, on real git with one
//! clone; production keeps `remove_as` until A4.2's switch. Every test here is named for the
//! sweep, so the no-sleep lint reads it (R-606): an open handle's retries wait on T1's
//! `VirtualClock`, never on a sleep.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::deleter::ByHand;
use purlis_core::sweep::trash::{self, Places, Rename};
use purlis_core::sweep::{
    Folder, Memory, Mode, Records, Scope, Step, StepKind, Swept, TrashPath, Trigger,
};
use purlis_same_user::{HeldDirectory, PrivateDirectory};

use super::super::support::Fixture;
use super::{How, swept_as};

mod a_copy_s_recovery_unlocks_a_registration_locked_for_a_mark_it_does_not_hold;
pub mod a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark;
mod a_delete_that_waits_after_removed_is_counted;
mod a_failed_rename_back_sets_the_entry_aside_with_its_manifest;
mod a_folder_on_another_disk_is_left_for_the_person;
mod a_folder_on_another_disk_waits_for_the_person;
mod a_folder_that_changed_since_it_was_judged_is_set_aside;
mod a_folder_written_to_during_the_move_goes_back;
mod a_lock_taken_during_the_move_keeps_the_folder;
mod a_place_on_the_plane_is_reached_only_by_a_held_walk;
mod a_set_aside_entry_is_left_alone;
mod an_open_handle_is_retried_three_times_on_the_clock;
mod every_fail_why_has_its_words_and_its_short_form;
mod every_step_keeps_its_direction;
pub mod finish_removing_rolls_forward_and_resets_the_count;
mod recover_returns_what_it_settled_and_set_aside;
mod recovery_and_its_run_count_a_failure_once;
pub mod recovery_follows_its_table_row_for_row;
mod recovery_leaves_a_live_child_s_mark;
mod recovery_writes_no_deleted_where_a_set_aside_place_cannot_be_told;
mod the_explorer_s_remove_of_a_set_aside_folder_says_where_it_is;
mod the_explorer_s_remove_says_why_it_could_not_remove;
pub mod three_failed_roll_forwards_set_the_entry_aside;

/// `EXDEV`, "cross-device link": 18 on Linux and on macOS alike.
pub const EXDEV: i32 = 18;
/// `EBUSY`, "resource busy": 16 on Linux and on macOS alike, what an open handle answers.
pub const EBUSY: i32 = 16;
/// `EACCES`, "permission denied": 13 on Linux and on macOS alike.
pub const EACCES: i32 = 13;

/// What arrives in the folder as it moves: a hook run with the folder's path.
type Arrival = Box<dyn FnOnce(&Path) + Send>;

/// **A rename a test scripts** (the `Rename` seam): `EXDEV` its first `exdev` times, `EBUSY`
/// its next `busy` times, then on the disk. `before` runs on the folder at its place just before
/// the rename that moves it, `after` on the entry just after it, and the move back fails with
/// `EACCES` where `back_fails`.
#[derive(Default)]
pub struct Scripted {
    exdev: Mutex<usize>,
    busy: Mutex<usize>,
    pub back_fails: AtomicBool,
    before: Mutex<Option<Arrival>>,
    after: Mutex<Option<Arrival>>,
    /// How many renames were tried, each way.
    tried: Mutex<(usize, usize)>,
}

impl Scripted {
    pub fn exdev(self, times: usize) -> Self {
        *self.exdev.lock().unwrap() = times;
        self
    }

    pub fn busy(self, times: usize) -> Self {
        *self.busy.lock().unwrap() = times;
        self
    }

    pub fn back_fails(self) -> Self {
        self.back_fails.store(true, Ordering::SeqCst);
        self
    }

    /// `arrive` runs on the folder at its place, just before the rename that moves it.
    pub fn before(self, arrive: impl FnOnce(&Path) + Send + 'static) -> Self {
        *self.before.lock().unwrap() = Some(Box::new(arrive));
        self
    }

    /// `arrive` runs on the entry in the trash, just after the rename that moved it.
    pub fn after(self, arrive: impl FnOnce(&Path) + Send + 'static) -> Self {
        *self.after.lock().unwrap() = Some(Box::new(arrive));
        self
    }

    /// The renames tried into the trash, and back.
    pub fn tried(&self) -> (usize, usize) {
        *self.tried.lock().unwrap()
    }
}

impl Rename for Scripted {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        self.tried.lock().unwrap().0 += 1;
        {
            let mut left = self.exdev.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                return Err(io::Error::from_raw_os_error(EXDEV));
            }
        }
        {
            let mut left = self.busy.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                return Err(io::Error::from_raw_os_error(EBUSY));
            }
        }
        if let Some(arrive) = self.before.lock().unwrap().take() {
            arrive(&from.path().join(name));
        }
        trash::OnDisk.rename(from, name, into, to)?;
        if let Some(arrive) = self.after.lock().unwrap().take() {
            arrive(&into.path().join(to));
        }
        Ok(())
    }

    fn rename_back(
        &self,
        from: &PrivateDirectory,
        name: &str,
        into: &HeldDirectory,
        to: &str,
    ) -> io::Result<()> {
        self.tried.lock().unwrap().1 += 1;
        if self.back_fails.load(Ordering::SeqCst) {
            return Err(io::Error::from_raw_os_error(EACCES));
        }
        from.rename_back(name, into, to)
    }
}

/// **The trash path's bench**: an app state of its own beside the plane, the project's state
/// folder in it, T1's clock, the scripted rename and the `Deleter` fake.
pub struct Bench {
    _dir: tempfile::TempDir,
    pub plane: PathBuf,
    pub state: PathBuf,
    pub project_state: PathBuf,
    pub clock: VirtualClock,
    pub rename: Scripted,
    pub deleter: ByHand,
}

impl Bench {
    /// A bench for `f`'s plane, renaming as `rename` does.
    pub fn new(f: &Fixture, rename: Scripted) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = dir
            .path()
            .canonicalize()
            .unwrap()
            .join("data/app-state/key");
        PrivateDirectory::open(&state).unwrap();
        let plane = f.plane.canonicalize().unwrap();
        let project_state = plane.join(".purlis");
        std::fs::create_dir_all(&project_state).unwrap();
        Self {
            _dir: dir,
            plane,
            state,
            project_state,
            clock: VirtualClock::new(1_764_000_000_000, 0),
            rename,
            deleter: ByHand::new(),
        }
    }

    /// The trash path the run removes through.
    pub fn path(&self) -> TrashPath<'_> {
        TrashPath {
            places: Places {
                plane: &self.plane,
                state: &self.state,
                project_state: &self.project_state,
            },
            rename: &self.rename,
            deleter: &self.deleter,
            time: &self.clock,
            queue: None,
        }
    }

    /// The trash entry of mark `id` for folder `piece`, in the app state's place.
    pub fn entry(&self, id: ulid::Ulid, piece: &str) -> PathBuf {
        self.state.join("trash").join(id.to_string()).join(piece)
    }
}

/// `f`'s folder `piece`, as the sweep names it.
pub fn folder(f: &Fixture, piece: &str) -> Folder {
    Folder {
        ws: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    }
}

/// A run of `mode` over `f`'s folder `piece` through the bench's trash path, asked as `trigger`
/// with nobody open: its answer and what it said.
pub fn removed_through(
    f: &Fixture,
    piece: &str,
    mode: Mode,
    trigger: Trigger,
    records: &dyn Records,
    bench: &Bench,
) -> (Swept, Vec<String>) {
    let path = bench.path();
    let how = How {
        trigger,
        mounts: None,
        trash: Some(&path),
    };
    swept_as(
        &f.plane,
        Scope::Folders(vec![folder(f, piece)]),
        mode,
        records,
        &OpenChats::nobody,
        &how,
    )
}

/// The person's Remove of `f`'s folder `piece` through the bench's trash path.
pub fn removed_by_you(
    f: &Fixture,
    piece: &str,
    records: &dyn Records,
    bench: &Bench,
) -> (Swept, Vec<String>) {
    removed_through(
        f,
        piece,
        super::removal::you(),
        Trigger::You,
        records,
        bench,
    )
}

/// The steps `records` holds of the marks of `piece`, in order.
pub fn steps_of(records: &Memory, piece: &str) -> Vec<Step> {
    records
        .steps()
        .into_iter()
        .filter(|(mark, _)| mark.folder.piece == piece)
        .map(|(_, step)| step)
        .collect()
}

/// [`steps_of`]'s kinds.
pub fn kinds_of(records: &Memory, piece: &str) -> Vec<StepKind> {
    steps_of(records, piece).iter().map(Step::kind).collect()
}

/// The id of the one mark `records` holds of `piece`.
pub fn mark_of(records: &Memory, piece: &str) -> purlis_core::sweep::Mark {
    let mut marks: Vec<_> = records
        .steps()
        .into_iter()
        .filter(|(mark, _)| mark.folder.piece == piece)
        .map(|(mark, _)| mark)
        .collect();
    marks.dedup();
    assert_eq!(marks.len(), 1, "one mark of {piece}: {marks:?}");
    marks.remove(0)
}

/// Every path below `root`, links not followed, relative to it, sorted.
pub fn every_path(root: &Path) -> Vec<String> {
    super::manifest::every_path(root)
}
