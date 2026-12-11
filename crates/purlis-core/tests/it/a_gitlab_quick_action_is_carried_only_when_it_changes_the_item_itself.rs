// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! G9b-C (row 31 of `docs/research/forge-route-gitlab-gaps.md`, part of #7795; the person's ruling
//! of 2026-12-10): a GitLab quick action that only changes the item it is written on is carried,
//! and every other one still refuses the whole text (`QuickAction`).
//!
//! - **Carried:** `/label` and `/unlabel` with labels by name (`~bug`, `~"needs review"`),
//!   `/assign_reviewer` and its alias `/reviewer` with `@username`s, and `/estimate` with a
//!   duration (`1d 4h`).
//! - **Refused:** every other action, `/milestone` included (a `%name` may be a group's
//!   milestone, which the text cannot tell), and an allowed action whose arguments name a label by
//!   id or another project's, a group, a bot's merge label, or anything the reader cannot classify.
//! - **Every line is read:** a line in a code fence of any shape, an HTML block or a `>>>` quote is
//!   read as any other, since GitLab's readers of blocks differ by version; so is a line past its
//!   indent and any list or quote markers.
//! - **The same on every path:** REST notes, note edits, issue and merge request bodies and edits,
//!   as JSON and as a form, and GraphQL's note and description mutations.

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};
use serde_json::json;

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

/// An issue of the chat's own project, `group/proj` (REST id 42).
const ISSUE: &str = "gid://gitlab/Issue/5";

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert(ISSUE.into(), "group/proj".into());
    Scene::with(TokenKind::Oauth, objects)
}

/// What each path the text can travel answers: `(path, outcome)`.
fn every_path(s: &Scene, text: &str) -> Vec<(&'static str, Outcome)> {
    let json_body = |key: &str| serde_json::to_vec(&json!({ key: text })).unwrap();
    let form = format!(
        "body={}",
        url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>()
    );
    let note = "/api/v4/projects/42/issues/5/notes";
    let gql = |query: &str| {
        s.send(
            "POST",
            "gitlab.com",
            "/api/graphql",
            &graphql(query, json!({ "t": text })),
        )
    };
    vec![
        (
            "rest note",
            s.send("POST", "gitlab.com", note, &json_body("body")),
        ),
        (
            "rest note as a form",
            s.send_typed(
                "gitlab.com",
                note,
                "application/x-www-form-urlencoded",
                form.as_bytes(),
            ),
        ),
        (
            "rest merge request note",
            s.send(
                "POST",
                "gitlab.com",
                "/api/v4/projects/42/merge_requests/3/notes",
                &json_body("body"),
            ),
        ),
        (
            "rest note edit",
            s.send(
                "PUT",
                "gitlab.com",
                "/api/v4/projects/42/issues/5/notes/7",
                &json_body("body"),
            ),
        ),
        (
            "rest merge request note edit",
            s.send(
                "PUT",
                "gitlab.com",
                "/api/v4/projects/42/merge_requests/3/notes/7",
                &json_body("body"),
            ),
        ),
        (
            "rest issue",
            s.send(
                "POST",
                "gitlab.com",
                "/api/v4/projects/42/issues",
                &serde_json::to_vec(&json!({"title": "t", "description": text})).unwrap(),
            ),
        ),
        (
            "rest issue edit",
            s.send(
                "PUT",
                "gitlab.com",
                "/api/v4/projects/42/issues/5",
                &json_body("description"),
            ),
        ),
        (
            "rest merge request edit",
            s.send(
                "PUT",
                "gitlab.com",
                "/api/v4/projects/42/merge_requests/3",
                &json_body("description"),
            ),
        ),
        (
            "graphql note",
            gql(
                "mutation($t:String!){ createNote(input:{noteableId:\"gid://gitlab/Issue/5\", body:$t}){ errors } }",
            ),
        ),
        (
            "graphql issue description",
            gql(
                "mutation($t:String!){ updateIssue(input:{projectPath:\"group/proj\", iid:\"5\", description:$t}){ errors } }",
            ),
        ),
        (
            "graphql merge request description",
            gql(
                "mutation($t:String!){ mergeRequestUpdate(input:{projectPath:\"group/proj\", iid:\"3\", description:$t}){ errors } }",
            ),
        ),
    ]
}

#[track_caller]
fn carried_everywhere(s: &Scene, text: &str) {
    for (path, out) in every_path(s, text) {
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{path}, {text:?}: {out:?}"
        );
    }
}

#[track_caller]
fn refused_everywhere(s: &Scene, text: &str) {
    for (path, out) in every_path(s, text) {
        assert!(
            is_refused(&out, Refusal::QuickAction),
            "{path}, {text:?}: {out:?}"
        );
    }
}

#[test]
fn each_allowed_quick_action_is_carried_on_every_path() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "/label ~bug",
        "/label ~bug ~docs",
        "/label ~\"needs review\"",
        "/label ~\"type::bug\" ~frontend",
        "/LABEL ~bug",
        "/unlabel ~wip",
        "/unlabel ~\"needs review\" ~bug",
        "/assign_reviewer @alice",
        "/assign_reviewer @alice @bob.smith @carol-d",
        "/reviewer @alice",
        "/estimate 1d",
        "/estimate 1mo 2w 3d 4h 30m",
        "/estimate 1h30m",
        "Ready for a look.\n\n/label ~bug\n/assign_reviewer @alice\n/estimate 2h",
        "/label ~bug   ",
        "/estimate 3h\n",
    ] {
        carried_everywhere(&s, text);
    }
}

#[test]
fn each_quick_action_off_the_list_refuses_the_whole_text() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "/close",
        "/reopen",
        "/close #4",
        "/move group/other",
        "/clone group/other",
        "/copy_metadata #4",
        "/relate #4",
        "/duplicate #4",
        "/target_branch main",
        "/assign @alice",
        "/unassign @alice",
        "/relabel ~bug",
        "/milestone %v1",
        "/milestone %\"Sprint 4\"",
        "/remove_milestone",
        "/remove_estimate",
        "/estimate_time 1h",
        "/spend 1h",
        "/request_review @alice",
        "/unassign_reviewer @alice",
        "/shrug",
        "/due tomorrow",
        "/confidential",
        "/draft",
    ] {
        refused_everywhere(&s, text);
    }
    // These are refused earlier, as a merge command a bot or the forge reads.
    for text in ["/rebase", "/submit_review", "/lock", "/merge", "/approve"] {
        for (path, out) in every_path(&s, text) {
            assert!(
                is_refused(&out, Refusal::MergeCommand),
                "{path}, {text:?}: {out:?}"
            );
        }
    }
}

#[test]
fn an_allowed_action_beside_a_refused_one_refuses_the_whole_text() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "/label ~bug\n/move group/other",
        "/move group/other\n/label ~bug",
        "Thanks!\n/assign_reviewer @alice\n/close",
        "/estimate 1h\n/spend 1h",
        "/label ~bug\r\n/relate #4",
        "/label ~bug\u{2028}/move group/other",
    ] {
        refused_everywhere(&s, text);
    }
}

#[test]
fn an_allowed_action_whose_arguments_name_another_project_or_an_id_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        // Labels by id, of another project, without the `~`, or spelled so GitLab may read another.
        "/label ~17",
        "/label group/other~bug",
        "/label other~bug",
        "/label bug",
        "/label ~bug,~docs",
        "/label ~bug~automerge",
        "/label ~bug.",
        "/label ~\"bug",
        "/label ~\"\"",
        "/label ~\"17\"",
        "/label ~\"17 days\"",
        "/label ~\"ok\"~docs",
        "/label ~bug\u{200b}",
        "/label\u{200b}~bug",
        "/label\t~bug",
        "/label",
        "/unlabel",
        // A label a bot merges on.
        "/label ~automerge",
        "/label ~\"ready to merge\"",
        "/unlabel ~merge-queue",
        // Reviewers by anything but a username.
        "/assign_reviewer alice",
        "/assign_reviewer @group/sub",
        "/assign_reviewer @alice,@bob",
        "/assign_reviewer @all",
        "/assign_reviewer @ALL",
        "/reviewer @All",
        "/assign_reviewer me",
        "/assign_reviewer @alice.",
        "/assign_reviewer @alice@example.com",
        "/assign_reviewer",
        "/reviewer #4",
        // An estimate that is not a duration.
        "/estimate",
        "/estimate tomorrow",
        "/estimate 1.5h",
        "/estimate -1h",
        "/estimate 1x",
        "/estimate 1 h",
        "/estimate 1H",
        "/estimate 1mon",
        // A word GitLab folds to one on the list is not read as it.
        "/\u{17f}hrug",
        "/labe\u{217c} ~bug",
    ] {
        refused_everywhere(&s, text);
    }
}

#[test]
fn a_refused_action_in_any_fence_html_or_quote_block_refuses_the_whole_text() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "Run this:\n```\n/move group/other\n```",
        "```sh\n/close\n/relate #4\n```\nDone.",
        "```\n/move group/other\n```\n/label ~bug",
        "~~~\n/move group/other\n~~~",
        "````\n/move group/other\n````",
        "```\n/move group/other\n`````",
        "```\n/move group/other\n   ```",
        "  ```\n/move group/other\n  ```",
        "``` a`b\n/move group/other\n```",
        "```\r/move group/other\r```",
        "```\r\n/move group/other\r\n```",
        "```\n/move group/other",
        "<details>\n/move group/other\n</details>",
        ">>>\n/move group/other\n>>>",
        "    /move group/other",
        "\t/close",
        // A label a bot merges on, inside a fence.
        "```\n/label ~automerge\n```",
        "~~~\n/label ~\"ready to merge\"\n~~~",
    ] {
        refused_everywhere(&s, text);
    }
}

#[test]
fn an_allowed_action_in_a_fence_is_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "```\n/label ~bug\n```",
        "~~~\n/estimate 1h\n~~~",
        "<details>\n/assign_reviewer @alice\n</details>",
    ] {
        carried_everywhere(&s, text);
    }
}

#[test]
fn an_action_a_list_item_or_a_quote_opens_with_is_read_as_one() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "- /close",
        "* /close",
        "+ /move group/other",
        "1. /close",
        "2) /close",
        "- [ ] /close",
        "> /close",
        ">/close",
        "> > /move group/other",
        "> - /close",
        "Notes:\n\n- /close",
    ] {
        refused_everywhere(&s, text);
    }
    for text in [
        "- /label ~bug",
        "> /estimate 1h",
        "- see /docs/path",
        "> a/b",
    ] {
        carried_everywhere(&s, text);
    }
}

#[test]
fn text_with_no_action_is_carried_as_before() {
    purlis_core::unsteered!();
    let s = scene();
    for text in [
        "see /docs/path and 1/2 done",
        "/usr/bin/env is the path",
        "a/b",
        "",
    ] {
        carried_everywhere(&s, text);
    }
}
