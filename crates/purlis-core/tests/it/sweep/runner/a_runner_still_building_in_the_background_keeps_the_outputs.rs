// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A build in the background keeps its outputs however long ago the chat's last turn was, and
//! however low the disk is: by its build slot, or, once its chat has ended, by Cargo's own lock.

use super::{Bench, has_its_target};

#[test]
fn a_chat_still_building_in_the_background_keeps_its_build_outputs() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    let one = bench.built("one", 1);
    bench.worked();
    let mut chat = bench.open_in(&one);
    chat.builds = true;
    bench.host.open.borrow_mut().push(chat);

    bench.look(100_000);
    assert!(has_its_target(&one), "it is building");

    bench.host.open.borrow_mut()[0].builds = false;
    bench.look(200_000);
    assert!(!one.join("target").exists(), "the build ended");
}

#[test]
fn an_ended_chats_build_that_runs_on_keeps_its_outputs() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 400);
    let one = bench.built("one", 1);
    let lock = one.join("target/debug/.cargo-lock");
    std::fs::write(&lock, "").unwrap();
    bench.knows("a", &one, true);
    let building = std::fs::File::open(&lock).unwrap();
    building.lock().unwrap();

    bench.look(100_000);
    assert!(has_its_target(&one), "Cargo holds its lock");

    drop(building);
    bench.look(200_000);
    assert!(!one.join("target").exists());
}
