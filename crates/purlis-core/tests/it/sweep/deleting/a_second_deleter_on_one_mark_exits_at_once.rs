// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-142: one deleter on a mark at a time**: a child that finds the mark's lock held exits at
//! once with its own code, deleting nothing and writing nothing; once the lock is let go of, the
//! next child deletes.

use purlis_core::sweep::child;
use purlis_core::sweep::{Ended, StepKind};

use super::Bench;

#[test]
fn a_second_deleter_on_one_mark_exits_at_once() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let lines = bench.kinds(mark);

    let first = bench
        .records()
        .lock_id(mark)
        .unwrap()
        .expect("the first deleter's lock");
    let second = bench.child(mark);
    assert_eq!(second.code, child::LOCK_HELD, "{}", second.said);
    assert_ne!(
        child::LOCK_HELD,
        70,
        "never the background wrapper's refusal"
    );
    assert!(bench.entry(mark, "done").is_dir());
    assert_eq!(bench.kinds(mark), lines, "nothing written");

    drop(first);
    let third = bench.child(mark);
    assert_eq!(third.code, child::DONE, "{}", third.said);
    assert!(matches!(third.ended, Some(Ended::Deleted(_))), "{third:?}");
    assert!(!bench.entry(mark, "done").exists());
    assert!(bench.kinds(mark).contains(&StepKind::Deleted));
}
