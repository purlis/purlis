// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one fetch is of the base's remote, whole** (R-217, C3.1; design §4.2 step 3, D6.20):
//! `finished::fetch_the_base` fetches the clone's `origin` with `fetch_remote`, so its
//! remote-tracking branches move and the finished test sees the merge commit, whatever the
//! request's base. `fetch_ref` would not do: it fetches the one ref it names, so a base other
//! than the one named, and a branch the forge deleted, would stay as they were.

use std::path::Path;

use super::super::support::{self, git};

fn sha(dir: &Path, rev: &str) -> String {
    String::from_utf8(git(dir, &["rev-parse", rev]).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn fetching_the_base_moves_origin_s_branches() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let away = tempfile::tempdir().unwrap();
    let origin = away.path().join("origin.git");
    git(
        away.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let origin_url = origin.to_str().unwrap();
    git(&f.clone, &["remote", "add", "origin", origin_url]);
    git(&f.clone, &["push", "-q", "origin", "main"]);
    git(&f.clone, &["push", "-q", "origin", "main:gone"]);
    git(&f.clone, &["fetch", "-q", "origin"]);
    let before = sha(&f.clone, "origin/main");

    // The request merges on the forge: origin's main moves on.
    let other = away.path().join("other");
    git(away.path(), &["clone", "-q", origin_url, "other"]);
    std::fs::write(other.join("MERGED.md"), "merged\n").unwrap();
    git(&other, &["add", "MERGED.md"]);
    git(&other, &["commit", "-q", "-m", "the merge"]);
    git(&other, &["push", "-q", "origin", "main"]);
    // Another base gets a merge too, and the forge deletes a merged head.
    git(&other, &["push", "-q", "origin", "HEAD:release"]);
    git(&other, &["push", "-q", "origin", "--delete", "gone"]);
    let merged = sha(&other, "HEAD");
    assert_ne!(before, merged);

    purlis_core::finished::fetch_the_base(&f.plane, "alpha", "api").expect("fetched");
    assert_eq!(
        sha(&f.clone, "origin/main"),
        merged,
        "the base's remote-tracking branch moved to the merge"
    );
    let listed = String::from_utf8(
        git(
            &f.clone,
            &[
                "for-each-ref",
                "--format=%(refname)",
                "refs/remotes/origin/",
            ],
        )
        .stdout,
    )
    .unwrap();
    assert!(
        listed.contains("refs/remotes/origin/release"),
        "the whole remote is fetched: {listed}"
    );
    assert!(
        !listed.contains("refs/remotes/origin/gone"),
        "a branch the forge deleted is pruned: {listed}"
    );
}
