// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::tests::FakeCluster;
use super::super::{ClaimTo, Keeping, Paired, Refused, claim_and_pair};
use crate::linkkey::{LinkKey, Pinned};
use std::time::Duration;

/// A Claim whose `Ready` is `False` for `reason`, its key not published yet.
fn on_its_way(reason: &str, message: &str) -> serde_json::Value {
    serde_json::json!({"status": {"conditions": [
        {"type": "Ready", "status": "False", "reason": reason, "message": message},
        {"type": "KeyPublished", "status": "False", "reason": "Starting"},
    ]}})
}

/// The stand-in's runner claimed as `ada/team-1`, given `patience`.
fn claimed_within(cluster: &FakeCluster, patience: Duration) -> Result<Paired, Refused> {
    claim_and_pair(
        &cluster.kubectl(),
        &cluster.pin(),
        &ClaimTo {
            pool: "default",
            namespace: "ada",
            name: "team-1",
            desktop: "0123456789abcdef",
            keeping: Keeping::Kept,
        },
        &Pinned {
            device: "01JA0DESKT0P00000000000000".into(),
            key: LinkKey::generate().unwrap().public(),
        },
        patience,
        Duration::from_millis(5),
    )
}

fn deleted(cluster: &FakeCluster) -> bool {
    cluster.calls().contains("delete claims.runners.purlis.dev")
}

/// **A cluster that adds a node and pulls the image is waited for**: neither counts against the
/// wait, so a runner on its way past it is still paired, and its claim kept.
#[test]
fn a_runner_being_scheduled_or_pulled_is_waited_for_past_the_wait() {
    let cluster = FakeCluster::new();
    cluster.vouch("ada", "team-1", "team-1", cluster.runner.key);
    let no_room = "The runner's pod waits for a node. The scheduler: 0/3 nodes are available";
    for at in 1..=3 {
        cluster.nth_read(at, &on_its_way("Scheduling", no_room));
    }
    for at in 4..=6 {
        cluster.nth_read(
            at,
            &on_its_way("Pulling", "The runner's node is pulling its image."),
        );
    }
    let paired = claimed_within(&cluster, Duration::from_millis(1)).unwrap();
    assert_eq!(paired.vouched.pod, "team-1");
    assert!(!deleted(&cluster), "{}", cluster.calls());
}

/// Only a runner still on its way is waited for longer: one starting, and one whose image can't
/// be pulled, are given the wait and no more.
#[test]
fn a_runner_starting_or_whose_image_cannot_be_pulled_is_given_the_wait_and_no_more() {
    for (reason, message) in [
        ("Starting", "The runner is starting."),
        (
            "Pulling",
            "The runner's image is not pulled yet: ImagePullBackOff manifest unknown",
        ),
    ] {
        let cluster = FakeCluster::new();
        cluster.write("claim.json", &on_its_way(reason, message).to_string());
        let why = claimed_within(&cluster, Duration::from_millis(20)).unwrap_err();
        assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
        assert!(why.to_string().contains(message), "{why}");
        assert!(deleted(&cluster), "{}", cluster.calls());
    }
}
