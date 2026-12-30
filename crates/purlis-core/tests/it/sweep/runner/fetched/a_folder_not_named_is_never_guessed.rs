// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A start knows the branch it needs and not which folder has it, so it names none: the folder is
//! the one on that branch, and where two may be, each stays.

use purlis_session_protocol::session::FolderCameTo;

use super::{ask, fetched, kept, said, worked_in};
use crate::support::git;

#[test]
fn the_folder_on_the_branch_goes() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let mut asked = fetched("one", &commit);
    asked.folder = None;
    let came = ask(&bench, &asked);
    assert_eq!(
        came,
        FolderCameTo::Gone {
            folder: "one".into()
        }
    );
    assert!(!one.exists());
}

#[test]
fn two_folders_on_the_branch_both_stay() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let two = one.with_file_name("two");
    let path = two.to_str().unwrap();
    git(&one, &["worktree", "add", "-q", "--force", path, "one"]);
    let mut asked = fetched("one", &commit);
    asked.folder = None;

    let why = kept(&bench, &asked);

    assert!(why.contains("has the branch one too"), "{why}");
    assert!(one.exists() && two.exists());
}

/// A folder on no branch, whose record is not where purlis looks for it, may have nothing to do
/// with the branch: it is not named, so no start is refused for it.
#[test]
fn a_folder_that_cannot_be_read_is_not_said_to_have_the_branch() {
    purlis_core::unsteered!();
    let (bench, one, _) = worked_in();
    // git names the record of a second folder called `two` another way.
    let first = bench.root.join("two");
    let two = one.with_file_name("two");
    for at in [&first, &two] {
        let at = at.to_str().unwrap();
        git(&one, &["worktree", "add", "-q", "--detach", at]);
    }
    git(&one, &["branch", "later"]);
    let mut asked = fetched("later", &said(&one, &["rev-parse", "HEAD"]));
    asked.folder = None;

    match ask(&bench, &asked) {
        FolderCameTo::Kept { folder, why } => {
            assert_eq!(folder, "");
            assert!(why.contains("two"), "{why}");
        }
        other => panic!("it was to be a doubt: {other:?}"),
    }
    assert!(one.exists() && two.exists());
}

/// git lists a folder with a rebase stopped in it as on no branch, and still gives the branch to
/// no other.
#[test]
fn a_folder_with_a_rebase_of_the_branch_stopped_in_it_stays() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let record = said(&one, &["rev-parse", "--absolute-git-dir"]);
    let rebase = std::path::Path::new(&record).join("rebase-merge");
    git(&one, &["checkout", "-q", "--detach"]);
    std::fs::create_dir(&rebase).unwrap();
    std::fs::write(rebase.join("head-name"), "refs/heads/one\n").unwrap();
    let mut asked = fetched("one", &commit);
    asked.folder = None;

    let why = kept(&bench, &asked);

    assert!(why.contains("a rebase of the branch one"), "{why}");
    assert!(one.exists());
}
