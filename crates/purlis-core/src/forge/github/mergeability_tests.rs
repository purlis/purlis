// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `Requests::open_mergeability` on GitHub (#8855, R-287): one GraphQL read for every open pull
//! request of a repo, each one's `mergeable` word read as purlis's `Mergeable`.

use std::sync::Arc;

use serde_json::{Value, json};

use super::graphql::open_mergeability;
use crate::forge::backend::Caller;
use crate::forge::pr::{Mergeable, Merging, OPEN_MERGEABILITY_LISTED};
use crate::forge::recorded::Recorded;
use crate::forge::{Forge, ForgeBackend, Kind};

/// A GitHub backend that answers the one `OpenMergeability` read of `acme/api` with `out`.
fn over(out: &Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
    let exchange = json!({"call": {"endpoint": "graphql",
                                   "fields": [{"text": ["query", open_mergeability::QUERY]},
                                              {"text": ["owner", "acme"]},
                                              {"text": ["name", "api"]},
                                              {"typed": ["first", OPEN_MERGEABILITY_LISTED.to_string()]}]},
                          "reply": {"code": 0, "out": out.to_string()}});
    let text = json!({"source": "GitHub GraphQL schema", "exchanges": [exchange]});
    let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
    (backend, recorded)
}

/// **Every open request's mergeability is one read** (#8855): GitHub's `MERGEABLE` is Clean,
/// `CONFLICTING` Conflicts, and `UNKNOWN`, a word purlis does not know, or none, is Unknown.
/// Each one's head is the commit GitHub named, where it is a whole commit id, lowercased, and
/// the read lists at most [`OPEN_MERGEABILITY_LISTED`], asked as a typed `first`.
#[test]
fn every_open_request_s_mergeability_is_one_read() {
    let sha = "1111111111111111111111111111111111111111";
    let (github, recorded) = over(&json!({"data": {"repository": {"pullRequests": {"nodes": [
        {"number": 7, "mergeable": "MERGEABLE", "headRefOid": sha},
        {"number": 8, "mergeable": "CONFLICTING", "headRefOid": sha.to_uppercase()},
        {"number": 9, "mergeable": "UNKNOWN", "headRefOid": "1111"},
        {"number": 10, "mergeable": "SOMETHING_NEW", "headRefOid": null},
        {"number": 11, "mergeable": null}
    ]}}}}));
    let said = github
        .open_mergeability(&Caller::command(), "acme/api")
        .unwrap();
    let merging = |number, mergeable, head: Option<&str>| Merging {
        number,
        mergeable,
        head: head.map(str::to_owned),
    };
    assert_eq!(
        said,
        [
            merging(7, Mergeable::Clean, Some(sha)),
            merging(8, Mergeable::Conflicts, Some(sha)),
            merging(9, Mergeable::Unknown, None),
            merging(10, Mergeable::Unknown, None),
            merging(11, Mergeable::Unknown, None),
        ]
    );
    assert_eq!(
        recorded.unspent(),
        [],
        "the one read was made, and nothing else answered"
    );
}

/// **An answer that says no list is an error** (#8855): never an empty list, which would read
/// as "no open request" and so as nothing to keep.
#[test]
fn an_answer_with_no_list_is_an_error_never_an_empty_one() {
    for out in [
        json!({"data": {"repository": null}}),
        json!({"data": {"repository": {"pullRequests": {"nodes": "many"}}}}),
        json!({"data": {"repository": {"pullRequests": {"nodes": [{"mergeable": "MERGEABLE"}]}}}}),
    ] {
        let (github, _) = over(&out);
        let said = github.open_mergeability(&Caller::command(), "acme/api");
        assert!(said.is_err(), "{out} read as {said:?}");
    }
}

/// **A request's head read says whether it conflicts with its base** (#9728): GitHub's
/// `mergeable_state` `dirty`, or `mergeable` false, is a conflict; a clean one, and one GitHub
/// has not worked out yet (`null`, `unknown`), is none.
#[test]
fn a_heads_read_says_a_request_conflicts_only_where_github_says_so() {
    let cases = [
        (json!(false), json!("dirty"), true),
        (json!(null), json!("dirty"), true),
        (json!(false), json!("unknown"), true),
        (json!(true), json!("clean"), false),
        (json!(true), json!("blocked"), false),
        (json!(null), json!("unknown"), false),
        (json!(null), json!(null), false),
    ];
    for (mergeable, state, conflicts) in cases {
        let out = json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
                         "head": {"sha": "1111111111111111111111111111111111111111"},
                         "base": {"ref": "main", "repo": {"allow_merge_commit": true}},
                         "mergeable": mergeable, "mergeable_state": state});
        let exchange = json!({"call": {"endpoint": {"rest": {"method": null,
                                                             "path": "repos/acme/api/pulls/12"}},
                                       "fields": []},
                              "reply": {"code": 0, "out": out.to_string()}});
        let text = json!({"source": "GitHub REST", "exchanges": [exchange]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let github = Forge::default_of(Kind::GitHub).backend_over(recorded);
        let pr = crate::forge::pr::Pr {
            number: 12,
            url: String::new(),
        };
        let at = github
            .head(&Caller::window(), "acme/api", &pr)
            .expect("the head reads");
        assert_eq!(at.conflicts, conflicts, "{mergeable} {state}");
    }
}

/// **A closed request is no conflict, though GitHub may still say it is `dirty`** (#9845): it
/// is settled, so the person is never told to merge its base in.
#[test]
fn a_closed_request_github_still_says_is_dirty_is_no_conflict() {
    for (state, conflicts) in [("closed", false), ("open", true)] {
        let out = json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
                         "head": {"sha": "1111111111111111111111111111111111111111"},
                         "base": {"ref": "main", "repo": {"allow_merge_commit": true}},
                         "state": state, "mergeable": false, "mergeable_state": "dirty"});
        let exchange = json!({"call": {"endpoint": {"rest": {"method": null,
                                                             "path": "repos/acme/api/pulls/12"}},
                                       "fields": []},
                              "reply": {"code": 0, "out": out.to_string()}});
        let text = json!({"source": "GitHub REST", "exchanges": [exchange]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let github = Forge::default_of(Kind::GitHub).backend_over(recorded);
        let pr = crate::forge::pr::Pr {
            number: 12,
            url: String::new(),
        };
        let at = github
            .head(&Caller::window(), "acme/api", &pr)
            .expect("the head reads");
        assert_eq!(at.conflicts, conflicts, "{state}");
    }
}
