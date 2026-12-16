// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// R-087: a predecessor that did not answer is said on the next start, and only that one.
#[test]
fn a_predecessor_that_does_not_answer_seeds_nothing_and_says_so_once() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(said_once(config.path(), "first"), None);

    could_not_ask(config.path(), "first", "first-0");

    assert_eq!(said_once(config.path(), "other"), None);
    assert_eq!(
        said_once(config.path(), "first").as_deref(),
        Some(SENT_WHOLE)
    );
    assert_eq!(said_once(config.path(), "first"), None);
    // The next look at the same runner says nothing more.
    could_not_ask(config.path(), "first", "first-0");
    assert_eq!(said_once(config.path(), "first"), None);
}
