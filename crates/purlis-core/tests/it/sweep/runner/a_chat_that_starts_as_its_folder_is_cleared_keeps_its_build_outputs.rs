// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat that starts in the moment its folder is to be cleared loses nothing: one still
//! starting refuses the hold, and one that started just before it is seen under it. The host
//! keeps any other from starting until the outputs have moved
//! (`a_runners_host_holds_a_start_while_it_clears`, in the host's tests).

use super::{Bench, has_its_target};

#[test]
fn a_chat_that_starts_as_its_folder_is_cleared_keeps_its_build_outputs() {
    purlis_core::unsteered!();
    // Low, and under the floor: neither overrules a chat that starts.
    for free in [300, 40, 1] {
        let bench = Bench::new(free, 400);
        let one = bench.built("one", 1);
        bench.knows("a", &one, true);
        bench.worked();

        bench.host.starting.set(true);
        bench.look(120);
        assert!(
            has_its_target(&one),
            "a chat is starting there, {free} GB free"
        );
        assert_eq!(bench.host.held.lock().unwrap().1, 0);

        bench.host.starting.set(false);
        // An old chat woken: its last turn ended hours ago.
        let mut woken = bench.open_in(&one);
        woken.open_for = std::time::Duration::ZERO;
        *bench.host.opens_first.borrow_mut() = Some(woken);
        bench.look(180);
        assert_eq!(bench.host.held.lock().unwrap().1, 1, "it was about to go");
        assert!(has_its_target(&one), "a chat just started, {free} GB free");
        assert!(bench.logged().is_empty());
    }
}
