// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::Kind;
use crate::forge::pr::{Mergeable, Request as Pull, State};
use crate::reposmodel::Checks;

fn pull(number: u64, state: State) -> Pull {
    Pull {
        number,
        url: format!("https://github.com/o/r/pull/{number}"),
        state,
        head: "a".repeat(40),
        base: Some("main".to_owned()),
        mergeable: Mergeable::Unknown,
    }
}

/// **An open request said by its number alone** knows nothing of how it merges or of its checks
/// (M2, D28.32): what a test or a caller that only has the number builds.
#[test]
fn an_open_request_by_its_number_alone_says_nothing_of_how_it_merges() {
    assert_eq!(
        Request::open(12),
        Request::Open {
            number: 12,
            mergeable: crate::forge::pr::Mergeable::Unknown,
            checks: crate::reposmodel::Checks::None,
        }
    );
}

#[test]
fn an_open_request_carries_its_number_and_no_request_reads_none() {
    // Dormancy needs to tell an open request from none (design §6.1, R-269).
    assert_eq!(
        answered(Kind::GitHub, Ok(Some(pull(8005, State::Open)))),
        Request::Open {
            number: 8005,
            mergeable: Mergeable::Unknown,
            checks: Checks::None,
        }
    );
    // An open request carries how it merges as its forge answered (M2, R-287, D28.32): the
    // checks are not read by `by_head`, so they say nothing.
    let conflicting = Pull {
        mergeable: Mergeable::Conflicts,
        ..pull(8006, State::Open)
    };
    assert_eq!(
        answered(Kind::GitLab, Ok(Some(conflicting))),
        Request::Open {
            number: 8006,
            mergeable: Mergeable::Conflicts,
            checks: Checks::None,
        }
    );
    assert_eq!(answered(Kind::GitHub, Ok(None)), Request::None);

    // A merged and a closed request read as before, with the ref their forge keeps the head at.
    assert_eq!(
        answered(
            Kind::GitHub,
            Ok(Some(pull(7, State::Merged { commit: None })))
        ),
        Request::Merged {
            number: 7,
            head: "a".repeat(40),
            head_ref: "refs/pull/7/head".to_owned(),
            base: Some("main".to_owned()),
        }
    );
    assert_eq!(
        answered(Kind::GitLab, Ok(Some(pull(9, State::Closed)))),
        Request::Closed {
            number: 9,
            head: "a".repeat(40),
            head_ref: "refs/merge-requests/9/head".to_owned(),
        }
    );
    assert_eq!(
        answered(
            Kind::GitHub,
            Err(crate::forge::ForgeError::new("offline".to_owned()))
        ),
        Request::Unasked("offline".to_owned())
    );
}

/// A backend over one recorded answer to `path`.
fn over(kind: Kind, path: &str, out: serde_json::Value) -> Box<dyn crate::forge::ForgeBackend> {
    let text = serde_json::json!({"source": "a test's answer", "exchanges": [
        {"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
         "reply": {"code": 0, "out": out.to_string()}}]});
    let recorded =
        std::sync::Arc::new(crate::forge::recorded::Recorded::parse(&text.to_string()).unwrap());
    crate::forge::Forge::default_of(kind).backend_over(recorded)
}

#[test]
fn each_forge_reads_the_base_a_request_merged_into() {
    // R-065: GitHub's `base.ref`, GitLab's `target_branch`.
    let head = "b".repeat(40);
    let github = over(
        Kind::GitHub,
        "repos/acme/api/pulls?state=all&head=acme:lane&per_page=1",
        serde_json::json!([{"number": 7, "html_url": "https://github.com/acme/api/pull/7",
            "state": "closed", "merged_at": "2026-11-30T09:00:00Z",
            "head": {"sha": head, "ref": "lane", "repo": {"full_name": "acme/api"}},
            "base": {"ref": "release"}}]),
    );
    let asked = github
        .by_head(&crate::forge::Caller::command(), "acme/api", "lane")
        .unwrap();
    assert_eq!(
        answered(Kind::GitHub, Ok(asked)),
        Request::Merged {
            number: 7,
            head: head.clone(),
            head_ref: "refs/pull/7/head".to_owned(),
            base: Some("release".to_owned()),
        }
    );
    let gitlab = over(
        Kind::GitLab,
        "projects/acme%2Fapi/merge_requests?source_branch=lane&state=all&per_page=100",
        serde_json::json!([{"iid": 9, "web_url": "https://gitlab.com/acme/api/-/merge_requests/9",
            "state": "merged", "sha": head, "source_project_id": 1, "target_project_id": 1,
            "target_branch": "release"}]),
    );
    let asked = gitlab
        .by_head(&crate::forge::Caller::command(), "acme/api", "lane")
        .unwrap();
    assert_eq!(
        answered(Kind::GitLab, Ok(asked)),
        Request::Merged {
            number: 9,
            head,
            head_ref: "refs/merge-requests/9/head".to_owned(),
            base: Some("release".to_owned()),
        }
    );
}
