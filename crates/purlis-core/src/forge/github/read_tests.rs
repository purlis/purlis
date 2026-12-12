// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `WorkItems::read` on GitHub: an issue's REST answer, the GraphQL answer for what REST does not
//! hold, and its dependency listings, mapped onto the neutral work model (FW-6a).

use std::sync::Arc;

use serde_json::{Value, json};

use super::graphql::work_item;
use crate::forge::backend::{Caller, ForgeRef, MilestoneProgress};
use crate::forge::pr::Pr;
use crate::forge::recorded::Recorded;
use crate::forge::{Failure, Forge, ForgeBackend, Kind};
use crate::work::{ClosedAs, Iteration, Kind as ItemKind, Placement, Relation, State, TrackerKey};

fn over(exchanges: Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
    let text = json!({"source": "GitHub REST API version 2022-11-28 and GraphQL schema",
                      "exchanges": exchanges});
    let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
    (backend, recorded)
}

fn rest(path: &str, out: Value) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn gql(out: Value) -> Value {
    json!({"call": {"endpoint": "graphql",
                    "fields": [{"text": ["query", work_item::QUERY]},
                               {"text": ["owner", "acme"]},
                               {"text": ["name", "api"]},
                               {"typed": ["number", "12"]}]},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn key(text: &str) -> TrackerKey {
    TrackerKey::parse(text).unwrap()
}

/// Issue `number` of `repo`, as a REST listing answers it.
fn listed(repo: &str, number: u64) -> Value {
    json!({"id": 2000 + number, "node_id": format!("I_{number}"), "number": number,
           "title": "other", "state": "open",
           "html_url": format!("https://github.com/{repo}/issues/{number}")})
}

fn closed_issue() -> Value {
    json!({"id": 1012, "node_id": "I_kwDOAcme12", "number": 12, "title": "Port the picker",
           "state": "closed", "state_reason": "completed",
           "html_url": "https://github.com/acme/api/issues/12",
           "labels": [{"name": "ws:alpha"}],
           "assignees": [{"login": "octocat"}, {"login": "hubot"}],
           "milestone": {"number": 1, "node_id": "MI_1", "title": "v1", "state": "open",
                         "due_on": "2026-10-31T07:00:00Z"},
           "type": {"id": 7, "node_id": "IT_7", "name": "Bug"},
           "issue_dependencies_summary": {"blocked_by": 0, "blocking": 1,
                                          "total_blocked_by": 1, "total_blocking": 1}})
}

fn links() -> Value {
    json!({"data": {"repository": {"issue": {
        "parent": {"url": "https://github.com/acme/api/issues/3"},
        "subIssues": {"pageInfo": {"hasNextPage": false},
                      "nodes": [{"url": "https://github.com/acme/web/issues/14"}]},
        "closedByPullRequestsReferences": {"pageInfo": {"hasNextPage": false}, "nodes": [
            {"number": 20, "url": "https://github.com/acme/api/pull/20", "state": "MERGED"},
            {"number": 21, "url": "https://github.com/acme/api/pull/21", "state": "CLOSED"},
            {"number": 22, "url": "https://github.com/acme/api/pull/22", "state": "OPEN"}]},
        "projectItems": {"pageInfo": {"hasNextPage": false}, "nodes": [
            {"project": {"id": "PVT_1", "title": "Roadmap",
                         "url": "https://github.com/orgs/acme/projects/1"},
             "isArchived": false,
             "status": {"__typename": "ProjectV2ItemFieldSingleSelectValue", "name": "Done"},
             "fieldValues": {"pageInfo": {"hasNextPage": false}, "nodes": [
                 {"__typename": "ProjectV2ItemFieldTextValue"},
                 {"__typename": "ProjectV2ItemFieldIterationValue", "iterationId": "it3",
                  "title": "Sprint 3", "startDate": "2026-10-05", "duration": 14}]}},
            {"project": {"id": "PVT_2", "title": "Triage",
                         "url": "https://github.com/orgs/acme/projects/2"},
             "isArchived": false,
             "status": null,
             "fieldValues": {"pageInfo": {"hasNextPage": false}, "nodes": [
                 {"__typename": "ProjectV2ItemFieldIterationValue", "iterationId": "it9",
                  "title": "Sprint 9", "startDate": "2026-12-01", "duration": 7}]}}]}
    }}}})
}

#[test]
fn an_issue_is_read_with_its_type_reason_assignees_relations_boards_and_iteration() {
    let (backend, recorded) = over(json!([
        rest("repos/acme/api/issues/12", closed_issue()),
        gql(links()),
        rest(
            "repos/acme/api/issues/12/dependencies/blocked_by?per_page=100&page=1",
            json!([listed("acme/api", 11)])
        ),
        rest(
            "repos/acme/api/issues/12/dependencies/blocking?per_page=100&page=1",
            json!([listed("acme/web", 15)])
        ),
    ]));
    let item = backend.read(&Caller::command(), "acme/api", 12).unwrap();
    assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");

    assert_eq!(item.key, key("github:github.com/acme/api#12"));
    assert_eq!(item.forge_ref, Some(ForgeRef("I_kwDOAcme12".into())));
    assert_eq!(item.url, "https://github.com/acme/api/issues/12");
    assert_eq!(item.title, "Port the picker");
    assert_eq!(item.kind, ItemKind::Issue);
    assert_eq!(item.issue_type.as_deref(), Some("Bug"));
    assert_eq!(item.state, State::Closed);
    assert_eq!(item.closed_as, Some(ClosedAs::Completed));
    assert_eq!(item.labels, ["ws:alpha"]);
    assert_eq!(item.assignees, ["octocat", "hubot"]);
    assert_eq!(item.milestone.as_ref().unwrap().title, "v1");
    assert!(item.is_sub_issue());
    assert_eq!(
        item.relations,
        [
            Relation::Parent(key("github:github.com/acme/api#3")),
            Relation::Child(key("github:github.com/acme/web#14")),
            Relation::BlockedBy(key("github:github.com/acme/api#11")),
            Relation::Blocks(key("github:github.com/acme/web#15")),
            Relation::ClosedBy(Pr {
                number: 20,
                url: "https://github.com/acme/api/pull/20".into()
            }),
            Relation::ClosedBy(Pr {
                number: 22,
                url: "https://github.com/acme/api/pull/22".into()
            }),
        ],
        "a closed request that never merged closes nothing"
    );
    assert_eq!(
        item.placements,
        [
            Placement {
                board: ForgeRef("PVT_1".into()),
                board_title: "Roadmap".into(),
                board_url: "https://github.com/orgs/acme/projects/1".into(),
                status: Some("Done".into()),
                iteration: Some(sprint(3)),
            },
            Placement {
                board: ForgeRef("PVT_2".into()),
                board_title: "Triage".into(),
                board_url: "https://github.com/orgs/acme/projects/2".into(),
                status: None,
                iteration: Some(sprint(9)),
            },
        ]
    );
    assert_eq!(
        item.iteration,
        Some(sprint(3)),
        "the item's iteration is the first board's"
    );
    assert_eq!(
        item.status.as_deref(),
        Some("Done"),
        "an issue has no status of its own on GitHub: it is the first board's that has one"
    );
}

/// Sprint 3 or 9 as `links()` answers it.
fn sprint(n: u32) -> Iteration {
    let day = |m, d| crate::wallclock::day(2026, m, d);
    match n {
        3 => Iteration {
            forge_ref: Some(ForgeRef("it3".into())),
            title: Some("Sprint 3".into()),
            start: day(10, 5),
            end: day(10, 18),
        },
        _ => Iteration {
            forge_ref: Some(ForgeRef("it9".into())),
            title: Some("Sprint 9".into()),
            start: day(12, 1),
            end: day(12, 7),
        },
    }
}

#[test]
fn an_archived_board_item_is_not_a_placement() {
    let mut answer = links();
    let items = &mut answer["data"]["repository"]["issue"]["projectItems"]["nodes"];
    items[0]["isArchived"] = json!(true);
    items[1]["isArchived"] = json!(false);
    let (backend, recorded) = over(json!([
        rest("repos/acme/api/issues/12", closed_issue()),
        gql(answer),
        rest(
            "repos/acme/api/issues/12/dependencies/blocked_by?per_page=100&page=1",
            json!([listed("acme/api", 11)])
        ),
        rest(
            "repos/acme/api/issues/12/dependencies/blocking?per_page=100&page=1",
            json!([listed("acme/web", 15)])
        ),
    ]));
    let item = backend.read(&Caller::command(), "acme/api", 12).unwrap();
    assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
    assert!(
        work_item::QUERY.contains("projectItems(first: 100, includeArchived: false)"),
        "GitHub's default is to include archived items"
    );
    let boards: Vec<&str> = item
        .placements
        .iter()
        .map(|p| p.board_title.as_str())
        .collect();
    assert_eq!(boards, ["Triage"]);
    assert_eq!(item.iteration, Some(sprint(9)));
}

#[test]
fn a_pull_requests_number_is_refused_as_a_pull_request() {
    let mut pr = closed_issue();
    pr["pull_request"] = json!({"url": "https://api.github.com/repos/acme/api/pulls/12"});
    let (backend, _) = over(json!([rest("repos/acme/api/issues/12", pr)]));
    let refused = backend
        .read(&Caller::command(), "acme/api", 12)
        .unwrap_err();
    assert!(
        refused.said().contains("#12 is a pull request"),
        "{}",
        refused.said()
    );
}

#[test]
fn an_issue_with_no_dependencies_asks_for_none_and_reopened_is_no_close_reason() {
    let mut issue = closed_issue();
    issue["state"] = json!("open");
    issue["state_reason"] = json!("reopened");
    issue["type"] = Value::Null;
    issue["assignees"] = json!([]);
    issue["issue_dependencies_summary"] =
        json!({"blocked_by": 0, "blocking": 0, "total_blocked_by": 0, "total_blocking": 0});
    let nothing = json!({"data": {"repository": {"issue": {
        "parent": null,
        "subIssues": {"pageInfo": {"hasNextPage": false}, "nodes": []},
        "closedByPullRequestsReferences": {"pageInfo": {"hasNextPage": false}, "nodes": []},
        "projectItems": {"pageInfo": {"hasNextPage": false}, "nodes": []}}}}});
    let (backend, recorded) = over(json!([
        rest("repos/acme/api/issues/12", issue),
        gql(nothing)
    ]));
    let item = backend.read(&Caller::command(), "acme/api", 12).unwrap();
    assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
    assert_eq!(item.state, State::Open);
    assert_eq!(item.closed_as, None);
    assert_eq!(item.issue_type, None);
    assert!(item.assignees.is_empty());
    assert!(item.relations.is_empty());
    assert!(item.placements.is_empty());
    assert_eq!(item.iteration, None);
}

#[test]
fn an_answer_with_no_dependency_summary_asks_for_no_dependencies() {
    // A GitHub Enterprise Server without issue dependencies answers no summary.
    let mut issue = closed_issue();
    issue
        .as_object_mut()
        .unwrap()
        .remove("issue_dependencies_summary");
    let (backend, recorded) = over(json!([
        rest("repos/acme/api/issues/12", issue),
        gql(links())
    ]));
    let item = backend.read(&Caller::command(), "acme/api", 12).unwrap();
    assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
    assert!(
        !item
            .relations
            .iter()
            .any(|r| matches!(r, Relation::BlockedBy(_) | Relation::Blocks(_)))
    );
}

#[test]
fn more_relations_than_one_answer_holds_is_an_error_never_a_shorter_list() {
    let page = |answer: &mut Value, at: &str| {
        let issue = &mut answer["data"]["repository"]["issue"];
        match at {
            "fieldValues" => {
                issue["projectItems"]["nodes"][0]["fieldValues"]["pageInfo"] =
                    json!({"hasNextPage": true})
            }
            _ => issue[at]["pageInfo"]["hasNextPage"] = json!(true),
        }
    };
    for (at, what) in [
        ("subIssues", "sub-issues"),
        ("closedByPullRequestsReferences", "closing pull requests"),
        ("projectItems", "boards"),
        ("fieldValues", "board fields"),
    ] {
        let mut more = links();
        page(&mut more, at);
        let (backend, _) = over(json!([
            rest("repos/acme/api/issues/12", closed_issue()),
            gql(more)
        ]));
        let refused = backend
            .read(&Caller::command(), "acme/api", 12)
            .unwrap_err();
        assert!(refused.said().contains(what), "{at}: {}", refused.said());
    }
}

#[test]
fn an_issue_graphql_cannot_find_is_not_found() {
    let (backend, _) = over(json!([
        rest("repos/acme/api/issues/12", closed_issue()),
        gql(json!({"data": {"repository": {"issue": null}}})),
    ]));
    let refused = backend
        .read(&Caller::command(), "acme/api", 12)
        .unwrap_err();
    assert!(
        matches!(refused.failure(), Failure::NotFound),
        "{refused:?}"
    );
}

#[test]
fn a_repo_s_milestones_are_read_with_their_progress_open_ones_by_default() {
    let (github, recorded) = over(json!([
        rest(
            "repos/acme/api/milestones?state=open&per_page=100&page=1",
            json!([{
                "number": 4, "title": "M4", "description": null, "due_on": "2026-12-01T08:00:00Z",
                "state": "open", "open_issues": 3, "closed_issues": 9,
                "html_url": "https://github.com/acme/api/milestone/4",
                "updated_at": "2026-11-10T09:00:00Z", "node_id": "MI_4"
            }])
        ),
        rest(
            "repos/acme/api/milestones?state=all&per_page=100&page=1",
            json!([{
                "number": 1, "title": "M1", "description": "The first.", "due_on": null,
                "state": "closed", "open_issues": 0, "closed_issues": 2,
                "html_url": "https://github.com/acme/api/milestone/1",
                "updated_at": "2026-01-02T03:04:05Z"
            }])
        ),
    ]));
    let open = github
        .milestone_progress(&Caller::window(), "acme/api", false)
        .unwrap();
    assert!(!open.cut);
    assert_eq!(
        open.listed,
        vec![MilestoneProgress {
            number: 4,
            title: "M4".into(),
            description: String::new(),
            due_on: Some("2026-12-01T08:00:00Z".into()),
            state: "open".into(),
            open_issues: Some(3),
            closed_issues: Some(9),
            url: "https://github.com/acme/api/milestone/4".into(),
            updated_at: "2026-11-10T09:00:00Z".into(),
        }]
    );
    let all = github
        .milestone_progress(&Caller::window(), "acme/api", true)
        .unwrap();
    assert_eq!(all.listed[0].description, "The first.");
    assert_eq!(all.listed[0].due_on, None);
    assert_eq!(recorded.unspent(), Vec::new());
}

#[test]
fn a_repo_s_milestones_are_read_a_few_pages_at_most_and_say_when_more_were_left() {
    let page = |n: usize| {
        let listed: Vec<Value> = (0..100)
            .map(|i| {
                json!({
                    "number": n * 100 + i, "title": "M", "description": null, "due_on": null,
                    "state": "open", "open_issues": 0, "closed_issues": 0,
                    "html_url": "https://github.com/acme/api/milestone/1",
                    "updated_at": "2026-11-10T09:00:00Z"
                })
            })
            .collect();
        rest(
            &format!("repos/acme/api/milestones?state=open&per_page=100&page={n}"),
            Value::Array(listed),
        )
    };
    let pages: Vec<Value> = (1..=3).map(page).collect();
    let (github, recorded) = over(Value::Array(pages));
    let read = github
        .milestone_progress(&Caller::window(), "acme/api", false)
        .unwrap();
    assert_eq!(read.listed.len(), 300);
    assert!(read.cut, "a full last page may have more after it");
    // No page past the last was asked for: the recording holds none, and every one was spent.
    assert_eq!(recorded.unspent(), Vec::new());
}
