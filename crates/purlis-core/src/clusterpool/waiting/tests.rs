// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::tests::{CLAIM_UID, FakeCluster, REQUESTER};
use super::super::{ClaimTo, Claimed, Keeping, Paired, Refused, Vouched, claim_and_pair};
use super::{Standing, Waits, standing_of, vouched_within};
use purlis_session_protocol::hostlink::{LinkKey, Pinned};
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
        // One taken for on its way would end at `most`, as another refusal.
        let given = Waits {
            patience: Duration::from_millis(20),
            most: Duration::from_secs(10),
            ..waits(Duration::ZERO)
        };
        let why = waited(&cluster, &given).unwrap_err();
        assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
        assert!(why.to_string().contains(message), "{why}");
    }
}

/// **No wait is longer than the most its limit can be**, a runner still on its way too, and its end
/// offers no longer one.
#[test]
fn a_runner_still_on_its_way_is_waited_for_no_longer_than_the_most() {
    let cluster = FakeCluster::new();
    cluster.write(
        "claim.json",
        &on_its_way("Scheduling", "no node").to_string(),
    );
    let most = Duration::from_millis(50);
    let given = Waits {
        most,
        ..waits(Duration::ZERO)
    };
    let began = std::time::Instant::now();
    let why = waited(&cluster, &given).unwrap_err();
    assert!(began.elapsed() >= most);
    assert!(matches!(why, Refused::Other(_)), "{why:?}");
    assert!(why.to_string().contains("Scheduling: no node"), "{why}");

    let hour = Duration::from_secs(60 * 60);
    let given = Waits::given(Duration::from_secs(1200), Duration::from_secs(2));
    assert_eq!(given.most, hour);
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

/// **A read no later one could better ends the wait at once with its error**: the person may not
/// read the claim, or kubectl can't be started.
#[test]
fn a_claim_that_may_not_be_read_or_a_kubectl_that_cannot_start_ends_the_wait_at_once() {
    let forbidden = FakeCluster::new();
    forbidden.write("can-i", "no\n");
    forbidden.nth_read_fails(1, "Error from server (Forbidden): claims is forbidden");
    let why = waited(&forbidden, &waits(Duration::ZERO)).unwrap_err();
    assert!(matches!(why, Refused::Other(_)), "{why:?}");
    assert!(why.to_string().contains("claims is forbidden"), "{why}");
    assert_eq!(reads(&forbidden), 1);

    // A no that may be an authorizer's failure, and a no to another failure, are asked again.
    let refused = "Error from server (Forbidden): claims is forbidden";
    for (no, said, failed) in [
        ("no - webhook: context deadline exceeded\n", "", refused),
        ("no\n", "Warning: the server is shutting down\n", refused),
        ("no\n", "", "Unable to connect to the server: i/o timeout"),
    ] {
        let passing = FakeCluster::new();
        passing.vouch("ada", "team-1", "team-1", passing.runner.key);
        passing.write("can-i", no);
        passing.write("can-i.said", said);
        passing.nth_read_fails(1, failed);
        let vouched = waited(&passing, &waits(Duration::ZERO));
        assert!(vouched.is_ok(), "{no}{said}{failed}: {vouched:?}");
        assert_eq!(reads(&passing), 2);
    }

    let gone = FakeCluster::new();
    let kubectl = gone.kubectl();
    std::fs::remove_file(gone.path("bin/kubectl")).unwrap();
    let why = vouched_within(&kubectl, &gone.pin(), &claimed(), &waits(Duration::ZERO));
    let why = why.unwrap_err();
    assert!(why.to_string().contains("could not be run"), "{why}");
}

#[test]
fn a_wait_whose_reads_fail_to_its_end_says_the_last_reads_error() {
    let cluster = FakeCluster::new();
    // Not counted, so the wait ends at a read that failed however slow this machine's reads are.
    cluster.nth_read(
        1,
        &on_its_way("Scheduling", "The runner's pod waits for a node."),
    );
    for at in 2..=200 {
        cluster.nth_read_fails(at, "Unable to connect to the server: i/o timeout");
    }
    let why = claimed_within(&cluster, Duration::from_millis(50)).unwrap_err();
    assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
    let said = why.to_string();
    assert!(said.contains("i/o timeout"), "{said}");
    assert!(said.contains("The runner's pod waits for a node"), "{said}");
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

/// What the operator writes on a Claim whose runner's pod it refuses (`operator/src/vouch.rs`,
/// `Vouching::condition`), its runner ready.
fn refused_by_the_operator() -> serde_json::Value {
    serde_json::json!({"status": {"conditions": [
        {"type": "Ready", "status": "True", "reason": "SandboxReady", "message": "Sandbox is ready"},
        {"type": "KeyPublished", "status": "False", "reason": "NotVouched", "message":
            "The cluster operator vouches for no key of this claim's runner: its pod is not the \
             one the operator's template makes (it differs in hostUsers)."},
    ]}})
}

/// The stand-in's claim `ada/team-1`.
fn claimed() -> Claimed {
    Claimed {
        namespace: "ada".into(),
        name: "team-1".into(),
        uid: CLAIM_UID.into(),
        requester: REQUESTER.into(),
    }
}

/// [`claimed`] waited on as `waits` says.
fn waited(cluster: &FakeCluster, waits: &Waits) -> Result<Vouched, Refused> {
    vouched_within(&cluster.kubectl(), &cluster.pin(), &claimed(), waits)
}

/// Waits of 10 minutes, a refusal ending them once it stood for `no`.
fn waits(no: Duration) -> Waits {
    Waits {
        refused_for: no,
        ..Waits::given(Duration::from_secs(600), Duration::from_millis(5))
    }
}

/// **A runner the operator refuses is said with the operator's reason, long before the wait is
/// up**, and no longer wait is offered for it.
#[test]
fn a_refused_runner_ends_the_wait_with_the_operators_reason() {
    let cluster = FakeCluster::new();
    cluster.write("claim.json", &refused_by_the_operator().to_string());
    let began = std::time::Instant::now();
    let why = waited(&cluster, &waits(Duration::from_millis(30))).unwrap_err();
    assert!(began.elapsed() < Duration::from_secs(300));
    assert!(matches!(why, Refused::Other(_)), "{why:?}");
    assert!(why.to_string().contains("it differs in hostUsers"), "{why}");
}

/// **The operator's refusal is said whole** (#11092): it names every label it did not accept, past
/// what is repeated of any other words.
#[test]
fn a_refusal_that_names_many_labels_is_said_whole() {
    let names: Vec<String> = (0..8)
        .map(|n| format!("a-long-prefix.of-a-platform.example.com/label-number-{n}"))
        .collect();
    let message = format!(
        "The cluster operator vouches for no key of this claim's runner: it carries labels that \
         are not among the labels a platform may set: {}",
        names.join(", ")
    );
    assert!(message.len() > super::MOST_REPEATED);
    let cluster = FakeCluster::new();
    let refused = serde_json::json!({"status": {"conditions": [
        {"type": "KeyPublished", "status": "False", "reason": "NotVouched", "message": message},
    ]}});
    cluster.write("claim.json", &refused.to_string());
    let why = waited(&cluster, &waits(Duration::ZERO)).unwrap_err();
    assert!(matches!(why, Refused::Other(_)), "{why:?}");
    assert!(why.to_string().contains(&message), "{why}");
}

/// **Only time the operator was read to refuse it counts as a refusal's**: not that of reads that
/// failed, and none from before it took the refusal back.
#[test]
fn a_refusals_time_stops_at_failed_reads_and_starts_again_once_taken_back() {
    for reads_fail in [true, false] {
        let cluster = FakeCluster::new();
        cluster.vouch("ada", "team-1", "team-1", cluster.runner.key);
        cluster.nth_read(1, &refused_by_the_operator());
        // Each read is 5 ms after the last at the soonest, so these take longer than the refusal
        // has to stand.
        for at in 2..=31 {
            if reads_fail {
                cluster.nth_read_fails(at, "Unable to connect to the server: i/o timeout");
            } else {
                cluster.nth_read(at, &on_its_way("Starting", "The runner is starting."));
            }
        }
        cluster.nth_read(32, &refused_by_the_operator());
        let vouched = waited(&cluster, &waits(Duration::from_millis(100)));
        assert!(vouched.is_ok(), "{vouched:?}");
        assert_eq!(reads(&cluster), 33);
    }
}

/// **What the operator could not apply is tried again**, so it is given the pool's own wait and is
/// no refusal, in the words of an operator from before it had a reason of its own too.
#[test]
fn a_claim_that_could_not_be_applied_is_given_the_pools_own_wait() {
    for reason in ["NotApplied", "NotVouched"] {
        let not_applied = serde_json::json!({"status": {"conditions": [
            {"type": "Ready", "status": "False", "reason": "Scheduling", "message": "waits"},
            {"type": "KeyPublished", "status": "False", "reason": reason, "message":
                "The cluster operator vouches for no key of this claim's runner: what its claim \
                 asks for could not be applied (etcdserver: request timed out)."},
        ]}});
        let cluster = FakeCluster::new();
        cluster.vouch("ada", "team-1", "team-1", cluster.runner.key);
        for at in 1..=3 {
            cluster.nth_read(at, &not_applied);
        }
        assert!(waited(&cluster, &waits(Duration::ZERO)).is_ok(), "{reason}");

        let never = FakeCluster::new();
        never.write("claim.json", &not_applied.to_string());
        let given = Waits {
            patience: Duration::from_millis(30),
            ..waits(Duration::ZERO)
        };
        let why = waited(&never, &given).unwrap_err();
        assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
        assert!(why.to_string().contains("request timed out"), "{why}");
    }
}

/// The operator looks again at a runner it refused, and may take it back: a refusal ends the wait
/// only once it has stood past that look.
#[test]
fn a_refusal_the_operator_takes_back_ends_nothing() {
    let cluster = FakeCluster::new();
    cluster.vouch("ada", "team-1", "team-1", cluster.runner.key);
    cluster.nth_read(1, &refused_by_the_operator());
    cluster.nth_read(2, &refused_by_the_operator());
    let vouched = waited(&cluster, &waits(Duration::from_secs(300))).unwrap();
    assert_eq!(vouched.pod, "team-1");

    // `RECHECK` in operator/src/vouch.rs is a minute.
    let given = Waits::given(Duration::from_secs(1200), Duration::from_secs(2));
    assert!(given.refused_for > Duration::from_secs(60));
    assert!(given.refused_for < Duration::from_secs(120));
}

/// **A claim held up for a reason someone may put right is given the pool's own wait**, not a
/// shorter one, and its end says the reason and offers a longer wait.
#[test]
fn a_claim_held_up_is_given_the_pools_own_wait_and_ends_with_its_reason() {
    for (reason, message) in [
        ("OverQuota", "5 claims"),
        ("PolicyNotInForce", "A cluster admin can install it again"),
    ] {
        let held = on_its_way(reason, message);
        // Counted, as a start is: nothing of its own ends the wait before the pool's.
        assert_eq!(standing_of(&held), Standing::Counted, "{reason}");
        let cluster = FakeCluster::new();
        cluster.write("claim.json", &held.to_string());
        let patience = Duration::from_millis(60);
        let began = std::time::Instant::now();
        let given = Waits {
            patience,
            ..waits(Duration::ZERO)
        };
        let why = waited(&cluster, &given).unwrap_err();
        assert!(began.elapsed() >= patience);
        assert!(matches!(why, Refused::WaitRanOut(_)), "{why:?}");
        let said = format!("{reason}: {message}");
        assert!(why.to_string().contains(&said), "{why}");
    }

    let freed = FakeCluster::new();
    freed.vouch("ada", "team-1", "team-1", freed.runner.key);
    freed.nth_read(1, &on_its_way("OverQuota", "5 claims"));
    freed.nth_read(
        2,
        &on_its_way("Pulling", "The runner's node is pulling its image."),
    );
    assert!(waited(&freed, &waits(Duration::from_secs(300))).is_ok());
}
