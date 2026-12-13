// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::forge::backend::{Asker, Fixed};
use crate::forge::recorded::Recorded;
use crate::forge::{Forge, Kind};

/// The GraphQL documents GitLab is sent, word for word as recorded: a recording names the
/// document's text, never the constant that builds it, so a change to what is sent fails here
/// instead of passing by construction. `SET_ITERATION` is an Enterprise Edition document
/// (`issueSetIteration`, iterations being Premium), which no Community Edition schema can check
/// (ADR 0070, FW-2b amendment); `CHILDREN` and `SET_PARENT` stay constants until #1031 vendors
/// the CE schema they would be checked against.
const RECORDED_CHILDREN: &str = "query($id:WorkItemID!,$after:String){workItem(id:$id){widgets{__typename ... on WorkItemWidgetHierarchy{children(first:100,after:$after){pageInfo{hasNextPage endCursor} nodes{id iid title state webUrl workItemType{name}}}}}}}";
const RECORDED_SET_PARENT: &str = "mutation($id:WorkItemID!,$parent:WorkItemID){workItemUpdate(input:{id:$id,hierarchyWidget:{parentId:$parent}}){errors}}";
/// The epic documents (#1032): an epic is a work item of type Epic, which only GitLab's
/// Enterprise Edition has, so these stay constants too.
const RECORDED_EPICS: &str = "query($path:ID!,$state:IssuableState,$after:String){group(fullPath:$path){workItems(types:[EPIC],state:$state,first:100,after:$after){pageInfo{hasNextPage endCursor} nodes{id iid title description state webUrl widgets{__typename ... on WorkItemWidgetLabels{labels{nodes{title}}}}}}}}";
const RECORDED_EPIC_TYPE: &str =
    "query($path:ID!){namespace(fullPath:$path){workItemTypes(name:EPIC){nodes{id}}}}";
const RECORDED_CREATE_WORK_ITEM: &str = "mutation($path:ID!,$type:WorkItemsTypeID!,$title:String!,$description:String!){workItemCreate(input:{namespacePath:$path,workItemTypeId:$type,title:$title,descriptionWidget:{description:$description}}){errors workItem{id iid title description state webUrl widgets{__typename ... on WorkItemWidgetLabels{labels{nodes{title}}}}}}}";
const RECORDED_SET_ITERATION: &str = "mutation($path:ID!,$iid:String!,$iteration:IterationID){issueSetIteration(input:{projectPath:$path,iid:$iid,iterationId:$iteration}){errors issue{iteration{id}}}}";

/// GitLab over these recorded exchanges, and the recording to check afterwards.
fn over(exchanges: Value) -> (GitLab, Arc<Recorded>) {
    let text = json!({"source": "GitLab 19.4 REST API docs (issues.md, issue_links.md, \
                                 milestones.md, epics.md, iterations.md, boards.md) and its \
                                 GraphQL reference (workItem, workItemUpdate, issueSetIteration)",
                      "exchanges": exchanges});
    let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let gitlab = GitLab(Asker {
        forge: Forge::default_of(Kind::GitLab),
        transports: Arc::new(Fixed(recorded.clone())),
    });
    (gitlab, recorded)
}

fn spent(recorded: &Recorded) {
    assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
}

fn rest(method: Option<&str>, path: &str, fields: Value, out: Value) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn gql(query: &str, variables: Value, out: Value) -> Value {
    let mut fields = vec![json!({"text": ["query", query]})];
    fields.extend(variables.as_array().unwrap().iter().cloned());
    json!({"call": {"endpoint": "graphql", "fields": fields},
           "reply": {"code": 0, "out": out.to_string()}})
}

fn issue(iid: u64, title: &str) -> Value {
    json!({"id": 84000 + iid, "iid": iid, "project_id": 3, "title": title,
           "description": null, "state": "opened",
           "web_url": format!("https://gitlab.com/acme/api/-/issues/{iid}"),
           "labels": ["bug"], "milestone": null, "iteration": null, "issue_type": "issue"})
}

fn me() -> Caller {
    Caller::command()
}

#[test]
fn issues_are_listed_page_by_page_and_written_with_their_fields_as_literals() {
    let page: Vec<Value> = (1..=100).map(|n| issue(n, "one")).collect();
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/issues?state=opened&per_page=100&page=1",
            json!([]),
            json!(page)
        ),
        rest(
            None,
            "projects/acme%2Fapi/issues?state=opened&per_page=100&page=2",
            json!([]),
            json!([issue(101, "last")])
        ),
        rest(
            None,
            "projects/acme%2Fapi/issues/7",
            json!([]),
            issue(7, "seven")
        ),
        rest(
            Some("POST"),
            "projects/acme%2Fapi/issues",
            json!([{"text": ["title", "@not-a-file"]}, {"text": ["description", "why"]},
                   {"text": ["labels", "bug,charter::ws::alpha"]},
                   {"typed": ["milestone_id", "5"]}, {"text": ["issue_type", "incident"]}]),
            issue(8, "@not-a-file")
        ),
        rest(
            Some("PUT"),
            "projects/acme%2Fapi/issues/8",
            json!([{"text": ["state_event", "close"]}, {"text": ["labels", ""]}]),
            issue(8, "@not-a-file")
        ),
    ]));
    let open = gitlab.issues(&me(), "acme/api", "opened").unwrap();
    assert_eq!(open.len(), 101);
    assert_eq!(open[100].title, "last");
    let seven = gitlab.issue(&me(), "acme/api", 7).unwrap();
    assert_eq!(
        (seven.iid, seven.id, seven.labels.as_slice()),
        (7, 84007, &["bug".to_string()][..])
    );
    assert_eq!(seven.forge_ref(), ForgeRef("84007".into()));
    assert_eq!(seven.work_item_id(), "gid://gitlab/WorkItem/84007");
    let made = gitlab
        .create_issue(
            &me(),
            "acme/api",
            &NewIssue {
                title: "@not-a-file".into(),
                description: Some("why".into()),
                labels: vec!["bug".into(), "charter::ws::alpha".into()],
                milestone_id: Some(5),
                issue_type: Some("incident".into()),
            },
        )
        .unwrap();
    assert_eq!(made.iid, 8);
    gitlab
        .update_issue(
            &me(),
            "acme/api",
            8,
            &IssueEdit {
                state_event: Some("close".into()),
                labels: Some(Vec::new()),
                ..IssueEdit::default()
            },
        )
        .unwrap();
    spent(&recorded);
}

#[test]
fn an_edit_with_no_milestone_sends_milestone_id_0() {
    let (gitlab, recorded) = over(json!([rest(
        Some("PUT"),
        "projects/acme%2Fapi/issues/8",
        json!([{"typed": ["milestone_id", "0"]}]),
        issue(8, "t")
    )]));
    gitlab
        .update_issue(
            &me(),
            "acme/api",
            8,
            &IssueEdit {
                milestone_id: Some(None),
                ..IssueEdit::default()
            },
        )
        .unwrap();
    spent(&recorded);
}

#[test]
fn a_change_that_names_nothing_reads_the_issue_and_sends_no_put() {
    let mut answer = issue(8, "t");
    answer["references"] = json!({"full": "acme/api#8"});
    let (gitlab, recorded) = over(json!([rest(
        None,
        "projects/acme%2Fapi/issues/8",
        json!([]),
        answer
    )]));
    let item = crate::forge::backend::WorkItems::update(
        &gitlab,
        &me(),
        "acme/api",
        8,
        &crate::forge::backend::ItemChange::default(),
    )
    .unwrap();
    assert_eq!(item.title, "t");
    spent(&recorded);
}

#[test]
fn a_milestone_is_found_by_its_iid_and_one_the_repo_does_not_list_is_not_found() {
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/milestones?iids%5B%5D=2",
            json!([]),
            json!([{"id": 502, "iid": 2, "title": "v2", "state": "active"}])
        ),
        rest(
            None,
            "projects/acme%2Fapi/milestones?iids%5B%5D=4",
            json!([]),
            json!([])
        ),
    ]));
    assert_eq!(gitlab.milestone_id(&me(), "acme/api", 2, "t"), Ok(502));
    let missing = gitlab.milestone_id(&me(), "acme/api", 4, "t").unwrap_err();
    assert_eq!(missing.failure(), &crate::forge::Failure::NotFound);
    assert!(missing.to_string().contains("no milestone 4"), "{missing}");
    spent(&recorded);
}

#[test]
fn a_label_with_a_comma_is_refused_before_anything_is_sent() {
    let (gitlab, recorded) = over(json!([]));
    let refused = gitlab.create_issue(
        &me(),
        "acme/api",
        &NewIssue {
            title: "t".into(),
            labels: vec!["a,b".into()],
            ..NewIssue::default()
        },
    );
    assert!(refused.unwrap_err().to_string().contains("a,b"));
    spent(&recorded);
}

#[test]
fn blocking_links_are_read_and_written_by_iid_and_removed_by_link_id() {
    let mut blocker = issue(4, "blocker");
    blocker["issue_link_id"] = json!(91);
    blocker["link_type"] = json!("is_blocked_by");
    let mut related = issue(5, "related");
    related["issue_link_id"] = json!(92);
    related["link_type"] = json!("relates_to");
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/issues/1/links",
            json!([]),
            json!([blocker, related])
        ),
        rest(
            Some("POST"),
            "projects/acme%2Fapi/issues/1/links",
            json!([{"text": ["target_project_id", "acme/web"]},
                   {"typed": ["target_issue_iid", "4"]},
                   {"text": ["link_type", "is_blocked_by"]}]),
            json!({"source_issue": issue(1, "parent"), "target_issue": issue(4, "blocker"),
                   "link_type": "is_blocked_by"})
        ),
        rest(
            Some("DELETE"),
            "projects/acme%2Fapi/issues/1/links/91",
            json!([]),
            json!({"source_issue": issue(1, "parent"), "target_issue": issue(4, "blocker"),
                   "link_type": "is_blocked_by"})
        ),
    ]));
    let blockers = gitlab.blocked_by(&me(), "acme/api", 1).unwrap();
    assert_eq!(
        blockers.len(),
        1,
        "only the blocking link, not the related one"
    );
    assert_eq!((blockers[0].issue.iid, blockers[0].link_id), (4, 91));
    gitlab
        .add_blocked_by(&me(), "acme/api", 1, "acme/web", 4)
        .unwrap();
    gitlab.remove_link(&me(), "acme/api", 1, 91).unwrap();
    spent(&recorded);
}

#[test]
fn child_items_are_read_and_a_parent_is_set_and_cleared_through_work_items() {
    let (gitlab, recorded) = over(json!([
        gql(
            RECORDED_CHILDREN,
            json!([{"text": ["id", "gid://gitlab/WorkItem/84001"]}]),
            json!({"data": {"workItem": {"widgets": [
                {"__typename": "WorkItemWidgetDescription"},
                {"__typename": "WorkItemWidgetHierarchy", "children": {
                    "pageInfo": {"hasNextPage": true, "endCursor": "c1"},
                    "nodes": [{"id": "gid://gitlab/WorkItem/84002", "iid": "2",
                               "title": "child", "state": "OPEN",
                               "webUrl": "https://gitlab.com/acme/api/-/work_items/2",
                               "workItemType": {"name": "Task"}}]}}]}}})
        ),
        gql(
            RECORDED_CHILDREN,
            json!([{"text": ["id", "gid://gitlab/WorkItem/84001"]},
                   {"text": ["after", "c1"]}]),
            json!({"data": {"workItem": {"widgets": [
                {"__typename": "WorkItemWidgetHierarchy", "children": {
                    "pageInfo": {"hasNextPage": false, "endCursor": null},
                    "nodes": [{"id": "gid://gitlab/WorkItem/84003", "iid": "3",
                               "title": "second", "state": "CLOSED",
                               "webUrl": "https://gitlab.com/acme/api/-/work_items/3",
                               "workItemType": {"name": "Issue"}}]}}]}}})
        ),
        gql(
            RECORDED_SET_PARENT,
            json!([{"text": ["id", "gid://gitlab/WorkItem/84002"]},
                   {"text": ["parent", "gid://gitlab/WorkItem/84001"]}]),
            json!({"data": {"workItemUpdate": {"errors": []}}})
        ),
        gql(
            RECORDED_SET_PARENT,
            json!([{"text": ["id", "gid://gitlab/WorkItem/84002"]},
                   {"typed": ["parent", "null"]}]),
            json!({"data": {"workItemUpdate": {"errors": []}}})
        ),
    ]));
    let children = gitlab
        .children(&me(), "gid://gitlab/WorkItem/84001")
        .unwrap();
    assert_eq!(
        children
            .iter()
            .map(|c| (c.iid.as_str(), c.kind.as_str()))
            .collect::<Vec<_>>(),
        [("2", "Task"), ("3", "Issue")]
    );
    gitlab
        .set_parent(
            &me(),
            "gid://gitlab/WorkItem/84002",
            Some("gid://gitlab/WorkItem/84001"),
        )
        .unwrap();
    gitlab
        .set_parent(&me(), "gid://gitlab/WorkItem/84002", None)
        .unwrap();
    spent(&recorded);
}

#[test]
fn a_mutation_gitlab_refuses_in_its_payload_is_an_error_in_its_words() {
    let (gitlab, recorded) = over(json!([gql(
        RECORDED_SET_PARENT,
        json!([{"text": ["id", "gid://gitlab/WorkItem/84002"]},
               {"text": ["parent", "gid://gitlab/WorkItem/84001"]}]),
        json!({"data": {"workItemUpdate": {"errors": ["No matching work item found"]}}})
    )]));
    let refused = gitlab.set_parent(
        &me(),
        "gid://gitlab/WorkItem/84002",
        Some("gid://gitlab/WorkItem/84001"),
    );
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("No matching work item found")
    );
    spent(&recorded);
}

#[test]
fn a_payload_refusal_reaches_the_window_as_one_line_and_capped() {
    let long = "x".repeat(5_000);
    let (gitlab, recorded) = over(json!([gql(
        RECORDED_SET_PARENT,
        json!([{"text": ["id", "gid://gitlab/WorkItem/84002"]},
               {"text": ["parent", "gid://gitlab/WorkItem/84001"]}]),
        json!({"data": {"workItemUpdate": {"errors": ["first\nline\u{202e}reversed", long]}}})
    )]));
    let said = gitlab
        .set_parent(
            &me(),
            "gid://gitlab/WorkItem/84002",
            Some("gid://gitlab/WorkItem/84001"),
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("first⟦U+000A⟧line⟦U+202E⟧reversed"), "{said}");
    assert!(!said.contains('\n') && !said.contains('\u{202e}'), "{said}");
    assert!(
        said.chars().count() < 1_000,
        "{} characters",
        said.chars().count()
    );
    spent(&recorded);
}

#[test]
fn milestones_are_read_whatever_their_state_and_one_is_made() {
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/milestones?per_page=100&page=1",
            json!([]),
            json!([{"id": 50, "iid": 1, "title": "M1", "state": "closed",
                    "due_date": "2026-11-01", "start_date": null}])
        ),
        rest(
            Some("POST"),
            "projects/acme%2Fapi/milestones",
            json!([{"text": ["title", "M2"]}, {"text": ["due_date", "2026-12-01"]}]),
            json!({"id": 51, "iid": 2, "title": "M2", "state": "active"})
        ),
    ]));
    let all = gitlab.milestones(&me(), "acme/api").unwrap();
    assert_eq!(
        (all[0].title.as_str(), all[0].state.as_str()),
        ("M1", "closed")
    );
    let made = gitlab
        .create_milestone(
            &me(),
            "acme/api",
            &NewMilestone {
                title: "M2".into(),
                due_date: Some("2026-12-01".into()),
                ..NewMilestone::default()
            },
        )
        .unwrap();
    assert_eq!((made.id, made.iid), (51, 2));
    spent(&recorded);
}

#[test]
fn a_groups_epics_are_read_made_and_given_an_issue_as_work_items() {
    let epic = |iid: u64, title: &str, labels: Value| {
        json!({"id": format!("gid://gitlab/WorkItem/{}", 900 + iid), "iid": iid.to_string(),
               "title": title, "description": null, "state": "OPEN",
               "webUrl": format!("https://gitlab.com/groups/acme/platform/-/work_items/{iid}"),
               "widgets": [{"__typename": "WorkItemWidgetDescription"},
                           {"__typename": "WorkItemWidgetLabels",
                            "labels": {"nodes": labels}}]})
    };
    let page = |nodes: Value, next: Option<&str>| {
        json!({"data": {"group": {"workItems": {
            "pageInfo": {"hasNextPage": next.is_some(), "endCursor": next},
            "nodes": nodes}}}})
    };
    let (gitlab, recorded) = over(json!([
        gql(
            RECORDED_EPICS,
            json!([{"text": ["path", "acme/platform"]}, {"text": ["state", "opened"]}]),
            page(
                json!([epic(1, "Q4", json!([{"title": "roadmap"}]))]),
                Some("c1")
            )
        ),
        gql(
            RECORDED_EPICS,
            json!([{"text": ["path", "acme/platform"]}, {"text": ["state", "opened"]},
                   {"text": ["after", "c1"]}]),
            page(json!([epic(3, "Q1", json!([]))]), None)
        ),
        gql(
            RECORDED_EPIC_TYPE,
            json!([{"text": ["path", "acme/platform"]}]),
            json!({"data": {"namespace": {"workItemTypes": {"nodes": [
                {"id": "gid://gitlab/WorkItems::Type/8"}]}}}})
        ),
        gql(
            RECORDED_CREATE_WORK_ITEM,
            json!([{"text": ["path", "acme/platform"]},
                   {"text": ["type", "gid://gitlab/WorkItems::Type/8"]},
                   {"text": ["title", "Port"]}, {"text": ["description", "why"]}]),
            json!({"data": {"workItemCreate": {"errors": [],
                   "workItem": epic(2, "Port", json!([]))}}})
        ),
        gql(
            RECORDED_SET_PARENT,
            json!([{"text": ["id", "gid://gitlab/WorkItem/84007"]},
                   {"text": ["parent", "gid://gitlab/WorkItem/902"]}]),
            json!({"data": {"workItemUpdate": {"errors": []}}})
        ),
    ]));
    let epics = gitlab.epics(&me(), "acme/platform", "opened").unwrap();
    let read: Vec<(u64, &str, &[String])> = epics
        .iter()
        .map(|e| (e.iid, e.title.as_str(), e.labels.as_slice()))
        .collect();
    assert_eq!(
        read,
        [(1, "Q4", &["roadmap".to_string()][..]), (3, "Q1", &[][..])],
        "every page, each epic with its labels"
    );
    assert_eq!(epics[0].id, "gid://gitlab/WorkItem/901");
    let made = gitlab
        .create_epic(
            &me(),
            "acme/platform",
            &NewEpic {
                title: "Port".into(),
                description: Some("why".into()),
            },
        )
        .unwrap();
    assert_eq!(
        (made.iid, made.id.as_str()),
        (2, "gid://gitlab/WorkItem/902")
    );
    let seven: Issue = serde_json::from_value(issue(7, "seven")).unwrap();
    gitlab.add_to_epic(&me(), &made, &seven).unwrap();
    spent(&recorded);
}

#[test]
fn a_group_whose_gitlab_has_no_epic_type_makes_no_epic() {
    let (gitlab, recorded) = over(json!([gql(
        RECORDED_EPIC_TYPE,
        json!([{"text": ["path", "acme"]}]),
        json!({"data": {"namespace": {"workItemTypes": {"nodes": []}}}})
    )]));
    let refused = gitlab
        .create_epic(
            &me(),
            "acme",
            &NewEpic {
                title: "Port".into(),
                description: None,
            },
        )
        .unwrap_err();
    assert!(refused.said().contains("has no epics"), "{refused}");
    spent(&recorded);
}

#[test]
fn no_epic_is_asked_of_v4s_epics_endpoints() {
    let source = include_str!("work.rs");
    assert!(
        !source.contains("/epics"),
        "GitLab deprecated v4's epics API in 17.0; epics are work items (#1032)"
    );
}

#[test]
fn a_groups_iterations_are_read_and_an_issue_is_set_to_one() {
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "groups/acme/iterations?state=opened&include_ancestors=true&per_page=100&page=1",
            json!([]),
            json!([{"id": 53, "iid": 13, "sequence": 1, "group_id": 6, "title": null,
                    "state": 2, "start_date": "2026-10-01", "due_date": "2026-10-14",
                    "web_url": "https://gitlab.com/groups/acme/-/iterations/53"}])
        ),
        gql(
            RECORDED_SET_ITERATION,
            json!([{"text": ["path", "acme/api"]}, {"text": ["iid", "7"]},
                   {"text": ["iteration", "gid://gitlab/Iteration/53"]}]),
            json!({"data": {"issueSetIteration": {"errors": [],
                   "issue": {"iteration": {"id": "gid://gitlab/Iteration/53"}}}}})
        ),
    ]));
    let iterations = gitlab.iterations(&me(), "acme", "opened").unwrap();
    assert_eq!(
        (iterations[0].id, iterations[0].start_date.as_str()),
        (53, "2026-10-01")
    );
    assert_eq!(iterations[0].global_id(), "gid://gitlab/Iteration/53");
    gitlab
        .set_iteration(&me(), "acme/api", 7, Some("gid://gitlab/Iteration/53"))
        .unwrap();
    spent(&recorded);
}

#[test]
fn a_boards_lists_are_read_and_an_issue_is_moved_onto_one_by_its_label() {
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/boards?per_page=100&page=1",
            json!([]),
            json!([{"id": 2, "name": "Development", "lists": [
                {"id": 21, "label": {"id": 7, "name": "Doing"}, "position": 0},
                {"id": 22, "label": null, "position": 1}]}])
        ),
        rest(
            Some("PUT"),
            "projects/acme%2Fapi/issues/7",
            json!([{"text": ["add_labels", "Doing"]}]),
            issue(7, "seven")
        ),
    ]));
    let boards = gitlab.boards(&me(), "acme/api").unwrap();
    assert_eq!(boards[0].name, "Development");
    let doing = &boards[0].lists[0];
    assert_eq!(doing.label.as_deref(), Some("Doing"));
    assert_eq!(boards[0].lists[1].label, None, "a list with no label");
    gitlab.put_on_list(&me(), "acme/api", 7, doing).unwrap();
    let refused = gitlab.put_on_list(&me(), "acme/api", 7, &boards[0].lists[1]);
    assert!(
        refused.is_err(),
        "a list with no label holds nothing purlis can move onto it"
    );
    spent(&recorded);
}

#[test]
fn a_repos_pipelines_are_read_at_a_ref() {
    let (gitlab, recorded) = over(json!([rest(
        None,
        "projects/acme%2Fapi/pipelines?ref=feature%2Fx&per_page=100&page=1",
        json!([]),
        json!([{"id": 77, "iid": 12, "sha": "6dcb09b5", "ref": "feature/x",
                "status": "success", "web_url": "https://gitlab.com/acme/api/-/pipelines/77"}])
    )]));
    let pipelines = gitlab.pipelines(&me(), "acme/api", "feature/x").unwrap();
    assert_eq!(
        (pipelines[0].id, pipelines[0].status.as_str()),
        (77, "success")
    );
    spent(&recorded);
}

/// A milestone of `acme/api` as GitLab lists it.
fn milestone(iid: u64, title: &str, state: &str, due: Option<&str>) -> Value {
    json!({"id": 4000 + iid, "iid": iid, "project_id": 3, "title": title,
           "description": null, "due_date": due, "start_date": null, "state": state,
           "updated_at": "2026-11-10T09:00:00.000Z", "created_at": "2026-10-01T09:00:00.000Z",
           "expired": false, "web_url": format!("https://gitlab.com/acme/api/-/milestones/{iid}")})
}

/// The issue statistics GitLab answers for milestone `title` of `acme/api`.
fn statistics(title: &str, opened: u64, closed: u64) -> Value {
    rest(
        None,
        &format!(
            "projects/acme%2Fapi/issues_statistics?milestone={}",
            crate::forge::quote(title)
        ),
        json!([]),
        json!({"statistics": {"counts": {"all": opened + closed, "closed": closed, "opened": opened}}}),
    )
}

#[test]
fn a_projects_milestones_are_read_with_their_progress_active_ones_by_default() {
    use crate::forge::backend::MilestoneProgress;
    let mut closed = milestone(1, "M1", "closed", None);
    closed["description"] = json!("The first.");
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/milestones?state=active&per_page=100&page=1",
            json!([]),
            json!([milestone(4, "M4", "active", Some("2026-12-01"))])
        ),
        statistics("M4", 3, 9),
        rest(
            None,
            "projects/acme%2Fapi/milestones?per_page=100&page=1",
            json!([]),
            json!([closed])
        ),
        // A closed milestone is not counted: no `issues_statistics` call is made for it.
    ]));
    let open = gitlab.milestone_progress(&me(), "acme/api", false).unwrap();
    assert!(!open.cut);
    assert_eq!(
        open.listed,
        vec![MilestoneProgress {
            number: 4,
            title: "M4".into(),
            description: String::new(),
            due_on: Some("2026-12-01".into()),
            state: "open".into(),
            open_issues: Some(3),
            closed_issues: Some(9),
            url: "https://gitlab.com/acme/api/-/milestones/4".into(),
            updated_at: "2026-11-10T09:00:00.000Z".into(),
        }]
    );
    let all = gitlab.milestone_progress(&me(), "acme/api", true).unwrap();
    let first = &all.listed[0];
    assert_eq!(
        (
            first.description.as_str(),
            first.due_on.as_deref(),
            first.state.as_str(),
            first.open_issues,
            first.closed_issues
        ),
        ("The first.", None, "closed", None, None)
    );
    spent(&recorded);
}

/// #9553's review: past the first [`MILESTONE_COUNTS`] active milestones, none is counted, so a
/// read makes at most [`milestone_calls`] calls.
///
/// [`MILESTONE_COUNTS`]: crate::forge::backend::MILESTONE_COUNTS
/// [`milestone_calls`]: crate::forge::backend::milestone_calls
#[test]
fn a_projects_milestones_are_read_a_few_pages_at_most_and_say_when_more_were_left() {
    use crate::forge::backend::{MILESTONE_COUNTS, milestone_calls};
    let mut exchanges = Vec::new();
    for page in 1..=3u64 {
        let listed: Vec<Value> = (0..100)
            .map(|i| {
                milestone(
                    page * 100 + i,
                    &format!("M{}", page * 100 + i),
                    "active",
                    None,
                )
            })
            .collect();
        exchanges.push(rest(
            None,
            &format!("projects/acme%2Fapi/milestones?state=active&per_page=100&page={page}"),
            json!([]),
            Value::Array(listed),
        ));
    }
    let counted = u64::try_from(MILESTONE_COUNTS).unwrap();
    for i in 0..counted {
        exchanges.push(statistics(&format!("M{}", 100 + i), 1, 0));
    }
    assert!(exchanges.len() <= milestone_calls(crate::forge::Kind::GitLab));
    let (gitlab, recorded) = over(Value::Array(exchanges));
    let read = gitlab.milestone_progress(&me(), "acme/api", false).unwrap();
    assert_eq!(read.listed.len(), 300);
    assert!(read.cut, "a full last page may have more after it");
    let counts: Vec<_> = read.listed.iter().map(|m| m.open_issues).collect();
    assert_eq!(counts[..MILESTONE_COUNTS], vec![Some(1); MILESTONE_COUNTS]);
    assert!(
        counts[MILESTONE_COUNTS..].iter().all(Option::is_none),
        "past the first counted, none is"
    );
    // No page past the third was asked for: the recording holds none, and every one was spent.
    spent(&recorded);
}

#[test]
fn a_milestones_counts_are_asked_by_its_title_written_as_one_value() {
    let title = "v2.0 & beyond/next";
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/milestones?state=active&per_page=100&page=1",
            json!([]),
            json!([milestone(7, title, "active", None)])
        ),
        rest(
            None,
            "projects/acme%2Fapi/issues_statistics?milestone=v2.0%20%26%20beyond%2Fnext",
            json!([]),
            json!({"statistics": {"counts": {"all": 5, "closed": 1, "opened": 4}}})
        ),
    ]));
    let read = gitlab.milestone_progress(&me(), "acme/api", false).unwrap();
    assert_eq!(read.listed[0].title, title);
    assert_eq!(
        (read.listed[0].open_issues, read.listed[0].closed_issues),
        (Some(4), Some(1))
    );
    spent(&recorded);
}

/// #9553's review: **a milestone whose own count fails has none**, and the read goes on: the
/// others keep theirs.
#[test]
fn a_milestone_whose_count_fails_has_none_and_the_rest_are_counted() {
    let mut failed = statistics("M1", 0, 0);
    failed["reply"] = json!({"code": 1, "out": "{\"message\":\"500 Internal Server Error\"}",
                                 "err": "glab: 500 Internal Server Error (HTTP 500)",
                                 "status": 500});
    let (gitlab, recorded) = over(json!([
        rest(
            None,
            "projects/acme%2Fapi/milestones?state=active&per_page=100&page=1",
            json!([]),
            json!([
                milestone(1, "M1", "active", None),
                milestone(2, "M2", "active", None)
            ])
        ),
        failed,
        statistics("M2", 2, 5),
    ]));
    let read = gitlab.milestone_progress(&me(), "acme/api", false).unwrap();
    let counts: Vec<_> = read
        .listed
        .iter()
        .map(|m| (m.title.as_str(), m.open_issues, m.closed_issues))
        .collect();
    assert_eq!(counts, [("M1", None, None), ("M2", Some(2), Some(5))]);
    spent(&recorded);
}

/// Issue `iid` of `acme/api` in `state` (`opened` or `closed`), last changed at `at`, as the
/// issues listing answers it.
fn changed(iid: u64, state: &str, at: &str) -> Value {
    let mut row = issue(iid, &format!("#{iid}"));
    row["state"] = json!(state);
    row["updated_at"] = json!(at);
    row["references"] = json!({"full": format!("acme/api#{iid}")});
    row["assignees"] = json!([]);
    row
}

/// The listing page `GET projects/acme%2Fapi/issues` answers for `state` from `after`.
fn listing(state: &str, after: Option<&str>, page: u32, rows: Vec<Value>) -> Value {
    let after = after
        .map(|at| format!("&updated_after={}", crate::forge::quote(at)))
        .unwrap_or_default();
    rest(
        None,
        &format!(
            "projects/acme%2Fapi/issues?state={state}&order_by=updated_at&sort=asc&scope=all{after}&per_page=100&page={page}"
        ),
        json!([]),
        Value::Array(rows),
    )
}

/// `count` open items numbered from `first`, all changed at the one millisecond `at`.
fn at_once(first: u64, count: u64, at: &str) -> Vec<Value> {
    (first..first + count)
        .map(|n| changed(n, "opened", at))
        .collect()
}

/// A full page: a hundred items numbered from `first`, in `state`, changed a minute apart
/// from `start`, each at its own millisecond.
fn hundred(first: u64, state: &str, start: &str) -> Vec<Value> {
    let start: jiff::Timestamp = start.parse().unwrap();
    (0..100)
        .map(|i| {
            let at = start + jiff::SignedDuration::from_mins(i);
            changed(first + i as u64, state, &at.to_string())
        })
        .collect()
}

fn numbers(page: &ItemPage) -> Vec<u64> {
    page.items
        .iter()
        .map(|item| {
            let (_, n) = item.key.as_str().rsplit_once('#').unwrap();
            n.parse().unwrap()
        })
        .collect()
}

fn listed(gitlab: &GitLab, since: Since<'_>) -> ItemPage {
    use crate::forge::WorkItems;
    WorkItems::list(gitlab, &me(), "acme/api", since).unwrap()
}

fn first_fill() -> Since<'static> {
    Since::First {
        now: "2026-12-09T00:00:00Z".parse().unwrap(),
    }
}

/// Ruling P5 on GitLab: a first fill reads the open issues changed before the cut-off, then
/// everything changed since it, to the millisecond GitLab says, and stops after five pages,
/// saying there is more, with a cursor to go on from.
#[test]
fn a_first_fill_reads_open_items_then_what_changed_since_its_cut_off_and_stops_at_its_bound() {
    let cutoff = "2026-09-10T00:00:00Z";
    let (gitlab, recorded) = over(json!([
        listing(
            "opened",
            None,
            1,
            hundred(1, "opened", "2026-01-01T00:00:00.250Z")
        ),
        listing(
            "opened",
            Some("2026-01-01T01:39:00.25Z"),
            1,
            vec![
                changed(100, "opened", "2026-01-01T01:39:00.250Z"),
                changed(200, "opened", "2026-09-20T00:00:00.125Z"),
            ]
        ),
        listing(
            "all",
            Some(cutoff),
            1,
            hundred(1000, "closed", "2026-09-10T00:00:00.5Z")
        ),
        listing(
            "all",
            Some("2026-09-10T01:39:00.5Z"),
            1,
            hundred(1099, "closed", "2026-09-10T01:39:00.5Z")
        ),
        listing(
            "all",
            Some("2026-09-10T03:18:00.5Z"),
            1,
            hundred(1198, "closed", "2026-09-10T03:18:00.5Z")
        ),
    ]));
    let page = listed(&gitlab, first_fill());
    spent(&recorded);
    assert!(page.more, "five full pages leave more to read");
    assert_eq!(page.cursor, "2026-09-10T04:57:00.5Z");
    let read = numbers(&page);
    // Each item once, though a page starts on the item the page before ended on; the open item
    // changed after the cut-off is read with what changed since.
    assert_eq!(read.len(), 100 + 298);
    assert_eq!(read[99..101], [100, 1000]);
    assert!(
        !read.contains(&200),
        "not yet: it changed after the cut-off"
    );
    assert_eq!(
        page.items[0].updated_at.to_string(),
        "2026-01-01T00:00:00.25Z"
    );
    // The fill goes on from that cursor, and reads only what changed since.
    let (gitlab, recorded) = over(json!([listing(
        "all",
        Some("2026-09-10T04:57:00.5Z"),
        1,
        vec![
            changed(1297, "closed", "2026-09-10T04:57:00.500Z"),
            changed(200, "opened", "2026-09-20T00:00:00.125Z"),
        ]
    )]));
    let rest = listed(&gitlab, Since::Cursor(&page.cursor));
    spent(&recorded);
    assert_eq!(
        (numbers(&rest), rest.cursor.as_str(), rest.more),
        (vec![1297, 200], "2026-09-20T00:00:00.125Z", false)
    );
}

/// A later poll asks only for what changed since its cursor, open and closed alike, with each
/// item's labels, milestone and assignees; a poll that finds nothing keeps its cursor.
#[test]
fn a_later_poll_reads_only_what_changed_since_its_cursor() {
    let since = "2026-12-01T00:00:00Z";
    let mut seven = changed(7, "closed", "2026-12-02T10:00:00.001Z");
    seven["milestone"] = json!({"id": 51, "iid": 4, "title": "M4", "state": "active",
                                "due_date": "2026-12-01"});
    seven["assignees"] = json!([{"username": "octocat"}]);
    let (gitlab, recorded) = over(json!([
        listing(
            "all",
            Some(since),
            1,
            vec![seven, changed(3, "opened", "2026-12-03T11:30:00.999Z")]
        ),
        listing("all", Some("2026-12-03T11:30:00.999Z"), 1, vec![]),
    ]));
    let page = listed(&gitlab, Since::Cursor(since));
    assert_eq!(numbers(&page), [7, 3]);
    let seven = &page.items[0];
    assert_eq!(seven.state, crate::work::State::Closed);
    assert_eq!(seven.labels, ["bug"]);
    assert_eq!(seven.assignees, ["octocat"]);
    assert_eq!(
        seven.milestone.as_ref().map(|m| (m.title.as_str(), m.due)),
        Some(("M4", Some(jiff::civil::date(2026, 12, 1))))
    );
    assert_eq!(seven.url, "https://gitlab.com/acme/api/-/issues/7");
    assert_eq!(
        (page.cursor.as_str(), page.more),
        ("2026-12-03T11:30:00.999Z", false)
    );
    let quiet = listed(&gitlab, Since::Cursor(&page.cursor));
    assert_eq!(
        (quiet.items.len(), quiet.cursor.as_str(), quiet.more),
        (0, "2026-12-03T11:30:00.999Z", false)
    );
    spent(&recorded);
    let refused =
        crate::forge::WorkItems::list(&gitlab, &me(), "acme/api", Since::Cursor("not a cursor"))
            .unwrap_err();
    assert!(
        refused.to_string().contains("no cursor purlis wrote"),
        "{refused}"
    );
}

/// A hundred items or more that GitLab changed at the one millisecond fill a page and spill
/// into the next: a call whose pages run out between the two goes on at that time's second
/// page, not at its first again.
#[test]
fn a_cut_inside_a_crowded_millisecond_goes_on_at_its_next_page() {
    let at = "2026-12-01T12:00:00.042Z";
    let mut pages = vec![];
    let mut from = "2026-12-01T00:00:00Z".to_string();
    for n in 0..4u64 {
        let mut rows = hundred(1 + 100 * n, "opened", &from);
        if n == 3 {
            rows[99] = changed(400, "opened", at);
        }
        let next = rows[99]["updated_at"].as_str().unwrap().to_string();
        let next: jiff::Timestamp = next.parse().unwrap();
        pages.push(listing("all", Some(&from), 1, rows));
        from = next.to_string();
    }
    let mut crowded = vec![changed(400, "opened", at)];
    crowded.extend(at_once(1000, 99, at));
    pages.push(listing("all", Some(at), 1, crowded));
    let (gitlab, recorded) = over(Value::Array(pages));
    let page = listed(&gitlab, Since::Cursor("2026-12-01T00:00:00Z"));
    spent(&recorded);
    assert!(page.more);
    assert_eq!(page.cursor, format!("{at} p2"));
    let (gitlab, recorded) = over(json!([listing("all", Some(at), 2, at_once(1099, 30, at))]));
    let rest = listed(&gitlab, Since::Cursor(&page.cursor));
    spent(&recorded);
    assert_eq!(numbers(&rest), (1099..1129).collect::<Vec<_>>());
    assert_eq!((rest.cursor.as_str(), rest.more), (at, false));
}

/// #9387's review, the GitLab twin of GitHub's test through the shared walk: a first fill cut
/// among the open items inside a crowded millisecond (`open <from> <cut-off> p<n>`) goes on at
/// page `n` of it, and once the open items run out, reads everything since the cut-off from
/// its own first page: the open walk's page is never carried across the switch to `all`.
#[test]
fn an_open_cursor_with_a_page_resumes_there_and_reads_all_from_its_first_page() {
    let from = "2025-01-01T08:15:00.042Z";
    let cutoff = "2026-09-10T00:00:00Z";
    let (gitlab, recorded) = over(json!([
        // Page 3 of the open items changed at that millisecond: the rest of them, then one
        // changed after the cut-off, where the open walk ends.
        listing(
            "opened",
            Some(from),
            3,
            vec![
                changed(301, "opened", from),
                changed(302, "opened", "2026-01-01T00:00:00.000Z"),
                changed(303, "opened", "2026-10-01T00:00:00.000Z"),
            ]
        ),
        // Everything changed since the cut-off, from page 1.
        listing(
            "all",
            Some(cutoff),
            1,
            vec![changed(303, "opened", "2026-10-01T00:00:00.000Z")]
        ),
    ]));
    let cursor = format!("open {from} {cutoff} p3");
    let page = listed(&gitlab, Since::Cursor(&cursor));
    spent(&recorded);
    assert_eq!(
        (numbers(&page), page.cursor.as_str(), page.more),
        (vec![301, 302, 303], "2026-10-01T00:00:00Z", false)
    );
}

/// Five hundred items or more changed at one millisecond fill every page a call may ask: the
/// next call reads on from the page after them, among the open items of a first fill too, so
/// the listing moves and ends rather than reading the same five pages for ever.
#[test]
fn five_hundred_items_at_one_millisecond_are_read_across_calls() {
    let at = "2026-12-01T12:00:00.042Z";
    let pages: Vec<Value> = (0..5u32)
        .map(|p| {
            listing(
                "all",
                Some(at),
                p + 1,
                at_once(1 + 100 * u64::from(p), 100, at),
            )
        })
        .collect();
    let (gitlab, recorded) = over(Value::Array(pages));
    let page = listed(&gitlab, Since::Cursor(at));
    spent(&recorded);
    assert_eq!(numbers(&page), (1..=500).collect::<Vec<_>>());
    assert_eq!(
        (page.cursor.as_str(), page.more),
        (&*format!("{at} p6"), true)
    );
    let (gitlab, recorded) = over(json!([listing("all", Some(at), 6, at_once(501, 20, at))]));
    let rest = listed(&gitlab, Since::Cursor(&page.cursor));
    spent(&recorded);
    assert_eq!(
        (rest.items.len(), rest.cursor.as_str(), rest.more),
        (20, at, false)
    );
    // Among a first fill's open items, cut at that time, the cursor keeps the page as well.
    let at = "2026-03-01T12:00:00.042Z";
    let pages: Vec<Value> = (0..5u32)
        .map(|p| {
            let after = (p > 0).then_some(at);
            let page = if p == 0 { 1 } else { p };
            let mut rows = at_once(1 + 100 * u64::from(p), 100, at);
            if p == 1 {
                rows[0] = changed(100, "opened", at);
            }
            listing("opened", after, page, rows)
        })
        .collect();
    let (gitlab, recorded) = over(Value::Array(pages));
    let page = listed(&gitlab, first_fill());
    spent(&recorded);
    assert_eq!(
        (page.cursor.as_str(), page.more),
        (&*format!("open {at} 2026-09-10T00:00:00Z p5"), true)
    );
}

/// A row purlis cannot key is left out and counted, and the rest of the listing is read; a row
/// with no time it changed fails the listing, which could not say where to go on from.
#[test]
fn a_row_with_no_reference_to_key_it_by_is_skipped_and_counted() {
    let since = "2026-12-01T00:00:00Z";
    let mut odd = changed(4, "opened", "2026-12-01T08:00:00.000Z");
    odd["references"] = json!(null);
    let (gitlab, recorded) = over(json!([listing(
        "all",
        Some(since),
        1,
        vec![odd, changed(5, "opened", "2026-12-01T09:00:00.000Z")]
    )]));
    let page = listed(&gitlab, Since::Cursor(since));
    spent(&recorded);
    assert_eq!((numbers(&page), page.skipped), (vec![5], 1));
    assert_eq!(page.cursor, "2026-12-01T09:00:00Z");
    let mut timeless = changed(6, "opened", "2026-12-01T08:00:00.000Z");
    timeless["updated_at"] = json!(null);
    let (gitlab, _) = over(json!([listing("all", Some(since), 1, vec![timeless])]));
    let refused = crate::forge::WorkItems::list(&gitlab, &me(), "acme/api", Since::Cursor(since))
        .unwrap_err();
    assert!(
        refused.to_string().contains("no time it changed"),
        "{refused}"
    );
}
