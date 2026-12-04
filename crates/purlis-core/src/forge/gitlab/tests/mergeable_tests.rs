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
