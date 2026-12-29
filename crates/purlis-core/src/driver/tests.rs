// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A `runners.json` holding the cluster pool `team` and its runner.
fn a_cluster_pool_kept(config: &Path) {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let folder = crate::machine::dir(config);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let file = serde_json::json!({
        "version": 1,
        "pools": [{
            "name": "team", "kind": "cluster", "kubeconfig": "/home/ada/.kube/config",
            "context": "team", "pool": "default", "namespace": "ada",
            "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
            "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
            "holds": ["/opt/homebrew/bin/kubectl"],
        }],
        "runners": [{
            "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-1",
            "claimUid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60", "requester": "ada@example.com",
            "pod": "team-1", "device": "01JB0RUNNER0000000000000000", "key": "4d".repeat(32),
            "paired": 1_800_000_000_u64,
        }],
    });
    let mut written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(folder.join(crate::machine::RUNNERS_FILE))
        .unwrap();
    std::io::Write::write_all(&mut written, file.to_string().as_bytes()).unwrap();
}

/// This machine with neither program: what needs one is refused, saying which.
fn nothing_found(config: &Path) -> Here {
    Here {
        config: config.to_path_buf(),
        docker: Arc::new(|| Err("no docker here".to_owned())),
        kubectl: Arc::new(|| Err("no kubectl here".to_owned())),
    }
}

#[test]
fn a_pools_name_and_its_runners_whole_name_reach_one_place() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_kept(config.path());
    let here = nothing_found(config.path());
    let (_, by_pool) = reach(&here, "team").unwrap();
    let (_, whole) = reach(&here, "team/team").unwrap();
    assert_eq!(by_pool, whole);
    assert_eq!(by_pool.name(), "team/team");
    assert_eq!(
        by_pool.reached(),
        format!("team/team@{}", "4d".repeat(32)),
        "a link reports the key it was pinned with"
    );
    assert!(reach(&here, "team/other").is_err());
    assert!(reach(&here, "builds").is_err(), "no pool is called so");
}

#[test]
fn places_are_listed_without_asking_a_cluster() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_kept(config.path());
    let here = nothing_found(config.path());
    let drivers = every(&here).unwrap();
    assert_eq!(drivers.len(), 1);
    let listed = drivers[0].list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].place.name(), "team/team");
    assert_eq!(listed[0].state, State::NotAsked);
}

#[test]
fn a_chat_that_ends_on_a_shared_place_leaves_it() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_kept(config.path());
    let here = nothing_found(config.path());
    let (driver, place) = reach(&here, "team").unwrap();
    driver
        .stop(&place)
        .expect("nothing is asked of the cluster");
    assert_eq!(reach(&here, "team").unwrap().1, place, "it is still there");
}

#[test]
fn a_place_whose_runner_was_replaced_is_never_attached_to() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    a_cluster_pool_kept(config.path());
    let (driver, mut place) = reach(&nothing_found(config.path()), "team").unwrap();
    place.pinned.device = "01JB0ANOTHER000000000000000".to_owned();
    let why = driver
        .attach(&place, Asleep::Wake, "01JA0DESKT0P00000000000000")
        .err()
        .expect("another runner is refused");
    assert!(why.contains("no longer keeps"), "{why}");
}
