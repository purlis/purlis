// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A list for Clear build outputs, carried out** (#10750, R-236, C76): it removes no folder, it
//! hands on only those it showed going, each judged again, and a single row's own Clear is refused
//! in its two sentences. What a clearing takes of a folder is `sweep::clear`'s, tested there: here
//! the steps answer what the test says.

use std::sync::atomic::Ordering;
use std::sync::mpsc;

use purlis_core::reposmodel::changed::ActOutcome;
use purlis_core::reposmodel::{ConfirmAction, ConfirmList, Outputs};

use super::{Bench, World, at, carried_out, folders, git, in_workspace, over, place};

/// The id of the Removed line each clearing here writes.
pub(super) const LINE: ulid::Ulid = ulid::Ulid(7);

/// A bench with the finished folders `done` and the changed ones `dirty`, whose build outputs
/// the first run finds as `outputs` says.
fn holding(done: &[&str], dirty: &[&str], outputs: &[(&str, Outputs)]) -> Bench {
    let world = World::default();
    for (piece, outputs) in outputs {
        world.has(piece, *outputs);
    }
    over(folders(done, dirty), world)
}

impl Bench {
    /// The list for Clear build outputs over `branches`, as the person is shown it now.
    fn clears(&self, branches: &[&str]) -> ConfirmList {
        self.shown_for(ConfirmAction::ClearBuildOutputs, branches)
    }

    /// The folders each clearing was asked of.
    fn clearings(&self) -> Vec<Vec<String>> {
        let asked = self.world.clearings.lock().unwrap();
        asked.iter().map(|(pieces, _)| pieces.clone()).collect()
    }

    /// The sentence the yes to `shown` is refused with.
    fn refused(&self, shown: ConfirmList) -> String {
        match self.applied(shown) {
            ActOutcome::Refused(why) => why.in_window,
            ActOutcome::Applied(applied) => panic!("carried out: {applied:?}"),
        }
    }
}

/// How many rows of `list` go and stay.
fn sides(list: &ConfirmList) -> (usize, usize) {
    (list.goes.len(), list.stays.len())
}

/// A finished folder too, which a list for Remove would take whole.
#[test]
fn a_clear_list_removes_no_folder() {
    purlis_core::unsteered!();
    let bench = holding(
        &["one"],
        &["dirty"],
        &[("one", Outputs::Go), ("dirty", Outputs::Go)],
    );
    let shown = bench.clears(&["one", "dirty"]);
    assert_eq!(sides(&shown), (2, 0), "{shown:?}");

    let mut applied = carried_out(bench.applied(shown));

    applied.cleared.sort();
    assert_eq!(applied.cleared, [at("dirty"), at("one")]);
    assert_eq!(
        applied.lines,
        vec![in_workspace("alpha", LINE.to_string()); 2]
    );
    assert!(applied.removed.is_empty() && applied.kept.is_empty());
    assert!(!bench.world.removing.load(Ordering::SeqCst));
    assert!(bench.there("one") && place(&bench.f, "dirty").join("README.md").is_file());
    assert!(bench.has_branch("one"));
    // The next list is of what is left.
    assert_eq!(sides(&bench.clears(&["one", "dirty"])), (0, 2));
    // On this clock purlis has just started: no age can be told, and the clearing is told so.
    assert!(!bench.world.clearings.lock().unwrap()[0].1);
}

/// And the other way: a list for Remove takes the finished folder and clears nothing of any other.
#[test]
fn a_remove_list_clears_no_build_outputs() {
    purlis_core::unsteered!();
    let bench = holding(
        &["one"],
        &["dirty"],
        &[("one", Outputs::Go), ("dirty", Outputs::Go)],
    );
    let shown = bench.shown(&["one", "dirty"]);
    assert_eq!(sides(&shown), (1, 1), "{shown:?}");

    let applied = carried_out(bench.applied(shown));

    assert_eq!(applied.removed, [at("one")]);
    assert!(applied.cleared.is_empty(), "{applied:?}");
    assert!(bench.clearings().is_empty() && !bench.there("one"));
}

/// The list shown is never trusted, either way: a row it showed staying keeps its outputs though
/// they could go by now, and one it showed going is kept for the chat that started there since.
#[test]
fn only_rows_shown_going_are_cleared_and_each_is_judged_again() {
    purlis_core::unsteered!();
    let bench = holding(
        &["one", "two", "three"],
        &[],
        &[
            ("one", Outputs::Go),
            ("two", Outputs::LinkedInto),
            ("three", Outputs::Go),
        ],
    );
    let shown = bench.clears(&["one", "two", "three"]);
    assert_eq!(sides(&shown), (2, 1), "{shown:?}");
    bench.world.has("two", Outputs::Go);
    bench.world.working.lock().unwrap().push("three".to_owned());

    let applied = carried_out(bench.applied(shown));

    assert_eq!(bench.clearings(), [["one"]]);
    assert_eq!(applied.cleared, [at("one")]);
    let [(kept, why)] = &applied.kept[..] else {
        panic!("{applied:?}");
    };
    assert_eq!(kept, &at("three"));
    assert_eq!(why.in_window, "A chat is working in it");
}

/// One folder of the list is gone, and another is linked into in part: each is said.
#[test]
fn what_stays_of_a_clear_list_is_said() {
    purlis_core::unsteered!();
    let bench = holding(
        &["one", "two"],
        &[],
        &[("one", Outputs::GoInPart), ("two", Outputs::Go)],
    );
    let shown = bench.clears(&["one", "two"]);
    assert_eq!(sides(&shown), (2, 0), "{shown:?}");
    git(
        &bench.f.clone,
        &[
            "worktree",
            "remove",
            "--force",
            place(&bench.f, "two").to_str().unwrap(),
        ],
    );

    let mut applied = carried_out(bench.applied(shown));

    assert_eq!(applied.cleared, [at("one")]);
    applied.kept.sort_by(|a, b| a.0.cmp(&b.0));
    let said: Vec<_> = applied
        .kept
        .iter()
        .map(|(row, why)| (row.clone(), &*why.in_window))
        .collect();
    assert_eq!(
        said[0],
        (at("one"), "Another folder uses its build outputs")
    );
    assert_eq!(said[1].0, at("two"));
    assert_eq!(bench.clearings(), [["one"]]);
}

/// **C76, R-236**: a row's own Clear draws no list, so it is answered in words, and clears nothing.
#[test]
fn a_rows_single_clear_answers_both_refusals() {
    purlis_core::unsteered!();
    let bench = holding(&["one"], &[], &[("one", Outputs::LinkedInto)]);
    assert_eq!(
        bench.refused(bench.clears(&["one"])),
        "Build outputs not cleared: another folder uses them."
    );
    assert_eq!(bench.clearings(), [["one"]], "asked again, not trusted");

    bench.world.has("one", Outputs::Go);
    bench.world.working.lock().unwrap().push("one".to_owned());
    assert_eq!(
        bench.refused(bench.clears(&["one"])),
        "Build outputs not cleared: a chat is working in it."
    );
    assert_eq!(bench.clearings().len(), 1, "nothing more was asked to go");

    // The chat's turn ended: the same list, which showed it staying, clears it now.
    let shown = bench.clears(&["one"]);
    assert_eq!(sides(&shown), (0, 1), "{shown:?}");
    bench.world.working.lock().unwrap().clear();
    let applied = carried_out(bench.applied(shown));
    assert_eq!(applied.cleared, [at("one")]);
}

/// Reading the outputs again after a clear walks the disk: the model is read meanwhile, never
/// made to wait for it.
#[test]
fn what_was_seen_is_read_while_an_act_reads_the_outputs_again() {
    purlis_core::unsteered!();
    let bench = holding(&["one"], &[], &[("one", Outputs::Go)]);
    let (began, begun) = mpsc::channel();
    let (read, was_read) = mpsc::channel();
    let (waited, came) = mpsc::channel();
    *bench.world.reading.lock().unwrap() = Some(Box::new(move || {
        began.send(()).unwrap();
        // The turns run out only where nothing could read it: no run that passes takes them all.
        let read = (0..10_000_000).any(|_| {
            let read: Result<(), _> = was_read.try_recv();
            if read.is_err() {
                std::thread::yield_now();
            }
            read.is_ok()
        });
        waited.send(read).unwrap();
    }));
    let shown = bench.clears(&["one"]);

    std::thread::scope(|threads| {
        let act = threads.spawn(|| bench.applied(shown));
        begun.recv().expect("the outputs are read again");
        let _ = bench.sweeper.seen();
        // Nobody hears it where the wait has ended.
        let _ = read.send(());
        assert!(
            came.recv().expect("the reading ended"),
            "what was seen could not be read while the outputs were"
        );
        carried_out(act.join().expect("the act ends"));
    });
}

/// An act not built yet does nothing, whatever list it comes with: not a Remove, not a clearing.
#[test]
fn a_list_for_an_act_not_built_yet_is_refused() {
    purlis_core::unsteered!();
    let bench = holding(&["one"], &[], &[("one", Outputs::Go)]);
    for action in [
        ConfirmAction::PutAway,
        ConfirmAction::MarkDone,
        ConfirmAction::CanGo,
    ] {
        let shown = ConfirmList {
            action,
            ..bench.shown(&["one"])
        };
        assert_eq!(sides(&shown), (1, 0));
        let said = bench.refused(shown);
        assert!(said.contains("is not available yet"), "{said}");
    }
    assert!(!bench.world.removing.load(Ordering::SeqCst));
    assert!(bench.clearings().is_empty() && bench.there("one"));
}
