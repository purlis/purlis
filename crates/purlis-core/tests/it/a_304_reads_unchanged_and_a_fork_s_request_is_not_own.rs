// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What `recently_closed` answers on each backend** (R-211; design §4.1, C21): a `304` is
//! `Unchanged`, every other answer is the list, and only a request from the repo itself is
//! `own`. A fork's request and a deleted fork's are not, on GitHub by the head repository and
//! on GitLab by project. A read that fails or cannot be read is an error, never an
//! empty list: "nothing closed" is an answer only the forge gives.
//!
//! Each backend is asked over the recorded transport, with the replies written here.

use std::sync::Arc;

use purlis_core::forge::pr::Asking;
use purlis_core::forge::pr::{Closed, Polled};
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{Caller, Forge, ForgeBackend, Kind};
use serde_json::{Value, json};

const GITHUB_PATH: &str =
    "repos/acme/api/pulls?state=closed&sort=updated&direction=desc&per_page=100";
const GITLAB_PATH: &str =
    "projects/acme%2Fapi/merge_requests?state=all&order_by=updated_at&sort=desc&per_page=100";

fn over(kind: Kind, path: &str, replies: Vec<Value>) -> Box<dyn ForgeBackend> {
    let exchanges: Vec<Value> = replies
        .into_iter()
        .map(|reply| {
            json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
                   "reply": reply})
        })
        .collect();
    let text = json!({"source": "written here", "exchanges": exchanges}).to_string();
    Forge::default_of(kind).backend_over(Arc::new(Recorded::parse(&text).unwrap()))
}

fn answered(out: Value) -> Value {
    json!({"code": 0, "out": out.to_string(), "err": "", "status": 200})
}

fn closed(number: u64, head_ref: &str, own: bool, updated_at: &str) -> Closed {
    Closed {
        number,
        head_ref: head_ref.into(),
        own,
        updated_at: updated_at.parse().unwrap(),
    }
}

fn caller() -> Caller {
    Caller::command()
}

/// A GitHub pull request into `acme/api` from `branch` of the repo `head` names, or of none.
fn pull(number: u64, branch: &str, head: Value, merged: bool) -> Value {
    json!({"number": number, "state": "closed",
           "updated_at": format!("2026-11-30T10:00:{number:02}Z"),
           "merged_at": if merged { json!("2026-11-30T09:00:00Z") } else { Value::Null },
           "head": {"ref": branch, "sha": "6dcb09b5b57875f334f61aebed695e2e4193db5e", "repo": head},
           "base": {"ref": "main", "repo": {"full_name": "acme/api", "owner": {"login": "acme"}}}})
}

/// A GitLab merge request into project 1 from `branch` of project `source`.
fn mr(iid: u64, branch: &str, source: Value, state: &str) -> Value {
    json!({"iid": iid, "state": state, "source_branch": branch,
           "updated_at": format!("2026-11-30T10:00:{iid:02}.000Z"),
           "source_project_id": source, "target_project_id": 1,
           "sha": "6dcb09b5b57875f334f61aebed695e2e4193db5e"})
}

#[test]
fn a_304_reads_unchanged_and_a_fork_s_request_is_not_own() {
    purlis_core::unsteered!();
    // GitHub: the repo's own, a fork's (another owner's repo), a deleted fork's (no repo) and
    // one from another repo of the same owner.
    let page = json!([
        pull(
            3,
            "own",
            json!({"full_name": "acme/api", "owner": {"login": "acme"}}),
            true
        ),
        pull(
            2,
            "forked",
            json!({"full_name": "hubot/api", "owner": {"login": "hubot"}}),
            true
        ),
        pull(1, "gone", Value::Null, false),
        // A fork inside the repo's own organisation: its branch is not in acme/api either.
        pull(
            4,
            "same-owner",
            json!({"full_name": "acme/api-fork", "owner": {"login": "acme"}}),
            true
        ),
    ]);
    let github = over(
        Kind::GitHub,
        GITHUB_PATH,
        vec![
            answered(page),
            json!({"code": 0, "out": "", "err": "", "status": 304}),
        ],
    );
    assert_eq!(
        github.recently_closed(&caller(), "acme/api", Asking::IfChanged),
        Ok(Polled::Changed(vec![
            closed(3, "own", true, "2026-11-30T10:00:03Z"),
            closed(2, "forked", false, "2026-11-30T10:00:02Z"),
            closed(1, "gone", false, "2026-11-30T10:00:01Z"),
            closed(4, "same-owner", false, "2026-11-30T10:00:04Z"),
        ]))
    );
    assert_eq!(
        github.recently_closed(&caller(), "acme/api", Asking::IfChanged),
        Ok(Polled::Unchanged),
        "a 304 is unchanged"
    );

    // GitLab: the project's own, a fork's (another project) and a deleted fork's (no project).
    // An open one is not closed, and is left out.
    let page = json!([
        mr(4, "open", json!(1), "opened"),
        mr(3, "own", json!(1), "merged"),
        mr(2, "forked", json!(9), "merged"),
        mr(1, "gone", Value::Null, "closed"),
    ]);
    let gitlab = over(
        Kind::GitLab,
        GITLAB_PATH,
        vec![
            answered(page),
            json!({"code": 0, "out": "", "err": "", "status": 304}),
        ],
    );
    assert_eq!(
        gitlab.recently_closed(&caller(), "acme/api", Asking::IfChanged),
        Ok(Polled::Changed(vec![
            closed(3, "own", true, "2026-11-30T10:00:03Z"),
            closed(2, "forked", false, "2026-11-30T10:00:02Z"),
            closed(1, "gone", false, "2026-11-30T10:00:01Z"),
        ]))
    );
    assert_eq!(
        gitlab.recently_closed(&caller(), "acme/api", Asking::IfChanged),
        Ok(Polled::Unchanged),
        "a 304 is unchanged"
    );
}

#[test]
fn a_closed_list_that_failed_or_cannot_be_read_is_an_error_never_nothing_closed() {
    purlis_core::unsteered!();
    for (kind, path) in [(Kind::GitHub, GITHUB_PATH), (Kind::GitLab, GITLAB_PATH)] {
        let refused = json!({"code": 1, "out": "", "err": "HTTP 502", "status": 502});
        let not_a_list = answered(json!({"message": "Not Found"}));
        let no_branch = answered(json!([{"number": 1, "iid": 1, "state": "closed",
                                         "updated_at": "2026-11-30T10:00:00Z"}]));
        let no_time = answered(json!([{"number": 1, "iid": 1, "state": "closed",
                                       "head": {"ref": "b"}, "source_branch": "b",
                                       "base": {"repo": {"full_name": "acme/api"}},
                                       "target_project_id": 1}]));
        let malformed = json!({"code": 0, "out": "[{", "err": "", "status": 200});
        for reply in [refused, not_a_list, no_branch, no_time, malformed] {
            let backend = over(kind, path, vec![reply.clone()]);
            let answer = backend.recently_closed(&caller(), "acme/api", Asking::IfChanged);
            assert!(answer.is_err(), "{kind:?}: {reply} read as {answer:?}");
        }
        // Malformed JSON is said as every read says it, with what came first (#6960).
        let backend = over(
            kind,
            path,
            vec![json!({"code": 0, "out": "[{", "err": "",
                                                    "status": 200})],
        );
        let said = backend
            .recently_closed(&caller(), "acme/api", Asking::IfChanged)
            .unwrap_err()
            .to_string();
        assert!(
            said.contains("answered malformed JSON") && said.contains("its first line: \"[{\""),
            "{kind:?}: {said}"
        );
        // Nothing recorded at all: the transport has no answer, and that is no list either.
        let nothing = over(kind, path, Vec::new());
        assert!(
            nothing
                .recently_closed(&caller(), "acme/api", Asking::IfChanged)
                .is_err()
        );
    }
}

#[test]
fn a_github_repo_named_without_its_owner_is_an_error_and_asks_nothing() {
    purlis_core::unsteered!();
    // Were the path read as owner "acme" and an empty name, this is what would be asked.
    let backend = over(
        Kind::GitHub,
        "repos/acme//pulls?state=closed&sort=updated&direction=desc&per_page=100",
        vec![answered(json!([]))],
    );
    for path in ["acme", "acme/", "/api"] {
        let answer = backend.recently_closed(&caller(), path, Asking::IfChanged);
        assert!(answer.is_err(), "{path:?} read as {answer:?}");
    }
}
