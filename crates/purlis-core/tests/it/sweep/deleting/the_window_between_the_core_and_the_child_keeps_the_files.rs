// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Ruling D28.34: the window between the core's release of the mark's lock and the child's
//! take.** The child reads the mark's record again under its own lock and acts only on the step
//! it finds there. Another writer that, in between, takes the lock (exit 75, nothing written),
//! moves the record on (`delete_asked`, `set_aside`), removes it, or leaves a line that does not
//! read, makes the child keep the files and write nothing; a record that cannot be read ends
//! with its own code, never counted done.

use purlis_core::sweep::child;
use purlis_core::sweep::{Ended, Place, PlaceRoot, SetAsideWhy, Step};

use super::{Bench, ts};

/// The child, once the record was changed by `between`: it keeps the files and writes nothing.
fn kept(between: impl Fn(&Bench, ulid::Ulid)) -> child::Outcome {
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    between(&bench, mark);
    let file = bench.state.join("removing").join(format!("{mark}.jsonl"));
    let before = std::fs::read(&file).ok();
    let out = bench.child(mark);
    assert!(
        !matches!(out.ended, Some(Ended::Deleted(_) | Ended::SetAside(_))),
        "{out:?}"
    );
    assert!(
        bench.entry(mark, "done").join("README.md").is_file(),
        "{out:?}"
    );
    assert_eq!(
        std::fs::read(&file).ok(),
        before,
        "nothing written: {out:?}"
    );
    out
}

#[test]
fn the_window_between_the_core_and_the_child_keeps_the_files() {
    purlis_core::unsteered!();
    // Another process holds the lock.
    let held = std::sync::Mutex::new(None);
    let out = kept(|bench, mark| {
        *held.lock().unwrap() = bench.records().lock_id(mark).unwrap();
    });
    assert_eq!(out.code, child::LOCK_HELD, "{}", out.said);

    // The person asked to delete it: the app's, not the child's.
    let out = kept(|bench, mark| bench.append(mark, Step::DeleteAsked { ts: ts() }));
    assert_eq!(out.code, child::DONE, "{}", out.said);

    // Another writer set it aside.
    let out = kept(|bench, mark| {
        bench.append(
            mark,
            Step::SetAside {
                ts: ts(),
                at: Place {
                    at: PlaceRoot::State,
                    path: format!("trash/{mark}/done"),
                },
                why: SetAsideWhy::ChangedAfterRemoval,
            },
        );
    });
    assert_eq!(out.code, child::DONE, "{}", out.said);

    // The record is gone.
    let out = kept(|bench, mark| {
        std::fs::remove_file(bench.state.join("removing").join(format!("{mark}.jsonl"))).unwrap();
    });
    assert_eq!(out.code, child::REFUSED, "{}", out.said);

    // A line that does not read.
    let out = kept(|bench, mark| {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(bench.state.join("removing").join(format!("{mark}.jsonl")))
            .unwrap();
        file.write_all(b"{\"v\":1,\"not\":\"a step\"}\n").unwrap();
    });
    // Its own code, never done: A4.2's doctor row tells it from a delete.
    assert_eq!(out.code, child::UNREADABLE, "{}", out.said);

    // A record emptied, so it no longer begins with its mark (one that begins with any other
    // line is read as unreadable): the same code, nothing written.
    let out = kept(|bench, mark| {
        let file = bench.state.join("removing").join(format!("{mark}.jsonl"));
        std::fs::write(&file, "").unwrap();
    });
    assert_eq!(out.code, child::UNREADABLE, "{}", out.said);
    assert!(
        out.said.contains("does not begin with its mark"),
        "{}",
        out.said
    );
}
