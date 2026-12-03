// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A re-cut at a folder git is removing is refused** (A2.3, A2.2's delta review): while a
//! mark at `git_removing` is open, its folder's place is held by the open marker, so a folder
//! cut there again is refused, `BeingRemoved`; the mark, once its lock is free, is rolled
//! forward from where its folder went, never `released` as if the folder were still in place.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Mark, Records, Step, StepKind};
use purlis_core::worktree::{self, Refusal};

use super::super::super::support::{self, git};
use super::super::swept_with;
use super::{cut, every, folder, kinds_in, marked_by_another, project_state, you};

#[test]
fn a_re_cut_at_a_folder_git_is_removing_is_refused() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "again");
    let (_state, records) = project_state(&f);
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, 1),
        folder: folder(&f, "again"),
    };
    // A removal that stopped while git removed the folder: its folder, registration and
    // branch are gone, and its mark's lock is free.
    {
        let _held = records.lock_mark(&mark).unwrap().expect("free");
        records.step(&mark, marked_by_another(&mark)).unwrap();
        records
            .step(
                &mark,
                Step::GitRemoving {
                    ts: "2026-11-29T09:12:04Z".to_owned(),
                },
            )
            .unwrap();
    }
    git(
        &f.clone,
        &["worktree", "remove", "--force", &path.display().to_string()],
    );
    git(&f.clone, &["branch", "-D", "again"]);

    let refused = worktree::add(&f.plane, &f.ws, &f.repo, "again", None);
    assert!(
        matches!(&refused, Err(Refusal::BeingRemoved { piece, .. }) if piece == "again"),
        "{refused:?}"
    );
    assert!(!path.exists(), "nothing was cut");

    let (_, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
    assert_eq!(
        kinds_in(&records, mark.id),
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ],
        "{said:?}"
    );
}
