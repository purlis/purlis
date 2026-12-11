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
    // The recorded issue 12 and milestone `v1`, or on a live forge the case's own per-run
    // issue and milestone, made for it and ended after it (`live.rs`, `make_item`).
    let it = scene
        .item
        .as_ref()
        .expect("the scene names the issue update changes");
    let body = "Port the picker to React.\n\nKeys stay as they are.";
    let item = over
        .backend
        .update(
            &over.caller,
            &scene.path("api"),
            it.number,
            &ItemChange {
                title: Some("Port the picker to React".into()),
                body: Some(body.into()),
                state: Some(work::State::Closed),
                labels: Some(vec![it.label.clone()]),
                milestone: Some(Some(it.milestone)),
            },
        )
        .unwrap();
    assert_eq!(item.key.as_str(), scene.issue_key(it.number));
    assert_eq!(item.url, scene.issue_url(it.number));
    assert_eq!(item.kind, work::Kind::Issue);
    assert_eq!(item.title, "Port the picker to React");
    assert_eq!(item.body, body);
    assert_eq!(item.state, work::State::Closed);
    assert_eq!(item.labels, [it.label.as_str()]);
    assert_eq!(
        item.milestone.as_ref().map(|m| m.title.as_str()),
        Some(it.milestone_title.as_str())
    );
    assert_eq!(item.assignees, it.assignees);
    assert!(
        item.forge_ref.as_ref().is_some_and(|r| !r.0.is_empty()),
        "{:?}",
        item.forge_ref
    );
    spent(&over);
}
