// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A window's start of a chat on a runner carries the chat's forge route on the desktop**
//! (1.107, #8734, ADR 0128 D9 as amended 2026-12-03): the sentinel the desktop's route issued,
//! the certificate authority its doors present, the hosts they serve and the repos recorded for
//! the run. A start without one reads as before, and the sentinel is in no `Debug` line.

use purlis_session_protocol::forge::{Forwarded, Repo, RepoKind};
use purlis_session_protocol::session::{ProgramKind, StartProgram};

fn forwarded() -> Forwarded {
    Forwarded {
        sentinel: "purlis-sentinel-0123456789abcdef".to_owned(),
        ca: "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n".to_owned(),
        hosts: vec!["github.com".to_owned(), "api.github.com".to_owned()],
        repos: vec![Repo {
            host: "github.com".to_owned(),
            owner: "purlis".to_owned(),
            name: "purlis".to_owned(),
            kind: RepoKind::GitHub,
        }],
    }
}

#[test]
fn a_start_carries_its_forge_route_both_ways() {
    let mut start = StartProgram::of("project-1", ProgramKind::Harness);
    start.forge = Some(forwarded());
    let written = serde_json::to_string(&start).unwrap();
    let read: StartProgram = serde_json::from_str(&written).unwrap();
    assert_eq!(read, start);
}

#[test]
fn a_start_without_a_forge_route_writes_none_and_reads_as_before() {
    let start = StartProgram::of("project-1", ProgramKind::Harness);
    let written = serde_json::to_value(&start).unwrap();
    assert!(written.get("forge").is_none(), "{written}");
    let read: StartProgram = serde_json::from_value(written).unwrap();
    assert_eq!(read.forge, None);
}

#[test]
fn the_sentinel_is_in_no_debug_line() {
    let mut start = StartProgram::of("project-1", ProgramKind::Harness);
    start.forge = Some(forwarded());
    let said = format!("{start:?}");
    assert!(!said.contains("purlis-sentinel-0123456789abcdef"), "{said}");
    assert!(said.contains("github.com"), "{said}");
}
