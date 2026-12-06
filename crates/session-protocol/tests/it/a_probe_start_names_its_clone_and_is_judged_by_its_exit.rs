// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Probe proves a pool runner's forge calls by its exit code alone** (1.108, #8288, ADR 0128
//! as amended 2026-12-05): its start names the clone its dry-run push runs in, and the runner and
//! the desktop read the same named exit codes. A start of any other kind writes no clone, and
//! reads as before.

use purlis_session_protocol::probe::{self, Line, Reading};
use purlis_session_protocol::session::{self, Exit, ProgramKind, StartProgram};
use purlis_session_protocol::version::Version;

#[test]
fn a_probe_start_names_its_clone_both_ways() {
    let mut start = StartProgram::of("project-1", ProgramKind::Probe);
    start.probe_clone = Some("purlis".to_owned());
    let written = serde_json::to_value(&start).unwrap();
    assert_eq!(written["kind"], "probe", "{written}");
    assert_eq!(written["probe_clone"], "purlis", "{written}");
    let read: StartProgram = serde_json::from_value(written).unwrap();
    assert_eq!(read, start);
}

#[test]
fn a_start_with_no_clone_writes_none_and_reads_as_before() {
    let start = StartProgram::of("project-1", ProgramKind::Harness);
    let written = serde_json::to_value(&start).unwrap();
    assert!(written.get("probe_clone").is_none(), "{written}");
    let read: StartProgram = serde_json::from_value(written).unwrap();
    assert_eq!(read.probe_clone, None);
}

#[test]
fn a_probe_exits_ten_where_gh_fails_twenty_where_the_push_fails_and_zero_where_both_pass() {
    assert_eq!(probe::PASSED, 0);
    assert_eq!((probe::GH_FAILED, probe::PUSH_FAILED), (10, 20));
    assert_eq!(probe::NOT_SET_UP, 30);
}

/// The exit a desktop reads a Probe by, as two lines, `gh` then `git push` (#8288, PR 2).
fn lines(exit: Exit) -> (Reading, Line, Line) {
    let reading = probe::read(&exit);
    (reading, reading.gh(), reading.push())
}

#[test]
fn a_probe_that_exits_zero_passes_both_lines() {
    assert_eq!(
        lines(Exit::Code(0)),
        (Reading::Passed, Line::Passed, Line::Passed)
    );
}

#[test]
fn a_probe_whose_gh_failed_leaves_its_push_unchecked() {
    assert_eq!(
        lines(Exit::Code(10)),
        (Reading::GhFailed, Line::Failed, Line::NotChecked)
    );
}

#[test]
fn a_probe_whose_push_failed_passed_gh() {
    assert_eq!(
        lines(Exit::Code(20)),
        (Reading::PushFailed, Line::Passed, Line::Failed)
    );
}

#[test]
fn a_probe_that_could_not_be_set_up_checked_neither_line() {
    assert_eq!(
        lines(Exit::Code(30)),
        (Reading::NotSetUp, Line::NotChecked, Line::NotChecked)
    );
}

#[test]
fn a_probe_that_did_not_finish_is_never_a_pass() {
    for exit in [
        Exit::Code(1),
        Exit::Code(127),
        Exit::Code(137),
        Exit::Code(256),
        Exit::Signal("SIGKILL".to_owned()),
        Exit::Signal("SIGTERM".to_owned()),
    ] {
        assert_eq!(
            lines(exit.clone()),
            (
                Reading::DidNotFinish,
                Line::NotChecked,
                Line::NotChecked
            ),
            "{exit:?}"
        );
    }
}

#[test]
fn a_desktop_sends_a_probe_only_to_a_host_at_the_version_that_reads_one() {
    assert_eq!(
        probe::PROBES_FORGE,
        Version {
            major: 1,
            minor: 108
        }
    );
    assert!(session::VERSION >= probe::PROBES_FORGE);
}
