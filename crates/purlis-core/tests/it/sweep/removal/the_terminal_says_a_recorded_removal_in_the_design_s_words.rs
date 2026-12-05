// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-157: the person's terminal prune says each removal it recorded in design §3.6's words**
//! (A4.2, #8160): its size, then how to get it back, by Repos and `purlis worktree add` where its
//! branch was kept, or by the hidden ref where it was deleted. A size not known is not said; a
//! folder on no branch is offered Repos alone. Until the Repos view is mounted (X1), a kept
//! branch's line offers `purlis worktree add` alone and one on no branch nothing more (D24.4).

use purlis_core::sweep::{BranchFate, said};

#[test]
fn the_terminal_says_a_recorded_removal_in_the_design_s_words() {
    purlis_core::unsteered!();
    let _mounted = purlis_core::sweep::view_mounted_for_a_test(true);
    let mark = ulid::Ulid::from_string("01KBX7Q3M2N4P5R6S7T8V9W0XY").unwrap();
    let gb = 28 * (1u64 << 30);
    assert_eq!(
        said::removed("svc · fix-one", gb, "fix-one", BranchFate::Kept, mark),
        "Removed svc · fix-one · 28.0 GB. You can restore it from Repos for 30 days, or cut it \
         again with `purlis worktree add` on `fix-one`."
    );
    assert_eq!(
        said::removed("svc · fix-one", gb, "fix-one", BranchFate::Deleted, mark),
        "Removed svc · fix-one · 28.0 GB. Its branch was deleted. To bring its commits back: \
         `git branch fix-one refs/purlis/removed/01KBX7Q3M2N4P5R6S7T8V9W0XY`."
    );
    assert_eq!(
        said::removed("svc · fix-one", 0, "fix-one", BranchFate::Kept, mark),
        "Removed svc · fix-one. You can restore it from Repos for 30 days, or cut it again \
         with `purlis worktree add` on `fix-one`."
    );
    assert_eq!(
        said::removed("svc · detached", 0, "", BranchFate::Kept, mark),
        "Removed svc · detached. You can restore it from Repos for 30 days."
    );
}

/// **R-157's other three lines** (new copy, R-395's plain words): the progress before each pass,
/// what `--no-wait` leaves, and what still waits after the lock's retries, each
/// with the singular for one and the plural for more.
#[test]
fn the_terminal_says_what_it_deletes_and_what_it_leaves() {
    use purlis_core::prune::left_in_the_trash;
    use purlis_core::sweep::here::deleting_said;

    purlis_core::unsteered!();
    assert_eq!(deleting_said(1), "Deleting 1 removed folder…");
    assert_eq!(deleting_said(3), "Deleting 3 removed folders…");
    assert_eq!(
        left_in_the_trash(1, true),
        "Left 1 removed folder in purlis's trash; the purlis app deletes it when it next opens \
         this project."
    );
    assert_eq!(
        left_in_the_trash(2, true),
        "Left 2 removed folders in purlis's trash; the purlis app deletes them when it next \
         opens this project."
    );
    assert_eq!(
        left_in_the_trash(1, false),
        "1 removed folder is still in purlis's trash. The purlis app deletes it when it next \
         opens this project."
    );
    assert_eq!(
        left_in_the_trash(2, false),
        "2 removed folders are still in purlis's trash. The purlis app deletes them when it next \
         opens this project."
    );
}

/// **D24.4's interim words**: while the Repos view is not mounted, nothing points at it.
#[test]
fn until_the_view_is_mounted_the_terminal_offers_only_worktree_add() {
    purlis_core::unsteered!();
    let _mounted = purlis_core::sweep::view_mounted_for_a_test(false);
    let mark = ulid::Ulid::from_string("01KBX7Q3M2N4P5R6S7T8V9W0XY").unwrap();
    let gb = 28 * (1u64 << 30);
    assert_eq!(
        said::removed("svc · fix-one", gb, "fix-one", BranchFate::Kept, mark),
        "Removed svc · fix-one · 28.0 GB. Cut it again with `purlis worktree add` on `fix-one`."
    );
    assert_eq!(
        said::removed("svc · detached", 0, "", BranchFate::Kept, mark),
        "Removed svc · detached."
    );
    assert_eq!(
        said::removed("svc · fix-one", gb, "fix-one", BranchFate::Deleted, mark),
        "Removed svc · fix-one · 28.0 GB. Its branch was deleted. To bring its commits back: \
         `git branch fix-one refs/purlis/removed/01KBX7Q3M2N4P5R6S7T8V9W0XY`."
    );
}
