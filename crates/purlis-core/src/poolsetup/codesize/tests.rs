// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use super::*;

fn git(dir: &Path, args: &[&str]) {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
}

/// `mib` MiB that no compression shrinks, so what git keeps of them is about as large.
fn noise(mib: usize) -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..mib * 1024 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// A clone `name` in workspace `workspace` of `project`, with one commit of `mib` MiB.
fn a_clone(project: &Path, workspace: &str, name: &str, mib: usize) {
    let dir = project.join("workspaces").join(workspace).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("blob"), noise(mib)).unwrap();
    git(&dir, &["add", "blob"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "blob",
        ],
    );
}

#[test]
fn a_workspaces_code_is_measured_as_what_its_clones_keep() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap();
    a_clone(&project, "app", "web", 3);
    a_clone(&project, "app", "api", 1);

    let measured = of_workspace(&project, "app").unwrap();

    assert!((4..=5).contains(&measured), "measured {measured} MiB");
}

#[test]
fn a_workspace_with_no_clone_measures_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(project.join("workspaces/app")).unwrap();

    assert_eq!(of_workspace(&project, "app").unwrap(), 0);
}

#[test]
fn what_git_counts_is_added_up_from_its_loose_and_packed_sizes() {
    let said = "count: 3\nsize: 1500\nin-pack: 9\npacks: 1\nsize-pack: 2548\nprune-packable: 0\n\
                garbage: 0\nsize-garbage: 0\n";
    assert_eq!(counted(said), 4048);
}

fn a_pool_kept(config: &Path, name: &str) {
    crate::runners::record_pool(
        config,
        &crate::runners::tests::pool(name, crate::runners::Set::default()),
    )
    .unwrap();
}

#[test]
fn code_over_a_new_pools_limit_is_offered_a_limit_that_holds_it() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "docker-contabo");

    let hit = over_the_limit(config.path(), "docker-contabo", 2550)
        .unwrap()
        .expect("2550 MiB is over the default 1024");

    assert_eq!((hit.in_force, hit.needed), (1024, 2550));
    assert!(
        hit.suggested.is_some_and(|raise_to| raise_to >= 2550),
        "{hit:?}"
    );
}

#[test]
fn code_within_a_pools_limit_is_offered_nothing() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "docker-local");

    assert_eq!(
        over_the_limit(config.path(), "docker-local", 900).unwrap(),
        None
    );
}

#[test]
fn a_limit_raised_by_the_person_holds_what_it_holds() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "docker-contabo");
    crate::runners::set_pool_limit(
        config.path(),
        "docker-contabo",
        crate::poollimits::LimitId::CodeSize,
        Some(4096),
    )
    .unwrap();

    assert_eq!(
        over_the_limit(config.path(), "docker-contabo", 2550).unwrap(),
        None
    );
}
