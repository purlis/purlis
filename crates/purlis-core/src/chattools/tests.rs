// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

/// A project with `charter.toml` and the named workspaces, each with charter's own template.
fn project(workspaces: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("charter.toml"), "").unwrap();
    for ws in workspaces {
        let found = crate::workspaces::Plane::open(dir.path())
            .workspace(ws)
            .unwrap();
        std::fs::create_dir_all(found.dir()).unwrap();
        found.scaffold_charter().unwrap();
    }
    dir
}

fn at(h: i8, m: i8) -> jiff::civil::DateTime {
    crate::wallclock::day(2026, 10, 3).unwrap().at(h, m, 0, 0)
}

fn in_ws(name: &str) -> Place {
    Place::Workspace(name.to_owned())
}

fn args(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn call_ok(root: &std::path::Path, place: &Place, tool: &str, given: serde_json::Value) -> String {
    call(root, place, tool, &args(given), at(9, 0))
        .unwrap_or_else(|why| panic!("{tool} refused: {why}"))
}

#[test]
fn a_todo_added_through_the_tools_is_listed_in_the_chat_s_workspace() {
    let p = project(&["alpha"]);
    let said = call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        json!({"text": "Ship the MCP server"}),
    );
    assert!(said.contains("alpha"), "{said}");

    let listed = call_ok(p.path(), &in_ws("alpha"), "todo_list", json!({}));
    assert!(listed.contains("Ship the MCP server"), "{listed}");
}

#[test]
fn a_todo_in_another_workspace_is_out_of_the_chat_s_reach() {
    let p = project(&["alpha", "beta"]);
    call_ok(
        p.path(),
        &in_ws("beta"),
        "todo_add",
        json!({"text": "Beta's own work"}),
    );

    let listed = call_ok(p.path(), &in_ws("alpha"), "todo_list", json!({}));
    assert!(!listed.contains("Beta's own work"), "{listed}");
}

#[test]
fn no_tool_takes_a_workspace_a_project_or_a_path_as_an_argument() {
    // The chat's scope is where it works, never what the model names (HP-7).
    for tool in &TOOLS {
        let schema = (tool.schema)();
        let properties = schema["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for key in properties.keys() {
            assert!(
                ![
                    "workspace",
                    "plane",
                    "project",
                    "root",
                    "path",
                    "dir",
                    "cwd"
                ]
                .contains(&key.as_str()),
                "{} takes {key}",
                tool.name
            );
        }
    }
}

#[test]
fn the_tools_are_the_ones_charter_names_and_each_says_what_it_does() {
    let names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        [
            "todo_list",
            "todo_add",
            "todo_done",
            "todo_reopen",
            "memory_search",
            "memory_add",
            "persona_remember",
            "persona_where",
            "session_record_list",
            "session_record_read",
            "session_record",
            "worktree_update",
            "worktree_remove",
            "workspace_vision",
            "workspace_section",
            "change_status",
            // A task's branch given to another task, added on purpose (#10674).
            "worktree_give",
            // What a chat says of a request's head, added on purpose (#10645).
            "vouch",
            "forge_milestones",
            "dispatch",
            "dispatch_list",
            "dispatch_read",
            "dispatch_wait",
            "dispatch_tell",
            "dispatch_answer",
            "dispatch_pass_on",
            "dispatch_cancel",
            "dispatch_close",
            "dispatch_report",
            "secret_ask",
            "dispatch_note",
            "dispatch_ask",
            "ask_operator",
            "queries",
            "chats",
        ]
    );
    for tool in &TOOLS {
        assert!(!tool.description.is_empty(), "{}", tool.name);
        assert_eq!((tool.schema)()["type"], "object", "{}", tool.name);
    }
}

#[test]
fn closing_a_todo_leaves_its_trace_in_the_journal() {
    let p = project(&["alpha"]);
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        json!({"text": "Write the tests"}),
    );
    let ws = crate::workspaces::Plane::open(p.path())
        .workspace("alpha")
        .unwrap();
    let slug = ws.todos().unwrap()[0].slug.clone();

    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_done",
        json!({"slug": slug}),
    );

    assert!(ws.todos().unwrap().is_empty());
    assert!(
        ws.memories()
            .unwrap()
            .iter()
            .any(|m| m.title == "Closed todo: Write the tests")
    );
    // It stays as done, and opens again as it was (ADR 0106).
    let done = ws.done_todos().unwrap();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].slug, slug);
    ws.reopen_todo(&slug).unwrap();
    assert_eq!(ws.todos().unwrap()[0].title, "Write the tests");
}

#[test]
fn a_todo_closed_twice_under_one_name_keeps_both_done() {
    let p = project(&["alpha"]);
    let ws = crate::workspaces::Plane::open(p.path())
        .workspace("alpha")
        .unwrap();
    for _ in 0..2 {
        call_ok(
            p.path(),
            &in_ws("alpha"),
            "todo_add",
            json!({"text": "Write the tests"}),
        );
        let slug = ws.todos().unwrap()[0].slug.clone();
        call_ok(
            p.path(),
            &in_ws("alpha"),
            "todo_done",
            json!({"slug": slug}),
        );
    }

    let done: Vec<String> = ws
        .done_todos()
        .unwrap()
        .into_iter()
        .map(|t| t.slug)
        .collect();
    assert_eq!(done.len(), 2, "{done:?}");
    assert!(done.iter().any(|slug| slug.ends_with("-2")), "{done:?}");
}

#[test]
fn closing_a_todo_that_is_not_there_is_refused_by_name() {
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "todo_done",
        &args(json!({"slug": "no-such-todo"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("no-such-todo"), "{refused}");
}

#[test]
fn a_slug_that_walks_out_of_the_todos_is_refused() {
    let p = project(&["alpha"]);
    std::fs::write(p.path().join("charter.toml.bak"), "x").unwrap();
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "todo_done",
        &args(json!({"slug": "../../../charter"})),
        at(9, 0),
    );
    assert!(refused.is_err(), "{refused:?}");
    assert!(p.path().join("charter.toml").exists());
}

#[test]
fn a_memory_added_through_the_tools_is_found_by_a_search() {
    let p = project(&["alpha"]);
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_add",
        json!({"text": "The sandbox denies the vaults to every chat"}),
    );

    let found = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({"query": "vaults"}),
    );
    assert!(found.contains("The sandbox denies the vaults"), "{found}");
    let missed = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({"query": "zebra"}),
    );
    assert!(!missed.contains("sandbox"), "{missed}");
}

/// A project whose workspace `alpha` holds `n` memories, `Memory 1` the oldest and `Memory n`
/// the newest, each written a minute after the one before.
fn project_with_memories(n: u32) -> tempfile::TempDir {
    let p = project(&["alpha"]);
    let dir = p.path().join("workspaces/alpha/memory");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 1..=n {
        let when = at(8, 0) + jiff::SignedDuration::from_mins(i64::from(i));
        std::fs::write(
            dir.join(format!("{}memory-{i}.md", when.strftime("%Y%m%d-%H%M%S-"))),
            format!(
                "# Memory {i}\n\n_{} · memory_\n\nBody of memory {i}.\n",
                when.strftime("%Y-%m-%d %H:%M")
            ),
        )
        .unwrap();
    }
    p
}

/// The titles of the memories an answer shows, in the order it shows them.
fn titles_in(answer: &str) -> Vec<String> {
    answer
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_search_with_no_query_shows_only_the_newest_twenty_memories_newest_first() {
    let p = project_with_memories(45);
    let answer = call_ok(p.path(), &in_ws("alpha"), "memory_search", json!({}));
    let expected: Vec<String> = (26..=45).rev().map(|i| format!("Memory {i}")).collect();
    assert_eq!(titles_in(&answer), expected, "{answer}");
}

/// The cursor an answer gives to the page after it, if it gives one.
fn cursor_in(answer: &str) -> Option<String> {
    let (_, rest) = answer.split_once("cursor \"")?;
    Some(rest.split_once('"')?.0.to_owned())
}

#[test]
fn following_the_cursor_shows_the_next_twenty_memories_and_then_the_end() {
    let p = project_with_memories(45);
    let first = call_ok(p.path(), &in_ws("alpha"), "memory_search", json!({}));
    let cursor = cursor_in(&first).unwrap_or_else(|| panic!("no cursor in {first}"));

    let second = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({ "cursor": cursor }),
    );
    let expected: Vec<String> = (6..=25).rev().map(|i| format!("Memory {i}")).collect();
    assert_eq!(titles_in(&second), expected, "{second}");
    let cursor = cursor_in(&second).unwrap_or_else(|| panic!("no cursor in {second}"));

    let last = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({ "cursor": cursor }),
    );
    let expected: Vec<String> = (1..=5).rev().map(|i| format!("Memory {i}")).collect();
    assert_eq!(titles_in(&last), expected, "{last}");
    assert_eq!(cursor_in(&last), None, "{last}");
    assert!(last.contains("oldest"), "{last}");
}

#[test]
fn a_memory_written_between_two_pages_never_moves_one_onto_the_next() {
    let p = project_with_memories(25);
    let first = call_ok(p.path(), &in_ws("alpha"), "memory_search", json!({}));
    let cursor = cursor_in(&first).unwrap_or_else(|| panic!("no cursor in {first}"));
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_add",
        json!({"text": "Written while the chat read"}),
    );

    let second = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({ "cursor": cursor }),
    );
    let expected: Vec<String> = (1..=5).rev().map(|i| format!("Memory {i}")).collect();
    assert_eq!(titles_in(&second), expected, "{second}");
}

#[test]
fn a_workspace_with_twenty_memories_or_fewer_gives_no_cursor() {
    let p = project_with_memories(20);
    let answer = call_ok(p.path(), &in_ws("alpha"), "memory_search", json!({}));
    assert_eq!(titles_in(&answer).len(), 20, "{answer}");
    assert_eq!(cursor_in(&answer), None, "{answer}");
}

#[test]
fn a_search_with_a_query_ranks_every_memory_and_gives_no_cursor() {
    let p = project_with_memories(45);
    let answer = call_ok(
        p.path(),
        &in_ws("alpha"),
        "memory_search",
        json!({ "query": "memory 3" }),
    );
    assert!(
        titles_in(&answer).contains(&"Memory 3".to_owned()),
        "{answer}"
    );
    assert_eq!(cursor_in(&answer), None, "{answer}");
}

#[test]
fn a_tool_that_needs_a_workspace_says_so_at_the_project_root() {
    let p = project(&[]);
    let refused = call(
        p.path(),
        &Place::PlaneRoot,
        "todo_list",
        &args(json!({})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("workspace"), "{refused}");
}

#[test]
fn a_workspace_that_is_not_there_is_never_created_by_a_tool() {
    let p = project(&[]);
    let refused = call(
        p.path(),
        &in_ws("ghost"),
        "todo_add",
        &args(json!({"text": "Haunt"})),
        at(9, 0),
    );
    assert!(refused.is_err());
    assert!(!p.path().join("workspaces/ghost").exists());
}

#[test]
fn a_missing_argument_is_named() {
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        &args(json!({})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("text"), "{refused}");
}

#[test]
fn a_tool_charter_does_not_have_is_refused_by_name() {
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "vault_read",
        &args(json!({})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("vault_read"), "{refused}");
}

#[test]
fn session_records_are_listed_and_read_where_the_chat_works() {
    let p = project(&["alpha"]);
    let recorded = crate::sessionrecord::record(
        p.path(),
        &crate::sessionrecord::New {
            title: "Built the server",
            body: "## Goal\n\nG.\n\n## Done\n\n- d\n\n## Decisions\n\n- x\n\n## Open\n\nNothing.\n\n## How to resume\n\nRead it.\n",
            facts: &crate::sessionrecord::Facts {
                place: in_ws("alpha"),
                at: at(8, 0),
                chat: None,
                persona: None,
                pieces: Vec::new(),
            },
        },
    )
    .unwrap();
    let file = recorded
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();

    let listed = call_ok(p.path(), &in_ws("alpha"), "session_record_list", json!({}));
    assert!(
        listed.contains("Built the server") && listed.contains(&file),
        "{listed}"
    );

    let read = call_ok(
        p.path(),
        &in_ws("alpha"),
        "session_record_read",
        json!({"file": file}),
    );
    assert!(read.contains("Read it."), "{read}");
}

#[test]
fn a_session_record_is_read_by_its_file_name_and_never_by_a_path() {
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "session_record_read",
        &args(json!({"file": "../../charter.toml"})),
        at(9, 0),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn change_status_reads_the_record_and_never_asks_the_forge() {
    let p = project(&["alpha"]);
    let said = call_ok(p.path(), &in_ws("alpha"), "change_status", json!({}));
    assert!(said.contains("No changes"), "{said}");
}

#[test]
fn ask_operator_is_answered_by_the_server_and_not_by_call() {
    // It needs the harness to ask the person, which only the server that holds the
    // connection can do.
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        ASK_OPERATOR,
        &args(json!({"question": "Merge?"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains(ASK_OPERATOR), "{refused}");
}

#[test]
fn a_session_record_is_handed_to_the_app_by_the_server_and_not_written_by_call() {
    // A brokered write (#1332): the server hands it to the app over the chat's socket.
    let p = tempfile::tempdir().unwrap();
    let before = snapshot(p.path());
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        SESSION_RECORD,
        &args(json!({"title": "t", "body": "b"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains(SESSION_RECORD), "{refused}");
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn a_vision_and_a_section_entry_are_handed_to_the_app_by_the_server_and_not_written_by_call() {
    // Brokered writes (#1384), as the session record is: workspace.md is an instruction file,
    // which the app writes for the chat and nothing in the chat writes itself.
    let p = project(&["alpha"]);
    let before = snapshot(p.path());
    for (tool, given) in [
        (WORKSPACE_VISION, json!({"text": "Ship it"})),
        (
            WORKSPACE_SECTION,
            json!({"section": "glossary", "text": "`svc` — the service"}),
        ),
    ] {
        let refused = call(p.path(), &in_ws("alpha"), tool, &args(given), at(9, 0)).unwrap_err();
        assert!(refused.contains(tool), "{refused}");
    }
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn a_workspace_md_tool_s_arguments_are_its_text_and_for_a_section_which_one() {
    use crate::brokered::{Section, Write};
    assert_eq!(
        workspace_write(WORKSPACE_VISION, &args(json!({"text": "Ship it"}))),
        Ok(Write::WorkspaceVision {
            text: "Ship it".to_owned()
        })
    );
    assert_eq!(
        workspace_write(
            WORKSPACE_SECTION,
            &args(json!({"section": "decisions", "text": "Fridays only"}))
        ),
        Ok(Write::WorkspaceSection {
            section: Section::Decisions,
            text: "Fridays only".to_owned()
        })
    );
    let other = workspace_write(
        WORKSPACE_SECTION,
        &args(json!({"section": "sessions", "text": "x"})),
    )
    .unwrap_err();
    assert!(other.contains("decisions or glossary"), "{other}");
    let missing = workspace_write(WORKSPACE_SECTION, &args(json!({"text": "x"}))).unwrap_err();
    assert!(missing.contains("`section`"), "{missing}");
    let no_text = workspace_write(WORKSPACE_VISION, &args(json!({}))).unwrap_err();
    assert!(no_text.contains("`text`"), "{no_text}");
    // The schema offers exactly the sections the write takes.
    let schema = (TOOLS
        .iter()
        .find(|tool| tool.name == WORKSPACE_SECTION)
        .unwrap()
        .schema)();
    assert_eq!(
        schema["properties"]["section"]["enum"],
        json!(["decisions", "glossary"])
    );
}

#[test]
fn a_dispatch_and_its_report_are_handed_to_the_app_by_the_server_and_never_done_by_call() {
    // #1436: only the app starts a chat, and only the app knows which chat a report goes to.
    let p = tempfile::tempdir().unwrap();
    let before = snapshot(p.path());
    for (tool, given) in [
        (
            DISPATCH,
            json!({"name": "check the queue", "brief": "look at it"}),
        ),
        (
            DISPATCH_REPORT,
            json!({"outcome": "done", "text": "looked"}),
        ),
    ] {
        let refused = call(p.path(), &in_ws("alpha"), tool, &args(given), at(9, 0)).unwrap_err();
        assert!(refused.contains(tool), "{refused}");
    }
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn a_dispatch_s_arguments_are_its_name_its_brief_and_a_persona_where_one_is_named() {
    assert_eq!(
        dispatch_args(&args(
            json!({"name": "check", "brief": "look at it", "to": " devops "})
        )),
        Ok((
            Some("devops".to_owned()),
            "check".to_owned(),
            "look at it".to_owned()
        ))
    );
    // No persona named, or a blank one, is the chat's own.
    for given in [
        json!({"name": "check", "brief": "b"}),
        json!({"name": "check", "brief": "b", "to": "  "}),
        json!({"name": "check", "brief": "b", "to": null}),
    ] {
        assert_eq!(dispatch_args(&args(given)).map(|(to, ..)| to), Ok(None));
    }
    assert!(
        dispatch_args(&args(json!({"brief": "b"}))).is_err(),
        "no name"
    );
    assert!(
        dispatch_args(&args(json!({"name": "n"}))).is_err(),
        "no brief"
    );
    assert!(dispatch_args(&args(json!({"name": "n", "brief": "b", "to": 7}))).is_err());
    // A profile is a name where one is given, and none where it is left out or blank.
    assert_eq!(
        dispatch_profile(&args(
            json!({"name": "n", "brief": "b", "profile": " codex-ops "})
        )),
        Ok(Some("codex-ops".to_owned()))
    );
    for given in [json!({"name": "n", "brief": "b"}), json!({"profile": "  "})] {
        assert_eq!(dispatch_profile(&args(given)), Ok(None));
    }
    assert!(dispatch_profile(&args(json!({"profile": ["a"]}))).is_err());
    // Where it works is a word where one is given (#1453), and none where it is left out.
    assert_eq!(
        dispatch_place(&args(
            json!({"name": "n", "brief": "b", "in": " worktree "})
        )),
        Ok(Some("worktree".to_owned()))
    );
    for given in [json!({"name": "n", "brief": "b"}), json!({"in": "  "})] {
        assert_eq!(dispatch_place(&args(given)), Ok(None));
    }
    assert!(dispatch_place(&args(json!({"in": {"folder": "/"}}))).is_err());
    // And the tool's schema offers it, and no field for a folder or a branch.
    let dispatch = TOOLS.iter().find(|tool| tool.name == DISPATCH).unwrap();
    let schema = (dispatch.schema)();
    let mut offered: Vec<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    offered.sort_unstable();
    assert_eq!(
        offered,
        [
            "brief",
            "in",
            "long",
            "name",
            "pool",
            "profile",
            "this_machine",
            "to",
            "wait",
            "wait_seconds"
        ]
    );
}

#[test]
fn a_dispatch_waits_only_when_told_to_and_for_the_default_unless_told_how_long() {
    // #1441: carry on is the default.
    assert_eq!(
        dispatch_waits(&args(json!({"name": "n", "brief": "b"}))),
        Ok(None)
    );
    assert_eq!(
        dispatch_waits(&args(json!({"wait": false, "wait_seconds": 30}))),
        Ok(None)
    );
    assert_eq!(dispatch_waits(&args(json!({"wait": true}))), Ok(Some(100)));
    assert_eq!(
        dispatch_waits(&args(json!({"wait": true, "wait_seconds": 30}))),
        Ok(Some(30))
    );
    assert!(dispatch_waits(&args(json!({"wait": "yes"}))).is_err());
    assert!(dispatch_waits(&args(json!({"wait": true, "wait_seconds": -1}))).is_err());
}

#[test]
fn a_dispatch_is_long_running_only_when_told_to() {
    // #3905: one job with one answer is the default.
    assert_eq!(
        dispatch_long(&args(json!({"name": "n", "brief": "b"}))),
        Ok(false)
    );
    assert_eq!(dispatch_long(&args(json!({"long": false}))), Ok(false));
    assert_eq!(dispatch_long(&args(json!({"long": true}))), Ok(true));
    assert!(dispatch_long(&args(json!({"long": "yes"}))).is_err());
}

#[test]
fn the_list_of_dispatched_tasks_is_the_apps_to_answer() {
    let p = tempfile::tempdir().unwrap();
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        DISPATCH_LIST,
        &args(json!({})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains(DISPATCH_LIST), "{refused}");
}

#[test]
fn a_dispatch_report_s_arguments_are_its_outcome_its_text_and_what_changed() {
    assert_eq!(
        dispatch_report_args(&args(
            json!({"outcome": "blocked", "text": "stuck", "changed": "svc: 2 files"})
        )),
        Ok((
            "blocked".to_owned(),
            "stuck".to_owned(),
            Some("svc: 2 files".to_owned())
        ))
    );
    assert_eq!(
        dispatch_report_args(&args(json!({"outcome": "done", "text": "t"}))).map(|r| r.2),
        Ok(None)
    );
    assert!(
        dispatch_report_args(&args(json!({"text": "t"}))).is_err(),
        "no outcome"
    );
}

#[test]
fn a_session_record_s_arguments_are_its_title_body_and_pieces() {
    assert_eq!(
        record_args(&args(json!({"title": "T", "body": "B", "pieces": ["r/p"]}))),
        Ok(("T".to_owned(), "B".to_owned(), vec!["r/p".to_owned()]))
    );
    assert_eq!(
        record_args(&args(json!({"title": "T", "body": "B"}))),
        Ok(("T".to_owned(), "B".to_owned(), Vec::new()))
    );
    assert!(record_args(&args(json!({"title": "T"}))).is_err_and(|e| e.contains("body")));
    assert!(record_args(&args(json!({"title": "T", "body": "B", "pieces": [1]}))).is_err());
}

#[test]
fn a_question_for_the_operator_needs_words() {
    assert!(question(&args(json!({"question": "  "}))).is_err());
    assert_eq!(
        question(&args(json!({"question": " Merge it? "}))).unwrap(),
        "Merge it?"
    );
}

// --- V74: every store and entry inside `workspaces/<ws>/`, with no link on the way ----------- //

/// Every file under `dir`, as `(path, bytes)`, so a test can say nothing was written.
fn snapshot(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_dir() {
            out.extend(snapshot(&path));
        } else if kind.is_file() {
            out.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

/// What each tool touches, and a call that would write or read there.
fn calls_on(store: &str) -> Vec<(&'static str, serde_json::Value)> {
    match store {
        "todos" => vec![
            ("todo_list", json!({})),
            ("todo_add", json!({"text": "Planted through a link"})),
            ("todo_done", json!({"slug": "their-todo"})),
        ],
        "memory" => vec![
            ("memory_search", json!({})),
            ("memory_add", json!({"text": "Planted through a link"})),
            ("todo_done", json!({"slug": "mine"})),
        ],
        "sessions" => vec![
            ("session_record_list", json!({})),
            (
                "session_record_read",
                json!({"file": "20261003-080000-theirs.md"}),
            ),
        ],
        "changes" => vec![("change_status", json!({}))],
        other => panic!("no store {other}"),
    }
}

/// A project where `beta` and a persona each hold `store`, with a file in it.
fn project_with_targets(store: &str) -> tempfile::TempDir {
    let p = project(&["alpha", "beta"]);
    for target in ["workspaces/beta", "personas/devops"] {
        let dir = p.path().join(target).join(store);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("their-todo.md"),
            "# Theirs\n\n_2026-10-01 09:00 · todo_\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("20261003-080000-theirs.md"),
            "---\ntitle: theirs\n---\n",
        )
        .unwrap();
        std::fs::write(dir.join("theirs.json"), "{}").unwrap();
    }
    // alpha's own todo, so `todo_done` has something real to close when the memory is linked.
    if store == "memory" {
        let ws = crate::workspaces::Plane::open(p.path())
            .workspace("alpha")
            .unwrap();
        std::fs::create_dir_all(ws.dir().join("todos")).unwrap();
        ws.add_todo("Mine", at(8, 0)).unwrap();
        let slug = ws.todos().unwrap()[0].slug.clone();
        std::fs::rename(
            ws.dir().join("todos").join(format!("{slug}.md")),
            ws.dir().join("todos/mine.md"),
        )
        .unwrap();
    }
    p
}

#[cfg(unix)]
fn refused_with_nothing_written(p: &tempfile::TempDir, store: &str) {
    let before = snapshot(p.path());
    for (tool, given) in calls_on(store) {
        let answered = call(p.path(), &in_ws("alpha"), tool, &args(given), at(9, 0));
        assert!(
            answered.is_err(),
            "{tool} on a linked {store} answered {answered:?}"
        );
    }
    assert_eq!(
        snapshot(p.path()),
        before,
        "something was written for {store}"
    );
}

#[cfg(unix)]
#[test]
fn a_store_that_is_a_link_to_another_workspace_or_a_persona_is_refused() {
    for store in ["todos", "memory", "sessions", "changes"] {
        for target in ["../beta", "../../personas/devops"] {
            let p = project_with_targets(store);
            std::os::unix::fs::symlink(
                format!("{target}/{store}"),
                p.path().join("workspaces/alpha").join(store),
            )
            .unwrap();
            refused_with_nothing_written(&p, store);
        }
    }
}

#[cfg(unix)]
#[test]
fn a_store_holding_a_link_to_a_file_outside_is_refused() {
    for store in ["todos", "memory", "sessions", "changes"] {
        let p = project_with_targets(store);
        let mine = p.path().join("workspaces/alpha").join(store);
        std::fs::create_dir_all(&mine).unwrap();
        for name in ["their-todo.md", "20261003-080000-theirs.md", "theirs.json"] {
            std::os::unix::fs::symlink(
                p.path().join("workspaces/beta").join(store).join(name),
                mine.join(name),
            )
            .unwrap();
        }
        refused_with_nothing_written(&p, store);
    }
}

#[cfg(unix)]
#[test]
fn a_store_holding_a_hard_link_to_a_file_outside_is_refused() {
    let p = project_with_targets("memory");
    let mine = p.path().join("workspaces/alpha/memory");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::hard_link(
        p.path().join("personas/devops/memory/their-todo.md"),
        mine.join("MEMORY.md"),
    )
    .unwrap();
    refused_with_nothing_written(&p, "memory");
}

#[test]
fn a_write_tool_rereads_whether_the_project_is_writable() {
    // FR-24: the server lives as long as the chat, and the project can move under it.
    let p = project(&["alpha"]);
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        json!({"text": "Before"}),
    );
    std::fs::write(p.path().join("charter.toml"), "schema = 999\n").unwrap();
    let before = snapshot(p.path());

    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "memory_add",
        &args(json!({"text": "After"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("999"), "{refused}");
    assert_eq!(snapshot(p.path()), before);
    // A read still answers.
    call_ok(p.path(), &in_ws("alpha"), "todo_list", json!({}));
}

#[test]
fn the_operator_reads_who_asks_and_that_no_secret_goes_there() {
    assert_eq!(asked("Merge it?"), "This chat asks: Merge it?");
}

#[test]
fn a_retried_question_is_bound_to_the_one_that_was_asked() {
    assert_eq!(question_state("Merge it?"), question_state("Merge it?"));
    assert_ne!(question_state("Merge it?"), question_state("Delete it?"));
    assert!(question_state("Merge it?").starts_with("ask_operator:"));
}

/// V74 under a race: a thread swaps the chat's real memory directory with a link to a
/// persona's memory, atomically and as fast as it can, while the tool writes. Measured before
/// the stores were held by descriptor: 34 of 1,500 writes landed in the persona.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_store_swapped_for_a_link_while_the_tool_runs_never_carries_a_write_outside() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const CALLS: usize = 2_000;
    let p = project(&["alpha", "beta"]);
    let persona = p.path().join("personas/devops/memory");
    std::fs::create_dir_all(&persona).unwrap();
    std::fs::write(persona.join("MEMORY.md"), "# Persona memory\n").unwrap();
    let alpha = p.path().join("workspaces/alpha");
    std::fs::create_dir_all(alpha.join("memory")).unwrap();
    std::os::unix::fs::symlink("../../personas/devops/memory", alpha.join("swap")).unwrap();
    let outside = || {
        (
            snapshot(&p.path().join("personas")),
            snapshot(&p.path().join("workspaces/beta")),
        )
    };
    let before = outside();

    let stop = Arc::new(AtomicBool::new(false));
    let swaps = Arc::new(AtomicUsize::new(0));
    let racer = {
        let (stop, swaps) = (stop.clone(), swaps.clone());
        let (from, to) = (alpha.join("memory"), alpha.join("swap"));
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if rustix::fs::renameat_with(
                    rustix::fs::CWD,
                    &from,
                    rustix::fs::CWD,
                    &to,
                    rustix::fs::RenameFlags::EXCHANGE,
                )
                .is_ok()
                {
                    swaps.fetch_add(1, Ordering::Relaxed);
                }
            }
        })
    };
    let mut written = 0;
    for i in 0..CALLS {
        let said = call(
            p.path(),
            &in_ws("alpha"),
            "memory_add",
            &args(json!({"text": format!("Raced note {i}")})),
            at(9, 0),
        );
        if said.is_ok() {
            written += 1;
        }
    }
    stop.store(true, Ordering::Relaxed);
    racer.join().unwrap();

    assert!(swaps.load(Ordering::Relaxed) > 0, "the racer never swapped");
    let after = outside();
    let landed: Vec<_> = after
        .0
        .iter()
        .chain(&after.1)
        .filter(|entry| !before.0.contains(entry) && !before.1.contains(entry))
        .map(|(path, _)| path.clone())
        .collect();
    assert!(
        landed.is_empty() && after == before,
        "{} files written or changed outside the workspace, the first: {:?}",
        landed.len(),
        landed.first()
    );
    // Every write the tool answered for is inside alpha, under whichever name its memory
    // directory has now.
    let inside = snapshot(&alpha)
        .iter()
        .filter(|(path, _)| path.to_string_lossy().contains("raced-note"))
        .count();
    assert_eq!(inside, written, "{written} answered, {inside} inside alpha");
}

/// `tool` called on another thread, answered within `seconds` or `None`.
#[cfg(unix)]
fn within(
    seconds: u64,
    root: &std::path::Path,
    tool: &'static str,
    given: serde_json::Value,
) -> Option<Result<String, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(call(&root, &in_ws("alpha"), tool, &args(given), at(9, 0)));
    });
    rx.recv_timeout(std::time::Duration::from_secs(seconds))
        .ok()
}

#[cfg(unix)]
#[test]
fn a_fifo_in_a_store_is_refused_at_once_and_the_store_is_let_go() {
    for (store, tool, given) in [
        ("memory", "memory_add", json!({"text": "Never written"})),
        ("memory", "memory_search", json!({})),
        ("todos", "todo_add", json!({"text": "Never written"})),
    ] {
        let p = project(&["alpha"]);
        let dir = p.path().join("workspaces/alpha").join(store);
        std::fs::create_dir_all(&dir).unwrap();
        let made = crate::forklock::status(
            std::process::Command::new("mkfifo").arg(dir.join("MEMORY.md")),
        )
        .expect("mkfifo runs");
        assert!(made.success());

        let answered = within(5, p.path(), tool, given).expect("answered, not hung");
        let why = answered.expect_err("refused");
        assert!(
            why.contains(store) && !why.contains(&p.path().display().to_string()),
            "{why}"
        );
        // The store's lock is let go: a `charter` command can take it.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _held = crate::rewrite::Lock::on(&dir);
            let _ = tx.send(());
        });
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("the store's lock was let go");
    }
}

#[test]
fn dispatch_read_names_the_task_by_its_chat_number_and_nothing_else() {
    // #2084: the same one argument `purlis dispatch read <chat>` takes.
    let args = |value: Value| value.as_object().cloned().unwrap_or_default();
    assert_eq!(dispatch_read_args(&args(json!({"chat": 9}))), Ok(9));
    for bad in [
        json!({}),
        json!({"chat": "9"}),
        json!({"chat": -1}),
        json!({"chat": 5_000_000_000_u64}),
    ] {
        let said = dispatch_read_args(&args(bad.clone())).expect_err("refused");
        assert!(said.contains("dispatch_list"), "{bad}: {said}");
    }
    let tool = TOOLS
        .iter()
        .find(|tool| tool.name == DISPATCH_READ)
        .expect("a tool");
    assert!(tool.read_only);
    assert_eq!((tool.schema)()["required"], json!(["chat"]));
}

/// #3786, ruled 2026-10-29: every `purlis dispatch` subcommand has a chat tool, so a chat has
/// nothing to pipe and nothing for a rider to meet; and each runs without its harness asking,
/// the one that only waits among the reads and the rest among the dispatch tools.
#[test]
fn every_dispatch_subcommand_has_a_tool_a_claude_code_chat_runs_without_asking() {
    for (tool, reads) in [
        (DISPATCH_LIST, true),
        (DISPATCH_READ, true),
        (DISPATCH_WAIT, true),
        (DISPATCH_TELL, false),
        (DISPATCH_ANSWER, false),
        (DISPATCH_PASS_ON, false),
        (DISPATCH_CANCEL, false),
        (DISPATCH_CLOSE, false),
        (DISPATCH_REPORT, false),
        (DISPATCH_NOTE, false),
        (DISPATCH_ASK, false),
    ] {
        let spec = TOOLS
            .iter()
            .find(|spec| spec.name == tool)
            .unwrap_or_else(|| panic!("{tool} is a tool"));
        assert_eq!(spec.read_only, reads, "{tool}");
        if reads {
            assert!(PRE_ALLOWED.contains(&tool), "{tool}");
        } else {
            assert!(DISPATCH_TOOLS.contains(&tool), "{tool}");
        }
        // Handed to the app, never run here.
        let said = call(
            std::path::Path::new("/nowhere"),
            &crate::active::Place::PlaneRoot,
            tool,
            &serde_json::Map::new(),
            crate::wallclock::day(2026, 10, 29)
                .map(|day| day.at(12, 0, 0, 0))
                .expect("a time"),
        )
        .expect_err("not run here");
        assert!(said.contains("purlis's MCP server"), "{tool}: {said}");
    }
}

#[test]
fn a_dispatch_tool_names_its_task_by_number_and_its_text_whole() {
    let args = |value: Value| value.as_object().cloned().unwrap_or_default();
    assert_eq!(
        dispatch_task(&args(json!({"chat": 12})), DISPATCH_CANCEL),
        Ok(12)
    );
    assert_eq!(
        dispatch_waiting_task(&args(json!({"waiting": 3}))),
        Ok(Some(3))
    );
    assert_eq!(dispatch_waiting_task(&args(json!({"chat": 12}))), Ok(None));
    assert!(dispatch_waiting_task(&args(json!({"waiting": "3"}))).is_err());
    // Both at once is refused, as the CLI refuses `--waiting` beside a chat number.
    assert!(
        dispatch_waiting_task(&args(json!({"waiting": 3, "chat": 12})))
            .expect_err("refused")
            .contains("not both")
    );
    let said = dispatch_task(&args(json!({"chat": "12"})), DISPATCH_CLOSE).expect_err("refused");
    assert_eq!(
        said,
        "dispatch_close needs `chat`: the task's chat, by its number in dispatch_list"
    );
    assert_eq!(
        dispatch_text(
            &args(json!({"text": "and the logs"})),
            "text",
            DISPATCH_TELL
        ),
        Ok("and the logs".to_owned())
    );
    assert_eq!(
        dispatch_flag(&args(json!({})), "all", DISPATCH_TELL),
        Ok(false)
    );
    assert_eq!(
        dispatch_flag(&args(json!({"all": true})), "all", DISPATCH_TELL),
        Ok(true)
    );
    assert!(dispatch_flag(&args(json!({"all": "yes"})), "all", DISPATCH_TELL).is_err());
    assert_eq!(dispatch_ack(&args(json!({"ack": 7}))), Ok(Some(7)));
    assert_eq!(dispatch_ack(&args(json!({}))), Ok(None));
    assert!(dispatch_ack(&args(json!({"ack": -1}))).is_err());
    let said = dispatch_text(&args(json!({})), "question", DISPATCH_ASK).expect_err("refused");
    assert_eq!(said, "dispatch_ask needs `question`, as text");
    assert_eq!(dispatch_wait_seconds(&args(json!({}))), Ok(None));
    assert_eq!(
        dispatch_wait_seconds(&args(json!({"wait_seconds": 60}))),
        Ok(Some(60))
    );
    assert!(dispatch_wait_seconds(&args(json!({"wait_seconds": "60"}))).is_err());
    for (tool, required) in [
        (DISPATCH_WAIT, json!(["chat"])),
        // `chat`, or `all` for every task still working (#3904).
        (DISPATCH_TELL, json!(["text"])),
        (DISPATCH_ANSWER, json!(["chat", "text"])),
        // It takes no question: the wording cannot change on its way (#4554).
        (DISPATCH_PASS_ON, json!(["chat"])),
        // `chat`, or `waiting` for a task with no chat yet (#9940).
        (DISPATCH_CANCEL, serde_json::Value::Null),
        (DISPATCH_CLOSE, json!(["chat"])),
        // `text`, or `ack` alone (#3904).
        (DISPATCH_NOTE, serde_json::Value::Null),
        (DISPATCH_ASK, json!(["question"])),
    ] {
        let spec = TOOLS.iter().find(|spec| spec.name == tool).expect("a tool");
        assert_eq!((spec.schema)()["required"], required, "{tool}");
    }
}

#[test]
fn dispatch_note_s_waiting_and_until_are_both_given_or_neither() {
    assert_eq!(
        dispatch_waiting(&args(json!({"waiting": "ci run 12345", "until": "45m"}))),
        Ok(Some(crate::silence::Waiting {
            on: "ci run 12345".to_owned(),
            for_secs: 45 * 60,
        }))
    );
    assert_eq!(dispatch_waiting(&args(json!({}))), Ok(None));
    assert_eq!(
        dispatch_waiting(&args(json!({"waiting": null, "until": null}))),
        Ok(None)
    );
    for one in [
        json!({"waiting": "ci run 12345"}),
        json!({"until": "45m"}),
        json!({"waiting": "ci run 12345", "until": null}),
    ] {
        let said = dispatch_waiting(&args(one.clone())).expect_err("one alone");
        assert!(said.contains("go together"), "{one}: {said}");
    }
    assert!(dispatch_waiting(&args(json!({"waiting": 5, "until": "45m"}))).is_err());
    assert!(dispatch_waiting(&args(json!({"waiting": "ci", "until": "3h"}))).is_err());
}

#[test]
fn the_tools_that_write_only_the_chat_s_own_scope_are_named_and_never_among_the_reads() {
    // #3829, ruled 2026-10-29: own-scope work runs without the harness asking, and
    // `ask_operator` is the person's question, asked once by the app. Kept apart from
    // PRE_ALLOWED, which a grade's chat is served alone (SK-16).
    assert_eq!(
        OWN_SCOPE_TOOLS,
        [
            "todo_add",
            "todo_done",
            "todo_reopen",
            "memory_add",
            "persona_remember",
            "workspace_section",
            "workspace_vision",
            "ask_operator",
            "worktree_update",
            "worktree_remove",
            "secret_ask",
        ]
    );
    for name in OWN_SCOPE_TOOLS {
        assert!(
            TOOLS.iter().any(|tool| tool.name == name),
            "{name} is not a tool"
        );
        assert!(!PRE_ALLOWED.contains(&name), "{name}");
    }
}

#[test]
fn every_tool_pre_allowed_in_claude_code_is_one_that_only_reads() {
    // V79: the pre-allowed tools are the five reads, and `persona_where` beside them
    // (V98a, #1450) and `dispatch_list` (#1463): each a tool the server offers and marks
    // read-only, and never `ask_operator`, which is marked read-only and still asks.
    assert_eq!(
        PRE_ALLOWED,
        [
            "todo_list",
            "memory_search",
            "session_record_list",
            "session_record_read",
            "change_status",
            "persona_where",
            "dispatch_list",
            "dispatch_read",
            // A wait on one of the chat's own tasks (#3786).
            "dispatch_wait",
            // The theme specimen's pictures (#2330, ADR 0064 amended 2026-10-17).
            "theme_preview",
            // The chat's own skills, read or loaded (SK-13, ADR 0063 amended 2026-10-20).
            "skill_list",
            "skill_runs",
            "skill_find",
            "skill_load",
            // The catalogue's listing, the binary's own (ADR 0122 §7, #5969).
            "queries",
            // The read-only artifact verbs' twins (#5978's review of spec #5948).
            "artifact_list",
            "artifact_check",
            "artifact_approve_status",
        ]
    );
    for name in PRE_ALLOWED {
        let tool = TOOLS
            .iter()
            .chain(crate::themepreview::TOOLS.iter())
            .chain(crate::skilltools::TOOLS.iter())
            .chain(crate::artifact::tools::TOOLS.iter())
            .find(|tool| tool.name == name)
            .unwrap_or_else(|| panic!("{name} is not a tool"));
        assert!(tool.read_only, "{name} writes");
        assert_ne!(name, ASK_OPERATOR);
    }
}

#[test]
fn an_acp_session_is_handed_the_server_with_the_chat_s_place_and_its_connection_to_the_app() {
    // ADR 0080 §1, and #1996: a stdio server, purlis's own binary, `mcp`, the scope variables,
    // and the chat's hook socket, number, token and harness, the very values its environment
    // holds, so the server reaches the app as the chat's hooks do. Nothing else of the chat's.
    let env = vec![
        ("PURLIS_ROOT".into(), "/p".into()),
        (crate::active::WORKSPACE_ENV.into(), "ws".into()),
        (crate::hookwire::TOKEN_ENV.into(), "the-chat-s-own".into()),
        (crate::hookwire::SOCKET_ENV.into(), "/p/hooks.sock".into()),
        (crate::hookwire::CHAT_ENV.into(), "7".into()),
        (crate::hookwire::HARNESS_ENV.into(), "opencode".into()),
        ("PATH".into(), "/bin".into()),
    ];
    let server =
        serde_json::to_value(acp_server(std::path::Path::new("/bin/charter"), &env)).expect("JSON");
    assert_eq!(
        server,
        json!({
            "name": "purlis",
            "command": "/bin/charter",
            "args": ["mcp"],
            "env": [
                {"name": "PURLIS_ROOT", "value": "/p"},
                {"name": crate::active::WORKSPACE_ENV, "value": "ws"},
                {"name": crate::hookwire::SOCKET_ENV, "value": "/p/hooks.sock"},
                {"name": crate::hookwire::CHAT_ENV, "value": "7"},
                {"name": crate::hookwire::TOKEN_ENV, "value": "the-chat-s-own"},
                {"name": crate::hookwire::HARNESS_ENV, "value": "opencode"},
            ],
        })
    );
}

#[test]
fn an_acp_chat_with_no_connection_to_the_app_hands_its_server_none() {
    // A chat the app has no socket for carries no token, and its server is handed none.
    let env = vec![("PURLIS_ROOT".into(), "/p".into())];
    let server =
        serde_json::to_value(acp_server(std::path::Path::new("/bin/charter"), &env)).expect("JSON");
    assert_eq!(
        server["env"],
        json!([{"name": "PURLIS_ROOT", "value": "/p"}])
    );
}

#[test]
fn an_acp_session_s_server_is_handed_each_scope_variable_once_with_the_chat_s_value() {
    // A chat's environment is the app's kept one, then the chat's own: `CHARTER_ROOT` the app
    // inherited comes first and the chat's after it. The agent is handed one value per name,
    // the one the chat starts with, whatever order an agent would read a repeated name in.
    let env = vec![
        ("PURLIS_ROOT".into(), "/the-app-s".into()),
        (crate::active::SESSION_ID_ENV.into(), "1".into()),
        ("PURLIS_CHAT_TOKEN".into(), "the-app-s-own".into()),
        ("PURLIS_ROOT".into(), "/the-chat-s".into()),
        (crate::active::SESSION_ID_ENV.into(), "7".into()),
        ("PURLIS_CHAT_TOKEN".into(), "the-chat-s-own".into()),
    ];
    let server =
        serde_json::to_value(acp_server(std::path::Path::new("/bin/charter"), &env)).expect("JSON");
    assert_eq!(
        server["env"],
        json!([
            {"name": "PURLIS_ROOT", "value": "/the-chat-s"},
            {"name": crate::active::SESSION_ID_ENV, "value": "7"},
            {"name": crate::hookwire::TOKEN_ENV, "value": "the-chat-s-own"},
        ])
    );
}

#[test]
fn an_update_is_handed_to_the_app_by_the_server_and_never_run_by_call() {
    // #3831: the app runs it, after judging it, outside the chat's sandbox.
    let p = tempfile::tempdir().unwrap();
    let before = snapshot(p.path());
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        WORKTREE_UPDATE,
        &serde_json::Map::new(),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("purlis's MCP server"), "{refused}");
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn an_update_s_arguments_are_its_step_and_at_a_start_a_base() {
    use crate::hookwire::UpdateStep;
    assert_eq!(
        worktree_update_args(&args(json!({}))),
        Ok(UpdateStep::Start { base: None })
    );
    assert_eq!(
        worktree_update_args(&args(json!({"step": "start", "base": "main"}))),
        Ok(UpdateStep::Start {
            base: Some("main".to_owned())
        })
    );
    assert_eq!(
        worktree_update_args(&args(json!({"step": "continue"}))),
        Ok(UpdateStep::Continue)
    );
    assert_eq!(
        worktree_update_args(&args(json!({"step": "abort"}))),
        Ok(UpdateStep::Abort)
    );
    assert_eq!(
        worktree_update_args(&args(json!({"step": "merge", "base": "main"}))),
        Ok(UpdateStep::Merge {
            base: Some("main".to_owned()),
            take_base_baselines: false,
        })
    );
    assert_eq!(
        worktree_update_args(&args(json!({"step": "merge", "take_base_baselines": true}))),
        Ok(UpdateStep::Merge {
            base: None,
            take_base_baselines: true,
        })
    );
    // Only a merge takes it: a rebase never hears of it and quietly does something else.
    assert!(worktree_update_args(&args(json!({"take_base_baselines": true}))).is_err());
    assert!(
        worktree_update_args(&args(
            json!({"step": "continue", "take_base_baselines": true})
        ))
        .is_err()
    );
    assert!(
        worktree_update_args(&args(json!({"step": "merge", "take_base_baselines": 1}))).is_err()
    );
    assert!(worktree_update_args(&args(json!({"step": "abort", "base": "main"}))).is_err());
    assert!(worktree_update_args(&args(json!({"step": "reset"}))).is_err());
    assert!(worktree_update_args(&args(json!({"base": 3}))).is_err());
}

/// #8356: the tool runs where the chat started, so a chat that moved into a folder it cut from
/// its workspace names that folder by repo and piece, both or neither.
#[test]
fn an_update_names_its_branch_folder_by_repo_and_piece_both_or_neither() {
    assert_eq!(worktree_update_folder(&args(json!({}))), Ok(None));
    assert_eq!(
        worktree_update_folder(&args(
            json!({"step": "merge", "repo": "purlis", "piece": " p1 "})
        )),
        Ok(Some(("purlis".to_owned(), "p1".to_owned())))
    );
    for half in [
        json!({"repo": "purlis"}),
        json!({"piece": "p1"}),
        json!({"repo": "purlis", "piece": ""}),
        json!({"repo": 3, "piece": "p1"}),
    ] {
        assert!(
            worktree_update_folder(&args(half.clone())).is_err(),
            "{half}"
        );
    }
    // The tool's schema offers both, so a harness that checks its arguments sends them.
    let tool = TOOLS
        .iter()
        .find(|tool| tool.name == WORKTREE_UPDATE)
        .expect("the tool");
    let schema = (tool.schema)();
    assert!(schema["properties"]["repo"].is_object(), "{schema}");
    assert!(schema["properties"]["piece"].is_object(), "{schema}");
}

#[test]
fn a_removal_is_handed_to_the_app_by_the_server_and_never_run_by_call() {
    // #3879: the app removes the folder, only where nothing would be lost.
    let p = tempfile::tempdir().unwrap();
    let before = snapshot(p.path());
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        WORKTREE_REMOVE,
        &args(json!({"repo": "widget", "piece": "p1"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("purlis's MCP server"), "{refused}");
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn a_give_names_a_folder_and_a_chat_and_never_the_branch_or_the_giver() {
    let give = |given: Value| worktree_give_args(&args(given), 7);
    let asked = crate::hookwire::GiveAsk {
        chat: 7,
        folder: "widget/p1".to_owned(),
        to: "9".to_owned(),
    };
    let whole = json!({"repo": "widget", "piece": "p1", "to": "9"});
    assert_eq!(give(whole), Ok(asked.clone()));
    // A number, as a chat is often named, and words that are the app's to say.
    let more = json!({"repo": " widget ", "piece": "p1", "to": 9, "chat": 2, "branch": "main"});
    assert_eq!(give(more), Ok(asked));
    for bad in [
        json!({"repo": "widget", "piece": "p1"}),
        json!({"repo": "widget", "to": "9"}),
        json!({"repo": "", "piece": "p1", "to": "9"}),
    ] {
        assert!(give(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn a_removal_s_arguments_are_a_folder_s_names_and_whether_to_delete_its_branch() {
    assert_eq!(
        worktree_remove_args(&args(json!({"repo": "widget", "piece": "p1"}))),
        Ok(("widget".to_owned(), "p1".to_owned(), false))
    );
    assert_eq!(
        worktree_remove_args(&args(
            json!({"repo": "widget", "piece": "p1", "delete_branch": true})
        )),
        Ok(("widget".to_owned(), "p1".to_owned(), true))
    );
    for bad in [
        json!({"piece": "p1"}),
        json!({"repo": "widget", "piece": " "}),
        json!({"repo": "widget", "piece": "p1", "delete_branch": "yes"}),
    ] {
        assert!(worktree_remove_args(&args(bad.clone())).is_err(), "{bad}");
    }
}

#[test]
fn a_dispatch_names_where_it_runs_as_the_command_does() {
    // #4536: `pool` and `this_machine`, read as `--pool` and `--this-machine` are.
    assert_eq!(dispatch_runs_on(&args(json!({}))), Ok((None, false)));
    assert_eq!(
        dispatch_runs_on(&args(json!({"pool": " builds "}))),
        Ok((Some("builds".to_owned()), false))
    );
    assert_eq!(
        dispatch_runs_on(&args(json!({"this_machine": true}))),
        Ok((None, true))
    );
    assert!(dispatch_runs_on(&args(json!({"pool": 3}))).is_err());
    assert!(
        dispatch_runs_on(&args(json!({"pool": "  "}))).is_err(),
        "a blank name is no pool"
    );
    assert!(dispatch_runs_on(&args(json!({"this_machine": "yes"}))).is_err());
}

/// Add `text` and mark it done through the tools; the done todo's slug.
fn add_and_close(root: &std::path::Path, text: &str) -> String {
    call_ok(root, &in_ws("alpha"), "todo_add", json!({"text": text}));
    let ws = crate::workspaces::Plane::open(root)
        .workspace("alpha")
        .unwrap();
    let slug = ws
        .todos()
        .unwrap()
        .into_iter()
        .find(|todo| todo.title == text)
        .unwrap()
        .slug;
    call_ok(root, &in_ws("alpha"), "todo_done", json!({"slug": slug}));
    slug
}

#[test]
fn todo_list_with_done_lists_the_done_todos_and_not_the_open_ones() {
    let p = project(&["alpha"]);
    let slug = add_and_close(p.path(), "Write the tests");
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        json!({"text": "Still open"}),
    );

    let done = call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_list",
        json!({"done": true}),
    );
    assert!(done.contains(&slug), "{done}");
    assert!(done.contains("Write the tests"), "{done}");
    assert!(!done.contains("Still open"), "{done}");

    let open = call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_list",
        json!({"done": false}),
    );
    assert!(open.contains("Still open"), "{open}");
    assert!(!open.contains("Write the tests"), "{open}");
}

#[test]
fn todo_list_with_done_in_a_workspace_that_closed_none_says_so_and_makes_nothing() {
    let p = project(&["alpha"]);
    let said = call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_list",
        json!({"done": true}),
    );
    assert_eq!(said, "No done todos in 'alpha'.");
    assert!(
        !p.path()
            .join("workspaces/alpha/todos")
            .join(crate::memstore::ARCHIVE)
            .exists()
    );
}

#[test]
fn todo_reopen_opens_a_done_todo_again_and_journals_nothing() {
    let p = project(&["alpha"]);
    let slug = add_and_close(p.path(), "Write the tests");
    let ws = crate::workspaces::Plane::open(p.path())
        .workspace("alpha")
        .unwrap();
    let journal = ws.memories().unwrap().len();

    let said = call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_reopen",
        json!({"slug": slug}),
    );

    assert!(said.contains(&slug), "{said}");
    let open = ws.todos().unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].slug, slug);
    assert_eq!(open[0].title, "Write the tests");
    assert!(ws.done_todos().unwrap().is_empty());
    assert_eq!(ws.memories().unwrap().len(), journal);
    let listed = call_ok(p.path(), &in_ws("alpha"), "todo_list", json!({}));
    assert!(listed.contains("Write the tests"), "{listed}");
    // Its index line is back, as `purlis ws todo reopen` puts it back.
    let index = std::fs::read_to_string(
        p.path()
            .join("workspaces/alpha/todos")
            .join(crate::memstore::INDEX),
    )
    .unwrap();
    assert!(index.contains(&format!("{slug}.md")), "{index}");
}

#[test]
fn todo_reopen_takes_the_end_of_a_done_todo_s_slug() {
    let p = project(&["alpha"]);
    add_and_close(p.path(), "Write the tests");

    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_reopen",
        json!({"slug": "write-the-tests"}),
    );

    let ws = crate::workspaces::Plane::open(p.path())
        .workspace("alpha")
        .unwrap();
    assert_eq!(ws.todos().unwrap().len(), 1);
}

#[test]
fn todo_reopen_of_an_open_todo_or_none_is_refused_by_name_and_changes_nothing() {
    let p = project(&["alpha"]);
    call_ok(
        p.path(),
        &in_ws("alpha"),
        "todo_add",
        json!({"text": "Still open"}),
    );
    let ws = crate::workspaces::Plane::open(p.path())
        .workspace("alpha")
        .unwrap();
    let open = ws.todos().unwrap()[0].slug.clone();

    for slug in [open.as_str(), "no-such-todo"] {
        let refused = call(
            p.path(),
            &in_ws("alpha"),
            "todo_reopen",
            &args(json!({"slug": slug})),
            at(9, 0),
        )
        .unwrap_err();
        assert!(refused.contains("no done todo"), "{refused}");
        assert!(refused.contains(slug), "{refused}");
    }
    assert_eq!(ws.todos().unwrap().len(), 1);
}

#[test]
fn todo_reopen_never_replaces_an_open_todo_of_the_same_name() {
    let p = project(&["alpha"]);
    let slug = add_and_close(p.path(), "Write the tests");
    let todos = p.path().join("workspaces/alpha/todos");
    std::fs::write(todos.join(format!("{slug}.md")), "# Someone else's\n").unwrap();

    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "todo_reopen",
        &args(json!({"slug": slug})),
        at(9, 0),
    )
    .unwrap_err();

    assert!(refused.contains(&slug), "{refused}");
    assert_eq!(
        std::fs::read_to_string(todos.join(format!("{slug}.md"))).unwrap(),
        "# Someone else's\n"
    );
    assert!(
        todos
            .join(crate::memstore::ARCHIVE)
            .join(format!("{slug}.md"))
            .exists()
    );
}

#[test]
fn todo_reopen_of_a_slug_that_walks_out_of_the_todos_is_refused() {
    let p = project(&["alpha"]);
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        "todo_reopen",
        &args(json!({"slug": "../memory/x"})),
        at(9, 0),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn the_queries_tool_answers_what_purlis_queries_json_prints() {
    let p = project(&["alpha"]);
    let said = call_ok(p.path(), &in_ws("alpha"), QUERIES, json!({}));
    let listing: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!(listing, crate::catalogue::listing());
    let at_root = call(
        p.path(),
        &Place::PlaneRoot,
        QUERIES,
        &args(json!({})),
        at(9, 0),
    );
    assert_eq!(
        at_root.as_deref(),
        Ok(said.as_str()),
        "it reads no workspace"
    );
}

/// The `forge_milestones` tool (#6233): a workspace `alpha` with the clone `api` of
/// `acme/api`, recorded in the project's inventory, and a forge that keeps who asked it.
mod forge_milestones_tool {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::forge::backend::{Principal, Surface, Transports};
    use crate::forge::route::{AccountState, Route};
    use crate::forge::transport::{Call, NoAnswer, Reply, Transport};
    use crate::forge::{Caller, Failure, Forge, ForgeError};

    fn plane() -> tempfile::TempDir {
        let p = project(&["alpha"]);
        let clone = p.path().join("workspaces/alpha/repos/api");
        std::fs::create_dir_all(&clone).unwrap();
        assert!(crate::testgit::run(&clone, &["init", "-q"]).ok());
        assert!(
            crate::testgit::run(
                &clone,
                &["remote", "add", "origin", "https://github.com/acme/api.git"]
            )
            .ok()
        );
        std::fs::create_dir_all(p.path().join("inventory")).unwrap();
        std::fs::write(
            p.path().join("inventory/repos.json"),
            json!({ "group": "acme", "count": 1, "repos": [{
                "name": "api", "path_with_namespace": "acme/api",
                "ssh_url": "git@github.com:acme/api.git", "forge": "github"
            }]})
            .to_string(),
        )
        .unwrap();
        p
    }

    /// Answers every milestone list with `listed`, and keeps each caller and path asked.
    struct Recording {
        listed: Value,
        /// Routes each caller as one whose CLI login the person imported, as the real route
        /// does, when set.
        imported: bool,
        callers: Mutex<Vec<Caller>>,
        asked: Arc<Mutex<Vec<String>>>,
    }

    struct Answers(Value, Arc<Mutex<Vec<String>>>);

    impl Transport for Answers {
        fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
            self.1.lock().unwrap().push(call.path().to_owned());
            Ok(Reply::of(0, self.0.to_string(), String::new()))
        }
        fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
            Ok(())
        }
    }

    impl Transports for Recording {
        fn for_caller(&self, caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError> {
            self.callers.lock().unwrap().push(caller.clone());
            let state = AccountState {
                signed_in: self.imported,
                imported_from_cli: self.imported,
                prefer_cli: false,
            };
            match crate::forge::route::route(state, caller) {
                Route::Refused(why) => Err(ForgeError::of(Failure::Forbidden, why)),
                _ => Ok(Arc::new(Answers(self.listed.clone(), self.asked.clone()))),
            }
        }
    }

    fn milestone(due_on: Value) -> Value {
        json!({
            "number": 7, "title": "M7", "description": "", "due_on": due_on,
            "state": "open", "open_issues": 1, "closed_issues": 3,
            "html_url": "https://github.com/acme/api/milestone/7",
            "updated_at": "2026-11-10T09:00:00Z"
        })
    }

    fn recording(listed: Value, imported: bool) -> Arc<Recording> {
        Arc::new(Recording {
            listed,
            imported,
            callers: Mutex::new(Vec::new()),
            asked: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn ask(root: &std::path::Path, given: Value, forge: &Arc<Recording>) -> Result<String, String> {
        let forge = forge.clone();
        forge_milestones(
            root,
            &in_ws("alpha"),
            &args(given),
            "chat-7",
            &move |repo| repo.forge.backend_for(forge.clone()),
        )
    }

    #[test]
    fn a_chat_asks_the_forge_as_itself_over_mcp_never_as_the_person() {
        let p = plane();
        let forge = recording(json!([milestone(json!("2026-11-30T07:00:00Z"))]), false);
        let said = ask(p.path(), json!({}), &forge).unwrap();
        assert!(said.starts_with("acme/api: 1 milestones"), "{said}");
        assert!(said.contains("due 2026-11-30"), "{said}");
        let callers = forge.callers.lock().unwrap().clone();
        assert!(!callers.is_empty());
        for caller in &callers {
            assert_eq!(caller, &Caller::mcp("chat-7"));
            assert_eq!(caller.surface(), Surface::Mcp);
            assert_eq!(caller.principal(), &Principal::Chat("chat-7".into()));
        }
    }

    #[test]
    fn a_chat_whose_cli_login_the_person_imported_is_refused_with_a_sentence() {
        let p = plane();
        let forge = recording(json!([milestone(Value::Null)]), true);
        assert_eq!(
            ask(p.path(), json!({}), &forge),
            Err("purlis may not read the milestones of acme/api with this login.".into())
        );
        assert!(forge.asked.lock().unwrap().is_empty(), "nothing was sent");
    }

    #[test]
    fn arguments_the_tool_does_not_take_are_refused_before_the_forge_is_asked() {
        let p = plane();
        let forge = recording(json!([]), false);
        for given in [
            json!({ "repo": 5 }),
            json!({ "state": true }),
            json!({ "owner": "acme" }),
        ] {
            let refused = ask(p.path(), given.clone(), &forge).unwrap_err();
            assert!(
                refused.contains("repo") && refused.contains("state"),
                "{given}: {refused}"
            );
        }
        assert!(forge.callers.lock().unwrap().is_empty());
    }

    #[test]
    fn a_repo_of_another_workspace_is_read_only_where_policy_guards_forge_does_not_enforce() {
        // Q308b: the workspace's bound is `guards.forge`'s.
        const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2D";
        for (policy, read, lines) in [("", false, 0), ("guards.forge = \"log\"\n", true, 1)] {
            let p = plane();
            let beta = crate::workspaces::Plane::open(p.path())
                .workspace("beta")
                .unwrap();
            std::fs::create_dir_all(beta.dir()).unwrap();
            beta.scaffold_charter().unwrap();
            let manifest = crate::names::manifest(p.path());
            let mut text = std::fs::read_to_string(&manifest).unwrap_or_default();
            text.push_str(&format!("\n[policy]\ntemplate = \"strict\"\n{policy}"));
            std::fs::write(&manifest, text).unwrap();
            let forge = recording(json!([milestone(Value::Null)]), false);
            let forge_of = forge.clone();
            let said = forge_milestones(
                p.path(),
                &in_ws("beta"),
                &args(json!({ "repo": "api" })),
                CHAT,
                &move |repo| repo.forge.backend_for(forge_of.clone()),
            );
            assert_eq!(said.is_ok(), read, "{policy:?}: {said:?}");
            if !read {
                assert!(
                    said.unwrap_err()
                        .contains("is not a repo of this workspace")
                );
            }
            let logged = crate::enforcement::read_log(p.path(), CHAT);
            assert_eq!(logged.len(), lines, "{policy:?}");
            assert!(
                logged.iter().all(|line| line.family == "guards.forge"
                    && line.rule == "forge.milestones.workspace")
            );
        }
    }

    #[test]
    fn a_due_date_in_any_script_is_cut_on_a_character() {
        let p = plane();
        let forge = recording(
            json!([milestone(json!("２０２６年十一月三十日まで"))]),
            false,
        );
        let said = ask(p.path(), json!({}), &forge).unwrap();
        assert!(said.contains("due ２０２６年十一月三十 "), "{said}");
    }
}

#[test]
fn a_vouch_is_handed_to_the_app_by_the_server_and_never_recorded_by_call() {
    // #10645: only the app knows which chat asks, and only it may write the record.
    let p = tempfile::tempdir().unwrap();
    let before = snapshot(p.path());
    let refused = call(
        p.path(),
        &in_ws("alpha"),
        VOUCH,
        &args(json!({"repo": "acme/app"})),
        at(9, 0),
    )
    .unwrap_err();
    assert!(refused.contains("purlis's MCP server"), "{refused}");
    assert_eq!(snapshot(p.path()), before, "call wrote something");
}

#[test]
fn a_vouchs_arguments_name_a_request_a_whole_commit_and_a_verdict_and_never_who_says_it() {
    use crate::forge::requestvouch::Verdict;
    let good = json!({
        "repo": "acme/app",
        "request": 12,
        "sha": "a".repeat(40),
        "verdict": "not ready",
        "summary": "The parser drops the last line.",
    });
    let with = |key: &str, value: Value| {
        let mut changed = good.clone();
        changed[key] = value;
        vouch_args(&args(changed), 3)
    };
    let read = vouch_args(&args(good.clone()), 3).expect("it reads");
    assert_eq!(
        read,
        crate::hookwire::VouchAsk {
            chat: 3,
            repo: "acme/app".to_owned(),
            request: 12,
            sha: "a".repeat(40),
            verdict: Verdict::NotReady,
            summary: "The parser drops the last line.".to_owned(),
        }
    );
    for forged in ["chat", "project_id"] {
        assert_eq!(with(forged, json!(9)), Ok(read.clone()), "{forged}");
    }
    for (key, bad) in [
        ("repo", json!(" ")),
        ("request", json!(0)),
        ("request", json!("12")),
        ("sha", json!("abc1234")),
        ("sha", json!("g".repeat(40))),
        ("verdict", json!("READY")),
        ("summary", json!("")),
    ] {
        assert!(with(key, bad.clone()).is_err(), "{key}: {bad}");
    }
}

/// #10579: a definite finding is refused with nothing written; a guess is written, and said.
#[test]
fn a_secret_in_a_memory_or_a_todo_is_refused_when_it_is_certain_and_said_when_it_is_a_guess() {
    let certain = format!("the deploy\nuses {}", crate::secretshape::escaped::token());
    let guess = "the deploy\npassword: hunter2is";
    for (tool, store) in [("memory_add", "memory"), ("todo_add", "todos")] {
        let project = project(&["alpha"]);
        let root = project.path();
        let ask = |text: &str| {
            call(
                root,
                &in_ws("alpha"),
                tool,
                &args(json!({"text": text})),
                at(9, 0),
            )
        };
        let entries = || {
            std::fs::read_dir(root.join("workspaces/alpha").join(store))
                .map(|all| {
                    all.flatten()
                        .filter(|one| one.file_name() != crate::memstore::INDEX)
                        .count()
                })
                .unwrap_or(0)
        };
        let before = entries();

        let refused = ask(&certain).expect_err("a token is refused");
        assert!(refused.contains("nothing was written"), "{tool}: {refused}");
        assert!(refused.contains("line 2"), "{tool}: {refused}");
        assert!(!refused.contains(&certain[20..]), "{tool}: {refused}");
        assert_eq!(entries(), before, "{tool}");

        let told = ask(guess).expect("a guess is written");
        assert!(told.contains("credential assignment"), "{tool}: {told}");
        assert!(!told.contains("hunter2is"), "{tool}: {told}");
        assert_eq!(entries(), before + 1, "{tool}");

        assert!(!ask("an ordinary line").unwrap().contains("SECURITY"));
    }
}
