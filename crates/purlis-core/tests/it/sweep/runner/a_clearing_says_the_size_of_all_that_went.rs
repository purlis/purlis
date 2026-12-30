// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A low disk measures an idle folder's `target/` alone. Once its chat ends, with the disk still
//! low, its `node_modules/` goes too, and the clearing's line counts both.

use super::{Bench, GB, REPO, WS, cut, has_its_target};

#[test]
fn a_clearing_says_the_size_of_all_that_went() {
    purlis_core::unsteered!();
    let bench = Bench::new(4, 20);
    let second = cut(&bench.plane, WS, REPO, "second");
    // `target/` is the last used, before and after.
    bench.output(&second.join("node_modules"), 3);
    bench.output(&second.join("target"), 1);

    // Measured, and then kept: a chat is starting, so no folder can be held.
    bench.host.starting.set(true);
    bench.look(120);
    assert!(has_its_target(&second), "it could not be held");
    assert!(!bench.disk.measured.lock().unwrap().is_empty());
    bench.host.starting.set(false);
    bench.knows("a", &second, true);
    bench.look(121);

    assert!(!second.join("node_modules").exists());
    let logged = bench.logged();
    let (piece, why, bytes) = logged.last().unwrap();
    assert_eq!((piece.as_str(), why.as_str()), ("second", "chat_ended"));
    assert_eq!(bytes / GB, 3, "of {bytes}, each rounded down to a kilobyte");
}
