// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A set-aside folder is put back, or deleted after a question** (M4, #8170, design §3.4 *Set
//! aside*): `sweep::setaside` over real git with one clone, the trash path's bench and the real
//! deleter. Each folder is set aside by a removal that stopped where a run of purlis's can stop.
//! Every test here is named for the sweep, so the no-sleep lint reads it (R-606).

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

use purlis_core::forge::budget::Time as _;
use purlis_core::pieces::Who;
use purlis_core::sweep::deleter::{Deleter, HeldWalk};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::setaside::{self, Acting, Question, Stop};
use purlis_core::sweep::sweeper::Standing;
use purlis_core::sweep::{
    Limits, Mark, Memory, PlaceRoot, Records, SetAsideWhy, Step, StepKind, TrashPath,
};

use super::super::support::Fixture;
use super::manifest::plane_and_folder;
use super::trash_path::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;
use super::trash_path::recovery_follows_its_table_row_for_row::set_aside;
use super::trash_path::{Bench, Scripted, removed_by_you};

mod a_delete_asked_mark_is_never_finished_while_its_entry_exists;
mod a_missing_manifest_lists_nothing_and_still_asks;
mod a_put_back_that_fails_answers_its_fail_why_and_stays_set_aside;
mod a_set_aside_folder_is_shown_and_can_be_put_back_or_deleted;
mod delete_it_deletes_only_what_it_showed;
mod put_it_back_needs_git_s_record_and_its_place;
mod the_delete_question_answers_from_the_kept_walk;

/// **One set-aside folder**, `done`, and what it is acted on through.
pub struct Aside<R: Records> {
    pub f: Fixture,
    /// Where the folder was.
    pub done: PathBuf,
    pub records: R,
    pub bench: Bench,
    pub mark: Mark,
}

/// `done` in the trash, set aside as `why` by a removal that died after its `moved` line: git's
/// record of it stands, locked. Recorded by what `make` makes.
pub fn aside_in<R: Records>(why: SetAsideWhy, make: impl FnOnce(&Bench) -> R) -> Aside<R> {
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = make(&bench);
    let crashing = Crashing {
        inner: &records,
        after: 2,
        written: AtomicUsize::new(0),
    };
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        removed_by_you(&f, "done", &crashing, &bench)
    }));
    assert!(died.is_err(), "the run died after `moved`");
    let mark = records.open_marks(&f.ws).unwrap().remove(0);
    let aside = Aside {
        f,
        done,
        records,
        bench,
        mark,
    };
    assert_eq!(aside.kinds(), [StepKind::Marked, StepKind::Moved]);
    aside.sets_aside(why);
    aside
}

/// [`aside_in`] over records in memory.
pub fn aside(why: SetAsideWhy) -> Aside<Memory> {
    aside_in(why, |_| Memory::new().unwrap())
}

/// The real records of `bench`'s state.
pub fn on_disk(bench: &Bench) -> StateRecords {
    StateRecords::at(&bench.state)
        .with_project(&bench.project_state)
        .with_plane(&bench.plane)
}

impl<R: Records> Aside<R> {
    /// Its entry in the trash.
    pub fn entry(&self) -> PathBuf {
        self.bench.entry(self.mark.id, "done")
    }

    pub fn steps(&self) -> Vec<Step> {
        self.records.steps_of(self.mark.id).unwrap().unwrap()
    }

    pub fn kinds(&self) -> Vec<StepKind> {
        self.steps().iter().map(Step::kind).collect()
    }

    /// One more line of its mark's.
    pub fn step(&self, step: Step) {
        self.records.step(&self.mark, step).unwrap();
    }

    /// Its entry in the trash set aside as `why`.
    pub fn sets_aside(&self, why: SetAsideWhy) {
        let path = format!("trash/{}/done", self.mark.id);
        self.step(set_aside(PlaceRoot::State, path, why));
    }

    /// The walk the sweeper's thread makes of it.
    pub fn walk(&self) {
        setaside::keep_walks(
            &self.records,
            &self.bench.path().places,
            std::slice::from_ref(&self.f.ws),
            &Limits::default(),
        );
    }

    pub fn question(&self) -> Result<Question, Stop> {
        let mark = self.mark.id.to_string();
        setaside::delete_question(&self.records, &self.f.ws, &mark, &Limits::default())
    }

    /// Walked, then asked.
    pub fn asked(&self) -> Question {
        self.walk();
        self.question().expect("the question answers")
    }

    /// **Delete it…** pressed on what `seen` showed.
    pub fn delete(&self, seen: &str) -> Result<(), Stop> {
        self.delete_through(&self.records, &HeldWalk::new(), seen)
    }

    /// [`Self::delete`], recorded by `records`, through `deleter`.
    pub fn delete_through(
        &self,
        records: &dyn Records,
        deleter: &dyn Deleter,
        seen: &str,
    ) -> Result<(), Stop> {
        let mark = self.mark.id.to_string();
        acting(&self.bench, records, deleter, &Standing::Sweeps, |with| {
            setaside::delete(with, &self.f.ws, &mark, seen)
        })
    }

    /// **Put it back** pressed.
    pub fn put_back(&self) -> Result<(), Stop> {
        let mark = self.mark.id.to_string();
        let deleter = HeldWalk::new();
        acting(
            &self.bench,
            &self.records,
            &deleter,
            &Standing::Sweeps,
            |with| setaside::put_back(with, &self.f.ws, &mark),
        )
    }

    /// git's record of it taken away.
    pub fn record_goes(&self) {
        std::fs::remove_dir_all(super::manifest::record_of(&self.f, "done")).unwrap();
    }

    /// Whether git still lists its registration.
    pub fn registered(&self) -> bool {
        purlis_core::worktree::list(&self.f.plane, &self.f.ws, &self.f.repo)
            .unwrap()
            .iter()
            .any(|one| one.piece == "done")
    }

    /// Whether its branch stands in the clone.
    pub fn branch_stands(&self) -> bool {
        self.f.clone.join(".git/refs/heads/done").is_file()
    }

    /// How many `removed` lines the piece log holds of it.
    pub fn logged(&self) -> usize {
        let any = purlis_core::pieces::log_path(&self.f.plane, &self.f.ws, "any");
        std::fs::read_dir(any.parent().unwrap())
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|log| {
                let text = std::fs::read_to_string(log.path()).unwrap();
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                    .collect::<Vec<_>>()
            })
            .filter(|line| line["event"] == "removed" && line["piece"] == "done")
            .count()
    }
}

/// `then`, with what an act on `bench`'s set-aside folders is run with.
pub fn acting<T>(
    bench: &Bench,
    records: &dyn Records,
    deleter: &dyn Deleter,
    standing: &Standing,
    then: impl FnOnce(&Acting<'_>) -> T,
) -> T {
    let trash = TrashPath {
        deleter,
        ..bench.path()
    };
    then(&Acting {
        plane: &bench.plane,
        standing,
        records,
        trash: &trash,
        who: &Who::here(None, None, None),
        now: jiff::Timestamp::from_millisecond(i64::try_from(bench.clock.wall()).unwrap()).unwrap(),
        limits: &Limits::default(),
    })
}
