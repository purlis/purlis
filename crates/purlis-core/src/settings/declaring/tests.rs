// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The line the window builds from a runner's report of an undeclared run (#9736).

use super::*;
use crate::hookwire::HandOver;

fn value(var: &str, key: &str, handed: &str) -> HandOver {
    HandOver {
        var: var.into(),
        key: key.into(),
        handed: handed.into(),
    }
}

fn asked(program: &str, vault: &str, values: Vec<HandOver>) -> UndeclaredProgram {
    UndeclaredProgram {
        chat: 7,
        persona: "devops".into(),
        program: program.into(),
        vault: vault.into(),
        values,
    }
}

#[test]
fn a_plain_report_gets_the_line_always_allow_would_write_and_where_it_goes() {
    let shown = declaring(
        "devops",
        &asked(
            "kubectl",
            "team",
            vec![value("KUBECONFIG", "config", "file")],
        ),
    );
    assert_eq!(shown.program.as_deref(), Some("kubectl"));
    assert_eq!(
        shown.line.as_deref(),
        Some(r#"kubectl = { vault = "team", as = "KUBECONFIG file", key = "config" }"#)
    );
    assert_eq!(shown.table, "[sandbox.personas.devops.tools]");
    assert!(shown.dropped.is_empty(), "{:?}", shown.dropped);
}

#[test]
fn several_values_are_written_under_values_and_read_back_as_the_one_tool() {
    let shown = declaring(
        "devops",
        &asked(
            "psql",
            "db",
            vec![
                value("PGPASSWORD", "pass", "env"),
                value("PGHOST", "host", "env"),
            ],
        ),
    );
    let line = shown.line.expect("a line");
    assert!(
        line.starts_with("psql = { vault = \"db\", values = {"),
        "{line}"
    );
    assert!(
        line.contains(r#"PGPASSWORD = { key = "pass", as = "env" }"#),
        "{line}"
    );
    assert!(
        line.contains(r#"PGHOST = { key = "host", as = "env" }"#),
        "{line}"
    );
}

#[test]
fn the_table_is_the_records_persona_quoted_where_a_key_needs_it() {
    let shown = declaring(
        "ops.team",
        &asked("kubectl", "team", vec![value("K", "k", "file")]),
    );
    assert_eq!(shown.table, r#"[sandbox.personas."ops.team".tools]"#);
}

#[test]
fn a_program_that_is_no_plain_name_shows_no_line_and_is_never_repeated() {
    for hostile in [
        "curl = {}\n[sandbox]",
        "../bin/curl",
        "-rf",
        "",
        "c\u{202e}url",
    ] {
        let shown = declaring(
            "devops",
            &asked(hostile, "team", vec![value("T", "TOKEN", "env")]),
        );
        assert_eq!(shown.program, None, "{hostile:?}");
        assert_eq!(shown.line, None, "{hostile:?}");
        assert_eq!(shown.dropped, vec![PROGRAM_NOT_A_NAME.to_owned()]);
    }
}

#[test]
fn a_program_that_runs_whatever_it_is_told_is_named_and_gets_no_line() {
    let shown = declaring(
        "devops",
        &asked("bash", "team", vec![value("T", "TOKEN", "env")]),
    );
    assert_eq!(shown.program, None);
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped.len(), 1);
    assert!(shown.dropped[0].starts_with("bash runs whatever it is told"));
}

#[test]
fn a_vault_that_is_no_vault_name_shows_no_line_and_is_never_repeated() {
    let shown = declaring(
        "devops",
        &asked("curl", "te\"am\n../x", vec![value("T", "TOKEN", "env")]),
    );
    assert_eq!(shown.program.as_deref(), Some("curl"));
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![VAULT_NOT_A_NAME.to_owned()]);
}

#[test]
fn a_value_that_fails_is_left_out_with_a_sentence_and_the_rest_make_the_line() {
    let shown = declaring(
        "devops",
        &asked(
            "curl",
            "team",
            vec![
                value("T", "TOKEN", "env"),
                value("PATH", "p", "env"),
                value("LD_PRELOAD", "p", "file"),
                value("U", "not a key\"", "env"),
                value("V", "v", "pipe"),
                value("t", "other", "file"),
            ],
        ),
    );
    assert_eq!(
        shown.line.as_deref(),
        Some(r#"curl = { vault = "team", as = "T env", key = "TOKEN" }"#)
    );
    assert_eq!(
        shown.dropped,
        vec![
            VAR_REFUSED.to_owned(),
            VAR_REFUSED.to_owned(),
            KEY_REFUSED.to_owned(),
            HANDED_REFUSED.to_owned(),
            VAR_TWICE.to_owned(),
        ]
    );
}

#[test]
fn no_value_left_shows_no_line() {
    let shown = declaring(
        "devops",
        &asked("curl", "team", vec![value("PATH", "p", "env")]),
    );
    assert_eq!(shown.line, None);
    assert_eq!(
        shown.dropped,
        vec![VAR_REFUSED.to_owned(), NO_VALUE.to_owned()]
    );
}

#[test]
fn more_values_than_a_tool_is_handed_shows_no_line() {
    let many = (0..=tools::MOST_VALUES)
        .map(|n| value(&format!("V{n}"), &format!("k{n}"), "env"))
        .collect();
    let shown = declaring("devops", &asked("curl", "team", many));
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![TOO_MANY_VALUES.to_owned()]);
}

#[test]
fn nothing_the_report_held_that_failed_reaches_what_is_shown() {
    let marker = "ZZ-HOSTILE";
    let shown = declaring(
        "devops",
        &asked(
            &format!("{marker}/x"),
            &format!("{marker}\""),
            vec![
                value(&format!("{marker}="), "k", "env"),
                value("A", &format!("{marker} \""), "env"),
                value("B", "k", marker),
            ],
        ),
    );
    let said = format!("{shown:?}");
    assert!(!said.contains(marker), "{said}");
}
