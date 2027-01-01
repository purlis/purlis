// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An older published cluster operator is updated while a runner of it runs**: the manifests and
//! the image main published on 2026-11-22 (`operator/e2e/older-operator/`) are installed as an
//! older purlis installed them, a Claim on a Pool there becomes ready, and Pool setup's Update the
//! operator puts this build's in its place. The runner that ran goes on, its pod the same one and
//! not started again, and the updated operator makes another.
//!
//! It needs a bare cluster in `OLDER_OPERATOR_TEST_CONTEXT`, and the rest as
//! `pool_setup_on_a_kind_cluster` does. `operator/e2e/kind.sh` runs it with `--ignored`. An older
//! image that can't be pulled fails it, by name: it is never passed over.

#![cfg(unix)]

use std::time::{Duration, Instant};

use purlis_core::clusterpool::{Keeping, Kubectl};
use purlis_core::poolsetup::install::{OPERATOR_REPOSITORY, Part, PartId};
use purlis_core::poolsetup::{self, ActionId, Here, StepId};

use crate::pool_setup_on_a_kind_cluster::{kubectl, needed};

const OLDER_IMAGE: &str = include_str!("../../../../operator/e2e/older-operator/image.txt");
const OLDER_CRDS: &str = include_str!("../../../../operator/e2e/older-operator/crds.yaml");
const OLDER_POLICY: &str = include_str!("../../../../operator/e2e/older-operator/policy.yaml");
const OLDER_OPERATOR: &str = include_str!("../../../../operator/e2e/older-operator/operator.yaml");

const DEPLOYMENT: &str = "deployment/purlis-cluster-operator";

/// What kubectl printed, where it did as asked.
fn ran(on: &Kubectl, args: &[&str], input: Option<&str>) -> String {
    let answer = on.asked(args, input).unwrap();
    assert!(answer.ok, "kubectl {args:?}: {}", answer.said);
    answer.printed
}

/// Waits until the older operator runs, or says its image can't be pulled where that is why.
fn the_older_operator_runs(on: &Kubectl, image: &str) {
    let rolled = on
        .asked(
            &[
                "--namespace",
                "purlis-system",
                "rollout",
                "status",
                DEPLOYMENT,
                "--timeout=180s",
            ],
            None,
        )
        .unwrap();
    if rolled.ok {
        return;
    }
    let waits = ran(
        on,
        &[
            "--namespace",
            "purlis-system",
            "get",
            "pods",
            "--output",
            "jsonpath={range .items[*].status.containerStatuses[*]}{.state.waiting.reason}: {.state.waiting.message}{\"\\n\"}{end}",
        ],
        None,
    );
    assert!(
        !waits.contains("ImagePull"),
        "the older operator's image {image} can't be pulled, so no update from it was tried: {waits}"
    );
    panic!("the older operator never ran: {} {waits}", rolled.said);
}

/// Claims a fresh runner of the Pool `older` and waits until it is ready.
fn claimed(on: &Kubectl, name: &str) {
    let requester = on.whoami().unwrap();
    on.claim("default", name, "older", &requester, Keeping::Fresh)
        .unwrap();
    let waited = on
        .asked(
            &[
                "wait",
                "--for=condition=Ready",
                &format!("claims.runners.purlis.dev/{name}"),
                "--namespace",
                "default",
                "--timeout=300s",
            ],
            None,
        )
        .unwrap();
    assert!(
        waited.ok,
        "the Claim {name} never became ready: {} {:?}",
        waited.said,
        on.claim_said("default", name)
    );
}

/// Each runner's pod: its uid, and how often its containers were started again.
fn runners(on: &Kubectl) -> Vec<String> {
    let pods = ran(
        on,
        &[
            "get",
            "pods",
            "--all-namespaces",
            "--selector",
            "agents.x-k8s.io/sandbox-name-hash",
            "--output",
            "jsonpath={range .items[*]}{.metadata.uid} {.status.containerStatuses[*].restartCount}{\"\\n\"}{end}",
        ],
        None,
    );
    pods.lines().map(str::to_owned).collect()
}

#[test]
#[ignore = "needs a bare kind cluster: operator/e2e/kind.sh runs it"]
fn a_runner_goes_on_as_its_older_operator_is_updated_and_the_new_one_makes_another() {
    purlis_core::unsteered!();
    let context = needed("OLDER_OPERATOR_TEST_CONTEXT");
    let older = OLDER_IMAGE.trim();
    let config = tempfile::tempdir().unwrap();
    poolsetup::choose_cluster(config.path(), &context).unwrap();
    let kubectl = kubectl();
    let on = kubectl.clone().with_context(&context);
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("this test asks no Docker".into()),
        kubectl: Ok(&kubectl),
    };
    let operator_part = || -> Part {
        let setup = poolsetup::read(&here, None).unwrap();
        let parts = &setup.step(StepId::Install).unwrap().parts;
        let operator = parts.iter().find(|part| part.id == PartId::Operator);
        operator.expect("Install has the operator's part").clone()
    };

    // As an older purlis installed it: the same applies, of its own files.
    poolsetup::install_part(config.path(), &kubectl, PartId::Upstream)
        .unwrap_or_else(|why| panic!("agent-sandbox: {why}"));
    let apply = ["apply", "--server-side", "-f", "-"];
    ran(&on, &apply, Some(OLDER_CRDS));
    ran(&on, &apply, Some(OLDER_POLICY));
    poolsetup::install_part(config.path(), &kubectl, PartId::SigningKey)
        .unwrap_or_else(|why| panic!("the signing key: {why}"));
    let placeholder = format!("{OPERATOR_REPOSITORY}@sha256:{}", "0".repeat(64));
    assert_eq!(OLDER_OPERATOR.matches(&placeholder).count(), 1);
    ran(
        &on,
        &apply,
        Some(&OLDER_OPERATOR.replace(&placeholder, older)),
    );
    the_older_operator_runs(&on, older);

    // A Pool, and a runner of it that the older operator made, once Pool setup says Claims are
    // taken: the operator refuses for good one made before its policy settled.
    poolsetup::create_cluster_pool(
        config.path(),
        &kubectl,
        "older",
        &needed("POOL_SETUP_TEST_RUNNER_IMAGE"),
    )
    .unwrap();
    let by = Instant::now() + Duration::from_secs(120);
    loop {
        let setup = poolsetup::read(&here, None).unwrap();
        let next = setup.step(StepId::Pool).unwrap().next.as_ref();
        if next.map(|next| next.id) == Some(ActionId::AddClusterPool) {
            break;
        }
        assert!(Instant::now() < by, "the pool is never offered: {setup:#?}");
        std::thread::sleep(Duration::from_secs(1));
    }
    claimed(&on, "made-by-the-older");
    let before = runners(&on);
    assert_eq!(before.len(), 1, "{before:?}");

    // Updated, as the person's press does.
    poolsetup::choose_operator_image(
        config.path(),
        Some(&needed("POOL_SETUP_TEST_OPERATOR_IMAGE")),
    )
    .unwrap();
    let offered = operator_part()
        .next
        .expect("the older operator is offered its update");
    assert_eq!(offered.label, "Update the operator");
    poolsetup::install_part(config.path(), &kubectl, PartId::Operator)
        .unwrap_or_else(|why| panic!("the update: {why}"));
    let updated = operator_part();
    assert!(updated.done && updated.next.is_none(), "{updated:#?}");

    // The updated operator works, and the runner it found there is the one that ran.
    claimed(&on, "made-by-the-updated");
    let after = runners(&on);
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(
        after.contains(&before[0]),
        "the runner was replaced or started again: {before:?}, then {after:?}"
    );
    let first = ran(
        &on,
        &[
            "get",
            "claims.runners.purlis.dev/made-by-the-older",
            "--namespace",
            "default",
            "--output",
            "jsonpath={.status.conditions[?(@.type==\"Ready\")].status}",
        ],
        None,
    );
    assert_eq!(
        first,
        "True",
        "{:?}",
        on.claim_said("default", "made-by-the-older")
    );
}
