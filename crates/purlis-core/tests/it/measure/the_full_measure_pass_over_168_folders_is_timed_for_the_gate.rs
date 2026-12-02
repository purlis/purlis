// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The full measure pass over the 168-folder fixture, for phase 2's gate** (R-253, K2): perf
//! evidence, not a CI assertion, so it is ignored by default and timed from outside, as no
//! file of the effort reads the real clock (R-606). **The pass alone is timed**, not the
//! fixture's building: it prints a line once the fixture is built and another once the 168
//! walks have ended, and the time between the two is the pass:
//!
//! `cargo test -p purlis-core --test it -- --ignored the_full_measure_pass_over_168 --nocapture
//! | perl -MTime::HiRes=time -ne 'printf "%.3f %s", time, $_'`
//!
//! Each folder holds a `target/` of 400 files and a checkout of 100, about 2 MB, warm in the
//! page cache once built; the worker runs its launch pass with the real `du`, two at a time,
//! in the background class. It is not comparable with D5.1's real `target/` trees: the
//! real-tree and cold figures are #8611's.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::worker::Shown;

use super::{Recorded, project, readings, then_idle, worker};

#[cfg(unix)]
#[test]
#[ignore = "perf evidence for the gate, timed from outside"]
fn the_full_measure_pass_over_168_folders_is_timed_for_the_gate() {
    let pieces: Vec<String> = (0..168).map(|n| format!("p{n:03}")).collect();
    let names: Vec<&str> = pieces.iter().map(String::as_str).collect();
    let p = project(&names);
    for piece in &names {
        let at = purlis_core::worktree::path_for(&p.plane, "alpha", "api", piece).unwrap();
        for n in 0..400 {
            std::fs::write(at.join(format!("target/debug/o{n}")), vec![1u8; 4096]).unwrap();
        }
        std::fs::create_dir_all(at.join("src")).unwrap();
        for n in 0..100 {
            std::fs::write(at.join(format!("src/f{n}.rs")), vec![2u8; 2048]).unwrap();
        }
    }
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::real());
    let worker = worker(
        &p.plane,
        &clock,
        &measure,
        &Shown::new(),
        Carried::default(),
        None,
    );
    println!("fixture built: the pass starts");

    then_idle(&clock, || worker.swept(&readings(&names), &[]));

    assert_eq!(measure.walked().len(), 168);
    println!("the pass ended: 168 folders walked");
}
