// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

/// #10669 (R-052): whether a repo has a merge train, by what the project and the instance answer.
#[test]
fn a_train_is_ruled_out_only_by_the_project_or_by_a_community_edition() {
    let community = json!({"version": "19.4.0", "enterprise": false});
    let enterprise = json!({"version": "19.4.0-ee", "enterprise": true});
    let unnamed = json!({"version": "19.4.0"});
    let no_release = json!({"enterprise": false});
    let has = json!({"id": 3, "merge_trains_enabled": true});
    let none = json!({"id": 3, "merge_trains_enabled": false});
    let unsaid = json!({"id": 3});
    let null = json!({"id": 3, "merge_trains_enabled": null});
    for (what, project, instance, train) in [
        ("the project has one", &has, None, Some(true)),
        ("the project has none", &none, None, Some(false)),
        // The project's own word is read first.
        ("one, on the CE", &has, Some(&community), Some(true)),
        ("none, on the EE", &none, Some(&enterprise), Some(false)),
        ("unsaid, on the CE", &unsaid, Some(&community), Some(false)),
        ("null, on the CE", &null, Some(&community), Some(false)),
        ("unsaid, on the EE", &unsaid, Some(&enterprise), None),
        ("unsaid, no edition named", &unsaid, Some(&unnamed), None),
        ("unsaid, no release named", &unsaid, Some(&no_release), None),
        ("unsaid, metadata unanswered", &unsaid, None, None),
        ("no project record", &json!([]), None, None),
    ] {
        assert_eq!(train_in(project, instance), train, "{what}");
    }
}
