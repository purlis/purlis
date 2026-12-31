// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const OLD: &str = "ghcr.io/purlis/purlis-cluster-operator@sha256:1111111111111111111111111111111111111111111111111111111111111111";
const NEW: &str = "ghcr.io/purlis/purlis-cluster-operator@sha256:2222222222222222222222222222222222222222222222222222222222222222";
const MIRROR: &str = "registry.example.com/operator@sha256:2222222222222222222222222222222222222222222222222222222222222222";

#[test]
fn a_release_names_only_purlis_own_operator_by_its_digest_and_anything_else_is_none() {
    assert_eq!(named_by_the_release(Some(NEW)), Some(NEW));
    let spaced = format!("{NEW}\n");
    for said in [
        None,
        Some(""),
        Some("ghcr.io/purlis/purlis-cluster-operator:main"),
        Some(MIRROR),
        Some(&NEW[..NEW.len() - 1]),
        Some(&spaced),
    ] {
        assert_eq!(named_by_the_release(said), None, "{said:?}");
    }
}

#[test]
fn a_release_installs_its_own_digest_from_a_mirror_if_one_is_named() {
    assert_eq!(picked(Some(NEW), None), Some(NEW));
    assert_eq!(picked(Some(NEW), Some(MIRROR)), Some(MIRROR));
    // One typed for an earlier build never goes with this one's files.
    assert_eq!(picked(Some(NEW), Some(OLD)), Some(NEW));
    // A build that names none takes what the person named, or nothing.
    assert_eq!(picked(None, Some(OLD)), Some(OLD));
    assert_eq!(picked(None, None), None);
}
