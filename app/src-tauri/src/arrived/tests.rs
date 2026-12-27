// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_core::sandbox::arrived::{self, relayed::Relayed};

const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";

/// #10542: what a runner's look found is told in the project it was found in, and in no other this
/// window holds on the same runner.
#[test]
fn a_runners_finding_is_told_in_its_own_project_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let found = |project: String| Relayed {
        chat: CHAT.to_owned(),
        project,
        at: 1_793_440_800,
        paths: vec!["workspaces/app/.envrc".to_owned()],
        unread: Vec::new(),
        cut_short: false,
    };

    super::heard(
        &root,
        Some("builds"),
        None,
        &found("01J9THER000000000000000000".to_owned()),
    );
    assert!(arrived::told(&root).is_empty());

    let its_own = purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap();
    super::heard(
        &root,
        Some("builds"),
        Some("Fix the build"),
        &found(its_own),
    );
    let told = arrived::told(&root);
    assert_eq!(told.len(), 1);
    let words = told[0].words(&root);
    assert!(
        words.contains("on builds in a folder it can write: workspaces/app/.envrc"),
        "{words}"
    );
}
