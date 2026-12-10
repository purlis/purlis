// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! GitLab's issue links and project search on the chat's own project (G9b-G, part of #7795;
//! rows 33 and 12 of `docs/research/forge-route-gitlab-gaps.md`), carried with GitHub's bounds:
//!
//! - **An issue link** is GitHub's sub-issue and blocked-by write: an update of the issue its
//!   path names ([`Class::IssueWrite`]), only when the issue it links to is in the same recorded
//!   project. A link to another project's issue is refused as GitHub refuses another repo's
//!   issue. Reading an issue's links and removing one stay refused: each names the other side by
//!   GitLab's link id alone, which the route can't place, and a read of the links returns the
//!   titles of whatever issues they point at, as GitHub's sub-issue read would.
//! - **Project search** is GitHub's `search/issues` and `search/commits`: issues, merge requests
//!   or commits of the recorded project ([`Class::ApiRead`]). A search of any other scope, with a
//!   key the route does not know, or of a group or the whole instance, is refused.

use purlis_core::forge::proxy::{Class, Outcome, Refusal};

use crate::support::forge_proxy::{Scene, is_refused};

/// `group/proj` on gitlab.com is the chat's own project, with GitLab's id 42.
const OWN: &str = "/api/v4/projects/42";

fn send(s: &Scene, method: &str, target: &str, body: serde_json::Value) -> Outcome {
    let body = if body.is_null() {
        Vec::new()
    } else {
        body.to_string().into_bytes()
    };
    s.send(method, "gitlab.com", target, &body)
}

fn link(s: &Scene, issue: &str, body: serde_json::Value) -> Outcome {
    send(s, "POST", &format!("{issue}/issues/5/links"), body)
}

fn search(s: &Scene, query: &str) -> Outcome {
    send(
        s,
        "GET",
        &format!("{OWN}/search?{query}"),
        serde_json::Value::Null,
    )
}

#[test]
fn an_issue_link_within_the_chats_own_project_is_carried_as_an_issue_update() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for project in [
        serde_json::json!(42),
        serde_json::json!("42"),
        serde_json::json!("group/proj"),
    ] {
        for iid in [serde_json::json!(7), serde_json::json!("7")] {
            for link_type in [
                None,
                Some("relates_to"),
                Some("blocks"),
                Some("is_blocked_by"),
            ] {
                let mut body =
                    serde_json::json!({ "target_project_id": project, "target_issue_iid": iid });
                if let Some(t) = link_type {
                    body["link_type"] = t.into();
                }
                for issue in [OWN, "/api/v4/projects/group%2Fproj"] {
                    match link(&s, issue, body.clone()) {
                        Outcome::Forward(allowed) => {
                            assert_eq!(allowed.class, Class::IssueWrite, "{issue} {body}")
                        }
                        other => panic!("{issue} {body}: not carried: {other:?}"),
                    }
                }
            }
        }
    }
}

#[test]
fn an_issue_link_to_another_project_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for project in [
        serde_json::json!(43),
        serde_json::json!("43"),
        serde_json::json!("group/other"),
        serde_json::json!("other/proj"),
        serde_json::json!("group%2Fproj"),
        serde_json::json!("group/proj/sub"),
    ] {
        let body = serde_json::json!({ "target_project_id": project, "target_issue_iid": 7 });
        let out = link(&s, OWN, body.clone());
        assert!(is_refused(&out, Refusal::OtherRepo), "{body}: {out:?}");
    }
    // A link written on another project's issue is that project's write.
    let out = link(
        &s,
        "/api/v4/projects/group%2Fother",
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7 }),
    );
    assert!(is_refused(&out, Refusal::OtherRepo), "{out:?}");
}

#[test]
fn an_issue_link_with_an_odd_body_is_refused_as_malformed() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for body in [
        serde_json::json!({}),
        serde_json::json!({ "target_project_id": 42 }),
        serde_json::json!({ "target_issue_iid": 7 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 0 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": -7 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7.5 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": "07" }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": " 7" }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": "0x7" }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": [7] }),
        serde_json::json!({ "target_project_id": [42], "target_issue_iid": 7 }),
        serde_json::json!({ "target_project_id": null, "target_issue_iid": 7 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7, "link_type": "duplicates" }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7, "link_type": "Blocks" }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7, "link_type": 1 }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7, "link_type": null }),
        serde_json::json!({ "target_project_id": 42, "target_issue_iid": 7, "confidential": true }),
        serde_json::json!([{ "target_project_id": 42, "target_issue_iid": 7 }]),
        serde_json::Value::Null,
    ] {
        let out = link(&s, OWN, body.clone());
        assert!(
            is_refused(&out, Refusal::MalformedRequest),
            "{body}: {out:?}"
        );
    }
    // A link written in a query, or with a form, is not read.
    let out = send(
        &s,
        "POST",
        &format!("{OWN}/issues/5/links?target_project_id=42&target_issue_iid=7"),
        serde_json::Value::Null,
    );
    assert!(is_refused(&out, Refusal::MalformedRequest), "{out:?}");
    let out = s.send_typed(
        "gitlab.com",
        &format!("{OWN}/issues/5/links"),
        "application/x-www-form-urlencoded",
        b"target_project_id=42&target_issue_iid=7",
    );
    assert!(is_refused(&out, Refusal::MalformedRequest), "{out:?}");
}

#[test]
fn an_issue_links_read_and_removal_stay_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for (method, target) in [
        ("GET", format!("{OWN}/issues/5/links")),
        ("GET", format!("{OWN}/issues/5/links/9")),
        ("DELETE", format!("{OWN}/issues/5/links/9")),
        ("PUT", format!("{OWN}/issues/5/links/9")),
    ] {
        let out = send(&s, method, &target, serde_json::Value::Null);
        assert!(
            is_refused(&out, Refusal::NotOnList),
            "{method} {target}: {out:?}"
        );
    }
}

#[test]
fn a_project_search_of_issues_merge_requests_or_commits_is_carried_as_a_read() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for query in [
        "scope=issues&search=flaky",
        "scope=issues&search=flaky&state=opened&confidential=false",
        "scope=merge_requests&search=flaky&order_by=created_at&sort=desc",
        "scope=commits&search=fix&ref=main&page=2&per_page=50",
    ] {
        match search(&s, query) {
            Outcome::Forward(allowed) => assert_eq!(allowed.class, Class::ApiRead, "{query}"),
            other => panic!("{query}: not carried: {other:?}"),
        }
    }
}

#[test]
fn a_project_search_of_another_scope_or_with_an_unknown_key_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for query in [
        "scope=blobs&search=x",
        "scope=wiki_blobs&search=x",
        "scope=notes&search=x",
        "scope=milestones&search=x",
        "scope=users&search=x",
        "scope=projects&search=x",
        "scope=Issues&search=x",
        "scope=issues&scope=blobs&search=x",
        "scope=issues&search=x&search_type=advanced",
        "scope=issues&search=x&fields[]=title",
        "Scope=blobs&search=x",
        "scope=issues&search=x&render_html=true",
    ] {
        let out = search(&s, query);
        assert!(is_refused(&out, Refusal::NotOnList), "{query}: {out:?}");
    }
    let out = search(&s, "scope=issues&search=x&sudo=root");
    assert!(matches!(out, Outcome::Refused(_)), "{out:?}");
}

#[test]
fn a_group_or_instance_wide_search_or_another_projects_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for target in [
        "/api/v4/search?scope=issues&search=x",
        "/api/v4/search?scope=projects&search=x",
        "/api/v4/groups/7/search?scope=issues&search=x",
        "/api/v4/groups/group/search?scope=issues&search=x",
    ] {
        let out = send(&s, "GET", target, serde_json::Value::Null);
        assert!(is_refused(&out, Refusal::NotOnList), "{target}: {out:?}");
    }
    let out = send(
        &s,
        "GET",
        "/api/v4/projects/group%2Fother/search?scope=issues&search=x",
        serde_json::Value::Null,
    );
    assert!(is_refused(&out, Refusal::OtherRepo), "{out:?}");
}
