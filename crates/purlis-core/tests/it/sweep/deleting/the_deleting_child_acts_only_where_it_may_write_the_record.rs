// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-3: the child refuses a chat by what a chat may not touch**: it acts only where it can
//! take the mark's lock and append to the mark's record. Where `<state>/removing/` may not be
//! written, as a chat's sandbox denies it, the child refuses, writes no line and leaves the
//! entry, whatever its environment says. It never asks whether it runs in a chat.
//!
//! The sandbox itself is A3a's (`sandbox::app_state_held`); here the folder is made read-only
//! for this user, which refuses the same writes.

use std::os::unix::fs::PermissionsExt as _;

use purlis_core::sweep::child;

use super::Bench;

#[test]
fn the_deleting_child_acts_only_where_it_may_write_the_record() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let lines = bench.kinds(mark);
    let removing = bench.state.join("removing");
    let file = removing.join(format!("{mark}.jsonl"));

    // The record read-only: no append, so nothing.
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o400)).unwrap();
    let out = bench.child(mark);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(out.code, child::REFUSED, "{}", out.said);
    assert!(bench.entry(mark, "done").is_dir());
    assert_eq!(bench.kinds(mark), lines);

    // Its lock file not writable: no lock taken, so nothing.
    let lock = removing.join(format!("{mark}.lock"));
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o400)).unwrap();
    let out = bench.child(mark);
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(out.code, child::REFUSED, "{}", out.said);
    assert!(bench.entry(mark, "done").is_dir());
    assert_eq!(bench.kinds(mark), lines);

    // Neither: it deletes.
    assert_eq!(bench.child(mark).code, child::DONE);
    assert!(!bench.entry(mark, "done").exists());

    // Nothing in the child asks whether it runs in a chat.
    let source = include_str!("../../../../src/sweep/child.rs");
    assert!(!source.contains("in_a_chat"));
    assert!(!source.contains("std::env::var"));
}
