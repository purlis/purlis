// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use super::{Diagnostics, StepLine, step_line, step_lines};
use crate::poolstatus::{Standing, State, StepTime};

fn at(stamp: &str) -> jiff::Timestamp {
    stamp.parse().expect("a timestamp")
}

fn a_log(dir: &Path, day: &str, lines: &[&str]) {
    std::fs::write(
        dir.join(format!("charter.{day}.log")),
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>(),
    )
    .expect("a log file");
}

#[test]
fn a_step_line_is_read_back_with_the_contracts_fields() {
    let line = "2026-11-29T12:26:46.948860Z  WARN purlis::step: purlis: step link_dial refused \
                after 2210 ms (pool: lab, parent: first_link, cause: unreachable, attempt: 2, \
                start: 5YF07YJD6QWNPQK9GNRDYA5TTA) step=\"link_dial\" outcome=\"refused\" \
                ms=2210 pool=\"lab\" parent=\"first_link\" cause=\"unreachable\" attempt=2 \
                start=\"5YF07YJD6QWNPQK9GNRDYA5TTA\"";

    assert_eq!(
        step_line(line),
        Some(StepLine {
            at: "2026-11-29T12:26:46.94886Z".to_owned(),
            step: "link_dial".to_owned(),
            outcome: "refused".to_owned(),
            ms: 2210,
            pool: Some("lab".to_owned()),
            parent: Some("first_link".to_owned()),
            cause: Some("unreachable".to_owned()),
            attempt: Some(2),
            start: Some("5YF07YJD6QWNPQK9GNRDYA5TTA".to_owned()),
        })
    );
}

#[test]
fn a_line_an_older_purlis_wrote_with_its_elapsed_ms_and_empty_fields_is_read_too() {
    let line = "2026-11-29T00:32:29.097798Z  INFO purlis::step: purlis: step start_program_call \
                done after 28 ms step=\"start_program_call\" elapsed_ms=28 outcome=\"done\" \
                pool=\"\" parent=\"\"";

    let read = step_line(line).expect("a step line");

    assert_eq!((read.step.as_str(), read.ms), ("start_program_call", 28));
    assert_eq!((read.pool, read.parent), (None, None));
}

#[test]
fn a_word_outside_the_contracts_sets_is_dropped_so_no_host_user_or_path_is_kept() {
    let line = "2026-11-29T12:00:00Z  WARN purlis::step: purlis: step link_dial refused after 3 \
                ms step=\"link_dial\" outcome=\"refused\" ms=3 \
                pool=\"me@build.example.com\" parent=\"/Users/me/.ssh/id_ed25519\" \
                cause=\"ssh: connect to host build.example.com\" attempt=1 \
                start=\"build.example.com\"";

    let read = step_line(line).expect("the step and its outcome are the contract's");
    let kept = serde_json::to_string(&read).unwrap();

    assert_eq!(
        (read.pool, read.parent, read.cause, read.start),
        (None, None, None, None)
    );
    for leak in ["example.com", "me@", "/Users", ".ssh"] {
        assert!(!kept.contains(leak), "{leak} in {kept}");
    }
}

#[test]
fn a_line_whose_step_or_outcome_is_no_word_of_the_contract_is_not_kept() {
    let no_step = "2026-11-29T12:00:00Z  INFO purlis::step: purlis: step docker_inspect done after \
                   1 ms step=\"build.example.com\" outcome=\"done\" ms=1";
    let no_outcome = "2026-11-29T12:00:00Z  INFO purlis::step: purlis: step link_dial x after 1 \
                      ms step=\"link_dial\" outcome=\"me@build.example.com\" ms=1";
    let another_target = "2026-11-29T12:00:00Z  INFO purlis::hostlink: step=\"link_dial\" \
                          outcome=\"done\" ms=1";

    assert_eq!(step_line(no_step), None);
    assert_eq!(step_line(no_outcome), None);
    assert_eq!(step_line(another_target), None);
}

#[test]
fn the_last_seven_days_of_step_lines_are_read_from_every_days_file_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    let line = |stamp: &str, step: &str| {
        format!(
            "{stamp}  INFO purlis::step: purlis: step {step} done after 5 ms step=\"{step}\" \
             outcome=\"done\" ms=5"
        )
    };
    a_log(
        dir.path(),
        "2026-11-21",
        &[&line("2026-11-21T09:00:00Z", "link_dial")],
    );
    a_log(
        dir.path(),
        "2026-11-23",
        &[
            &line("2026-11-23T09:00:00Z", "link_check"),
            "2026-11-23T09:00:01Z  INFO purlis_app::chats: a chat started",
        ],
    );
    a_log(
        dir.path(),
        "2026-11-29",
        &[&line("2026-11-29T08:00:00Z", "runner_start")],
    );
    std::fs::write(
        dir.path().join("panics.log"),
        line("2026-11-29T08:00:00Z", "link_dial"),
    )
    .unwrap();

    let read: Vec<String> = step_lines(dir.path(), at("2026-11-29T12:00:00Z"))
        .into_iter()
        .map(|line| line.step)
        .collect();

    assert_eq!(read, ["link_check", "runner_start"]);
}

#[test]
fn diagnostics_say_the_versions_and_keep_only_what_a_pools_standing_may_say() {
    let mut lab = Standing::of("lab", None).unwrap();
    lab.state = State::Unreachable;
    lab.cause = Some("ssh: connect to host build.example.com".to_owned());
    lab.last_link = vec![StepTime {
        step: "/Users/me/.ssh/config".to_owned(),
        outcome: "done".to_owned(),
        ms: 1,
    }];
    let mut wrong = Standing::of("lab", None).unwrap();
    wrong.pool = "me@build.example.com".to_owned();
    let dir = tempfile::tempdir().unwrap();
    a_log(
        dir.path(),
        "2026-11-29",
        &[
            "2026-11-29T08:00:00Z  WARN purlis::step: purlis: step link_dial refused after 9 ms \
           step=\"link_dial\" outcome=\"refused\" ms=9 pool=\"lab\" cause=\"unreachable\" \
           attempt=4",
            "2026-11-29T08:00:01Z  INFO purlis::step: purlis: step link_check done after 2 ms \
           step=\"link_check\" outcome=\"done\" ms=2",
        ],
    );

    let said = Diagnostics::gather(
        Some(dir.path()),
        vec![lab, wrong],
        at("2026-11-29T12:00:00Z"),
    );
    let written = serde_json::to_string_pretty(&said).unwrap();

    let session = purlis_session_protocol::session::VERSION;
    assert_eq!(
        said.versions.session_protocol,
        format!("{}.{}", session.major, session.minor)
    );
    assert_eq!(said.versions.link_protocol, "1.0");
    assert_eq!(said.versions.purlis, env!("CARGO_PKG_VERSION"));
    assert_eq!(said.pools.len(), 1, "{written}");
    assert_eq!(said.pools[0].cause, None);
    assert!(said.pools[0].last_link.is_empty());
    assert_eq!(said.steps.len(), 2);
    assert_eq!(
        said.link_attempts
            .iter()
            .map(|line| (line.attempt, line.outcome.as_str()))
            .collect::<Vec<_>>(),
        [(Some(4), "refused")]
    );
    for leak in ["example.com", "me@", "/Users", ".ssh"] {
        assert!(!written.contains(leak), "{leak} in {written}");
    }
}

#[test]
fn with_no_log_folder_the_diagnostics_say_no_step_lines() {
    let said = Diagnostics::gather(None, Vec::new(), at("2026-11-29T12:00:00Z"));

    assert!(said.steps.is_empty() && said.link_attempts.is_empty());
}

#[test]
fn the_file_is_named_for_the_moment_it_was_written() {
    assert_eq!(
        super::file_name(at("2026-11-29T12:03:04.5Z")),
        "purlis-diagnostics-20261129T120304Z.json"
    );
}

#[test]
fn a_step_line_quoted_inside_another_targets_line_is_not_counted() {
    let quoted = "2026-11-29T12:00:00Z  INFO purlis_app::chats: a chat said \" purlis::step: purlis: \
                  step link_dial done after 1 ms\" step=\"link_dial\" outcome=\"done\" ms=1";

    assert_eq!(step_line(quoted), None);
}

#[test]
fn a_step_line_inside_its_steps_spans_is_read() {
    let spanned = "2026-11-29T12:00:00Z  INFO step{step=\"first_link\"}:step{step=\"link_dial\"}: \
                   purlis::step: purlis: step link_dial done after 4 ms step=\"link_dial\" \
                   outcome=\"done\" ms=4";

    assert_eq!(step_line(spanned).map(|line| line.ms), Some(4));
}
