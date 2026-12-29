// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The event log drops what is a month old, a chat's last finish with it. A chat open for longer
//! than that has been idle for as long, so on a low disk its folder's `target/` goes; one open for
//! two days, of which the log says no finish, may be in its first turn.

use std::time::Duration;

use super::{Bench, has_its_target};

#[test]
fn a_chat_idle_for_longer_than_the_event_log_is_kept_counts_as_idle() {
    purlis_core::unsteered!();
    for (days, goes) in [(2, false), (31, true)] {
        let bench = Bench::new(4, 20);
        let one = bench.built("one", 1);
        let mut open = bench.open_in(&one);
        open.open_for = Duration::from_secs(days * 24 * 60 * 60);
        bench.host.open.borrow_mut().push(open);

        bench.look(100_000);

        assert_eq!(!has_its_target(&one), goes, "open for {days} days");
    }
}
