// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The iPhone app's bridge can depend on this crate without the core: it depends on none of
//! purlis's own crates, on no network client and on no runtime.

/// What this crate links, by name. Another is one more the phone builds, and a review of whether
/// it reaches the network or starts a thread.
const LINKED: &[&str] = &["jiff", "serde", "serde_json", "tempfile", "uuid"];

#[test]
fn it_links_these_crates_and_no_other() {
    let manifest: toml::Table = include_str!("../../Cargo.toml").parse().unwrap();
    let linked: Vec<&str> = manifest["dependencies"]
        .as_table()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = linked.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, LINKED);
    for other in ["target", "build-dependencies"] {
        assert!(!manifest.contains_key(other), "{other}");
    }
}
