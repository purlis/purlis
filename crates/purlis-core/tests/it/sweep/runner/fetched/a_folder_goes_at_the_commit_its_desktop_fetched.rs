// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The desktop fetched the very commit the folder's branch is at, and nothing else is in the
//! folder: it goes, with its branch and its build outputs, and the event log says so.

use purlis_core::sweep::RemovedWhy;
use purlis_session_protocol::session::FolderCameTo;

use super::{
    ask, clone_of, committed, fetched, gone_in_the_log, has_branch, kept, said, worked_in,
};
use crate::support::git;

#[test]
fn a_folder_goes_at_the_commit_its_desktop_fetched() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let other = bench.built("other", 1);
    bench.knows("a", &one, true);

    let came = ask(&bench, &fetched("one", &commit));

    let gone = FolderCameTo::Gone {
        folder: "one".to_owned(),
    };
    assert_eq!(came, gone);
    assert!(!one.exists());
    assert!(!has_branch(&bench, "one"), "its branch goes with it");
    assert_eq!(
        gone_in_the_log(&bench),
        [("one".to_owned(), "one".to_owned(), commit.clone())]
    );
    assert_eq!(bench.removed(), [RemovedWhy::Fetched]);
    assert!(other.exists(), "no other folder is touched");
    assert!(has_branch(&bench, "other"));

    // Asked again, as a desktop that never heard the answer does.
    assert_eq!(
        ask(&bench, &fetched("one", &commit)),
        FolderCameTo::NotThere {}
    );
}

#[test]
fn the_folder_that_holds_a_branch_is_found_by_the_branch_alone() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let mut asked = fetched("one", &commit);
    asked.folder = None;

    // The very folder the next chat stands in is not an earlier task's.
    asked.but = Some("one".to_owned());
    assert_eq!(ask(&bench, &asked), FolderCameTo::NotThere {});
    assert!(one.exists());

    asked.but = Some("the-next-tasks".to_owned());
    assert!(matches!(ask(&bench, &asked), FolderCameTo::Gone { folder } if folder == "one"));
    assert!(!one.exists());
}

#[test]
fn a_folder_with_a_commit_made_after_the_fetch_stays() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let after = committed(&one, "more.txt");

    let why = kept(&bench, &fetched("one", &commit));

    assert!(
        why.contains("commits your computer has not fetched"),
        "{why}"
    );
    assert_eq!(said(&one, &["rev-parse", "HEAD"]), after);
    assert!(gone_in_the_log(&bench).is_empty());
}

#[test]
fn a_folder_whose_work_is_on_its_base_still_waits_for_the_fetched_commit() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    git(&clone_of(&bench), &["merge", "-q", "--ff-only", "one"]);

    let before = said(&one, &["rev-parse", "HEAD~1"]);
    kept(&bench, &fetched("one", &before));
    assert!(
        one.exists(),
        "that its base has it does not say that the desktop does"
    );

    assert!(matches!(
        ask(&bench, &fetched("one", &commit)),
        FolderCameTo::Gone { .. }
    ));
}
