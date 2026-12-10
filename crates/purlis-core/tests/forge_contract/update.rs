// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The contract case `update` (W11, #738): an issue's title, body, state, labels and milestone
//! changed through the seam, and the answer read back in the neutral model with its body. Both
//! forges answer the same item; GitLab first finds the milestone's instance-wide id by the
//! number its listing gives it.

use purlis_core::forge::backend::ItemChange;

use super::*;

pub fn update(kind: &str, how: How) {
    let Some(over) = over(kind, "update", how) else {
        return;
    };
    let scene = &over.scene;
    let body = "Port the picker to React.\n\nKeys stay as they are.";
    let item = over
        .backend
        .update(
            &over.caller,
            &scene.path("api"),
            12,
            &ItemChange {
                title: Some("Port the picker to React".into()),
                body: Some(body.into()),
                state: Some(work::State::Closed),
                labels: Some(vec!["bug".into()]),
                milestone: Some(Some(1)),
            },
        )
        .unwrap();
    assert_eq!(item.key.as_str(), scene.issue_key(12));
    assert_eq!(item.url, scene.issue_url(12));
    assert_eq!(item.kind, work::Kind::Issue);
    assert_eq!(item.title, "Port the picker to React");
    assert_eq!(item.body, body);
    assert_eq!(item.state, work::State::Closed);
    assert_eq!(item.labels, ["bug"]);
    assert_eq!(
        item.milestone.as_ref().map(|m| m.title.as_str()),
        Some("v1")
    );
    assert_eq!(item.assignees, ["octocat"]);
    assert!(
        item.forge_ref.as_ref().is_some_and(|r| !r.0.is_empty()),
        "{:?}",
        item.forge_ref
    );
    spent(&over);
}
