// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch of a cross-repo change is never merged on its own** (M2, R-611, D21.1): every
//! local merge comes through `worktree::merge_at`, which refuses a member's branch in spec.md's
//! words before git merges anything, and leaves a branch in no change to merge as before.

use purlis_core::provenance::not_merged_alone;
use purlis_core::worktree;

use crate::support;

/// The commit `branch` points at in the clone.
fn at(f: &support::Fixture, branch: &str) -> String {
    let named = format!("refs/heads/{branch}");
    String::from_utf8_lossy(&support::git(&f.clone, &["rev-parse", &named]).stdout)
        .trim()
        .to_owned()
}

#[test]
fn a_member_s_branch_is_refused_by_both_merges_and_any_other_still_merges() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let mut record = purlis_core::change::Record::new(
        "billing-v2",
        "one bill",
        "steward",
        "2026-10-02T00:00:00Z",
    );
    record.members.push(purlis_core::change::Member {
        repo: f.repo.clone(),
        branch: "change/billing-v2".into(),
        needs: Vec::new(),
    });
    purlis_core::change::store::write(&f.plane, &f.ws, &record).unwrap();
    let member = worktree::add(
        &f.plane,
        &f.ws,
        &f.repo,
        "member",
        Some("change/billing-v2"),
    )
    .unwrap();
    f.commit(&member.path, "bill");
    let tip = at(&f, "change/billing-v2");
    let was = at(&f, "main");

    for refused in [
        worktree::merge(&f.plane, &f.ws, &f.repo, "member").unwrap_err(),
        worktree::merge_at(&f.plane, &f.ws, &f.repo, "member", Some(&tip)).unwrap_err(),
    ] {
        assert_eq!(refused.in_window(), not_merged_alone("billing-v2"));
    }
    assert_eq!(at(&f, "main"), was, "nothing merged");

    let alone = worktree::add(&f.plane, &f.ws, &f.repo, "alone", Some("alone")).unwrap();
    f.commit(&alone.path, "solo");
    let merged = worktree::merge(&f.plane, &f.ws, &f.repo, "alone").expect("merged");
    assert_eq!(merged.now, at(&f, "alone"));
    assert_eq!(at(&f, "main"), merged.now);
}
