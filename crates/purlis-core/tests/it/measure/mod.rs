// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure queue and worker** (D2, #8162, design §5.2, §5.3): sizes kept in the model, at
//! a pace that never competes with the person's work. Every test here is named for the measure,
//! so the no-sleep lint reads it (R-606).

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::{Folder, Timestamp};

mod a_disk_under_pressure_sets_the_measure_pace;
mod a_folder_gone_is_forgotten_and_one_cut_again_is_measured_anew;
mod a_hidden_window_reads_free_space_only_while_a_task_waits;
mod a_measure_pass_emits_at_most_one_event_a_second;
mod a_trash_deletion_still_reads_free_space_while_hidden;
mod a_two_disk_model_serializes_as_its_snapshot;
mod du_reads_one_walk_per_folder_under_a_twenty_chat_event_script;
mod each_event_dirties_its_folder_and_it_is_remeasured_after_thirty_quiet_seconds;
mod free_space_is_read_after_each_event_and_every_sixty_seconds_while_shown;
mod on_linux_the_timer_marks_every_folder_the_watch_cannot_hear;
mod one_filesystem_reached_by_two_folders_is_one_disk;
mod pressure_holds_tasks_and_never_the_person;
mod pressure_is_on_when_any_disk_holding_folders_is_under_its_threshold;
mod pressure_on_turns_the_clearing_on_and_off_per_filesystem;
mod pressure_turns_on_below_the_threshold_and_off_five_gb_above_it;
mod prune_dry_run_prints_each_folders_size_from_the_cache;
mod the_full_measure_pass_over_168_folders_is_timed_for_the_gate;
mod the_measure_pass_runs_after_recover_and_the_sweep_under_one_limiter;
mod the_measure_queue_is_pure_on_an_injected_clock;
mod the_measure_queue_keeps_its_pace;
mod the_measure_takes_the_sweeps_ignored_reading_and_starts_no_git;
mod the_measure_worker_answers_kept_sizes_as_stale_until_it_measures_them;
mod while_every_window_is_hidden_nothing_is_measured;

/// The folder `piece` of `api` in `alpha`.
pub(super) fn folder(piece: &str) -> Folder {
    Folder {
        ws: "alpha".into(),
        repo: "api".into(),
        piece: piece.into(),
    }
}

/// The moment `clock` reads now.
pub(super) fn at(clock: &VirtualClock) -> Timestamp {
    Timestamp::read(clock)
}

/// One second, in the clock's milliseconds.
pub(super) const SECOND: u64 = 1_000;

/// One minute, in the clock's milliseconds.
pub(super) const MINUTE: u64 = 60 * SECOND;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use purlis_core::forklock::counting::Carried;
use purlis_core::measure::worker::{Built, Shown, Worker};
use purlis_core::measure::{Measure, Volume};
use purlis_core::sweep::Limits;

/// **A project of branch folders**, no git in it: each folder of `api` in `alpha` holds a
/// `Cargo.toml` and a 64 KiB `target/`, so its `--ignored` reading names one build output.
pub(super) struct Project {
    _dir: tempfile::TempDir,
    pub(super) plane: PathBuf,
}

pub(super) fn project(pieces: &[&str]) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    for piece in pieces {
        let at = purlis_core::worktree::path_for(&plane, "alpha", "api", piece).unwrap();
        std::fs::create_dir_all(at.join("target/debug")).unwrap();
        std::fs::write(at.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(at.join("target/debug/app"), vec![7u8; 64 * 1024]).unwrap();
    }
    Project { _dir: dir, plane }
}

/// The sweep's readings of `pieces`: each ignores `target/`.
pub(super) fn readings(pieces: &[&str]) -> BTreeMap<Folder, Vec<String>> {
    pieces
        .iter()
        .map(|piece| (folder(piece), vec!["target/".to_owned()]))
        .collect()
}

/// **A `Measure` that records each folder it walks**, answering 4 KiB for each path; where
/// `real` it runs the real `du` instead, through the background class, so a counted scope sees
/// its process.
#[derive(Default)]
pub(super) struct Recorded {
    walked: Mutex<Vec<PathBuf>>,
    real: bool,
    /// Hidden as each walk ends: every window hid while a pass measured.
    hides: Option<Arc<Shown>>,
}

impl Recorded {
    /// A fake that hides every window of `shown` as it walks.
    pub(super) fn hiding(shown: &Arc<Shown>) -> Recorded {
        Recorded {
            hides: Some(Arc::clone(shown)),
            ..Recorded::default()
        }
    }

    pub(super) fn real() -> Recorded {
        Recorded {
            real: true,
            ..Recorded::default()
        }
    }

    /// The folders walked, in order.
    pub(super) fn walked(&self) -> Vec<PathBuf> {
        self.walked.lock().unwrap().clone()
    }

    /// How many walks of `piece`.
    pub(super) fn walks_of(&self, plane: &Path, piece: &str) -> usize {
        let at = purlis_core::worktree::path_for(plane, "alpha", "api", piece).unwrap();
        self.walked().iter().filter(|one| **one == at).count()
    }
}

impl Measure for Recorded {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        self.walked.lock().unwrap().push(paths[0].clone());
        if let Some(shown) = &self.hides {
            shown.set_every_hidden(true);
        }
        if self.real {
            purlis_core::measure::du::walk(&purlis_core::background::Background::here(), paths)
        } else {
            vec![Some(4); paths.len()]
        }
    }
}

/// A worker over `plane` on `clock`, measuring with `measure`, reading `shown`, counting in
/// `counts`, its sizes kept under `data` where one is given; and the clock's waits begun once
/// it waits for the first time.
pub(super) fn worker(
    plane: &Path,
    clock: &Arc<VirtualClock>,
    measure: &Arc<Recorded>,
    shown: &Arc<Shown>,
    counts: Carried,
    data: Option<&Path>,
) -> Worker {
    worker_with(
        plane,
        clock,
        measure,
        // No disk: these tests are the measure's, and free space is D3's to read.
        Arc::new(purlis_core::measure::Volumes::new()),
        shown,
        counts,
        data,
        false,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "each is a seam a test sets: the fakes, the signal, its scope, its file and the timer"
)]
pub(super) fn worker_with(
    plane: &Path,
    clock: &Arc<VirtualClock>,
    measure: &Arc<Recorded>,
    volume: Arc<dyn Volume>,
    shown: &Arc<Shown>,
    counts: Carried,
    data: Option<&Path>,
    timer_fallback: bool,
) -> Worker {
    let begun = clock.waits_begun();
    let worker = Worker::start_counted(
        Built {
            plane: plane.to_owned(),
            data: data.map(Path::to_owned),
            time: Arc::clone(clock) as _,
            measure: Arc::clone(measure) as _,
            volume,
            shown: Arc::clone(shown),
            limits: Limits::default(),
            changed: None,
            room: None,
            timer_fallback,
        },
        counts,
    )
    .expect("the worker starts");
    clock.until_waiting(begun + 1);
    worker
}

/// Runs `act`, which wakes the worker, and waits until it waits again.
pub(super) fn then_idle(clock: &VirtualClock, act: impl FnOnce()) {
    let begun = clock.waits_begun();
    act();
    clock.until_waiting(begun + 1);
}

/// Moves `clock` `ms` forward, where the worker's next wait ends at that moment or before, and
/// waits until it waits again.
pub(super) fn advance_to_its_due(clock: &VirtualClock, ms: u64) {
    then_idle(clock, || clock.advance(ms));
}

/// One decimal gigabyte, as the disk is shown (C31).
pub(super) const GB: u64 = 1_000_000_000;

/// **A project on two filesystems** (D3, R-255): each folder of `api` in `alpha` and `beta`, as
/// [`project`] makes them, and a `Volumes` fake that puts `alpha`'s branch folders on a disk of
/// its own and `beta`'s on another, so their free space is met in a test.
pub(super) struct TwoDisks {
    pub(super) p: Project,
    pub(super) alpha: PathBuf,
    pub(super) beta: PathBuf,
    pub(super) volumes: Arc<purlis_core::measure::Volumes>,
}

/// [`TwoDisks`], `alpha`'s disk `free_a` free of `size_a`, `beta`'s `free_b` of `size_b`.
pub(super) fn two_disks(free_a: u64, size_a: u64, free_b: u64, size_b: u64) -> TwoDisks {
    let p = project(&[]);
    let mut roots = Vec::new();
    for ws in ["alpha", "beta"] {
        let at = purlis_core::worktree::path_for(&p.plane, ws, "api", "lane").unwrap();
        std::fs::create_dir_all(at.join("target/debug")).unwrap();
        std::fs::write(at.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(at.join("target/debug/app"), vec![7u8; 64 * 1024]).unwrap();
        roots.push(at.parent().unwrap().parent().unwrap().to_path_buf());
    }
    let [alpha, beta] = <[PathBuf; 2]>::try_from(roots).unwrap();
    let volumes = Arc::new(
        purlis_core::measure::Volumes::new()
            .disk(&alpha, free_a, size_a)
            .disk(&beta, free_b, size_b),
    );
    TwoDisks {
        p,
        alpha,
        beta,
        volumes,
    }
}

/// The sweep's reading of the folder `lane` of `api` in each of `alpha` and `beta`.
pub(super) fn both_lanes() -> BTreeMap<Folder, Vec<String>> {
    ["alpha", "beta"]
        .into_iter()
        .map(|ws| {
            (
                Folder {
                    ws: ws.into(),
                    repo: "api".into(),
                    piece: "lane".into(),
                },
                vec!["target/".to_owned()],
            )
        })
        .collect()
}

/// A worker over `disks`' project on `clock`, a window shown.
pub(super) fn worker_on(disks: &TwoDisks, clock: &Arc<VirtualClock>) -> Worker {
    worker_with(
        &disks.p.plane,
        clock,
        &Arc::new(Recorded::default()),
        Arc::clone(&disks.volumes) as _,
        &Shown::new(),
        Carried::default(),
        None,
        false,
    )
}
