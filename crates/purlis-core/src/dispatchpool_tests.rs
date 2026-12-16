// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A grant for a dispatch that names a pool (#9677).

use super::*;

fn project(workspaces: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a project");
    std::fs::create_dir_all(dir.path().join("workspaces")).expect("workspaces");
    for name in workspaces {
        std::fs::create_dir_all(dir.path().join("workspaces").join(name)).expect("a workspace");
    }
    dir
}

fn one(asking: &str, workspace: &str, pool: &str) -> PoolGrant {
    PoolGrant::new(asking, workspace, pool).expect("a grant")
}

#[test]
fn a_persona_in_a_workspace_is_covered_for_that_pool_after_the_person_grants_it() {
    let dir = project(&["runners"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    assert!(covers(dir.path(), "steward", "runners", "ci"));
}

#[test]
fn nothing_is_covered_before_any_grant() {
    let dir = project(&["runners"]);
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
}

#[test]
fn a_grant_covers_its_pool_alone() {
    let dir = project(&["runners"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    assert!(!covers(dir.path(), "steward", "runners", "gpu"));
}

#[test]
fn a_grant_covers_its_workspace_alone() {
    let dir = project(&["runners", "docs"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    assert!(!covers(dir.path(), "steward", "docs", "ci"));
}

#[test]
fn a_grant_covers_its_persona_alone() {
    let dir = project(&["runners"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    assert!(!covers(dir.path(), "devops", "runners", "ci"));
}

#[test]
fn a_revoked_grant_covers_nothing_and_says_it_was_there() {
    let dir = project(&["runners"]);
    let it = one("steward", "runners", "ci");
    grant(dir.path(), &it).expect("granted");
    assert!(revoke(dir.path(), &it).expect("revoked"));
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    assert!(!revoke(dir.path(), &it).expect("revoked again"));
}

#[test]
fn a_grant_is_listed_where_the_person_made_it() {
    let dir = project(&["runners"]);
    let it = one("steward", "runners", "ci");
    grant(dir.path(), &it).expect("granted");
    assert_eq!(yours(dir.path()), vec![it]);
}

#[test]
fn granting_twice_keeps_one() {
    let dir = project(&["runners"]);
    let it = one("steward", "runners", "ci");
    grant(dir.path(), &it).expect("granted");
    grant(dir.path(), &it).expect("granted again");
    assert_eq!(yours(dir.path()).len(), 1);
}

#[test]
fn no_grant_is_kept_for_a_workspace_that_is_not_there() {
    let dir = project(&[]);
    assert!(grant(dir.path(), &one("steward", "runners", "ci")).is_err());
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
}

#[test]
fn a_workspace_removed_and_made_again_inherits_nothing() {
    let dir = project(&["runners"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    std::fs::remove_dir_all(dir.path().join("workspaces/runners")).expect("removed");
    // Looked at while it is gone, as a dispatch judged then would.
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    std::fs::create_dir_all(dir.path().join("workspaces/runners")).expect("made again");
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
}

#[test]
fn a_name_that_is_no_persona_pool_or_workspace_makes_no_grant() {
    assert!(PoolGrant::new("not a persona", "runners", "ci").is_err());
    assert!(PoolGrant::new("steward", "../runners", "ci").is_err());
    assert!(PoolGrant::new("steward", "runners", "").is_err());
    assert!(PoolGrant::new("steward", "runners", "ci\nrm").is_err());
}

#[test]
fn a_grant_is_said_with_its_persona_workspace_and_pool() {
    assert_eq!(
        one("steward", "runners", "ci").said(),
        "steward in runners → pool ci"
    );
}

#[test]
fn a_grant_written_by_hand_carries_no_seal_and_covers_nothing_whatever_its_workspace_does() {
    // Only the app's own write seals a grant as the person's answer (ADR 0069): one typed into
    // the file counts at no time, in a workspace that is there or one made again.
    let dir = project(&["runners"]);
    let path = local::path(dir.path());
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    std::fs::write(
        &path,
        r#"{"dispatch_pool":[{"asking":"steward","workspace":"runners","pool":"ci","seen":0}]}"#,
    )
    .expect("written");
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    std::fs::remove_dir_all(dir.path().join("workspaces/runners")).expect("removed");
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    std::fs::create_dir_all(dir.path().join("workspaces/runners")).expect("made again");
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
}

#[test]
fn a_persona_removed_and_made_again_under_its_name_keeps_no_pool_grant() {
    // Every other dispatch grant ends with its persona (`set_aside_dispatch`); this one named
    // no persona of its own in `granted_names`, so it outlived one.
    let dir = project(&["runners"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    grant(dir.path(), &one("devops", "runners", "ci")).expect("granted");
    assert!(
        local::dispatch_granted_names(dir.path()).contains(&"steward".to_owned()),
        "a pool grant names its persona"
    );
    local::set_aside_dispatch(dir.path(), &|name| name == "steward").expect("set aside");
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    assert!(covers(dir.path(), "devops", "runners", "ci"));
}

#[test]
fn a_pool_removed_and_added_again_under_its_name_inherits_no_grant() {
    let dir = project(&["runners", "docs"]);
    grant(dir.path(), &one("steward", "runners", "ci")).expect("granted");
    grant(dir.path(), &one("devops", "docs", "ci")).expect("granted");
    grant(dir.path(), &one("steward", "runners", "gpu")).expect("granted");
    assert_eq!(
        local::drop_dispatch_pool_named(dir.path(), "ci").expect("dropped"),
        2
    );
    assert!(!covers(dir.path(), "steward", "runners", "ci"));
    assert!(!covers(dir.path(), "devops", "docs", "ci"));
    assert!(covers(dir.path(), "steward", "runners", "gpu"));
    assert_eq!(
        local::drop_dispatch_pool_named(dir.path(), "ci").expect("nothing left"),
        0
    );
}
