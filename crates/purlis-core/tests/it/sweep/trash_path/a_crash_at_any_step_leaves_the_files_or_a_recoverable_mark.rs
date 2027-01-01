// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-514: a crash at any step of the trash path leaves the files intact or the mark
//! recoverable** (A4.2, #8160, design §3.5): the person's Remove through the trash dies on
//! either side of its rename, and just after each line of its intent record is written, every
//! one of them in turn. Each time, before anything recovers, the folder's files are whole at its
//! place or in its trash entry, or the record says they were deleted. Then one recovery, as the
//! next app runs it, settles the mark: the folder back at its place with every file, the mark
//! `released`, or the folder gone, the mark `deleted`, one Removed line, and no trash entry. A
//! second recovery has nothing to do.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::filelock::Held;
use purlis_core::sweep::{
    BranchFate, Folder, Mark, Memory, Records, Recovered, RemovedLine, Step, StepKind,
    UnreadableMark, Unrecorded,
};

use super::super::manifest::plane_and_folder;
use super::recovery_follows_its_table_row_for_row::recover;
use super::{Bench, Scripted, kinds_of, removed_by_you};

/// **Records that die just after their `after`th step line is written**, as a process killed
/// there: the line is kept, and nothing after it runs.
pub struct Crashing<'a> {
    pub inner: &'a dyn Records,
    pub after: usize,
    pub written: AtomicUsize,
}

impl Records for Crashing<'_> {
    fn step(&self, mark: &Mark, step: Step) -> std::io::Result<()> {
        self.inner.step(mark, step)?;
        if self.written.fetch_add(1, Ordering::SeqCst) + 1 == self.after {
            panic!("the process died after line {}", self.after);
        }
        Ok(())
    }
    fn removed(&self, line: &RemovedLine) -> std::io::Result<()> {
        self.inner.removed(line)
    }
    fn open_marks(&self, ws: &str) -> std::io::Result<Vec<Mark>> {
        self.inner.open_marks(ws)
    }
    fn every_mark(&self, ws: &str) -> std::io::Result<Vec<Mark>> {
        self.inner.every_mark(ws)
    }
    fn lock_mark(&self, mark: &Mark) -> std::io::Result<Option<Held>> {
        self.inner.lock_mark(mark)
    }
    fn newer_version(&self) -> std::io::Result<bool> {
        self.inner.newer_version()
    }
    fn unreadable_marks(&self, ws: &str) -> std::io::Result<Vec<UnreadableMark>> {
        self.inner.unreadable_marks(ws)
    }
    fn unrecorded(&self) -> Option<Unrecorded> {
        self.inner.unrecorded()
    }
    fn being_removed(&self, folder: &Folder) -> std::io::Result<bool> {
        self.inner.being_removed(folder)
    }
    fn steps_of(&self, id: ulid::Ulid) -> std::io::Result<Option<Vec<Step>>> {
        self.inner.steps_of(id)
    }
    fn has_removed(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.has_removed(mark)
    }
    fn settle_marker(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.settle_marker(mark)
    }
    fn branch_for(
        &self,
        mark: &Mark,
        fate: BranchFate,
        now: jiff::Timestamp,
    ) -> std::io::Result<()> {
        self.inner.branch_for(mark, fate, now)
    }
    fn freed(&self, mark: &Mark, bytes: u64, now: jiff::Timestamp) -> std::io::Result<()> {
        self.inner.freed(mark, bytes, now)
    }
    fn restoring(&self, mark: &Mark) -> std::io::Result<bool> {
        self.inner.restoring(mark)
    }
    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> std::io::Result<()> {
        self.inner.keep_manifest(mark, lines)
    }
    fn forget_manifest(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.forget_manifest(mark)
    }
    fn kept_manifest(&self, mark: &Mark, tree: &str) -> std::io::Result<Vec<u8>> {
        self.inner.kept_manifest(mark, tree)
    }
    fn unnamed_manifest(&self, mark: &Mark) -> std::io::Result<Vec<u8>> {
        self.inner.unnamed_manifest(mark)
    }
    fn keep_walk(&self, mark: &Mark, walk: &purlis_core::sweep::KeptWalk) -> std::io::Result<()> {
        self.inner.keep_walk(mark, walk)
    }
    fn kept_walk(&self, mark: &Mark) -> std::io::Result<Option<purlis_core::sweep::KeptWalk>> {
        self.inner.kept_walk(mark)
    }
    fn forget_walk(&self, mark: &Mark) -> std::io::Result<()> {
        self.inner.forget_walk(mark)
    }
}

/// Where the run died.
#[derive(Debug, Clone, Copy)]
enum Died {
    BeforeTheRename,
    AfterTheRename,
    AfterLine(usize),
}

/// The folder's files, whole, under `at`.
fn whole(at: &Path) -> bool {
    std::fs::read_to_string(at.join("README.md")).is_ok()
}

/// The trash entries of the bench's app state.
fn entries(bench: &Bench) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(bench.state.join("trash"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// What one death leaves, then what one recovery makes of it; `None` where the run finished
/// before it reached that line.
fn after(died: Died) -> Option<String> {
    after_on(died, false)
}

/// [`after`], the removal `in_place` where both renames answer `EXDEV`: the folder deleted where
/// it stands (design §3.5 *Where* 2).
fn after_on(died: Died, in_place: bool) -> Option<String> {
    let (f, done) = plane_and_folder("done");
    let rename = match died {
        Died::BeforeTheRename => Scripted::default().before(|_| panic!("died before the rename")),
        Died::AfterTheRename => Scripted::default().after(|_| panic!("died after the rename")),
        Died::AfterLine(_) if in_place => Scripted::default().exdev(2),
        Died::AfterLine(_) => Scripted::default(),
    };
    let bench = Bench::new(&f, rename);
    let records = Memory::new().unwrap();
    let crashing = Crashing {
        inner: &records,
        after: match died {
            Died::AfterLine(n) => n,
            _ => usize::MAX,
        },
        written: AtomicUsize::new(0),
    };
    let ran = std::panic::catch_unwind(AssertUnwindSafe(|| {
        removed_by_you(&f, "done", &crashing, &bench)
    }));
    if ran.is_ok() {
        return None;
    }
    let mut wrong = Vec::new();
    let steps = kinds_of(&records, "done");
    if in_place && steps.len() > 1 && !steps.contains(&StepKind::InPlace) {
        wrong.push(format!("{died:?}: not the in-place path: {steps:?}"));
    }
    // Before anything recovers: the files are somewhere whole, or the record says they went.
    let in_trash = entries(&bench)
        .iter()
        .any(|entry| whole(&entry.join("done")));
    let deleting = steps.contains(&StepKind::Deleting);
    if !(whole(&done) || in_trash || deleting) {
        wrong.push(format!(
            "{died:?}: the files are lost before recovery: {steps:?}"
        ));
    }

    let recovered = recover(&f, &records, &bench);
    let steps = kinds_of(&records, "done");
    match steps.last() {
        Some(StepKind::Released) => {
            if !whole(&done) {
                wrong.push(format!("{died:?}: released, its files not at its place"));
            }
        }
        Some(StepKind::Deleted) => {
            if done.exists() {
                wrong.push(format!("{died:?}: deleted, and the folder is at its place"));
            }
            let lines = records.lines().iter().filter(|l| l.piece == "done").count();
            if lines != 1 {
                wrong.push(format!("{died:?}: {lines} Removed lines"));
            }
        }
        _ => wrong.push(format!("{died:?}: not settled: {steps:?} {recovered:?}")),
    }
    let left = entries(&bench);
    if !left.is_empty() {
        let held: Vec<_> = left
            .iter()
            .map(|entry| std::fs::read_dir(entry).map(|d| d.count()).unwrap_or(0))
            .collect();
        wrong.push(format!(
            "{died:?}: a trash entry is left, holding {held:?}: {steps:?}"
        ));
    }
    if recover(&f, &records, &bench) != Recovered::default() {
        wrong.push(format!("{died:?}: a second recovery had something to do"));
    }
    Some(wrong.join("\n"))
}

#[test]
fn a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    let mut lines = 0;
    for died in [Died::BeforeTheRename, Died::AfterTheRename] {
        wrong.extend(after(died).filter(|said| !said.is_empty()));
    }
    // Every line in turn, until a run finishes before its death.
    for n in 1.. {
        match after(Died::AfterLine(n)) {
            None => break,
            Some(said) => {
                lines = n;
                if !said.is_empty() {
                    wrong.push(said);
                }
            }
        }
    }
    assert!(
        lines >= 5,
        "a removal through the trash writes at least five lines: {lines}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **The in-place path too** (#8160: "from step 1 to `deleted`, the in-place path … included"):
/// a folder on neither trash place's disk, removed by the person where it stands, dies just after
/// each line, `in_place` through `emptied` and `deleted`. Each time the files are whole at their
/// place or the record says their delete began, and one recovery settles the mark.
#[test]
fn a_crash_at_any_step_of_an_in_place_removal_leaves_the_files_or_a_recoverable_mark() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    let mut lines = 0;
    for n in 1.. {
        match after_on(Died::AfterLine(n), true) {
            None => break,
            Some(said) => {
                lines = n;
                if !said.is_empty() {
                    wrong.push(said);
                }
            }
        }
    }
    assert!(
        lines >= 5,
        "an in-place removal writes at least five lines: {lines}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **A clearing between its rename and its `cleared`** (D4.1, #8206): the build output is whole
/// in the mark's trash entry and the folder is as it was, and one recovery records `cleared`
/// and hands the mark to the deleting child, which leaves no entry.
#[test]
fn a_crash_between_a_clearings_rename_and_its_cleared_leaves_a_recoverable_mark() {
    use super::super::clearing::{self, Ask, DIES};

    purlis_core::unsteered!();
    let mut bench = clearing::Bench::built(&["target"]);
    bench.rename = clearing::Scripted::answering(&[DIES]);
    let now = bench.later();
    let target = bench.at("one").join("target");
    let ran = std::panic::catch_unwind(AssertUnwindSafe(|| {
        bench.clear(&Ask::default(), std::slice::from_ref(&target), now)
    }));
    assert!(ran.is_err(), "it finished");
    assert_eq!(
        bench.kinds(),
        [StepKind::Clearing, StepKind::ClearingEntry],
        "it died before `cleared`"
    );
    let (mark, _) = bench.marks().remove(0);
    let entry = bench.state.join("trash").join(mark.id.to_string());
    let made: Vec<_> = std::fs::read_dir(&entry)
        .unwrap()
        .map(|output| std::fs::read_to_string(output.unwrap().path().join("made.txt")).unwrap())
        .collect();
    assert_eq!(made, ["1234"], "the output is whole in its trash entry");
    assert!(whole_but_for_its_outputs(&bench.at("one")));

    bench.recover(&bench.records, now);

    assert_eq!(bench.kinds().last(), Some(&StepKind::Cleared));
    assert_eq!(bench.removed(now).len(), 1);
    assert_eq!(bench.handed(), [mark.id]);
    bench.child(mark.id, now);
    assert!(!entry.exists(), "the trash entry is left");
    assert!(whole_but_for_its_outputs(&bench.at("one")));
    assert_eq!(bench.recover(&bench.records, now), Recovered::default());
}

/// Whether the branch folder at `at` still holds its own files.
fn whole_but_for_its_outputs(at: &Path) -> bool {
    ["Cargo.toml", "package.json", ".gitignore"]
        .iter()
        .all(|file| at.join(file).is_file())
}
