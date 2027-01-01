// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! F3 (#8165): what the Repos view says of a removal (R-163, R-164).

use super::*;
use crate::sweep::{BranchFate, ClearedBecause, LastCommit, RemovedWhy};

/// A removal for `why`, its branch `fate`, with nothing known of its size.
fn entry(why: RemovedWhy, fate: BranchFate) -> Entry {
    Entry {
        id: ulid::Ulid::from_parts(1_764_000_000_000, 7),
        ts: "2026-11-29T09:12:03Z".to_owned(),
        repo: "purlis".to_owned(),
        title: None,
        branch_name: "fix-the-login".to_owned(),
        piece: "fix-the-login".to_owned(),
        base: "main".to_owned(),
        last_commit: LastCommit {
            sha: "9f31e19d".to_owned(),
            subject: "Retry once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 1_400_000_000,
        why,
        branch: fate,
        bytes_freed: None,
        restored: None,
    }
}

fn merged(forge: &str) -> RemovedWhy {
    RemovedWhy::PrMerged {
        number: 8015,
        forge: forge.to_owned(),
    }
}

fn cleared(because: ClearedBecause) -> RemovedWhy {
    RemovedWhy::BuildOutputsCleared { because }
}

/// The sentence alone: a branch that is `Gone` adds no clause, and no size is known.
fn sentence(why: RemovedWhy) -> String {
    why_said(&entry(why, BranchFate::Gone))
}

#[test]
fn each_removed_line_says_why_it_was_safe() {
    let elsewhere = RemovedWhy::MergedElsewhere {
        number: 12,
        into: "release".to_owned(),
    };
    for (why, said) in [
        (merged("github"), "Pull request #8015 merged"),
        (merged("gitlab"), "Merge request #8015 merged"),
        (RemovedWhy::OnBase, "Its commits are on main"),
        (
            RemovedWhy::Carried,
            "Its changes are in main, by a squash merge",
        ),
        (RemovedWhy::InHistory, "Its changes are in main"),
        (
            RemovedWhy::ClosedPushed { number: 9 },
            "Pull request #9 closed, and its commits are pushed",
        ),
        (elsewhere, "Pull request #12 merged into `release`"),
        (RemovedWhy::NothingLeft, "Nothing was left in it"),
        (RemovedWhy::NoBranch, "It was on no branch"),
        (RemovedWhy::YouRemoved, "You removed it"),
        (RemovedWhy::YouDeletedBranch, "You deleted the branch"),
        (RemovedWhy::ByChat { chat: 3 }, "Removed by chat 3"),
        (RemovedWhy::FromTerminal, "Removed from a terminal"),
        (RemovedWhy::YouDiscarded, "You discarded it"),
        (
            cleared(ClearedBecause::Pressure),
            "Build outputs cleared · disk was low",
        ),
        (
            cleared(ClearedBecause::ReachedBase),
            "Build outputs cleared · its commits are on main",
        ),
        (
            cleared(ClearedBecause::ChatEnded),
            "Build outputs cleared · its chat ended",
        ),
        (
            cleared(ClearedBecause::You),
            "You cleared its build outputs",
        ),
    ] {
        assert_eq!(sentence(why.clone()), said, "{why:?}");
    }

    let on_develop = Entry {
        base: "develop".to_owned(),
        ..entry(RemovedWhy::OnBase, BranchFate::Gone)
    };
    assert_eq!(why_said(&on_develop), "Its commits are on develop");
    let titled = Entry {
        title: Some("Fix the login".to_owned()),
        ..entry(RemovedWhy::ByChat { chat: 3 }, BranchFate::Gone)
    };
    assert_eq!(why_said(&titled), "Removed by “Fix the login”");
}

#[test]
fn removed_words_compose_the_branch_clause_and_the_gb_once() {
    const KEPT: &str = " · branch kept on this machine";
    const DELETED: &str = " · branch deleted on this machine";
    let freed = |why, fate, bytes| {
        why_said(&Entry {
            bytes_freed: Some(bytes),
            ..entry(why, fate)
        })
    };
    let gb = 1_000_000_000;
    assert_eq!(
        freed(merged("github"), BranchFate::Deleted, 28 * gb),
        format!("Pull request #8015 merged{DELETED} · 28 GB")
    );
    assert_eq!(
        freed(RemovedWhy::YouRemoved, BranchFate::Kept, 28 * gb),
        format!("You removed it{KEPT} · 28 GB")
    );
    // Not freed yet: no size is said, and none is made up.
    assert_eq!(
        why_said(&entry(RemovedWhy::YouRemoved, BranchFate::Kept)),
        format!("You removed it{KEPT}")
    );
    // The sentence already says what became of the branch, or there was none.
    for (why, fate, said) in [
        (
            RemovedWhy::YouDeletedBranch,
            BranchFate::Deleted,
            "You deleted the branch · 28 GB",
        ),
        (
            RemovedWhy::NoBranch,
            BranchFate::Kept,
            "It was on no branch · 28 GB",
        ),
    ] {
        assert_eq!(freed(why, fate, 28 * gb), said);
    }
    // A clearing removed no folder, so it says nothing of the branch it kept.
    for (because, said) in [
        (
            ClearedBecause::Pressure,
            "Build outputs cleared · disk was low · 28 GB",
        ),
        (
            ClearedBecause::ReachedBase,
            "Build outputs cleared · its commits are on main · 28 GB",
        ),
        (
            ClearedBecause::You,
            "You cleared its build outputs · 28 GB",
        ),
    ] {
        assert_eq!(freed(cleared(because), BranchFate::Kept, 28 * gb), said);
    }
    assert_eq!(
        clearings_said(4, 112e9),
        "Build outputs cleared in 4 folders · 112 GB"
    );
    assert_eq!(
        clearings_said(1, 28e9),
        "Build outputs cleared in 1 folder · 28 GB"
    );
}

/// Lines written before #8165 filled them hold no forge, no branch a request merged into and,
/// where none was recorded, no base: each still reads as a whole sentence, and none guesses.
#[test]
fn a_line_with_empty_fields_still_reads_well() {
    assert_eq!(sentence(merged("")), "Pull request #8015 merged");
    let elsewhere = RemovedWhy::MergedElsewhere {
        number: 12,
        into: String::new(),
    };
    assert_eq!(
        sentence(elsewhere),
        "Pull request #12 merged into another branch"
    );
    for (why, said) in [
        (RemovedWhy::OnBase, "Its commits are on its base branch"),
        (
            RemovedWhy::Carried,
            "Its changes are in its base branch, by a squash merge",
        ),
        (RemovedWhy::InHistory, "Its changes are in its base branch"),
        (
            cleared(ClearedBecause::ReachedBase),
            "Build outputs cleared · its commits are on its base branch",
        ),
    ] {
        let no_base = Entry {
            base: String::new(),
            ..entry(why, BranchFate::Gone)
        };
        assert_eq!(why_said(&no_base), said);
    }
    let blank_title = Entry {
        title: Some(" ".to_owned()),
        ..entry(RemovedWhy::ByChat { chat: 3 }, BranchFate::Gone)
    };
    assert_eq!(why_said(&blank_title), "Removed by chat 3");
}
