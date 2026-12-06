// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Probe proves a pool runner's forge calls by its exit code alone** (1.108, #8288, ADR 0128
//! as amended 2026-12-05): its start names the clone its dry-run push runs in, and the runner and
//! the desktop read the same named exit codes. A start of any other kind writes no clone, and
//! reads as before.

use purlis_session_protocol::probe;
use purlis_session_protocol::session::{self, ProgramKind, StartProgram};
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
