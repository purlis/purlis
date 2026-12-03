// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-197: every `FailWhy` has its words and its short form** (D24.8, D24.11, design §3.9):
//! `in_window()` word for word from R-197, `NameTaken` as D24.11 amends it, and `short()` word
//! for word from its draft (D21.2), the after-act form. `EACCES` and `EPERM` both map to
//! `NoPermission`.

use std::io;

use purlis_core::sweep::{FailWhy, said};

#[test]
fn every_fail_why_has_its_words_and_its_short_form() {
    let table = [
        (
            FailWhy::InUse,
            "Something has files open in this folder. Close it there, then try again.",
            "something has files open in it",
        ),
        (
            FailWhy::NoPermission("Operation not permitted".to_owned()),
            "purlis may not change this folder: Operation not permitted. Check who owns it.",
            "purlis may not change it: Operation not permitted",
        ),
        (
            FailWhy::DiskFull,
            "The disk is too full for purlis to record a removal. Free about 1 MB, then try again.",
            "the disk is too full to record it",
        ),
        (
            FailWhy::NameTaken,
            "purlis could not move this folder out of the way: something else took its place. \
             Try again.",
            "something else took its place",
        ),
        (
            FailWhy::PlaceTaken("/p/ws/.worktrees/api/done".to_owned()),
            "Something else is now where this folder was (`/p/ws/.worktrees/api/done`). Move \
             it, then try again.",
            "something else is where it was",
        ),
        (
            FailWhy::GitBusy,
            "Git is busy in this folder. Try again in a moment.",
            "git is busy in it",
        ),
        (
            FailWhy::Git("fatal: not a git repository".to_owned()),
            "Git refused: fatal: not a git repository.",
            "git refused: fatal: not a git repository",
        ),
        // A reason that ends a sentence of its own ends it once.
        (
            FailWhy::Git("the lock was taken.".to_owned()),
            "Git refused: the lock was taken.",
            "git refused: the lock was taken",
        ),
    ];
    for (why, in_window, short) in table {
        assert_eq!(why.in_window(), in_window, "{why:?}'s words");
        assert_eq!(why.short(), short, "{why:?}'s short form");
    }

    // A2.1's `DiskFull` says these words, never a copy of them.
    assert_eq!(said::DISK_FULL, FailWhy::DiskFull.in_window());

    // EACCES (13) and EPERM (1) are both a permission the system refused.
    for errno in [13, 1] {
        let refused = io::Error::from_raw_os_error(errno);
        assert!(
            matches!(FailWhy::of_io(&refused), FailWhy::NoPermission(_)),
            "errno {errno}: {:?}",
            FailWhy::of_io(&refused)
        );
    }
    // An open handle's refusal is InUse; a full disk DiskFull.
    assert_eq!(
        FailWhy::of_io(&io::Error::from_raw_os_error(super::EBUSY)),
        FailWhy::InUse
    );
    assert_eq!(
        FailWhy::of_io(&io::Error::from(io::ErrorKind::StorageFull)),
        FailWhy::DiskFull
    );
}
