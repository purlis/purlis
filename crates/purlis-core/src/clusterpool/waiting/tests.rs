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

fn reads(cluster: &FakeCluster) -> u32 {
    let kept = std::fs::read_to_string(cluster.path("reads")).unwrap_or_default();
    kept.trim().parse().unwrap_or(0)
}

/// **A read that fails is asked again**: a connection reset or a token being renewed is no word on
/// the runner, so the claim is kept and its runner paired.
#[test]
fn a_read_that_fails_is_asked_again_until_the_wait_ends() {
    let cluster = FakeCluster::new();
    cluster.vouch("ada", "team-1", "team-1", cluster.runner.key);
    cluster.nth_read_fails(
        1,
        "Unable to connect to the server: connection reset by peer",
    );
    cluster.nth_read(2, &on_its_way("Starting", "The runner is starting."));
    cluster.nth_read_fails(
        3,
        "error: You must be logged in to the server (Unauthorized)",
    );
    let paired = claimed_within(&cluster, Duration::from_secs(60)).unwrap();
    assert_eq!(paired.vouched.pod, "team-1");
    assert_eq!(reads(&cluster), 4);
    assert!(!deleted(&cluster), "{}", cluster.calls());
}

#[test]
fn a_wait_whose_reads_fail_to_its_end_says_the_last_reads_error() {
    let cluster = FakeCluster::new();
    cluster.nth_read(1, &on_its_way("Starting", "The runner is starting."));
    for at in 2..=200 {
        cluster.nth_read_fails(at, "Unable to connect to the server: i/o timeout");
    }
    let why = claimed_within(&cluster, Duration::from_millis(50)).unwrap_err();
    assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
    let said = why.to_string();
    assert!(said.contains("i/o timeout"), "{said}");
    assert!(said.contains("The runner is starting"), "{said}");
    assert!(deleted(&cluster), "{}", cluster.calls());
}

/// No later read could change it: a statement another key signed, and a claim that is gone.
#[test]
fn a_statement_that_does_not_verify_or_a_claim_that_is_gone_ends_the_wait_at_once() {
    let patience = Duration::from_secs(600);
    let forged = FakeCluster::new();
    let another = FakeCluster::new();
    another.vouch("ada", "team-1", "team-1", forged.runner.key);
    std::fs::copy(another.path("claim.json"), forged.path("claim.json")).unwrap();
    let why = claimed_within(&forged, patience).unwrap_err();
    assert!(matches!(why, Refused::NotVouched(_)), "{why:?}");
    assert_eq!(reads(&forged), 1);

    let gone = FakeCluster::new();
    gone.write("claim.json", "");
    let why = claimed_within(&gone, patience).unwrap_err();
    assert!(why.to_string().contains("was deleted"), "{why}");
    assert_eq!(reads(&gone), 1);
}
