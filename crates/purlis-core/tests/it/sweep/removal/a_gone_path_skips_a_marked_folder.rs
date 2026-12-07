// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A gone path skips a marked folder** (A2.3, R-131, R-519, design §3.4): every path that
//! clears a gone folder (prune's gone path and its branches whose folder is gone, `remove_as`
//! and `clear_gone`) reads the open marker first and leaves a folder another removal holds,
//! its registration and its branch as they are. A registration lock whose reason names a mark
//! that has ended is purlis's leftover, and recovery takes it off; a lock naming an open mark,
//! or written by anyone else, stays. Through the trash (A3b.2, R-519's later part), a prune in
//! another run between step 10 and step 12 finds the registration listed and locked, leaves it,
//! and the removal ends as it began.

use std::path::Path;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::pieces::Who;
use purlis_core::sweep::{self, Mark, Mode, Records, Step};
use purlis_core::worktree;

use super::super::super::support::{self, git};
use super::super::swept_with;
use super::{cut, every, folder, kinds_in, marked_by_another, project_state};

const NOW: &str = "2026-11-29T09:00:00Z";

/// `piece`'s registration, as git lists it, where it lists one.
fn registered(f: &support::Fixture, piece: &str) -> Option<worktree::Piece> {
    worktree::list(&f.plane, &f.ws, &f.repo)
        .unwrap()
        .into_iter()
        .find(|p| p.piece == piece)
}

/// Prune, not dry, keeping no branch.
fn prune() -> Mode {
    Mode::Prune {
        dry_run: false,
        keep_branches: false,
        repo: None,
    }
}

/// `piece`'s folder taken from under git, as a removal in flight leaves it: its registration
/// stands, and git lists it as one it can prune.
fn gone(path: &Path) {
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_gone_path_skips_a_marked_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "away");
    let (_state, records) = project_state(&f);
    let now = NOW.parse().unwrap();
    // The person's Remove has marked it, holds its mark, and has its folder off its place.
    let marking = purlis_core::prune::mark_removal(
        &f.plane,
        &folder(&f, "away"),
        false,
        false,
        &Who::here(None, None, None),
        now,
    )
    .unwrap()
    .expect("recorded");
    gone(&path);
    assert!(registered(&f, "away").is_some_and(|p| p.prunable.is_some()));

    // Prune's gone path keeps it, before any removal of it is tried.
    let (swept, said) = swept_with(&f.plane, every(&f), prune(), &records, &OpenChats::nobody);
    assert!(swept.failed.is_empty(), "{said:?}");
    assert!(
        swept.kept.iter().any(|(kept, _)| kept.piece == "away"),
        "{said:?}"
    );
    assert!(registered(&f, "away").is_some(), "{said:?}");

    // `remove_as`'s gone path and `clear_gone` leave it.
    assert!(worktree::remove(&f.plane, &f.ws, &f.repo, "away", false, false).is_err());
    assert!(registered(&f, "away").is_some());
    assert!(worktree::clear_gone(&f.plane, &f.ws, &f.repo, "away").is_err());
    assert!(registered(&f, "away").is_some());
    assert_eq!(
        kinds_in(&records, marking.id()),
        [sweep::StepKind::Marked],
        "the mark is left as its holder wrote it"
    );

    // Once its mark has ended the folder is anyone's to clear again.
    marking.ended(&f.plane, true, now).unwrap();
    assert_eq!(
        worktree::clear_gone(&f.plane, &f.ws, &f.repo, "away").ok(),
        Some(true)
    );
}

#[test]
fn prune_keeps_the_branch_of_a_gone_folder_another_removal_holds() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "away");
    let (_state, records) = project_state(&f);
    // Another removal is past its folder and its registration, and owes the branch its step
    // 13: it holds its mark.
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, 1),
        folder: folder(&f, "away"),
    };
    let _held = records.lock_mark(&mark).unwrap().expect("free");
    records.step(&mark, marked_by_another(&mark)).unwrap();
    git(
        &f.clone,
        &["worktree", "remove", "--force", &path.display().to_string()],
    );
    assert!(registered(&f, "away").is_none());
    let (_, said) = swept_with(&f.plane, every(&f), prune(), &records, &OpenChats::nobody);
    let branch = git(&f.clone, &["branch", "--list", "away"]);
    assert!(
        !String::from_utf8_lossy(&branch.stdout).trim().is_empty(),
        "prune deleted a branch another removal owes its step: {said:?}"
    );
}

#[test]
fn recovery_unlocks_a_registration_whose_lock_names_an_ended_mark_and_only_that_one() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let (_state, records) = project_state(&f);
    // Each folder is cut before its mark: no folder is cut where a mark is open.
    for piece in ["ended", "running", "theirs"] {
        cut(&f, piece);
    }
    let lock = |piece: &str, reason: &str| {
        let path = f
            .plane
            .join("workspaces")
            .join(&f.ws)
            .join(".worktrees")
            .join(&f.repo)
            .join(piece);
        git(
            &f.clone,
            &[
                "worktree",
                "lock",
                "--reason",
                reason,
                &path.display().to_string(),
            ],
        );
    };
    let mark = |piece: &str, n: u128| Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, n),
        folder: folder(&f, piece),
    };
    // A mark that ended `released`, whose removal never took its lock off.
    let ended = mark("ended", 1);
    {
        let _held = records.lock_mark(&ended).unwrap().expect("free");
        records.step(&ended, marked_by_another(&ended)).unwrap();
        records
            .step(
                &ended,
                Step::Released {
                    ts: NOW.to_owned(),
                    why: "it changed".to_owned(),
                },
            )
            .unwrap();
    }
    lock("ended", &sweep::lock_reason(ended.id));
    // A mark still open, its holder acting on it.
    let running = mark("running", 2);
    let _open_held = records.lock_mark(&running).unwrap().expect("free");
    records.step(&running, marked_by_another(&running)).unwrap();
    lock("running", &sweep::lock_reason(running.id));
    // Someone else's lock.
    lock("theirs", "on a USB disk");

    sweep::unlock_ended(&f.plane, &f.ws, &records);

    assert_eq!(registered(&f, "ended").and_then(|p| p.locked), None);
    assert_eq!(
        registered(&f, "running").and_then(|p| p.locked),
        Some(sweep::lock_reason(running.id))
    );
    assert_eq!(
        registered(&f, "theirs").and_then(|p| p.locked).as_deref(),
        Some("on a USB disk")
    );
}

#[cfg(unix)]
#[test]
fn a_prune_elsewhere_between_the_move_and_step_12_skips_the_folder() {
    use std::sync::{Arc, Mutex};

    use super::super::trash_path::{Bench, Scripted, kinds_of, removed_by_you};

    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    cut(&f, "done");
    let records = Arc::new(sweep::Memory::new().unwrap());
    // Straight after the move, before step 12: git's own prune, then purlis's, as another run
    // makes them; and git's list read there.
    let seen = Arc::new(Mutex::new(None));
    let (plane, clone, scope) = (f.plane.clone(), f.clone.clone(), every(&f));
    let (elsewhere, listed) = (records.clone(), seen.clone());
    let (ws, repo) = (f.ws.clone(), f.repo.clone());
    let rename = Scripted::default().after(move |_| {
        git(&clone, &["worktree", "prune"]);
        let (swept, said) = swept_with(&plane, scope, prune(), &*elsewhere, &OpenChats::nobody);
        assert!(swept.failed.is_empty(), "{said:?}");
        let piece = worktree::list(&plane, &ws, &repo)
            .unwrap()
            .into_iter()
            .find(|p| p.piece == "done");
        *listed.lock().unwrap() = Some(piece.and_then(|p| p.locked));
    });
    let bench = Bench::new(&f, rename);

    let (swept, said) = removed_by_you(&f, "done", &*records, &bench);

    let listed = seen.lock().unwrap().clone().expect("the prune ran");
    assert!(
        listed.as_deref().and_then(sweep::purlis_locked).is_some(),
        "listed and locked by the removal before step 12: {listed:?}"
    );
    assert_eq!(swept.removed.len(), 1, "{said:?} {swept:?}");
    let kinds = kinds_of(&records, "done");
    assert_eq!(
        kinds[..4],
        [
            sweep::StepKind::Marked,
            sweep::StepKind::Moved,
            sweep::StepKind::Branch,
            sweep::StepKind::Removed
        ],
        "{kinds:?}"
    );
    assert!(registered(&f, "done").is_none(), "step 12 cleared it");
}
