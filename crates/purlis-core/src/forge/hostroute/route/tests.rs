// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn app(id: u64, default_branch: &str, protected: &[&str]) -> AllowedRepo {
    AllowedRepo::new(
        crate::forge::proxy::Kind::GitHub,
        "github.com",
        443,
        "acme/app",
        default_branch,
    )
    .unwrap()
    .with_forge_id(ForgeRepoId::from_forge_read(id))
    .with_protected_branches(protected)
}

/// The project's list is read again as its chat is taken back, and may have lost a branch since.
#[test]
fn a_repo_had_again_protects_what_it_did_and_what_the_project_protects_now() {
    let had = Had::of(&app(7, "trunk", &["stable-*"]));

    let again = had.again(app(7, "next", &["qa"])).unwrap();

    for branch in ["trunk", "stable-1", "next", "qa"] {
        assert!(again.protects(branch), "{branch}");
    }
    assert!(!again.protects("a-chats-own"));
}

#[test]
fn a_repo_made_since_at_the_same_path_is_not_the_one_it_had() {
    let had = Had::of(&app(7, "main", &[]));

    assert!(had.again(app(8, "main", &[])).is_none());
}
