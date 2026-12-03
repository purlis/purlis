// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A mark's append the disk cuts short is taken back** (R-101, R-134): on the real disk, a
//! write that fails part way leaves the mark file at the length it had, and its error comes
//! back, so no half line is left for the next append to weld onto or for recovery to misread;
//! the next append lands whole.
//!
//! A full disk is played by `RLIMIT_FSIZE`, lowered in a child process of this test's own binary
//! (as R1.1's test for Removed does), so the limit is never this process's: the kernel lets the
//! first bytes of the line through and refuses the rest (`EFBIG`), with `SIGXFSZ` caught. The
//! reserve is made first, so the child's mark reaches its append.

use std::path::Path;

use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::{Records, StepKind};

use super::{mark, marked};

const CHILD: &str = "PURLIS_TEST_MARK_APPEND_CUT_SHORT_STATE";
const EXACT: &str = "sweep::intent::a_mark_append_cut_short_by_a_full_disk_is_taken_back::a_mark_append_cut_short_by_a_full_disk_is_taken_back";

fn child(state: &Path) {
    let records = StateRecords::at(state);
    let m = mark("fix-a", 1);
    let caught = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGXFSZ, caught).unwrap();
    let was = rustix::process::getrlimit(rustix::process::Resource::Fsize);
    rustix::process::setrlimit(
        rustix::process::Resource::Fsize,
        rustix::process::Rlimit {
            current: Some(10),
            maximum: was.maximum,
        },
    )
    .unwrap();
    match records.step(&m, marked(&m, 1)) {
        Ok(()) => println!("appended"),
        Err(why) => println!("refused: {why}"),
    }
}

#[test]
fn a_mark_append_cut_short_by_a_full_disk_is_taken_back() {
    if let Some(state) = std::env::var_os(CHILD) {
        child(Path::new(&state));
        return;
    }
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = std::fs::canonicalize(dir.path()).unwrap().join("state");
    let records = StateRecords::at(&state);
    records.ready().unwrap();
    let m = mark("fix-a", 1);

    let out = purlis_core::forklock::output(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", EXACT, "--nocapture", "--test-threads=1"])
            .env(CHILD, &state),
    )
    .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("refused:"), "the error comes back: {said}");
    assert!(!said.contains("could not be taken back"), "{said}");
    assert_eq!(
        std::fs::read(records.file_of(m.id)).unwrap(),
        b"",
        "taken back: no half line"
    );
    assert_eq!(
        records.read(m.id).unwrap(),
        Some(MarkFile::Lines(Vec::new()))
    );

    records.step(&m, marked(&m, 1)).unwrap();
    match records.read(m.id).unwrap() {
        Some(MarkFile::Lines(lines)) => assert_eq!(
            lines.iter().map(|l| l.step.kind()).collect::<Vec<_>>(),
            [StepKind::Marked]
        ),
        other => panic!("{other:?}"),
    }
}
