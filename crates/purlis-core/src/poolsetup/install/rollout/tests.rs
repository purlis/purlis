// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

/// `deployment`, with the status of one whose pod runs as it was applied.
pub(in crate::poolsetup) fn rolled(mut deployment: Value) -> Value {
    deployment["status"] = json!({
        "observedGeneration": 2, "replicas": 1, "updatedReplicas": 1, "availableReplicas": 1,
    });
    deployment
}

/// The Deployment of the image `new`, which the cluster has acted on and whose pod isn't up.
fn coming() -> Value {
    json!({
        "metadata": {"generation": 2},
        "spec": {
            "replicas": 1,
            "selector": {"matchLabels": {"app": "it", "part": "one"}},
            "template": {"spec": {"containers": [{"name": "main", "image": "new"}]}},
        },
        "status": {"observedGeneration": 2, "replicas": 1, "updatedReplicas": 1},
    })
}

fn refused_its_pod(why: &str) -> Value {
    let mut deployment = coming();
    deployment["status"] = json!({"observedGeneration": 2, "conditions": [
        {"type": "ReplicaFailure", "status": "True", "reason": "FailedCreate", "message": why},
    ]});
    deployment
}

/// The pods of a cluster whose one pod is of `image` and waits for `reason`.
fn waiting(image: &str, reason: &str) -> Value {
    json!({"items": [{
        "spec": {"containers": [{"name": "main", "image": image}]},
        "status": {"phase": "Pending", "containerStatuses": [
            {"name": "main", "state": {"waiting": {"reason": reason, "message": "says the cluster"}}},
        ]},
    }]})
}

/// The wait's answer on a cluster that stands as `looks`, one look after another and the last from
/// then on, each the Deployment (`None` for a read that fails) and its pods; and how many looks it
/// took.
fn waited(looks: &[(Option<Value>, Value)]) -> (Result<(), String>, usize) {
    waited_after(false, looks)
}

/// [`waited`], on a cluster that refused the pod before the apply where `refused_before`.
fn waited_after(
    refused_before: bool,
    looks: &[(Option<Value>, Value)],
) -> (Result<(), String>, usize) {
    let taken = std::cell::Cell::new(0);
    let run = |step: &str, args: &[&str], _: Option<&str>| {
        assert_eq!(step, "see it start");
        assert_eq!(args[..3], ["--namespace", "there", "get"], "{args:?}");
        if args[3] == "pods" {
            assert_eq!(args[4..6], ["--selector", "app=it,part=one"], "{args:?}");
            let at = (taken.get() - 1).min(looks.len() - 1);
            return Ok(looks[at].1.to_string());
        }
        assert_eq!(args[3], "deployment/it");
        let at = taken.get().min(looks.len() - 1);
        taken.set(taken.get() + 1);
        looks[at]
            .0
            .as_ref()
            .map(Value::to_string)
            .ok_or_else(|| Refused::Other("no route to the cluster".to_owned()))
    };
    let answer = until_up(
        &run,
        &Awaited {
            namespace: "there",
            deployment: "it",
            step: "see it start",
            refused_before,
        },
    )
    .map_err(|why| match why {
        NotUp::Down(why) => why,
        NotUp::Unread(why) => format!("unread: {why}"),
    });
    (answer, taken.get())
}

fn none() -> Value {
    json!({"items": []})
}

#[test]
fn it_is_waited_for_until_its_own_pod_is_available() {
    // As it was before this apply: up, and not yet acted on.
    let mut before = rolled(coming());
    before["status"]["observedGeneration"] = json!(1);
    // The pod before it still stands beside the new one.
    let mut both = rolled(coming());
    both["status"]["replicas"] = json!(2);
    let (answer, looks) = waited(&[
        (Some(before), none()),
        (Some(coming()), none()),
        (Some(both), none()),
        (Some(rolled(coming())), none()),
    ]);
    assert_eq!((answer, looks), (Ok(()), 4));
}

#[test]
fn a_pod_the_cluster_refuses_ends_the_wait_with_its_reason() {
    let full = || refused_its_pod("exceeded quota: none, requested: pods=1, limited: pods=0");
    let (answer, looks) = waited(&[(Some(full()), none())]);
    assert!(answer.unwrap_err().contains("exceeded quota: none"));
    assert_eq!(looks, 2);
    // What an earlier try left, gone at the next look.
    let (answer, _) = waited(&[(Some(full()), none()), (Some(rolled(coming())), none())]);
    assert_eq!(answer, Ok(()));
}

/// Pressed again once the quota was raised: the cluster still says what it said, until it tries.
#[test]
fn a_refusal_from_before_the_apply_ends_no_wait_early() {
    let full = || (Some(refused_its_pod("exceeded quota: none.")), none());
    assert!(refuses_its_pod(&full().0.unwrap()));
    assert!(!refuses_its_pod(&coming()));
    let (answer, looks) = waited_after(
        true,
        &[full(), full(), full(), (Some(rolled(coming())), none())],
    );
    assert_eq!((answer, looks), (Ok(()), 4));
    // It stays: waited for to the end, and said with why pressing again may help.
    let (answer, looks) = waited_after(true, &[full()]);
    let why = answer.unwrap_err();
    assert!(looks > 2, "{looks}");
    assert!(
        why.contains("exceeded quota: none. It said so before"),
        "{why}"
    );
    assert!(why.ends_with("some minutes to try again"), "{why}");
}

#[test]
fn a_webhook_that_does_not_answer_yet_is_waited_for() {
    let starting = || {
        refused_its_pod(
            "Internal error occurred: failed calling webhook \"pods.example.com\": failed to call \
             webhook: Post \"https://policy.example.svc:443/\": connect: connection refused",
        )
    };
    let (answer, looks) = waited(&[
        (Some(starting()), none()),
        (Some(starting()), none()),
        (Some(starting()), none()),
        (Some(rolled(coming())), none()),
    ]);
    assert_eq!((answer, looks), (Ok(()), 4));
}

#[test]
fn an_image_name_that_is_none_ends_the_wait_at_once() {
    let (answer, looks) = waited(&[(Some(coming()), waiting("new", "InvalidImageName"))]);
    assert_eq!(
        answer.unwrap_err(),
        "InvalidImageName: says the cluster",
        "the cluster's own reason"
    );
    assert_eq!(looks, 1);
}

#[test]
fn a_download_that_fails_again_ends_the_wait_and_one_that_mends_does_not() {
    let failing = |reason: &str| (Some(coming()), waiting("new", reason));
    let (answer, looks) = waited(&[
        failing("ErrImagePull"),
        failing("ErrImagePull"),
        failing("ImagePullBackOff"),
        failing("ErrImagePull"),
    ]);
    assert_eq!(
        answer.unwrap_err(),
        "ErrImagePull: says the cluster",
        "the cluster's own reason"
    );
    assert_eq!(
        looks, 4,
        "at its second failure, not at the first seen twice"
    );
    let (answer, _) = waited(&[failing("ErrImagePull"), (Some(rolled(coming())), none())]);
    assert_eq!(answer, Ok(()));
}

/// While the cluster tries again, the pod shows the failure before for as long as that takes.
#[test]
fn a_slow_download_after_one_that_failed_is_waited_for() {
    let mut looks = vec![(Some(coming()), waiting("new", "ErrImagePull"))];
    looks.extend(vec![
        (Some(coming()), waiting("new", "ImagePullBackOff"));
        60
    ]);
    looks.push((Some(rolled(coming())), none()));
    assert_eq!(waited(&looks), (Ok(()), 62));
}

#[test]
fn a_pod_of_an_earlier_image_says_nothing_of_this_one() {
    let (answer, _) = waited(&[
        (Some(coming()), waiting("old", "InvalidImageName")),
        (Some(rolled(coming())), none()),
    ]);
    assert_eq!(answer, Ok(()));
}

#[test]
fn reads_that_fail_are_tried_again_to_the_end_of_the_wait_and_said_as_unread() {
    let fails = || (None, none());
    let (answer, looks) = waited(&[fails(), fails(), fails(), (Some(rolled(coming())), none())]);
    assert_eq!((answer, looks), (Ok(()), 4));
    let (answer, looks) = waited(&[(Some(coming()), none()), fails()]);
    assert_eq!(answer.unwrap_err(), "unread: no route to the cluster");
    assert!(looks > 3, "{looks}");
}

#[test]
fn one_that_never_comes_up_is_said_with_what_the_cluster_says_of_it() {
    let nowhere = json!({"items": [{
        "spec": {"containers": [{"name": "main", "image": "new"}]},
        "status": {"phase": "Pending", "conditions": [
            {"type": "PodScheduled", "status": "False", "message": "0/3 nodes are available"},
        ]},
    }]});
    let (answer, _) = waited(&[(Some(coming()), nowhere)]);
    let why = answer.unwrap_err();
    assert!(why.starts_with("it wasn't up after "), "{why}");
    assert!(
        why.ends_with("The cluster says: no node takes its pod: 0/3 nodes are available"),
        "{why}"
    );
}
