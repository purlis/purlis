// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A lock failure that is not `WouldBlock` reads `StateUnwritable`** (R-075, design §3.9): a
//! try of `sweeper.lock` answering `EACCES` stands as unwritable with the error's words, its
//! proposals carry `StateUnwritable(why)` and say "purlis could not write its own records:
//! {why}.", and never the other-window sentence. The version check's `NewerVersion` wins.

use std::path::Path;

use purlis_core::sweep::sweeper::{Lock, Standing};
use purlis_core::sweep::{Because, said};

/// `EACCES`, which is 13 on every platform purlis builds for.
const EACCES: i32 = 13;

#[test]
fn a_lock_failure_that_is_not_would_block_reads_state_unwritable() {
    let at = Path::new("/data/app-state/key/sweeper.lock");
    let refused = Lock::of(
        Err(std::fs::TryLockError::Error(
            std::io::Error::from_raw_os_error(EACCES),
        )),
        at,
    );
    let Standing::Unwritable(why) = refused.standing() else {
        panic!("{:?}", refused.standing());
    };
    assert!(
        why.contains("/data/app-state/key/sweeper.lock") && why.contains("ermission denied"),
        "{why}"
    );
    assert_eq!(
        refused.standing().because(false),
        Because::StateUnwritable(why.clone())
    );
    let sentence = said::state_unwritable(&why);
    assert_eq!(
        sentence,
        format!("purlis could not write its own records: {why}.")
    );
    assert!(!sentence.contains(said::ANOTHER_WINDOW_SWEEPS));
    assert_ne!(refused.standing(), Standing::AnotherWindow);
    assert_eq!(refused.standing().because(true), Because::NewerVersion);

    // The control: only `WouldBlock` is another window.
    let blocked = Lock::of(Err(std::fs::TryLockError::WouldBlock), at);
    assert_eq!(
        blocked.standing().because(false),
        Because::AnotherWindowSweeps
    );
    assert_eq!(blocked.standing().because(true), Because::NewerVersion);
}
