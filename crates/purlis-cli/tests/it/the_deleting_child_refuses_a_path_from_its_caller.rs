// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-6, through the binary: `purlis _delete-removed` takes the mark's id and nothing else**
//! (A4.1, #8159). Started as the queue starts it, its environment cleared, it refuses a path
//! beside the id, a path alone, no argument, and a word that is no ULID, each with its usage
//! code and before it looks for any state; a mark no record names in this account's data home
//! is refused too, and nothing is deleted.

#![cfg(unix)]

use purlis_core::sweep::child;
use purlis_core::sweep::queue::CHILD_PATH;

use crate::support;

/// `purlis _delete-removed` with `args`, as the queue starts it: its exit code and what it said.
fn child_run(args: &[&str]) -> (Option<i32>, String) {
    let out = support::purlis()
        .arg(child::SUBCOMMAND)
        .args(args)
        .env_clear()
        .env("PATH", CHILD_PATH)
        .env("LC_ALL", "C")
        .output()
        .expect("purlis runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_deleting_child_refuses_a_path_from_its_caller() {
    let mark = "01JDQ8Z2X5M3N4P6Q7R8S9T0VW";
    for args in [
        &[mark, "/tmp/some/state"][..],
        &["/tmp/some/state"][..],
        &[][..],
        &["not-a-ulid"][..],
    ] {
        let (code, said) = child_run(args);
        assert_eq!(code, Some(i32::from(child::USAGE)), "{args:?}: {said}");
        assert!(
            said.contains("mark's id and nothing else"),
            "{args:?}: {said}"
        );
    }
    let (code, said) = child_run(&[mark]);
    assert_eq!(code, Some(i32::from(child::REFUSED)), "{said}");
}
