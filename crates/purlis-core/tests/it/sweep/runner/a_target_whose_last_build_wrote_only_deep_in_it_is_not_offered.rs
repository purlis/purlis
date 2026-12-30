// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A build that has built before writes only deep in `target/`. A runner reads when an output was
//! last used as deep as `sweep::clear` does, so it asks for no clearing that would be refused, and
//! asks again an hour after that build, not an hour after the folder itself last changed.

use std::time::Duration;

use super::{Bench, CHAT, has_its_target};

#[test]
fn a_target_whose_last_build_wrote_only_deep_in_it_is_not_offered() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 28);
    bench.knows(CHAT, &one, true);
    // Half an hour after the rest was written.
    let written = one.join("target/made.txt").metadata().unwrap().modified();
    let deep = one.join("target/debug/deps/made.o");
    std::fs::write(&deep, "1").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&deep)
        .unwrap()
        .set_modified(written.unwrap() + Duration::from_secs(30 * 60))
        .unwrap();

    bench.look(61);

    assert!(has_its_target(&one), "it was built in 31 minutes ago");
    let held = || bench.host.held.lock().unwrap().1;
    assert_eq!(held(), 0, "a clearing was tried");

    bench.look(92);

    assert!(!one.join("target").exists());
    assert!(held() > 0);
}
