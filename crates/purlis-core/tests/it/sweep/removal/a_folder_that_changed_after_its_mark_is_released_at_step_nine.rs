// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder that changed after its mark is released at step 9** (A2.4, R-133, C-08, #8020;
//! design §3.4 step 9): the person's Remove of a finished folder judges it again in place,
//! after its mark and before git acts. What arrives once its open marker stands keeps it: a
//! file git ignores that is not a build's, an uncommitted change, a commit that moves its tip,
//! the folder switched to another branch. Its mark ends `released`, nothing of it is removed,
//! and what arrived is still there. A build's ignored output alone does not keep it.

use std::path::Path;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Memory, StepKind};

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::{cut, folder, kinds_of, you};

/// What arrives in the folder once its open marker stands.
#[derive(Clone, Copy, Debug)]
enum Arrives {
    /// A file git ignores that no build writes.
    Secret,
    /// A change git sees.
    Uncommitted,
    /// A commit, so its branch's tip moves.
    Commit,
    /// The folder is switched to another branch.
    OtherBranch,
    /// A build's output git ignores: disposable, so the folder still goes.
    BuildOutput,
}

fn arrive(f: &Fixture, at: &Path, what: Arrives) {
    match what {
        Arrives::Secret => std::fs::write(at.join(".secret"), "the person's own\n").unwrap(),
        Arrives::Uncommitted => std::fs::write(at.join("README.md"), "changed\n").unwrap(),
        Arrives::Commit => f.commit(at, "late"),
        Arrives::OtherBranch => {
            support::git(at, &["switch", "-q", "-c", "elsewhere"]);
        }
        Arrives::BuildOutput => {
            std::fs::create_dir_all(at.join("__pycache__")).unwrap();
            std::fs::write(at.join("__pycache__/m.pyc"), "built\n").unwrap();
        }
    }
}

/// The person's Remove of `done`, `what` arriving once its marker stands: the steps of its
/// mark, and whether its folder is still there.
fn removing(what: Arrives) -> (Vec<StepKind>, bool, Fixture) {
    let f = support::plane_with_clone("api");
    // The clone ignores `.secret` and `__pycache__/`, as a repo's own `.gitignore` would.
    std::fs::write(f.clone.join(".gitignore"), ".secret\n__pycache__/\n").unwrap();
    support::git(&f.clone, &["add", ".gitignore"]);
    support::git(&f.clone, &["commit", "-q", "-m", "ignore"]);
    let done = cut(&f, "done");
    let records = Memory::new().unwrap();
    let arrived = std::sync::Once::new();
    let open = || {
        if records.markers().contains_key(&folder(&f, "done")) {
            arrived.call_once(|| arrive(&f, &done, what));
        }
        OpenChats::nobody()
    };
    let scope = purlis_core::sweep::Scope::Folders(vec![folder(&f, "done")]);
    let (_, said) = swept_with(&f.plane, scope, you(), &records, &open);
    assert!(arrived.is_completed(), "{what:?} never arrived: {said:?}");
    let there = done.is_dir();
    if there && !matches!(what, Arrives::BuildOutput | Arrives::OtherBranch) {
        let kept = match what {
            Arrives::Secret => done.join(".secret"),
            Arrives::Uncommitted | Arrives::Commit => {
                done.join(if matches!(what, Arrives::Commit) {
                    "late"
                } else {
                    "README.md"
                })
            }
            _ => unreachable!(),
        };
        assert!(kept.is_file(), "{what:?}: what arrived is gone");
    }
    (kinds_of(&records, "done"), there, f)
}

#[test]
fn a_folder_that_changed_after_its_mark_is_released_at_step_nine() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for what in [
        Arrives::Secret,
        Arrives::Uncommitted,
        Arrives::Commit,
        Arrives::OtherBranch,
    ] {
        let (steps, there, f) = removing(what);
        if steps != [StepKind::Marked, StepKind::Released] || !there {
            wrong.push(format!("{what:?}: {steps:?}, its folder there: {there}"));
        }
        // Its branch is where it was.
        assert!(
            support::git_tried(
                &f.clone,
                &["rev-parse", "--verify", "-q", "refs/heads/done"]
            )
            .status
            .success(),
            "{what:?}"
        );
    }
    // A build's output is disposable: the folder still goes, through its steps.
    let (steps, there, _f) = removing(Arrives::BuildOutput);
    if steps
        != [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed,
        ]
        || there
    {
        wrong.push(format!("BuildOutput: {steps:?}, its folder there: {there}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
