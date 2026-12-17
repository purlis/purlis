// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn peer(device: &str, key: u8) -> RunnerPeer {
    RunnerPeer {
        device: device.to_owned(),
        key: [key; 32],
    }
}

fn pairing(device: &str, key: u8, project: Option<&str>, chat: Option<&str>) -> Pairing {
    Pairing {
        device: device.to_owned(),
        key: [key; 32],
        project: project.map(PathBuf::from),
        chat: chat.map(str::to_owned),
    }
}

fn link(pairings: Vec<Pairing>) -> DesktopPairings {
    DesktopPairings::new(move || pairings.clone())
}

#[test]
fn a_runner_this_desktop_pinned_is_paired() {
    let link = link(vec![pairing("r1", 1, None, None)]);
    assert!(link.paired(&peer("r1", 1)));
}

#[test]
fn a_runner_nobody_pinned_is_not_paired() {
    assert!(!link(vec![]).paired(&peer("r1", 1)));
    assert!(!link(vec![pairing("r2", 1, None, None)]).paired(&peer("r1", 1)));
}

#[test]
fn a_known_device_with_another_key_is_not_paired() {
    let link = link(vec![pairing("r1", 1, Some("/p"), Some("c"))]);
    assert!(!link.paired(&peer("r1", 2)));
    assert_eq!(link.project_of(&peer("r1", 2), "c", "run"), None);
}

#[test]
fn a_fresh_runners_project_is_the_checkout_its_pairing_names() {
    let link = link(vec![pairing("r1", 1, Some("/work/app"), Some("c"))]);
    assert_eq!(
        link.project_of(&peer("r1", 1), "c", "any-run"),
        Some(PathBuf::from("/work/app"))
    );
}

#[test]
fn a_fresh_runner_serves_its_own_chat_and_no_other() {
    let link = link(vec![pairing("r1", 1, Some("/work/app"), Some("x"))]);
    assert_eq!(link.project_of(&peer("r1", 1), "y", "run"), None);
    assert!(link.project_of(&peer("r1", 1), "x", "run").is_some());
}

#[test]
fn a_pools_own_runner_names_no_project_so_none_is_served() {
    let link = link(vec![pairing("r1", 1, None, None)]);
    assert!(link.paired(&peer("r1", 1)));
    assert_eq!(link.project_of(&peer("r1", 1), "c", "run"), None);
}

#[test]
fn rows_of_one_runner_that_disagree_on_project_or_chat_pair_none() {
    for rows in [
        vec![
            pairing("r1", 1, Some("/a"), Some("c")),
            pairing("r1", 1, Some("/b"), Some("c")),
        ],
        vec![
            pairing("r1", 1, Some("/a"), Some("c")),
            pairing("r1", 1, Some("/a"), Some("d")),
        ],
        vec![
            pairing("r1", 1, None, None),
            pairing("r1", 1, Some("/a"), Some("c")),
        ],
    ] {
        let link = link(rows);
        assert!(!link.paired(&peer("r1", 1)));
        assert_eq!(link.project_of(&peer("r1", 1), "c", "run"), None);
    }
    // Rows that agree are one pairing.
    let same = link(vec![
        pairing("r1", 1, Some("/a"), Some("c")),
        pairing("r1", 1, Some("/a"), Some("c")),
    ]);
    assert_eq!(
        same.project_of(&peer("r1", 1), "c", "run"),
        Some(PathBuf::from("/a"))
    );
}

#[test]
fn a_pairing_removed_while_the_app_runs_is_gone_at_the_next_ask() {
    use std::sync::{Arc, Mutex};
    let held = Arc::new(Mutex::new(vec![pairing("r1", 1, None, None)]));
    let seen = Arc::clone(&held);
    let link = DesktopPairings::new(move || seen.lock().unwrap().clone());
    assert!(link.paired(&peer("r1", 1)));
    held.lock().unwrap().clear();
    assert!(!link.paired(&peer("r1", 1)));
}

// ---- read_store, over a temporary config root ----

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const DOCKER: &str = "01JB0RUNNER0000000000000001";
const DOCKER_GONE: &str = "01JB0RUNNER0000000000000002";
const POOL: &str = "01JB0RUNNER0000000000000003";
const FRESH: &str = "01JB0RUNNER0000000000000004";

fn docker_row(name: &str, device: &str, key: u8, unpaired: bool) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": name, "pool": "docker", "container": "a".repeat(64), "image": IMAGE,
        "user": "10001:10001", "home": "/home/purlis", "device": device,
        "key": format!("{key:02x}").repeat(32), "paired": 1,
    });
    if unpaired {
        row["unpaired"] = true.into();
    }
    row
}

fn cluster_row(device: &str, key: u8) -> serde_json::Value {
    serde_json::json!({
        "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-1",
        "claimUid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60", "requester": "ada@example.com",
        "pod": "team-1", "device": device, "key": format!("{key:02x}").repeat(32),
        "paired": 1_800_000_000_u64,
    })
}

fn fresh_row(
    device: &str,
    key: u8,
    chat: &str,
    plane: &str,
    root: Option<&Path>,
) -> serde_json::Value {
    let mut row = cluster_row(device, key);
    row["chat"] = chat.into();
    row["plane"] = plane.into();
    row["workspace"] = "main".into();
    if let Some(root) = root {
        row["root"] = root.to_str().unwrap().into();
    }
    row
}

fn store(config: &Path, runners: Vec<serde_json::Value>) {
    let folder =
        purlis_same_user::PrivateDirectory::open(&purlis_core::machine::dir(config)).unwrap();
    let file = serde_json::json!({
        "version": 1,
        "pools": [
            { "name": "first", "kind": "docker", "image": IMAGE },
            {
                "name": "team", "kind": "cluster", "kubeconfig": "/home/ada/.kube/config",
                "context": "team", "pool": "default", "namespace": "ada",
                "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
                "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
                "holds": ["/opt/homebrew/bin/kubectl"],
            },
        ],
        "runners": runners,
    });
    folder
        .replace_file(
            purlis_core::machine::RUNNERS_FILE,
            file.to_string().as_bytes(),
        )
        .unwrap();
}

/// Keeps a runner of `chat`'s own, of the project at `root`, under `config`.
pub(crate) fn keeps_a_runner_of(config: &Path, root: &Path, chat: &str) {
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(root).unwrap();
    store(
        config,
        vec![
            cluster_row(POOL, 3),
            fresh_row(FRESH, 4, chat, &plane, Some(root)),
        ],
    );
}

fn found(all: &[Pairing], device: &str) -> Pairing {
    all.iter()
        .find(|pairing| pairing.device == device)
        .unwrap_or_else(|| panic!("{device} in {all:?}"))
        .clone()
}

#[test]
fn the_store_pairs_a_docker_runner_unless_it_answered_that_this_desktop_is_out() {
    let config = tempfile::tempdir().unwrap();
    store(
        config.path(),
        vec![
            docker_row("first", DOCKER, 1, false),
            docker_row("first-01234567", DOCKER_GONE, 2, true),
        ],
    );
    let all = read_store(config.path());
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(found(&all, DOCKER).project, None);
}

#[test]
fn the_stores_pool_and_cluster_runners_name_no_project_or_chat() {
    let config = tempfile::tempdir().unwrap();
    store(
        config.path(),
        vec![docker_row("first", DOCKER, 1, false), cluster_row(POOL, 3)],
    );
    let all = read_store(config.path());
    assert_eq!(all.len(), 2, "{all:?}");
    for pairing in &all {
        assert_eq!((&pairing.project, &pairing.chat), (&None, &None));
    }
}

#[test]
fn a_fresh_runner_names_its_chat_and_the_checkout_that_still_holds_its_project() {
    let config = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(root.path()).unwrap();
    store(
        config.path(),
        vec![fresh_row(FRESH, 4, "chat-x", &plane, Some(root.path()))],
    );
    let pairing = found(&read_store(config.path()), FRESH);
    assert_eq!(pairing.project.as_deref(), Some(root.path()));
    assert_eq!(pairing.chat.as_deref(), Some("chat-x"));
}

#[test]
fn a_fresh_runner_whose_checkout_moved_away_or_holds_another_project_names_none() {
    let config = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(there.path()).unwrap();
    let replaced = tempfile::tempdir().unwrap();
    let gone = there.path().join("moved-away");
    store(
        config.path(),
        vec![
            // The row names a project that another now holds at that path.
            fresh_row(FRESH, 4, "chat-x", &plane, Some(replaced.path())),
            // The row's checkout no longer exists.
            fresh_row(POOL, 5, "chat-y", &plane, Some(&gone)),
        ],
    );
    // Two fresh rows on one pool are one pool's two chats: both are kept.
    let all = read_store(config.path());
    for device in [FRESH, POOL] {
        assert_eq!(found(&all, device).project, None, "{device}");
    }
}

#[test]
fn a_fresh_runner_with_no_checkout_named_has_no_project() {
    let config = tempfile::tempdir().unwrap();
    store(
        config.path(),
        vec![fresh_row(
            FRESH,
            4,
            "chat-x",
            "01JB0PLANE00000000000000AA",
            None,
        )],
    );
    let pairing = found(&read_store(config.path()), FRESH);
    assert_eq!(pairing.project, None);
    assert_eq!(pairing.chat.as_deref(), Some("chat-x"));
}

#[test]
fn a_store_that_is_missing_or_not_as_purlis_writes_it_pairs_none() {
    let config = tempfile::tempdir().unwrap();
    assert!(read_store(config.path()).is_empty(), "no file");

    let folder =
        purlis_same_user::PrivateDirectory::open(&purlis_core::machine::dir(config.path()))
            .unwrap();
    for text in ["not json", r#"{"version": 2, "runners": []}"#] {
        folder
            .replace_file(purlis_core::machine::RUNNERS_FILE, text.as_bytes())
            .unwrap();
        assert!(read_store(config.path()).is_empty(), "{text}");
    }
}

// ---- the runner a relayed link reached (#8734) ----

#[test]
fn a_docker_pools_runner_is_known_by_its_name_and_the_key_it_was_pinned_with() {
    let config = tempfile::tempdir().unwrap();
    store(
        config.path(),
        vec![
            docker_row("first", DOCKER, 1, false),
            docker_row("first-01234567", DOCKER_GONE, 2, true),
        ],
    );
    let kept = format!("first/first@{}", "01".repeat(32));
    assert_eq!(peer_reached(config.path(), &kept), Some(peer(DOCKER, 1)));
    // A runner this desktop is out of the peers of, one it does not keep, the name with
    // another key than the one pinned, and the name with no key are no one.
    let gone = format!("first-01234567/first-01234567@{}", "02".repeat(32));
    let other_key = format!("first/first@{}", "ee".repeat(32));
    for reached in [
        gone.as_str(),
        &other_key,
        "first/first",
        "first/second",
        "first",
        "",
    ] {
        assert_eq!(peer_reached(config.path(), reached), None, "{reached}");
    }
}

#[test]
fn a_cluster_or_fresh_runner_is_known_by_its_name_and_the_key_it_was_pinned_with() {
    let config = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(root.path()).unwrap();
    store(
        config.path(),
        vec![
            cluster_row(POOL, 3),
            fresh_row(FRESH, 4, "chat-x", &plane, Some(root.path())),
        ],
    );
    let rows = purlis_core::runners::fresh_runners(config.path())
        .unwrap()
        .into_iter()
        .chain(purlis_core::runners::cluster_runners(config.path()).unwrap());
    for row in rows {
        let reached = row.reached();
        let expected = if row.chat.is_some() {
            peer(FRESH, 4)
        } else {
            peer(POOL, 3)
        };
        assert_eq!(peer_reached(config.path(), &reached), Some(expected));
        // The same name with another key reached another runner than the one kept.
        let (name, _) = reached.split_once('@').unwrap();
        let other = format!("{name}@{}", "ee".repeat(32));
        assert_eq!(peer_reached(config.path(), &other), None, "{other}");
        assert_eq!(peer_reached(config.path(), name), None, "{name}");
    }
}

#[test]
fn a_pools_runner_is_the_one_a_link_to_the_pool_reaches_by_the_key_it_was_pinned_with() {
    let config = tempfile::tempdir().unwrap();
    store(
        config.path(),
        vec![docker_row("first", DOCKER, 1, false), cluster_row(POOL, 3)],
    );
    assert_eq!(
        pool_runner_of(config.path(), "first"),
        Some(peer(DOCKER, 1))
    );
    assert_eq!(pool_runner_of(config.path(), "team"), Some(peer(POOL, 3)));
    assert_eq!(pool_runner_of(config.path(), "nowhere"), None);

    // A runner that answered that this desktop is out of its peers is no one's.
    store(config.path(), vec![docker_row("first", DOCKER, 1, true)]);
    assert_eq!(pool_runner_of(config.path(), "first"), None);
}

#[test]
fn a_pools_own_runner_is_known_by_its_reached_name_and_a_chats_fresh_runner_is_not_one() {
    let config = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(root.path()).unwrap();
    store(
        config.path(),
        vec![
            docker_row("first", DOCKER, 1, false),
            cluster_row(POOL, 3),
            fresh_row(FRESH, 4, "chat-x", &plane, Some(root.path())),
        ],
    );
    let docker = format!("first/first@{}", "01".repeat(32));
    assert_eq!(
        pool_runner_reached(config.path(), &docker),
        Some(peer(DOCKER, 1))
    );
    for row in purlis_core::runners::cluster_runners(config.path()).unwrap() {
        assert_eq!(
            pool_runner_reached(config.path(), &row.reached()),
            Some(peer(POOL, 3))
        );
    }
    for row in purlis_core::runners::fresh_runners(config.path()).unwrap() {
        let reached = row.reached();
        assert_eq!(peer_reached(config.path(), &reached), Some(peer(FRESH, 4)));
        assert_eq!(
            pool_runner_reached(config.path(), &reached),
            None,
            "{reached}"
        );
    }
}

#[test]
fn a_chats_fresh_runner_is_the_one_its_row_names_for_that_chat_alone() {
    let config = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let plane = purlis_core::scaffold::planefile::id_to_hold_by(root.path()).unwrap();
    store(
        config.path(),
        vec![
            cluster_row(POOL, 3),
            fresh_row(FRESH, 4, "chat-x", &plane, Some(root.path())),
        ],
    );
    assert_eq!(
        fresh_runner_of(config.path(), "chat-x"),
        Some(peer(FRESH, 4))
    );
    // Another chat, and a pool's own runner, have no fresh runner.
    assert_eq!(fresh_runner_of(config.path(), "chat-y"), None);
    assert_eq!(fresh_runner_of(config.path(), ""), None);
}
