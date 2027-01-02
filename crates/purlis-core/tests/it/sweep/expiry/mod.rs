// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis keeps expires only when the clocks agree** (R1.2, #8161, design §3.6): the
//! sweeper's real steps, run as its thread runs them, over a plane with one clone and T1's
//! `VirtualClock`. Every test here is named for the sweep, so the no-sleep lint reads it (R-606).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::sweeper::{self, Limiter, Real, Steps as _, WhoIsOpen};
use purlis_core::sweep::{
    BranchFate, Expiring, Folder, Freshness, LastCommit, Limits, Mark, Marked, Pending, RemovedWhy,
    Steady, Step, Trigger, Writer,
};

use super::super::support::{self, Fixture, git};

mod a_clock_jump_removes_and_expires_nothing;
mod a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep;
mod a_set_aside_mark_is_listed_in_removed_while_its_entry_exists;
mod expiry_waits_until_the_clocks_agree;
mod hidden_refs_expire_by_their_own_age;
mod the_retention_pass_touches_only_the_files_it_names;
mod the_sweepers_thread_asks_for_an_expiry_after_each_run;

pub const MINUTE: u64 = 60 * 1000;
pub const HOUR: u64 = 60 * MINUTE;
pub const DAY: u64 = 24 * HOUR;
/// When every test here begins: 2025-11-24T16:00:00Z.
pub const START: u64 = 1_764_000_000_000;

/// The time `ms` milliseconds since the epoch.
pub fn time(ms: u64) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(i64::try_from(ms).unwrap()).unwrap()
}

/// A mark of `piece` in `ws`'s `api`, minted at `ms`.
pub fn mark(ws: &str, piece: &str, ms: u64, n: u128) -> Mark {
    Mark {
        id: ulid::Ulid::from_parts(ms, n),
        folder: Folder {
            ws: ws.to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
    }
}

/// `mark`'s judgment, written when it was minted.
pub fn judged(mark: &Mark) -> Marked {
    Marked {
        ts: time(mark.id.timestamp_ms()).to_string(),
        ws: mark.folder.ws.clone(),
        repo: mark.folder.repo.clone(),
        piece: mark.folder.piece.clone(),
        branch: mark.folder.piece.clone(),
        judged_tip: "9f31e19d0c2b9f31e19d0c2b9f31e19d0c2b9f31".to_owned(),
        base: "main".to_owned(),
        upstream: Default::default(),
        fate: BranchFate::Deleted,
        last_commit: LastCommit {
            sha: "9f31e19d0c2b9f31e19d0c2b9f31e19d0c2b9f31".to_owned(),
            subject: "Retry the queue once".to_owned(),
            at: "2025-09-01T18:00:00Z".to_owned(),
        },
        checkout_bytes: 412_000_000,
        why: RemovedWhy::OnBase,
        trigger: Trigger::You,
        title: Some("Fix the merge queue retry".to_owned()),
        by: "you".to_owned(),
        writer: Writer { pid: 1 },
    }
}

/// `mark`'s first step.
pub fn marked(mark: &Mark) -> Step {
    Step::Marked(Box::new(judged(mark)))
}

struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

/// **A project whose sweeper runs by hand**: the real steps over one clone, on T1's clock, with
/// what the thread keeps between two runs.
pub struct Bench {
    pub f: Fixture,
    pub state: PathBuf,
    pub clock: Arc<VirtualClock>,
    real: Real,
    limiter: Limiter,
    expiring: Expiring,
    steady: Steady,
    trigger: Trigger,
}

impl Bench {
    /// A project just opened, its runs each with `trigger` pending.
    pub fn new(trigger: Trigger) -> Self {
        let f = support::plane_with_clone("api");
        let records = purlis_core::prune::records_for(&f.plane, false, false, time(START));
        drop(records.unwrap());
        let state = purlis_core::appstate::dir(&f.plane).expect("made");
        let clock = Arc::new(VirtualClock::new(START, 0));
        let real = Real {
            plane: f.plane.clone(),
            open: Arc::new(Nobody),
            isolation: Default::default(),
            state: state.clone(),
            cache: Arc::new(purlis_core::finished::RequestCache::empty()),
            ask: Arc::new(|ws: &str, repo: &str, branch: &str| {
                purlis_core::finished::Forges::unasked()(ws, repo, branch)
            }),
            measure: None,
            deleting: None,
            arrival_followed: Arc::new(AtomicBool::new(true)),
            time: Arc::clone(&clock) as _,
            clearing: None,
        };
        let steady = Steady::begun(&*clock, &Limits::default());
        Self {
            f,
            state,
            clock,
            real,
            limiter: Limiter::new(Limits::default().readers),
            expiring: Expiring::default(),
            steady,
            trigger,
        }
    }

    /// One run, as the thread makes it: recovery, the sweep through `run_once`, the expiry.
    pub fn run(&mut self) {
        let pending = Pending::new(
            sweeper::every_folder(&self.f.plane),
            self.trigger,
            Freshness::CacheOnly,
        );
        self.real.recover(&self.limiter);
        self.real.sweep(&pending, &self.limiter, &|| false, &|_| {});
        self.real
            .expire(&mut self.expiring, &mut self.steady, &|| false);
    }

    /// `ms` later by both clocks, a run's expiry alone: no recovery and no sweep before it.
    pub fn expire_after(&mut self, ms: u64) {
        self.clock.advance(ms);
        self.real
            .expire(&mut self.expiring, &mut self.steady, &|| false);
    }

    /// `ms` later by both clocks, one run.
    pub fn run_after(&mut self, ms: u64) {
        self.clock.advance(ms);
        self.run();
    }

    /// The app quits and is started again: a monotonic clock of its own, and nothing remembered.
    pub fn launched_again(&mut self) {
        self.clock.set_monotonic(0);
        self.expiring = Expiring::default();
        self.steady = Steady::begun(&*self.clock, &Limits::default());
    }

    /// Two runs a day apart: the daily pass has noted its time once, at [`START`] and a day.
    pub fn settled(&mut self) {
        self.run();
        self.run_after(DAY);
    }

    /// The records, as the sweeper reads them.
    pub fn records(&self) -> StateRecords {
        StateRecords::reading(&self.state, &self.f.plane)
    }

    /// A hidden ref minted at `ms`, at the clone's commit: its whole name.
    pub fn hidden(&self, ms: u64, n: u128) -> String {
        let name = format!("refs/purlis/removed/{}", ulid::Ulid::from_parts(ms, n));
        self.points(&name);
        name
    }

    /// The ref `name` made at the clone's commit.
    pub fn points(&self, name: &str) {
        git(&self.f.clone, &["update-ref", name, "HEAD"]);
    }

    /// Whether the clone has the ref `name`.
    pub fn has(&self, name: &str) -> bool {
        support::git_tried(&self.f.clone, &["show-ref", "--verify", "--quiet", name])
            .status
            .success()
    }

    /// A Removed line of `ms`: the month file it is in.
    pub fn removed_line(&self, ms: u64, n: u128) -> PathBuf {
        let mark = mark(&self.f.ws, "done", ms, n);
        let line = judged(&mark).removed_line(mark.id, BranchFate::Deleted);
        let removed = purlis_core::sweep::removed::Removed::at(&self.state);
        removed.append(&self.f.ws, &line).unwrap();
        removed.file_of(&self.f.ws, &line.ts).unwrap()
    }

    /// The wall clock's reading.
    pub fn wall(&self) -> u64 {
        self.clock.wall()
    }
}

/// Every file below `dir`, by its path, with what it holds.
pub fn files_in(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(dir) = left.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                left.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    found
}
