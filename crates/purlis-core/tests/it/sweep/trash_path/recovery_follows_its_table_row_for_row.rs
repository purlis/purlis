// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-148, R-149, R-629: recovery follows design §3.5's table row for row** (A4.2, #8160). Each
//! case leaves one mark at one row, as a run that stopped there would: a panic in the rename's
//! hook stands in for a crash between the rename and the line after it, and the other rows are
//! the steps a run wrote, copied into fresh records, with the folder where the row says. Then
//! [`sweep::recover`] runs once, and the case reads what it wrote and where the folder is.
//!
//! The row is chosen by the mark's last line that is not `forward_failed`, never by a
//! `forward_failed`. Every row that rolls a mark to its end at neither place ends `deleted`. A
//! `released` mark found in the trash is set aside `Unexpected`; an unmarked entry in the trash is
//! never deleted (R-149). The restore record's rows go through R2.1's `restore::recover`, here a
//! spy. Every test here is named for the sweep, so the no-sleep lint reads it (R-606).

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use purlis_core::sweep::{
    self, BranchFate, Limits, Mark, Memory, Place, PlaceRoot, Records, Recovered, Recovering,
    SetAsideWhy, Step, StepKind, UnreadableMark,
};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::Fixture;
use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;
use super::three_failed_roll_forwards_set_the_entry_aside::stopped_after_moved;
use super::{Bench, Scripted, kinds_of, mark_of, removed_by_you, steps_of};

/// Recovery's time: the bench clock's wall, never the real clock.
fn at(bench: &Bench) -> jiff::Timestamp {
    use purlis_core::forge::budget::Time as _;
    jiff::Timestamp::from_millisecond(i64::try_from(bench.clock.wall()).unwrap()).unwrap()
}

/// **One recovery** of `f`'s workspace through the bench's trash path, the restore record's
/// rows told to `restored`.
pub fn recover_with(
    f: &Fixture,
    records: &dyn Records,
    bench: &Bench,
    restored: &(dyn Fn(&str, ulid::Ulid) + Sync),
    rolls_forward: bool,
) -> Recovered {
    let path = bench.path();
    sweep::recover(
        &f.plane,
        std::slice::from_ref(&f.ws),
        &Recovering {
            records,
            trash: Some(&path),
            limits: &Limits::default(),
            isolation: &Isolated::default(),
            restore: restored,
            rolls_forward,
        },
        at(bench),
    )
}

pub fn recover(f: &Fixture, records: &dyn Records, bench: &Bench) -> Recovered {
    recover_with(f, records, bench, &|_, _| {}, true)
}

/// **Recovery as production runs it, before a run that settles**: the roll-forward's rows are
/// left to that run.
pub fn recover_before_a_run(f: &Fixture, records: &dyn Records, bench: &Bench) -> Recovered {
    recover_with(f, records, bench, &|_, _| {}, false)
}

/// `f`'s folder `done` removed by the person through a rename whose hook panics, as a process
/// that died there: `before` the rename (the folder at its place), or `after` it (in the trash,
/// with no `moved`). git's registration is locked for the mark either way.
pub fn crashed(after: bool) -> (Fixture, PathBuf, Memory, Bench) {
    let (f, done) = plane_and_folder("done");
    let crash = |_: &Path| panic!("the process died here");
    let rename = if after {
        Scripted::default().after(crash)
    } else {
        Scripted::default().before(crash)
    };
    let bench = Bench::new(&f, rename);
    let records = Memory::new().unwrap();
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        removed_by_you(&f, "done", &records, &bench)
    }));
    assert!(died.is_err(), "the run died in the rename");
    assert_eq!(kinds_of(&records, "done"), [StepKind::Marked]);
    assert!(locked_by_purlis(&f, "done"), "git's registration is locked");
    (f, done, records, bench)
}

/// Fresh records holding `steps` of one mark, as a run wrote them, and the tree manifests
/// `first` kept.
fn holding(first: &Memory, steps: &[(Mark, Step)]) -> Memory {
    let records = Memory::new().unwrap();
    for (mark, step) in steps {
        Records::step(&records, mark, step.clone()).unwrap();
    }
    for (id, lines) in first.manifests() {
        let (mark, _) = &steps[0];
        assert_eq!(mark.id, id);
        Records::keep_manifest(&records, mark, &lines).unwrap();
    }
    records
}

/// The steps `records` holds of `done`, with their mark, keeping only those `keep` names.
fn kept_steps(records: &Memory, keep: &[StepKind]) -> Vec<(Mark, Step)> {
    records
        .steps()
        .into_iter()
        .filter(|(mark, step)| mark.folder.piece == "done" && keep.contains(&step.kind()))
        .collect()
}

/// Where `folder` stands below the plane, as purlis writes the place of one set aside there.
pub fn below_the_plane(f: &Fixture, folder: &Path) -> String {
    let below = folder.strip_prefix(&f.plane).expect("below the plane");
    below.to_str().unwrap().to_owned()
}

pub fn set_aside(at: PlaceRoot, path: String, why: SetAsideWhy) -> Step {
    Step::SetAside {
        ts: "2025-11-24T16:00:00Z".to_owned(),
        at: Place { at, path },
        why,
    }
}

fn released() -> Step {
    Step::Released {
        ts: "2025-11-24T16:00:00Z".to_owned(),
        why: "a test's".to_owned(),
    }
}

pub fn delete_asked() -> Step {
    Step::DeleteAsked {
        ts: "2025-11-24T16:00:00Z".to_owned(),
    }
}

fn forward_failed() -> Step {
    Step::ForwardFailed {
        ts: "2025-11-24T16:00:00Z".to_owned(),
        why: sweep::FailWhy::InUse,
    }
}

/// `f`'s `done` removed with both renames answering `EXDEV`, the deleter refusing: an `in_place`
/// mark whose folder still stands, and its steps.
pub fn in_place() -> (Fixture, PathBuf, Memory, Bench) {
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().exdev(2));
    let records = Memory::new().unwrap();
    bench
        .deleter
        .failing(Some(std::io::ErrorKind::PermissionDenied));
    let _ = removed_by_you(&f, "done", &records, &bench);
    assert!(
        kinds_of(&records, "done").contains(&StepKind::InPlace),
        "{:?}",
        kinds_of(&records, "done")
    );
    assert!(done.join("README.md").is_file(), "it stands");
    bench.deleter.failing(None);
    (f, done, records, bench)
}

/// The kinds `records` holds of `done` after `before`.
fn written_after(records: &Memory, before: usize) -> Vec<StepKind> {
    kinds_of(records, "done")[before..].to_vec()
}

#[test]
fn recovery_follows_its_table_row_for_row() {
    purlis_core::unsteered!();

    // `marked`, in the trash: renamed back, git's lock that names the mark taken off, `released`.
    {
        let (f, done, records, bench) = crashed(true);
        let mark = mark_of(&records, "done");
        assert!(bench.entry(mark.id, "done").is_dir(), "in the trash");
        let did = recover(&f, &records, &bench);
        assert!(
            done.join("README.md").is_file(),
            "marked, in the trash: back"
        );
        assert!(!bench.entry(mark.id, "done").exists());
        assert!(
            !locked_by_purlis(&f, "done"),
            "marked, in the trash: unlocked"
        );
        assert_eq!(written_after(&records, 1), [StepKind::Released]);
        assert_eq!(did.settled, [mark.id.to_string()]);
    }

    // `marked`, at its place: the lock that names the mark taken off, `released`.
    {
        let (f, done, records, bench) = crashed(false);
        let mark = mark_of(&records, "done");
        let did = recover(&f, &records, &bench);
        assert!(done.join("README.md").is_file());
        assert!(
            !locked_by_purlis(&f, "done"),
            "marked, at its place: unlocked"
        );
        assert_eq!(written_after(&records, 1), [StepKind::Released]);
        assert_eq!(did.settled, [mark.id.to_string()]);

        // `released`, at its place: nothing.
        let again = recover(&f, &records, &bench);
        assert_eq!(written_after(&records, 2), [] as [StepKind; 0]);
        assert_eq!(again, Recovered::default(), "released, at its place");
    }

    // `marked`, at neither place: `released`; the folder is Gone.
    {
        let (f, done, records, bench) = crashed(false);
        std::fs::remove_dir_all(&done).unwrap();
        recover(&f, &records, &bench);
        assert_eq!(written_after(&records, 1), [StepKind::Released]);
    }

    // `released`, in the trash: it cannot happen by the rules, so it is set aside `Unexpected`,
    // its entry left. A `forward_failed` after it never chooses the row (R-149).
    {
        let (f, _, records, bench) = crashed(true);
        let mark = mark_of(&records, "done");
        Records::step(&records, &mark, released()).unwrap();
        Records::step(&records, &mark, forward_failed()).unwrap();
        let did = recover(&f, &records, &bench);
        let steps = steps_of(&records, "done");
        assert!(
            matches!(
                steps.last(),
                Some(Step::SetAside {
                    why: SetAsideWhy::Unexpected,
                    ..
                })
            ),
            "released, in the trash: {:?}",
            kinds_of(&records, "done")
        );
        assert!(bench.entry(mark.id, "done").join("README.md").is_file());
        assert_eq!(bench.deleter.calls(), 0);
        assert_eq!(did.set_aside, [mark.id.to_string()]);
    }

    // `moved` or `branch`, in the trash: rolled forward from step 12, the entry deleted. A
    // `forward_failed` after `branch` leaves the row `branch`.
    {
        let (f, records, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        records.removed_fails(None);
        let mark = mark_of(&records, "done");
        Records::step(&records, &mark, forward_failed()).unwrap();
        let did = recover(&f, &records, &bench);
        assert_eq!(
            written_after(&records, 4),
            [StepKind::Removed, StepKind::Deleting, StepKind::Deleted],
            "branch, in the trash"
        );
        assert!(!bench.entry(mark.id, "done").exists());
        assert_eq!(records.lines().len(), 1);
        assert_eq!(did.settled, [mark.id.to_string()]);
    }

    // `removed`, in the trash, its Removed line not written: written from the record, then the
    // entry deleted.
    {
        let (f, first, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        let mut steps = kept_steps(
            &first,
            &[StepKind::Marked, StepKind::Moved, StepKind::Branch],
        );
        let mark = steps[0].0.clone();
        steps.push((
            mark.clone(),
            Step::Removed {
                ts: "2025-11-24T16:00:00Z".to_owned(),
            },
        ));
        let records = holding(&first, &steps);
        assert!(records.lines().is_empty());
        recover(&f, &records, &bench);
        assert_eq!(records.lines().len(), 1, "removed, in the trash: its line");
        assert_eq!(records.lines()[0].id, mark.id);
        assert_eq!(
            written_after(&records, 4),
            [StepKind::Deleting, StepKind::Deleted]
        );
        assert!(!bench.entry(mark.id, "done").exists());
    }

    // `moved` or later, at neither place: rolled forward with nothing freed, then `deleted`.
    {
        let (f, records, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        records.removed_fails(None);
        let mark = mark_of(&records, "done");
        std::fs::remove_dir_all(bench.entry(mark.id, "done")).unwrap();
        recover(&f, &records, &bench);
        assert_eq!(
            written_after(&records, 3),
            [StepKind::Removed, StepKind::Deleted],
            "moved or later, at neither place"
        );
        assert_eq!(records.lines().len(), 1);
        assert!(records.freed_lines().is_empty(), "bytes_freed stays null");

        // `deleted`, gone: nothing.
        recover(&f, &records, &bench);
        assert_eq!(written_after(&records, 5), [] as [StepKind; 0]);
    }

    // `in_place`, at its place: the in-place delete by identity and M0, then steps 12-15 and
    // `deleted`.
    {
        let (f, done, first, bench) = in_place();
        let records = holding(
            &first,
            &kept_steps(&first, &[StepKind::Marked, StepKind::InPlace]),
        );
        recover(&f, &records, &bench);
        assert!(!done.exists(), "in_place, at its place: deleted");
        let kinds = kinds_of(&records, "done");
        assert_eq!(kinds.last(), Some(&StepKind::Deleted), "{kinds:?}");
        assert!(kinds.contains(&StepKind::Emptied), "{kinds:?}");
    }

    // `deleting`, at its place for an `in_place` mark: the delete finished.
    {
        let (f, done, first, bench) = in_place();
        let records = holding(
            &first,
            &kept_steps(
                &first,
                &[StepKind::Marked, StepKind::InPlace, StepKind::Deleting],
            ),
        );
        recover(&f, &records, &bench);
        assert!(!done.exists(), "deleting, at its place: finished");
        assert_eq!(kinds_of(&records, "done").last(), Some(&StepKind::Deleted));
    }

    // `in_place`, `deleting` or `emptied`, at neither place: steps 12-15, then `deleted`.
    {
        let (f, done, first, bench) = in_place();
        let records = holding(
            &first,
            &kept_steps(
                &first,
                &[StepKind::Marked, StepKind::InPlace, StepKind::Deleting],
            ),
        );
        std::fs::remove_dir_all(&done).unwrap();
        recover(&f, &records, &bench);
        let kinds = kinds_of(&records, "done");
        assert_eq!(kinds.last(), Some(&StepKind::Deleted), "{kinds:?}");
        assert!(kinds.contains(&StepKind::Removed), "{kinds:?}");
        assert_eq!(records.lines().len(), 1);
    }

    // `deleting`, in the trash: a delete that began and died part way. What is left is deleted
    // by the remainder rule, never judged against the whole tree again, then `deleted`, with
    // the one Removed line the first run wrote.
    {
        let (f, records, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        records.removed_fails(None);
        let mark = mark_of(&records, "done");
        // A roll-forward that dies just after its `deleting` line (`removed`, then `deleting`).
        let crashing = Crashing {
            inner: &records,
            after: 2,
            written: AtomicUsize::new(0),
        };
        let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
            recover(&f, &crashing, &bench);
        }));
        assert!(died.is_err(), "the roll-forward died after `deleting`");
        assert_eq!(
            kinds_of(&records, "done")[3..],
            [StepKind::Removed, StepKind::Deleting]
        );
        assert_eq!(records.lines().len(), 1, "its Removed line, written");
        // Part of it was deleted before the process died.
        let entry = bench.entry(mark.id, "done");
        std::fs::remove_file(entry.join("README.md")).unwrap();
        recover(&f, &records, &bench);
        assert_eq!(
            written_after(&records, 5),
            [StepKind::Deleted],
            "deleting, in the trash"
        );
        assert!(!entry.exists(), "what was left is deleted");
        assert_eq!(records.lines().len(), 1, "no second Removed line");
    }

    // `deleted`, at its place: a folder cut again at the old name after the removal ended is
    // another folder. Nothing is written and nothing of it is touched.
    {
        let (f, done) = plane_and_folder("done");
        let bench = Bench::new(&f, Scripted::default());
        let records = Memory::new().unwrap();
        let _ = removed_by_you(&f, "done", &records, &bench);
        let kinds = kinds_of(&records, "done");
        assert_eq!(kinds.last(), Some(&StepKind::Deleted), "{kinds:?}");
        assert!(!done.exists());
        std::fs::create_dir_all(&done).unwrap();
        std::fs::write(done.join("new.txt"), "cut again").unwrap();
        let calls = bench.deleter.calls();
        let did = recover(&f, &records, &bench);
        assert_eq!(kinds_of(&records, "done"), kinds, "deleted, at its place");
        assert_eq!(
            std::fs::read_to_string(done.join("new.txt")).unwrap(),
            "cut again"
        );
        assert_eq!(bench.deleter.calls(), calls, "nothing deleted");
        assert_eq!(did, Recovered::default());
    }

    // Any row, its mark unreadable: counted as set aside, nothing written for it, and every
    // other mark of the workspace still settles.
    {
        let (f, done, records, bench) = crashed(true);
        let mark = mark_of(&records, "done");
        let garbled = ulid::Ulid::from_parts(1, 7);
        records.garbled(
            &f.ws,
            UnreadableMark {
                id: garbled,
                folder: None,
            },
        );
        let did = recover(&f, &records, &bench);
        assert_eq!(did.set_aside, [garbled.to_string()], "counted");
        assert!(
            records.steps().iter().all(|(m, _)| m.id != garbled),
            "nothing is written for it"
        );
        assert!(done.join("README.md").is_file(), "the other mark settles");
        assert_eq!(did.settled, [mark.id.to_string()]);
    }

    // `set_aside`, in the trash, and `delete_asked`, in the trash: nothing automatic.
    for asked in [false, true] {
        let (f, _, records, bench) = crashed(true);
        let mark = mark_of(&records, "done");
        let entry = format!("trash/{}/done", mark.id);
        Records::step(
            &records,
            &mark,
            set_aside(PlaceRoot::State, entry, SetAsideWhy::Unexpected),
        )
        .unwrap();
        if asked {
            Records::step(&records, &mark, delete_asked()).unwrap();
        }
        let before = kinds_of(&records, "done");
        let did = recover(&f, &records, &bench);
        assert_eq!(kinds_of(&records, "done"), before, "delete_asked {asked}");
        assert!(bench.entry(mark.id, "done").join("README.md").is_file());
        assert_eq!(did, Recovered::default());
    }

    // `set_aside`, where it stands (an `in_place` mark), and `delete_asked` there: nothing.
    for asked in [false, true] {
        let (f, done, records, bench) = crashed(false);
        let mark = mark_of(&records, "done");
        let place = below_the_plane(&f, &done);
        Records::step(
            &records,
            &mark,
            set_aside(PlaceRoot::Plane, place, SetAsideWhy::ChangedAfterRemoval),
        )
        .unwrap();
        if asked {
            Records::step(&records, &mark, delete_asked()).unwrap();
        }
        let before = kinds_of(&records, "done");
        recover(&f, &records, &bench);
        assert_eq!(kinds_of(&records, "done"), before, "delete_asked {asked}");
        assert!(done.join("README.md").is_file());
    }

    // `set_aside` (R-629) and `delete_asked`, at neither place: the registration still standing
    // cleared, steps 13-15 with the outcome the mark holds or `kept`, then `deleted` with one
    // Removed line.
    for asked in [false, true] {
        let (f, done, records, bench) = crashed(false);
        let mark = mark_of(&records, "done");
        let place = below_the_plane(&f, &done);
        Records::step(
            &records,
            &mark,
            set_aside(PlaceRoot::Plane, place, SetAsideWhy::ChangedAfterRemoval),
        )
        .unwrap();
        if asked {
            Records::step(&records, &mark, delete_asked()).unwrap();
        }
        // The person deleted it by hand.
        std::fs::remove_dir_all(&done).unwrap();
        let did = recover(&f, &records, &bench);
        let kinds = kinds_of(&records, "done");
        let before = if asked { 3 } else { 2 };
        assert_eq!(
            kinds[before..],
            [StepKind::Branch, StepKind::Removed, StepKind::Deleted],
            "delete_asked {asked}: {kinds:?}"
        );
        assert!(!locked_by_purlis(&f, "done"), "its registration cleared");
        assert!(
            purlis_core::worktree::list(&f.plane, &f.ws, &f.repo)
                .unwrap()
                .iter()
                .all(|p| p.piece != "done"),
            "delete_asked {asked}: no registration stands"
        );
        let lines = records.lines();
        assert_eq!(lines.len(), 1, "one Removed line");
        assert_eq!(lines[0].branch, BranchFate::Kept);
        assert_eq!(did.settled, [mark.id.to_string()]);
    }

    // The restore record: each mark a Restore began on is handed to R2.1's `restore::recover`
    // (J-11), with its workspace; this ticket reads no restore record itself.
    {
        let (f, records, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        records.removed_fails(None);
        let mark = mark_of(&records, "done");
        records.begin_restore(mark.id);
        let told = Mutex::new(Vec::new());
        recover_with(
            &f,
            &records,
            &bench,
            &|ws, id| told.lock().unwrap().push((ws.to_owned(), id)),
            true,
        );
        assert_eq!(*told.lock().unwrap(), [(f.ws.clone(), mark.id)]);
    }

    // An unmarked entry in the trash is never deleted (R-149).
    {
        let (f, records, bench) = stopped_after_moved(std::io::ErrorKind::PermissionDenied);
        records.removed_fails(None);
        let stray = bench.state.join("trash").join("not-a-mark").join("x");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::write(stray.join("kept"), "kept").unwrap();
        recover(&f, &records, &bench);
        assert!(stray.join("kept").is_file(), "an unmarked entry stays");
    }
}
