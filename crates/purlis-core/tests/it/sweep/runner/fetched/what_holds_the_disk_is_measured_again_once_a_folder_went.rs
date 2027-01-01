// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A refusal for want of room says what holds the runner's disk (#10752), and does not name what a
//! folder that left took with it: it is measured again. One that stayed changes nothing.

use purlis_host::Clears as _;
use purlis_session_protocol::session::FolderCameTo;

use super::{ask, fetched, worked_in};

#[test]
fn what_a_folder_that_left_held_is_not_said_to_be_there() {
    purlis_core::unsteered!();
    let (bench, _, commit) = worked_in();
    let caches = bench.root.join("data/cache-homes");
    bench.output(&caches, 12);
    // Measured on a thread of its own, so this gives way until that has ended.
    let measured = || {
        while bench
            .runner
            .holders(&bench.root.join("data/projects"))
            .is_none()
        {
            std::thread::yield_now();
        }
        let paths = bench.disk.measured.lock().unwrap();
        paths.iter().filter(|path| **path == caches).count()
    };
    assert_eq!(measured(), 1);

    let other = "5f0c1d2e3b4a59687f6e5d4c3b2a19080f1e2d3c";
    let stays = ask(&bench, &fetched("one", other));
    assert!(matches!(stays, FolderCameTo::Kept { .. }), "{stays:?}");
    assert_eq!(measured(), 1, "nothing went");

    let went = ask(&bench, &fetched("one", &commit));
    assert!(matches!(went, FolderCameTo::Gone { .. }), "{went:?}");
    assert_eq!(measured(), 2, "what went is not said to be there");
}
