// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one delete function** (map #7990, A1; R-062, R-066, R-520; design §3.4 step 13): every
//! branch purlis deletes goes through `standing::drop_carried`, which refuses a branch open in
//! any folder, writes `refs/purlis/removed/<id>` and deletes the branch at the judged tip in one
//! `git update-ref --stdin` transaction (both or neither), takes the branch's config section,
//! and waits out a held ref lock before it answers `Pending`.
//!
//! Real git, on a plane with one clone.

use crate::support;

use std::path::Path;

use purlis_core::worktree::standing::{self, Dropped};

use support::folders::has_branch;
use support::git;

/// The commit `rev` names in `dir`.
fn sha(dir: &Path, rev: &str) -> String {
    let out = git(dir, &["rev-parse", rev]);
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Every ref under `refs/purlis/removed/`, as `<sha> <name>` lines.
fn hidden(clone: &Path) -> String {
    let out = git(
        clone,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            "refs/purlis/removed/",
        ],
    );
    String::from_utf8(out.stdout).unwrap()
}

/// A branch `name` of the clone at its HEAD, with a base recorded as purlis records one.
fn cut(f: &support::Fixture, name: &str) -> String {
    git(&f.clone, &["branch", name]);
    git(
        &f.clone,
        &["config", &format!("branch.{name}.charterBase"), "main"],
    );
    sha(&f.clone, &format!("refs/heads/{name}"))
}

fn id() -> ulid::Ulid {
    ulid::Ulid::from_parts(1_780_000_000_000, 7)
}

fn dropped(f: &support::Fixture, branch: &str, tip: &str) -> Dropped {
    standing::drop_carried(&f.plane, &f.ws, &f.repo, branch, tip, id())
}

#[test]
fn a_branch_at_its_judged_tip_is_deleted_and_its_commit_kept_under_the_hidden_ref() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert!(!has_branch(&f.clone, "lane"));
    assert_eq!(
        hidden(&f.clone),
        format!("{tip} refs/purlis/removed/{}\n", id())
    );
}

#[test]
fn the_branch_s_config_section_goes_with_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["config", "branch.lane.remote", "origin"]);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    let left = support::git_tried(&f.clone, &["config", "--get-regexp", r"^branch\.lane\."]);
    assert!(
        left.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&left.stdout)
    );
}

#[test]
fn a_tip_moved_since_the_judge_writes_neither_ref() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let judged = cut(&f, "lane");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &["worktree", "add", "-q", lane.to_str().unwrap(), "lane"],
    );
    f.commit(&lane, "after the judge");
    git(
        &f.clone,
        &["worktree", "remove", "--force", lane.to_str().unwrap()],
    );
    let moved = sha(&f.clone, "refs/heads/lane");

    let answer = dropped(&f, "lane", &judged);

    assert!(matches!(answer, Dropped::Kept(_)), "{answer:?}");
    assert_eq!(sha(&f.clone, "refs/heads/lane"), moved);
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_branch_checked_out_in_another_folder_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lane = f.workspace().join("lane-folder");
    git(
        &f.clone,
        &["worktree", "add", "-q", lane.to_str().unwrap(), "lane"],
    );

    assert_eq!(
        dropped(&f, "lane", &tip),
        Dropped::Kept("`lane` is open in another folder".to_owned())
    );

    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_branch_checked_out_in_the_clone_itself_is_kept() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["checkout", "-q", "lane"]);

    assert_eq!(
        dropped(&f, "lane", &tip),
        Dropped::Kept("`lane` is open in another folder".to_owned())
    );

    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn the_same_delete_run_twice_is_done_the_second_time_and_writes_nothing_more() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);
    let after_once = hidden(&f.clone);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Deleted);

    assert_eq!(hidden(&f.clone), after_once);
    assert!(!has_branch(&f.clone, "lane"));
}

#[test]
fn a_branch_something_else_deleted_with_no_hidden_ref_is_gone() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(&f.clone, &["branch", "-q", "-D", "lane"]);

    assert_eq!(dropped(&f, "lane", &tip), Dropped::Gone);
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_held_ref_lock_is_waited_on_and_then_answers_pending() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lock = f.clone.join(".git/refs/heads/lane.lock");
    std::fs::write(&lock, "").unwrap();
    let mut waits = 0;

    let answer =
        standing::drop_carried_with(&f.plane, &f.ws, &f.repo, "lane", &tip, id(), &mut || {
            waits += 1;
            waits < 3
        });

    assert_eq!(answer, Dropped::Pending);
    assert_eq!(waits, 3, "it waited, then gave up");
    assert!(has_branch(&f.clone, "lane"));
    assert_eq!(hidden(&f.clone), "");
}

#[test]
fn a_ref_lock_let_go_during_the_wait_lets_the_delete_through() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    let lock = f.clone.join(".git/refs/heads/lane.lock");
    std::fs::write(&lock, "").unwrap();

    let answer =
        standing::drop_carried_with(&f.plane, &f.ws, &f.repo, "lane", &tip, id(), &mut || {
            std::fs::remove_file(&lock).unwrap();
            true
        });

    assert_eq!(answer, Dropped::Deleted);
    assert!(!has_branch(&f.clone, "lane"));
}

#[test]
fn a_hidden_ref_already_there_with_the_branch_back_keeps_the_branch() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = cut(&f, "lane");
    git(
        &f.clone,
        &["update-ref", &format!("refs/purlis/removed/{}", id()), &tip],
    );

    let answer = dropped(&f, "lane", &tip);

    assert!(matches!(answer, Dropped::Kept(_)), "{answer:?}");
    assert!(has_branch(&f.clone, "lane"));
}
