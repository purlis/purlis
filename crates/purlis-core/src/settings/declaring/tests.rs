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

/// [`declaring`] where the persona may use every vault.
fn any_vault(persona: &str, asked: &UndeclaredProgram) -> Declaring {
    declaring(persona, asked, &|_| true)
}

#[test]
fn a_plain_report_gets_the_line_always_allow_would_write_and_where_it_goes() {
    let shown = any_vault(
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
    let shown = any_vault(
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
    let shown = any_vault(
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
        let shown = any_vault(
            "devops",
            &asked(hostile, "team", vec![value("T", "TOKEN", "env")]),
        );
        assert_eq!(shown.program, None, "{hostile:?}");
        assert_eq!(shown.line, None, "{hostile:?}");
        assert_eq!(shown.dropped, vec![PROGRAM_NOT_A_NAME.to_owned()]);
    }
}

/// A program that runs other programs as it is told is offered no line, as ADR 0112 offers it no
/// Run grant, and its name is not repeated (#9736).
#[test]
fn a_program_that_runs_others_gets_no_line_and_is_not_named() {
    for program in ["bash", "npx", "git", "make", "python3"] {
        let shown = any_vault(
            "devops",
            &asked(program, "team", vec![value("T", "TOKEN", "env")]),
        );
        assert_eq!(shown.program, None, "{program}");
        assert_eq!(shown.line, None, "{program}");
        assert_eq!(shown.dropped, vec![RUNS_OTHERS.to_owned()], "{program}");
    }
}

/// A vault the persona may not use here gets no line, and the judgement is asked only of a vault
/// whose name passed.
#[test]
fn a_vault_the_persona_may_not_use_gets_no_line() {
    let asked_of = std::cell::RefCell::new(Vec::new());
    let usable = |vault: &str| {
        asked_of.borrow_mut().push(vault.to_owned());
        vault == "team"
    };
    let shown = declaring(
        "devops",
        &asked("curl", "prod-root", vec![value("T", "TOKEN", "env")]),
        &usable,
    );
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![VAULT_NOT_USABLE.to_owned()]);

    let shown = declaring(
        "devops",
        &asked("curl", "bad name", vec![value("T", "TOKEN", "env")]),
        &usable,
    );
    assert_eq!(shown.dropped, vec![VAULT_NOT_A_NAME.to_owned()]);
    assert_eq!(*asked_of.borrow(), ["prod-root"]);
}

/// A vault name longer than a tool's name may be is no vault name here: the Notice stays short.
#[test]
fn a_vault_name_past_the_longest_a_name_may_be_gets_no_line() {
    let long = "v".repeat(tools::MOST_NAME + 1);
    let shown = any_vault(
        "devops",
        &asked("curl", &long, vec![value("T", "k", "env")]),
    );
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![VAULT_NOT_A_NAME.to_owned()]);
}

#[test]
fn a_vault_that_is_no_vault_name_shows_no_line_and_is_never_repeated() {
    let shown = any_vault(
        "devops",
        &asked("curl", "te\"am\n../x", vec![value("T", "TOKEN", "env")]),
    );
    assert_eq!(shown.program.as_deref(), Some("curl"));
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![VAULT_NOT_A_NAME.to_owned()]);
}

#[test]
fn a_value_that_fails_is_left_out_with_a_sentence_and_the_rest_make_the_line() {
    let shown = any_vault(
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
    let shown = any_vault(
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
    let shown = any_vault("devops", &asked("curl", "team", many));
    assert_eq!(shown.line, None);
    assert_eq!(shown.dropped, vec![TOO_MANY_VALUES.to_owned()]);
}

#[test]
fn nothing_the_report_held_that_failed_reaches_what_is_shown() {
    let marker = "ZZ-HOSTILE";
    let shown = any_vault(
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

/// **The line the Notice shows, once in the project's file under its table, declares the
/// program** (#10010), read as a runner reads a persona's tools before it refuses a run: so the
/// window can drop the Notice by the same reading. Under another persona it declares nothing.
#[test]
fn the_line_shown_declares_the_program_once_it_is_in_the_project_file_under_its_table() {
    let project = tempfile::tempdir().unwrap();
    let manifest = project.path().join("charter.toml");
    std::fs::write(&manifest, "[sandbox]\nmode = \"on\"\n").unwrap();
    let shown = any_vault(
        "devops",
        &asked("psql", "db", vec![value("PGPASSWORD", "pass", "env")]),
    );
    assert!(!declared(project.path(), "devops", "psql"), "not yet");

    std::fs::write(
        &manifest,
        format!(
            "[sandbox]\nmode = \"on\"\n\n{}\n{}\n",
            shown.table,
            shown.line.expect("a line")
        ),
    )
    .unwrap();

    assert!(declared(project.path(), "devops", "psql"));
    assert!(
        declared(project.path(), "devops", "/usr/local/bin/psql"),
        "by its file name"
    );
    assert!(
        !declared(project.path(), "ops", "psql"),
        "another persona's"
    );
    assert!(
        !declared(project.path(), "devops", "pg_dump"),
        "another program"
    );
}

/// **What only looks like the line declares nothing** (#10010): commented out, under a table of
/// a persona whose name starts the same, for a program whose name starts the same, or in a file
/// that never turned the sandbox on. The Notice stays for each.
#[test]
fn a_line_that_only_looks_like_the_declaration_declares_nothing() {
    let project = tempfile::tempdir().unwrap();
    let manifest = project.path().join("charter.toml");
    let line = r#"psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }"#;
    let look_alikes = [
        format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n# {line}\n"),
        format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops-old.tools]\n{line}\n"),
        format!(
            "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{}\n",
            line.replacen("psql", "psql2", 1)
        ),
        // No `mode`: the sandbox was never turned on, so no policy is in force (a mode other than
        // "on" is read as on).
        format!("[sandbox.personas.devops.tools]\n{line}\n"),
    ];
    for text in look_alikes {
        std::fs::write(&manifest, &text).unwrap();
        assert!(!declared(project.path(), "devops", "psql"), "{text}");
    }
    // And the line itself does, so the look-alikes above fail for what they change.
    std::fs::write(
        &manifest,
        format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{line}\n"),
    )
    .unwrap();
    assert!(declared(project.path(), "devops", "psql"));
}

/// **The line in place waits for this machine's Allow, and only that Allow arms it** (#10050):
/// read as Settings' Allow of the persona's hosts and tools is kept, for the list as it is now.
/// A list changed since waits for the Allow again, and another persona's tools never stand in.
#[test]
fn a_declared_line_waits_for_the_allow_and_is_armed_once_the_list_as_it_is_is_allowed() {
    let project = tempfile::tempdir().unwrap();
    let manifest = project.path().join("charter.toml");
    let line = r#"psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }"#;
    std::fs::write(&manifest, "[sandbox]\nmode = \"on\"\n").unwrap();
    assert_eq!(
        standing(project.path(), "devops", "psql"),
        Standing::Undeclared
    );

    let declared = format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{line}\n");
    std::fs::write(&manifest, &declared).unwrap();
    assert_eq!(
        standing(project.path(), "devops", "psql"),
        Standing::WaitsForTheAllow
    );

    let allow = |root: &Path| {
        let shown = crate::sandbox::persona::shown(root)
            .into_iter()
            .find(|one| one.persona == "devops")
            .expect("devops's list is shown for its Allow");
        crate::sandbox::local::allow_persona_hosts(root, "devops", &shown.digest).unwrap();
    };
    allow(project.path());
    assert_eq!(standing(project.path(), "devops", "psql"), Standing::Armed);
    assert_eq!(
        standing(project.path(), "ops", "psql"),
        Standing::Undeclared,
        "another persona's"
    );

    // Another tool joins the list: the Allow kept is of the old one, so it grants nothing.
    std::fs::write(
        &manifest,
        format!(
            "{declared}pg_dump = {{ vault = \"db\", as = \"PGPASSWORD env\", key = \"pass\" }}\n"
        ),
    )
    .unwrap();
    assert_eq!(
        standing(project.path(), "devops", "psql"),
        Standing::WaitsForTheAllow
    );
}

/// **A policy that forbids a persona's tools holds the line, Allow or not** (#10050): no Allow
/// would arm it, so it never reads as waiting for one.
#[test]
fn a_declared_line_a_policy_forbids_is_held_and_never_waits_for_the_allow() {
    let project = tempfile::tempdir().unwrap();
    let line = r#"psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }"#;
    std::fs::write(
        project.path().join("charter.toml"),
        format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{line}\n"),
    )
    .unwrap();
    crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::parse(
        r#"{"sandbox": {"persona-tools": false}}"#,
        Path::new("/etc/purlis/policy.json"),
    ));
    let held = standing(project.path(), "devops", "psql");
    crate::sandbox::policy::set_for_this_test(crate::sandbox::policy::Locks::none());
    assert_eq!(held, Standing::Held);
    assert_eq!(
        standing(project.path(), "devops", "psql"),
        Standing::WaitsForTheAllow,
        "the policy lifted, only the Allow is left"
    );
}

/// **Reading where the line stands takes no Allow away** (#10050): an Allow of a list that has
/// changed since is not marked changed by the read, so the list coming back finds it in force.
#[test]
fn reading_where_a_line_stands_marks_no_allow_changed() {
    let project = tempfile::tempdir().unwrap();
    let manifest = project.path().join("charter.toml");
    let line = r#"psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }"#;
    let declared = format!("[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{line}\n");
    std::fs::write(&manifest, &declared).unwrap();
    let shown = crate::sandbox::persona::shown(project.path())
        .into_iter()
        .find(|one| one.persona == "devops")
        .expect("devops's list is shown for its Allow");
    crate::sandbox::local::allow_persona_hosts(project.path(), "devops", &shown.digest).unwrap();

    // A branch whose list differs, read while it is checked out.
    std::fs::write(
        &manifest,
        format!(
            "{declared}pg_dump = {{ vault = \"db\", as = \"PGPASSWORD env\", key = \"pass\" }}\n"
        ),
    )
    .unwrap();
    assert_eq!(
        standing(project.path(), "devops", "psql"),
        Standing::WaitsForTheAllow
    );

    std::fs::write(&manifest, &declared).unwrap();
    assert_eq!(standing(project.path(), "devops", "psql"), Standing::Armed);
    assert!(
        crate::sandbox::local::allowed_persona_hosts(project.path())
            .iter()
            .all(|one| !one.changed),
        "the Allow was not marked changed"
    );
}

/// **A line the person refused stands as refused, never as waiting for the Allow** (#10177). Of two
/// lines that declare one program, one still waiting has it wait, and one allowed arms it.
#[test]
fn a_line_the_person_refused_stands_as_refused_and_never_waits_for_the_allow() {
    use crate::sandbox::persona::{Press, keep_line, shown};
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let line = |name: &str, key: &str| {
        format!(
            "{name} = {{ program = \"psql\", vault = \"db\", as = \"PGPASSWORD env\", \
             key = \"{key}\" }}\n"
        )
    };
    std::fs::write(
        root.join("charter.toml"),
        format!(
            "[sandbox]\nmode = \"on\"\n\n[sandbox.personas.devops.tools]\n{}{}",
            line("read-db", "read"),
            line("write-db", "write"),
        ),
    )
    .unwrap();
    let press = |tool: &str, press: Press| {
        let now = shown(root)
            .into_iter()
            .find(|one| one.persona == "devops")
            .expect("devops is shown");
        let digest = now
            .lines
            .iter()
            .find(|line| line.tool.name == tool)
            .expect("its line")
            .digest
            .clone();
        keep_line(root, &now, tool, &digest, press).expect("kept");
    };
    press("read-db", Press::Refuse);
    assert_eq!(
        standing(root, "devops", "psql"),
        Standing::WaitsForTheAllow,
        "the other line still waits"
    );
    press("write-db", Press::Refuse);
    assert_eq!(standing(root, "devops", "psql"), Standing::Refused);
    press("write-db", Press::Allow);
    assert_eq!(standing(root, "devops", "psql"), Standing::Armed);
}
