// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A link in another window's records is not followed** (R-074): a second app reads the first
//! one's Removed and intent record by their files, and a link there that points above them is
//! passed over, as the version check passes it over: what it points at is not read, so a file
//! changed beside the records is not a change of them.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::Standing;

use super::{Asked, holder, recording, started, timer};

#[cfg(unix)]
#[test]
fn a_link_in_another_window_s_records_is_not_followed() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let removed = state.path().join("removed-folders");
    std::fs::create_dir_all(&removed).unwrap();
    std::os::unix::fs::symlink(state.path(), removed.join("up")).unwrap();
    let other = holder(state.path());
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let second = started(
        recording(plane.path(), state.path(), &clock, &asked),
        &clock,
        1,
    );
    let seen = second.seen();
    assert_eq!(seen.standing, Some(Standing::AnotherWindow));
    assert_eq!(seen.records_read, 1, "{seen:?}");
    // A file of the state beside the records, which the link reaches.
    std::fs::write(state.path().join("beside.json"), "{}\n").unwrap();
    clock.advance(timer());
    clock.until_waiting(2);
    assert_eq!(
        second.seen().records_read,
        1,
        "nothing the link points at was read"
    );
    drop(second);
    other.exits();
}
