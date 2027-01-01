// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const OLD: &str = "ghcr.io/purlis/purlis-cluster-operator@sha256:1111111111111111111111111111111111111111111111111111111111111111";
const NEW: &str = "ghcr.io/purlis/purlis-cluster-operator@sha256:2222222222222222222222222222222222222222222222222222222222222222";
const MIRROR: &str = "registry.example.com/operator@sha256:2222222222222222222222222222222222222222222222222222222222222222";
const ELSEWHERE: &str = "registry.example.com/own@sha256:3333333333333333333333333333333333333333333333333333333333333333";

#[test]
fn a_release_names_only_purlis_own_operator_by_its_digest_and_anything_else_is_none() {
    assert_eq!(named_by_the_release(Some(NEW)), Some(NEW));
    let spaced = format!("{NEW}\n");
    for said in [
        None,
        Some(""),
        Some("ghcr.io/purlis/purlis-cluster-operator:main"),
        Some(MIRROR),
        Some(&NEW[..NEW.len() - 1]),
        Some(&spaced),
    ] {
        assert_eq!(named_by_the_release(said), None, "{said:?}");
    }
}

#[test]
fn a_release_installs_its_own_digest_from_a_mirror_if_one_is_named() {
    assert_eq!(picked(Some(NEW), None), Some(NEW));
    assert_eq!(picked(Some(NEW), Some(MIRROR)), Some(MIRROR));
    // One typed for an earlier build never goes with this one's files.
    assert_eq!(picked(Some(NEW), Some(OLD)), Some(NEW));
    // A build that names none takes what the person named, or nothing.
    assert_eq!(picked(None, Some(OLD)), Some(OLD));
    assert_eq!(picked(None, None), None);
}

#[test]
fn a_release_refuses_another_digest_under_options_and_says_its_own() {
    let why = another_than(Some(NEW), OLD).unwrap();
    assert!(why.contains(NEW) && why.contains("mirror"), "{why}");
    assert_eq!(another_than(Some(NEW), MIRROR), None);
    assert_eq!(another_than(None, OLD), None);
}

const SET: (&str, &str) = ("kubectl-set", "Update");
const APPLIED: (&str, &str) = ("kubectl", "Apply");

/// The Deployment purlis's manifest makes, from `image`, whose image field `owners` hold, applied
/// by purlis `version`.
pub(crate) fn a_deployment(image: &str, owners: &[(&str, &str)], version: Option<&str>) -> Value {
    let held: Vec<Value> = owners
        .iter()
        .map(|(manager, operation)| {
            json!({"manager": manager, "operation": operation, "fieldsV1": {
                "f:spec": {"f:template": {"f:spec": {"f:containers": {
                    "k:{\"name\":\"operator\"}": {"f:image": {}}
                }}}}
            }})
        })
        .collect();
    let mut made = json!({
        "metadata": {
            "labels": {
                "app.kubernetes.io/name": "purlis-cluster-operator",
                "app.kubernetes.io/part-of": "purlis",
            },
            "resourceVersion": "42",
            "managedFields": held,
        },
        "spec": {"template": {"spec": {
            "serviceAccountName": "purlis-cluster-operator",
            "containers": [{"name": "operator", "image": image}],
        }}},
    });
    if let Some(version) = version {
        made["metadata"]["annotations"] = json!({VERSION_ANNOTATION: version});
    }
    made
}

fn left_alone(deployment: &Value) -> Option<String> {
    Found::of(deployment).unwrap().left_alone(Some(NEW))
}

#[test]
fn only_an_operator_of_purlis_own_install_may_be_updated() {
    for own in [
        a_deployment(OLD, &[APPLIED], None),
        a_deployment(OLD, &[SET], None),
        a_deployment(OLD, &[APPLIED, SET], Some("0.0.1")),
        // An update that stopped after `kubectl set image`'s hold was released: nobody's.
        a_deployment(OLD, &[], None),
        // From a mirror, as purlis's own install applied it.
        a_deployment(ELSEWHERE, &[APPLIED], Some("0.0.1")),
    ] {
        assert_eq!(left_alone(&own), None, "{own}");
    }
    let mut chart = a_deployment(OLD, &[APPLIED], None);
    chart["metadata"]["annotations"] = json!({"meta.helm.sh/release-name": "operator"});
    let mut unlabelled = a_deployment(OLD, &[APPLIED], None);
    unlabelled["metadata"]["labels"] = json!({});
    let mut account = a_deployment(OLD, &[APPLIED], None);
    account["spec"]["template"]["spec"]["serviceAccountName"] = json!("default");
    let mut container = a_deployment(OLD, &[APPLIED], None);
    container["spec"]["template"]["spec"]["containers"][0]["name"] = json!("main");
    for theirs in [
        chart,
        unlabelled,
        account,
        container,
        a_deployment(OLD, &[("helm", "Update")], None),
        a_deployment(OLD, &[APPLIED, ("argocd-controller", "Apply")], None),
        a_deployment(ELSEWHERE, &[APPLIED], None),
        a_deployment(ELSEWHERE, &[APPLIED], Some("not a version")),
        // Somebody's own image, set over purlis's install.
        a_deployment(ELSEWHERE, &[SET], Some("0.0.1")),
    ] {
        let why = left_alone(&theirs).unwrap_or_else(|| panic!("{theirs}"));
        assert!(why.contains("whoever installed it updates it"), "{why}");
    }
}

#[test]
fn an_operators_age_is_told_by_the_version_that_applied_it() {
    let found = |version| Found::of(&a_deployment(OLD, &[APPLIED], version)).unwrap();
    assert!(found(Some("999.0.0")).newer());
    for version in [None, Some("0.0.1"), Some(ours()), Some("not a version")] {
        assert!(!found(version).newer(), "{version:?}");
    }
    assert_eq!(found(Some("0.0.1")).age(), "purlis 0.0.1 installed it");
    assert!(found(None).age().contains("can't be told"));
    assert!(found(Some("not a version")).age().contains("can't be told"));
}

/// The operator's pod as kubectl lists it, with this status.
fn pods(status: &Value) -> Value {
    json!({"items": [
        {"metadata": {"name": "evicted"}, "status": {"phase": "Failed"}},
        {"metadata": {"name": "operator-1"}, "status": status},
    ]})
}

fn container(ready: bool, restarts: u64, state: &Value) -> Value {
    pods(&json!({"containerStatuses": [
        {"name": "sidecar", "ready": true, "restartCount": 0},
        {"name": "operator", "ready": ready, "restartCount": restarts, "state": state},
    ]}))
}

#[test]
fn a_pod_that_isnt_ready_gives_the_clusters_own_reason() {
    let why = |listed: Value| match of_pods(&listed) {
        Some(Stands::Not { why, ended }) => (why, ended),
        other => panic!("{other:?}"),
    };
    let waiting = |waiting: Value| container(false, 0, &json!({"waiting": waiting}));
    assert_eq!(
        why(waiting(
            json!({"reason": "ImagePullBackOff", "message": "Back-off pulling image"})
        )),
        ("ImagePullBackOff: Back-off pulling image".to_owned(), None)
    );
    let (making, _) = why(waiting(json!({"reason": "ContainerCreating"})));
    assert!(making.contains("may still be downloading"), "{making}");
    let (nowhere, _) = why(pods(&json!({"conditions": [
        {"type": "PodScheduled", "status": "False", "message": "0/3 nodes are available"}
    ]})));
    assert!(nowhere.contains("0/3 nodes are available"), "{nowhere}");
    let (_, ended) = why(container(false, 2, &json!({"waiting": {}})));
    assert_eq!(ended.as_deref(), Some("operator-1"));
    assert_eq!(of_pods(&json!({"items": []})), None);
}

/// The wait, on a cluster whose pod is listed as `looks`, one after another.
fn waited(looks: &[Value], before: Option<&str>) -> Result<(), Refused> {
    let at = std::cell::Cell::new(0);
    let run = |_: &str, args: &[&str], _: Option<&str>| {
        Ok(if args.contains(&"pods") {
            at.set(at.get() + 1);
            looks[at.get() - 1].to_string()
        } else if args.contains(&"logs") {
            "\u{1b}[31mERROR\u{1b}[0m no signing key\n".to_owned()
        } else {
            rollout::tests::rolled(json!({})).to_string()
        })
    };
    until_it_runs(&run, before, false)
}

#[test]
fn an_operator_that_starts_and_stops_is_not_ready_and_its_own_words_say_why() {
    let up = |restarts| container(true, restarts, &json!({}));
    waited(&[up(1), up(1)], None).unwrap();
    // Up as the rollout ends, then started again.
    let why = waited(&[up(0), up(1)], None).unwrap_err().to_string();
    assert!(why.contains("it stopped and was started again"), "{why}");
    assert!(why.contains("It said: ERROR no signing key"), "{why}");
    assert!(!why.contains("before it"), "{why}");
    // In the place of another, which has stopped.
    let why = waited(&[up(0), up(1)], Some(OLD)).unwrap_err().to_string();
    assert!(
        why.contains("from ghcr.io/purlis/purlis-cluster-operator@sha256:1111"),
        "{why}"
    );
    assert!(
        why.contains("this cluster's pools have no operator"),
        "{why}"
    );
}

/// The Deployment can't be read for the whole wait. Found up and steady right after, the operator
/// runs; else that couldn't be read, and nothing is said of it or of the one before it.
#[test]
fn an_operator_that_couldnt_be_read_is_not_said_to_be_down() {
    for read_after in [true, false] {
        let waited = std::cell::Cell::new(false);
        let run = |_: &str, args: &[&str], _: Option<&str>| {
            if args.contains(&"pods") {
                waited.set(true);
                return Ok(container(true, 0, &json!({})).to_string());
            }
            if waited.get() && read_after {
                return Ok(rollout::tests::rolled(json!({})).to_string());
            }
            Err(Refused::Other("no route to the cluster".to_owned()))
        };
        let answer = until_it_runs(&run, Some(OLD), false);
        if read_after {
            answer.unwrap();
        } else {
            let why = answer.unwrap_err().to_string();
            assert!(why.contains("couldn't be read: no route"), "{why}");
            assert!(!why.contains("isn't running"), "{why}");
            assert!(!why.contains("has stopped"), "{why}");
        }
    }
}
