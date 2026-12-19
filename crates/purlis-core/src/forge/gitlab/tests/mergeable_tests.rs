// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a merge request merges, as GitLab's record says** (M2, #8168; R-287, D28.32).

use serde_json::json;

use super::mergeable_of;
use crate::forge::pr::Mergeable;

#[test]
fn a_merge_request_merges_as_its_own_record_says() {
    let cases = [
        (
            json!({"has_conflicts": false, "detailed_merge_status": "mergeable"}),
            Mergeable::Clean,
        ),
        (
            json!({"has_conflicts": true, "detailed_merge_status": "mergeable"}),
            Mergeable::Conflicts,
        ),
        (json!({"has_conflicts": true}), Mergeable::Conflicts),
        (
            json!({"has_conflicts": false, "detailed_merge_status": "conflict"}),
            Mergeable::Conflicts,
        ),
        // Still being worked out, or blocked on something that is not a conflict: not known.
        (
            json!({"has_conflicts": false, "detailed_merge_status": "checking"}),
            Mergeable::Unknown,
        ),
        (
            json!({"has_conflicts": false, "detailed_merge_status": "ci_must_pass"}),
            Mergeable::Unknown,
        ),
        // An older GitLab that does not say.
        (json!({"has_conflicts": false}), Mergeable::Unknown),
        (
            json!({"detailed_merge_status": "mergeable"}),
            Mergeable::Unknown,
        ),
        (json!({}), Mergeable::Unknown),
    ];
    for (record, said) in cases {
        assert_eq!(mergeable_of(&record), said, "{record}");
    }
}

/// **A merge request's head read says whether it conflicts with its target** (#9728, #9752):
/// GitLab's `has_conflicts` true, or `detailed_merge_status` `conflict`, is a conflict; a
/// mergeable one, and one GitLab is still working out or does not say, is none.
#[test]
fn a_heads_read_says_a_merge_request_conflicts_only_where_gitlab_says_so() {
    use std::sync::Arc;

    use crate::forge::backend::Caller;
    use crate::forge::recorded::Recorded;
    use crate::forge::{Forge, Kind};

    let cases = [
        (json!(true), json!("mergeable"), true),
        (json!(true), json!(null), true),
        (json!(false), json!("conflict"), true),
        (json!(false), json!("mergeable"), false),
        (json!(false), json!("checking"), false),
        (json!(false), json!("ci_must_pass"), false),
        (json!(null), json!(null), false),
    ];
    for (has_conflicts, status, conflicts) in cases {
        let out = json!({"iid": 12, "title": "Add the parser", "author": {"username": "octo"},
                         "sha": "1111111111111111111111111111111111111111",
                         "target_branch": "main", "squash_on_merge": false,
                         "has_conflicts": has_conflicts, "detailed_merge_status": status});
        let exchange = json!({"call": {"endpoint": {"rest": {"method": null,
                                                             "path": "projects/acme%2Fapi/merge_requests/12"}},
                                       "fields": []},
                              "reply": {"code": 0, "out": out.to_string()}});
        let text = json!({"source": "GitLab REST", "exchanges": [exchange]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let gitlab = Forge::default_of(Kind::GitLab).backend_over(recorded);
        let pr = crate::forge::pr::Pr {
            number: 12,
            url: String::new(),
        };
        let at = gitlab
            .head(&Caller::window(), "acme/api", &pr)
            .expect("the head reads");
        assert_eq!(at.conflicts, conflicts, "{has_conflicts} {status}");
    }
}
