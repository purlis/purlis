// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An append the disk cuts short leaves the file as it was** (R-161, R-526, from the review of
//! #8413): a write that fails part way, as on a full disk, is taken back to the length the file
//! had before it, and its error comes back, so no half line is left for the next append's newline
//! to turn into a garbage line.
//!
//! A full disk is played by `RLIMIT_FSIZE`, lowered in a child process of this test's own binary
//! so the limit is never this process's: the kernel lets the write reach the limit and refuses
//! the rest (`EFBIG`), with `SIGXFSZ` caught so it does not end the child.

use std::path::Path;

use super::{WS, line_at, month_file, store};

/// The variable that makes this test's binary the child, naming the state folder.
const CHILD: &str = "PURLIS_TEST_APPEND_CUT_SHORT_STATE";

/// The child: lowers its file size limit to a few bytes past the month file's length, appends
/// one line, and prints how it ended.
fn child(state: &Path) {
    let removed = purlis_core::sweep::removed::Removed::at(state);
    let len = std::fs::metadata(month_file(&removed, "2026-11"))
        .unwrap()
        .len();
    let caught = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGXFSZ, caught).unwrap();
    let was = rustix::process::getrlimit(rustix::process::Resource::Fsize);
    rustix::process::setrlimit(
        rustix::process::Resource::Fsize,
        rustix::process::Rlimit {
            current: Some(len + 10),
            maximum: was.maximum,
        },
    )
    .unwrap();
    match removed.append(WS, &line_at("2026-11-29T10:00:00Z", 2)) {
        Ok(()) => println!("appended"),
        Err(why) => println!("refused: {why}"),
    }
}

#[test]
fn an_append_cut_short_by_a_full_disk_leaves_the_file_as_it_was() {
    if let Some(state) = std::env::var_os(CHILD) {
        child(Path::new(&state));
        return;
    }
    purlis_core::unsteered!();
    let (_dir, removed) = store();
    // A short first line, so the limit falls inside the next line on every system: Linux limits
    // a write by where it lands, macOS an appending one by its own length.
    let one = line_at("2026-11-29T09:00:00Z", 1);
    removed.append(WS, &one).unwrap();
    std::fs::write(month_file(&removed, "2026-11"), "").unwrap();
    removed
        .freed(WS, one.id, 1, super::time("2026-11-29T09:00:00Z"))
        .unwrap();
    let file = month_file(&removed, "2026-11");
    let before = std::fs::read(&file).unwrap();
    let state = removed.folder().parent().unwrap();

    let out = purlis_core::forklock::output(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
            "--exact",
            "sweep::removed::an_append_cut_short_by_a_full_disk_leaves_the_file_as_it_was::an_append_cut_short_by_a_full_disk_leaves_the_file_as_it_was",
            "--nocapture",
            "--test-threads=1",
        ])
            .env(CHILD, state),
    )
    .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("refused:"), "the error comes back: {said}");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "the file is as it was before the append"
    );
    let two = line_at("2026-11-29T11:00:00Z", 3);
    removed.append(WS, &two).unwrap();
    let read = removed
        .read(WS, super::time("2026-11-30T00:00:00Z"), super::keep_for())
        .unwrap();
    assert_eq!(read.unreadable, 0, "no half line was left");
    assert_eq!(read.entries.len(), 1);
}
