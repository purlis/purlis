// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-052's later part: `recover` returns what it settled and set aside** (A4.2, #8160): records
//! holding three marks left at `marked` whose folders are gone, which recovery releases, and one
//! `released` mark whose entry is in the trash, which it sets aside. `Recovered` counts each, and
//! its lists name those marks and no other. A second recovery has nothing left to do.

use purlis_core::sweep::{Mark, Memory, Records, Recovered, Step};

use super::folder;
use super::recovery_follows_its_table_row_for_row::{crashed, recover};

/// A mark of `f`'s folder `piece`, minted from `at`'s milliseconds so each is its own.
fn mark(f: &super::super::super::support::Fixture, piece: &str, at: u64) -> Mark {
    Mark {
        id: ulid::Ulid::from_parts(at, 7),
        folder: folder(f, piece),
    }
}

#[test]
fn recover_returns_what_it_settled_and_set_aside() {
    purlis_core::unsteered!();
    // A real `marked` line, from a run that died before its rename.
    let (f, _, first, bench) = crashed(false);
    let Some((_, Step::Marked(marked))) = first.steps().into_iter().next() else {
        unreachable!()
    };
    let records = Memory::new().unwrap();
    let mut settled = Vec::new();
    for (at, piece) in [(1, "gone-a"), (2, "gone-b"), (3, "gone-c")] {
        let mark = mark(&f, piece, 1_764_000_000_000 + at);
        let mut line = marked.clone();
        line.piece = piece.to_owned();
        Records::step(&records, &mark, Step::Marked(line)).unwrap();
        settled.push(mark.id.to_string());
    }
    let odd = mark(&f, "odd", 1_764_000_000_004);
    let mut line = marked.clone();
    line.piece = "odd".to_owned();
    Records::step(&records, &odd, Step::Marked(line)).unwrap();
    Records::step(
        &records,
        &odd,
        Step::Released {
            ts: "2025-11-24T16:00:00Z".to_owned(),
            why: "a test's".to_owned(),
        },
    )
    .unwrap();
    let entry = bench.entry(odd.id, "odd");
    std::fs::create_dir_all(&entry).unwrap();

    let did = recover(&f, &records, &bench);
    let mut got = did.settled.clone();
    got.sort();
    assert_eq!(got, settled, "{did:?}");
    assert_eq!(did.set_aside, [odd.id.to_string()], "{did:?}");
    assert_eq!((did.settled.len(), did.set_aside.len()), (3, 1));
    assert!(entry.is_dir(), "a set-aside entry stays");

    let again = recover(&f, &records, &bench);
    assert_eq!(again, Recovered::default(), "nothing left to do");
}
