// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A stopped home may have been written by another version of purlis (#10754): where its chats or
//! its claims cannot be read, its build outputs stay, however low the disk.

use super::{Bench, CHAT, WS, has_its_target};

/// A disk so low that every output would go.
fn low() -> Bench {
    let mut bench = Bench::new(1, 400);
    bench.runner = bench.runner.deleting_here();
    bench
}

#[test]
fn chats_that_cannot_be_read_keep_every_output() {
    purlis_core::unsteered!();
    for unread in [
        "not a chat\n",
        "{\"chat\":\"01JDQ8Z2X5M3N4P6Q7R8S9T0VC\",\"ended\":true}\n",
    ] {
        let bench = low();
        let one = bench.built("one", 28);
        bench.knows(CHAT, &one, true);
        let chats = format!("{}{unread}", bench.chats_kept());
        let looked = bench.look_once(120, &chats);
        assert_eq!(looked.cleared, 0);
        assert!(looked.more, "they are said to be left: {unread}");
        assert!(has_its_target(&one), "{unread}");
        // The same home, its chats read.
        assert!(bench.look_once(240, &bench.chats_kept()).cleared > 0);
        assert!(!one.join("target").exists());
    }
}

#[test]
fn claims_that_cannot_be_read_keep_their_workspaces_outputs() {
    purlis_core::unsteered!();
    let bench = low();
    let one = bench.built("one", 28);
    bench.knows(CHAT, &one, true);
    // A log that is not text.
    let logs = purlis_core::pieces::dir_for(&bench.plane, WS);
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("another.jsonl"), [0xff, 0xfe, b'\n']).unwrap();
    let looked = bench.look_once(120, &bench.chats_kept());
    assert_eq!(looked.cleared, 0);
    assert!(has_its_target(&one));
    assert!(looked.more, "they are said to be left");
}
