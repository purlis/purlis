// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `Requests::open_mergeability` on GitHub (#8855, R-287): one GraphQL read for every open pull
//! request of a repo, each one's `mergeable` word read as purlis's `Mergeable`.

use std::sync::Arc;

use serde_json::{Value, json};

use super::graphql::open_mergeability;
use crate::forge::backend::Caller;
use crate::forge::pr::Mergeable;
use crate::forge::recorded::Recorded;
use crate::forge::{Forge, ForgeBackend, Kind};

/// A GitHub backend that answers the one `OpenMergeability` read of `acme/api` with `out`.
fn over(out: &Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
    let exchange = json!({"call": {"endpoint": "graphql",
                                   "fields": [{"text": ["query", open_mergeability::QUERY]},
                                              {"text": ["owner", "acme"]},
                                              {"text": ["name", "api"]}]},
                          "reply": {"code": 0, "out": out.to_string()}});
    let text = json!({"source": "GitHub GraphQL schema", "exchanges": [exchange]});
    let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
    (backend, recorded)
}

/// **Every open request's mergeability is one read** (#8855): GitHub's `MERGEABLE` is Clean,
/// `CONFLICTING` Conflicts, and `UNKNOWN`, a word purlis does not know, or none, is Unknown.
#[test]
fn every_open_request_s_mergeability_is_one_read() {
    let (github, recorded) = over(&json!({"data": {"repository": {"pullRequests": {"nodes": [
        {"number": 7, "mergeable": "MERGEABLE"},
        {"number": 8, "mergeable": "CONFLICTING"},
        {"number": 9, "mergeable": "UNKNOWN"},
        {"number": 10, "mergeable": "SOMETHING_NEW"},
        {"number": 11, "mergeable": null}
    ]}}}}));
    let said = github
        .open_mergeability(&Caller::command(), "acme/api")
        .unwrap();
    assert_eq!(
        said,
        [
            (7, Mergeable::Clean),
            (8, Mergeable::Conflicts),
            (9, Mergeable::Unknown),
            (10, Mergeable::Unknown),
            (11, Mergeable::Unknown),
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
