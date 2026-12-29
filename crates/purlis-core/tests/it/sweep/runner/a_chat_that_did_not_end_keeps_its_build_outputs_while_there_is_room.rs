// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! While the disk has room, only a folder every known chat of which ended loses its build
//! outputs: not one a chat still open, hibernated or unknown to this host works in.

use super::{Bench, CHAT, has_its_target};

#[test]
fn a_chat_that_did_not_end_keeps_its_build_outputs_while_there_is_room() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let ended = bench.built("ended", 1);
    let hibernated = bench.built("hibernated", 1);
    let open = bench.built("open", 1);
    let unknown = bench.built("unknown", 1);
    bench.knows("a", &ended, true);
    // One chat of the folder ended, and another did not.
    bench.knows("b", &hibernated, true);
    bench.knows("c", &hibernated, false);
    // Started in the folder by another host than the one that noted the end of this one.
    bench.knows("d", &open, true);
    bench.worked();
    bench.host.open.borrow_mut().push(bench.open_in(&open));

    bench.look(100_000);

    assert!(!ended.join("target").exists());
    for (at, why) in [
        (&hibernated, "a chat of it is hibernated"),
        (&open, "a chat is open there"),
        (&unknown, "this host knows no chat of it"),
    ] {
        assert!(has_its_target(at), "{why}");
    }
}

#[test]
fn while_where_an_open_chat_stands_is_not_known_nothing_is_cleared() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    let one = bench.built("one", 1);
    bench.knows("a", &one, true);
    let mut somewhere = bench.open_in(&one);
    somewhere.cwd = None;
    bench.host.open.borrow_mut().push(somewhere);

    bench.look(100_000);

    assert!(has_its_target(&one));
    assert_eq!(bench.host.open.borrow()[0].id.as_deref(), Some(CHAT));
}
