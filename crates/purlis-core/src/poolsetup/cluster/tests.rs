// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::*;
use super::*;

use StepState::{Attention, Current, Done, Later};

fn on_a_cluster(cluster: ClusterFacts) -> Facts {
    Facts {
        engine: Engine::Missing,
        stopped: None,
        passed_over: None,
        elsewhere: None,
        connect: None,
        pool: None,
        identity: Identity::signed_out_of_github(),
        repos: true,
        cluster,
    }
}

fn contexts(names: &[&str], current: Option<&str>) -> ClusterFacts {
    ClusterFacts {
        contexts: names.iter().map(|name| (*name).to_owned()).collect(),
        current: current.map(str::to_owned),
        ..ClusterFacts::default()
    }
}

fn chose(context: &str) -> Choices {
    Choices {
        kind: Some(Kind::Cluster),
        context: Some(context.to_owned()),
        ..Choices::default()
    }
}

fn states(setup: &Setup) -> Vec<StepState> {
    setup.steps.iter().map(|step| step.state).collect()
}

/// Doctor's report on a cluster with nothing on it, as `docs/cluster-operator.md` shows it.
fn nothing_installed() -> doctor::Report {
    doctor::Report {
        holds: vec![
            "asked context kind-team, API server https://127.0.0.1:6443/".into(),
            "Kubernetes v1.36.4".into(),
            "you may apply the install's cluster-scoped definitions".into(),
        ],
        notes: Vec::new(),
        findings: vec![doctor::Finding {
            install: true,
            ..doctor::Finding::new(
                "upstream agent-sandbox v1.0.6: not installed",
                "apply it, step 1 of the install",
            )
        }],
    }
}

fn empty_cluster() -> Installed {
    Installed {
        definitions: false,
        key: false,
        operator: Operator::Absent,
        claims: Some((0, 0)),
        claims_in_force_in: None,
        found: None,
    }
}

fn chosen(report: doctor::Report, installed: Installed) -> ClusterFacts {
    ClusterFacts {
        chosen: Some("kind-team".into()),
        doctor: Some(report),
        installed: Some(Ok(installed)),
        ..contexts(&["kind-team"], Some("kind-team"))
    }
}

#[test]
fn a_cluster_has_the_seven_steps_of_the_ruling_in_order() {
    let names: Vec<_> = Kind::Cluster.steps().iter().map(|s| s.name()).collect();
    assert_eq!(
        names,
        [
            "Where chats run",
            "Check the cluster",
            "Install",
            "Pool",
            "Sign-ins",
            "Forge sign-in",
            "Try it"
        ]
    );
}

#[test]
fn where_on_a_cluster_recommends_the_current_context_and_keeps_nothing_until_it_is_chosen() {
    let facts = on_a_cluster(contexts(&["kind-team", "prod"], Some("kind-team")));
    let setup = of(Kind::Cluster, &facts, &Choices::default());
    let place = setup.step(StepId::Where).unwrap();
    assert_eq!(place.state, Current);
    assert!(place.findings[0].contains("context kind-team"), "{place:?}");
    assert!(place.findings[0].contains("keeps none of it"), "{place:?}");
    assert_eq!(place.next.as_ref().unwrap().id, ActionId::UseCluster);
    assert_eq!(setup.contexts.recommended.as_deref(), Some("kind-team"));
    assert_eq!(setup.contexts.chosen, None);
    // Docker is the choice purlis didn't recommend.
    assert_eq!(place.also.as_ref().unwrap().id, ActionId::UseDocker);
}

#[test]
fn where_with_no_context_says_there_is_no_cluster_and_offers_docker() {
    let setup = of(
        Kind::Cluster,
        &on_a_cluster(contexts(&[], None)),
        &Choices::default(),
    );
    let place = setup.step(StepId::Where).unwrap();
    assert_eq!(place.state, Attention);
    assert!(place.findings[0].contains("names no cluster"), "{place:?}");
    assert_eq!(place.next.as_ref().unwrap().id, ActionId::UseDocker);
}

#[test]
fn where_without_kubectl_opens_its_install_page() {
    let facts = on_a_cluster(ClusterFacts {
        no_kubectl: Some("purlis found no kubectl on this machine".into()),
        ..ClusterFacts::default()
    });
    let setup = of(Kind::Cluster, &facts, &Choices::default());
    let next = setup.step(StepId::Where).unwrap().next.clone().unwrap();
    assert_eq!(next.id, ActionId::GetKubectl);
    assert_eq!(next.url.as_deref(), Some(KUBECTL_INSTALL_PAGE));
}

#[test]
fn a_docker_setup_offers_the_cluster_its_kubeconfig_names_as_the_other_choice() {
    let facts = Facts {
        engine: Engine::Ready,
        ..on_a_cluster(contexts(&["kind-team"], Some("kind-team")))
    };
    let setup = of(Kind::Docker, &facts, &Choices::default());
    let place = setup.step(StepId::Where).unwrap();
    assert_eq!(place.next.as_ref().unwrap().id, ActionId::UseDocker);
    assert_eq!(place.also.as_ref().unwrap().id, ActionId::UseCluster);
}

#[test]
fn the_cluster_is_recommended_where_docker_isnt_ready_and_a_context_is_found() {
    let found = contexts(&["kind-team"], Some("kind-team"));
    let none = Choices::default();
    assert_eq!(kind_of(&none, Engine::Missing, None, &found), Kind::Cluster);
    assert_eq!(kind_of(&none, Engine::Ready, None, &found), Kind::Docker);
    assert_eq!(
        kind_of(&none, Engine::Missing, None, &contexts(&[], None)),
        Kind::Docker
    );
    // What the person chose wins over what purlis recommends.
    let docker = Choices {
        kind: Some(Kind::Docker),
        ..Choices::default()
    };
    assert_eq!(
        kind_of(&docker, Engine::Missing, None, &found),
        Kind::Docker
    );
}

#[test]
fn a_cluster_with_nothing_on_it_passes_the_check_and_leaves_upstream_to_the_install() {
    let facts = on_a_cluster(chosen(nothing_installed(), empty_cluster()));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(
        states(&setup)[..4],
        [Done, Done, Current, Later],
        "{setup:#?}"
    );
    let check = setup.step(StepId::Check).unwrap();
    assert_eq!(check.line.as_deref(), Some("Ready for the install"));
    let said: Vec<(Verdict, &str, Option<&str>)> = check
        .checks
        .iter()
        .map(|line| (line.verdict, line.title.as_str(), line.more.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            (
                Verdict::Ok,
                "asked context kind-team, API server https://127.0.0.1:6443/",
                None
            ),
            (Verdict::Ok, "Kubernetes v1.36.4", None),
            (
                Verdict::Ok,
                "you may apply the install's cluster-scoped definitions",
                None
            ),
            (
                Verdict::Todo,
                "upstream agent-sandbox v1.0.6: not installed",
                Some("The Install step adds it.")
            ),
        ]
    );
    assert_eq!(setup.at, Some(StepId::Install));
}

#[test]
fn a_cluster_that_lacks_what_the_install_doesnt_add_stops_at_the_check_saying_what() {
    let mut report = nothing_installed();
    report.holds.remove(1);
    report.findings.push(doctor::Finding::new(
        "Kubernetes 1.36 or later: this cluster runs v1.33.2",
        "upgrade the cluster to Kubernetes 1.36 or later",
    ));
    let facts = on_a_cluster(chosen(report, empty_cluster()));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(setup.at, Some(StepId::Check));
    let check = setup.step(StepId::Check).unwrap();
    assert_eq!(check.state, Attention);
    assert!(
        check
            .checks
            .iter()
            .any(|line| line.verdict == Verdict::Missing
                && line.title == "Kubernetes 1.36 or later: this cluster runs v1.33.2"
                && line.more.as_deref()
                    == Some("Next: upgrade the cluster to Kubernetes 1.36 or later.")),
        "{check:#?}"
    );
    assert_eq!(check.next.as_ref().unwrap().id, ActionId::CheckAgain);
    // Nothing after it is offered.
    assert_eq!(setup.step(StepId::Install).unwrap().state, Later);
}

#[test]
fn an_installed_operator_shows_check_and_install_done_with_what_was_found() {
    let facts = on_a_cluster(ClusterFacts {
        chosen: Some("kind-team".into()),
        doctor: None,
        installed: Some(Ok(Installed {
            definitions: true,
            key: true,
            operator: Operator::Running {
                image: "ghcr.io/purlis/purlis-cluster-operator@sha256:abc".into(),
            },
            claims: Some((3, 2)),
            claims_in_force_in: None,
            found: None,
        })),
        ..contexts(&["kind-team"], Some("kind-team"))
    });
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(states(&setup)[..4], [Done, Done, Done, Current]);
    let check = setup.step(StepId::Check).unwrap();
    assert!(
        check.findings[0].contains("ghcr.io/purlis/purlis-cluster-operator@sha256:abc"),
        "{check:#?}"
    );
    assert_eq!(check.checks[0].title, "purlis's cluster operator runs");
    assert_eq!(setup.at, Some(StepId::Pool));
}

#[test]
fn a_context_chosen_is_kept_by_its_name_alone() {
    let config = tempfile::tempdir().unwrap();
    choose_cluster(config.path(), "kind-team").unwrap();
    let choices = read_choices(config.path()).unwrap();
    assert_eq!(choices.kind, Some(Kind::Cluster));
    assert_eq!(choices.context.as_deref(), Some("kind-team"));
    let kept = crate::poolsetup::tests::the_draft_on_file(config.path());
    let mut keys: Vec<&String> = kept.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["cluster", "place", "started", "version"], "{kept}");
    assert_eq!(kept["cluster"], serde_json::json!({"context": "kind-team"}));
}

#[test]
fn a_name_no_context_could_have_is_refused() {
    let config = tempfile::tempdir().unwrap();
    assert!(choose_cluster(config.path(), "--kubeconfig=/tmp/x").is_err());
    assert!(choose_cluster(config.path(), "two words\nhere").is_err());
}

/// A stand-in kubectl answering as a kind cluster with nothing installed answers, and recording
/// each run's words.
#[cfg(unix)]
fn fresh_kind(dir: &std::path::Path) -> Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    let ran = dir.join("ran");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *"config view --minify --output json" | *"config view --minify --raw --output json") printf '%s' '{{"clusters":[{{"cluster":{{"server":"https://127.0.0.1:6443/"}}}}]}}' ;;
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"kind-team"}}],"current-context":"kind-team"}}' ;;
  *"version --output json") printf '%s' '{{"serverVersion":{{"major":"1","minor":"36","gitVersion":"v1.36.4"}}}}' ;;
  *"auth can-i"*) echo yes ;;
  *"get namespaces --selector"*) printf '%s' '{{"items":[]}}' ;;
  *"get nodes --output jsonpath="*) printf 'kind-control-plane\tlinux\t6.17.0-14-generic\n' ;;
  *"--ignore-not-found"*) ;;
  *"get claims"*) printf '%s' '{{"items":[]}}' ;;
  *) echo "unexpected: $*" >&2; exit 3 ;;
esac
"#,
            ran = ran.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Kubectl::at(script)
}

#[cfg(unix)]
#[test]
fn doctor_through_kubectl_says_of_a_fresh_cluster_what_the_operators_doctor_says() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = fresh_kind(dir.path());
    let facts = super::read(Ok(&kubectl), Some("kind-team"), true, RUN_WITHIN);
    let report = facts.doctor.clone().expect("doctor was asked");
    assert_eq!(
        report.to_string(),
        "ok: asked context kind-team, API server https://127.0.0.1:6443/\n\
         ok: Kubernetes v1.36.4\n\
         ok: Linux 6.12 or later on every node (1)\n\
         ok: you may apply the install's cluster-scoped definitions\n\
         missing: upstream agent-sandbox v1.0.6: not installed. Next: apply it, step 1 of the \
         install: kubectl apply --server-side -k operator/vendor/agent-sandbox/v1.0.6.\n\
         1 missing: install the cluster operator once doctor finds nothing missing"
    );
    assert_eq!(facts.installed, Some(Ok(empty_cluster())));
    // Every run was on the chosen context.
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    for line in ran
        .lines()
        .filter(|line| !line.starts_with("config view --output"))
    {
        assert!(line.starts_with("--context kind-team "), "{line}");
    }
}

#[cfg(unix)]
#[test]
fn the_signing_keys_secret_is_only_looked_for_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = fresh_kind(dir.path());
    let _ = super::read(Ok(&kubectl), Some("kind-team"), true, RUN_WITHIN);
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    let secrets: Vec<&str> = ran.lines().filter(|line| line.contains("secret")).collect();
    assert_eq!(secrets.len(), 1, "{ran}");
    // kubectl's table, which the API server fills with columns and never with what it holds.
    assert!(!secrets[0].contains("--output"), "{}", secrets[0]);
}

#[cfg(unix)]
#[test]
fn a_setup_on_docker_asks_the_cluster_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = fresh_kind(dir.path());
    let facts = super::read(Ok(&kubectl), Some("kind-team"), false, RUN_WITHIN);
    assert_eq!(facts.contexts, ["kind-team"]);
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    assert_eq!(
        ran.lines().collect::<Vec<_>>(),
        ["config view --output json"]
    );
}

fn operator_runs(pools: &[&str]) -> ClusterFacts {
    ClusterFacts {
        chosen: Some("kind-team".into()),
        installed: Some(Ok(Installed {
            definitions: true,
            key: true,
            operator: Operator::Running {
                image: "ghcr.io/purlis/purlis-cluster-operator@sha256:abc".into(),
            },
            claims: Some((0, 0)),
            claims_in_force_in: None,
            found: None,
        })),
        pools: Some(pools.iter().map(|pool| (*pool).to_owned()).collect()),
        ..contexts(&["kind-team"], Some("kind-team"))
    }
}

/// The key a kept pool pinned, as its row spells it.
const PINNED: &str = "ed25519:79b5562e8fe654f94078b112e8a98ba7901f853ae695bed7e0e3910bad049664";

fn a_cluster_pool(owned: bool, mints: bool, sign_ins: SignIns) -> PoolFacts {
    PoolFacts {
        name: "team".into(),
        runner: Runner::Running,
        sign_ins,
        others: None,
        paired: true,
        cluster: Some(KeptHere {
            context: "kind-team".into(),
            pool: "team".into(),
            owned,
            mints,
            pinned: PINNED.into(),
            now: crate::pools::PinNow::Holds,
        }),
    }
}

#[test]
fn a_cluster_with_no_pool_offers_to_create_one() {
    let facts = on_a_cluster(operator_runs(&[]));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(setup.at, Some(StepId::Pool));
    let pool = setup.step(StepId::Pool).unwrap();
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::CreateClusterPool);
    let see = pool.see.as_ref().unwrap();
    assert!(see.text.contains("kind: Pool"), "{see:?}");
    assert!(
        see.text
            .starts_with("kubectl --context kind-team create -f - "),
        "{see:?}"
    );
}

/// **Where another operator runs, Install says so and Pool leads there** (#11157), before a pool is
/// made and after.
#[test]
fn an_operator_that_can_be_updated_is_said_on_install_and_led_to_from_pool() {
    let image = |digit: &str| {
        format!(
            "{}@sha256:{}",
            super::super::install::OPERATOR_REPOSITORY,
            digit.repeat(64)
        )
    };
    let with = |runs: &str, pool: Option<PoolFacts>| {
        let mut cluster = operator_runs(&["team"]);
        let there = super::super::install::operator::tests::a_deployment(
            runs,
            &[("kubectl", "Apply")],
            None,
        );
        if let Some(Ok(installed)) = cluster.installed.as_mut() {
            installed.operator = Operator::Running { image: runs.into() };
            installed.found = super::super::install::operator::Found::of(&there);
        }
        cluster.doctor = None;
        let mut choices = chose("kind-team");
        choices.operator_image = Some(image("2"));
        // A cluster's upstream isn't asked once an operator runs.
        let facts = Facts {
            pool,
            ..on_a_cluster(cluster)
        };
        of(Kind::Cluster, &facts, &choices)
    };
    let kept = || Some(a_cluster_pool(true, true, SignIns::NotAsked));
    for pool in [None, kept()] {
        let setup = with(&image("1"), pool);
        let install = setup.step(StepId::Install).unwrap();
        assert_eq!(
            install.line.as_deref(),
            Some("Installed. The operator can be updated")
        );
        assert!(install.findings[0].contains("Update the operator"));
        let also = setup.step(StepId::Pool).unwrap().also.as_ref().unwrap();
        assert_eq!(also.id, ActionId::OpenInstall);
        assert!(also.does.contains("isn't the one this purlis installs"));
    }
    let same = with(&image("2"), kept());
    assert_eq!(
        same.step(StepId::Install).unwrap().line.as_deref(),
        Some("Installed")
    );
    assert_eq!(same.step(StepId::Pool).unwrap().also, None);
}

#[test]
fn a_teammate_on_a_cluster_with_pools_is_offered_to_add_one_and_passes_install() {
    let facts = on_a_cluster(operator_runs(&["team", "gpu"]));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(states(&setup)[..4], [Done, Done, Done, Current]);
    let pool = setup.step(StepId::Pool).unwrap();
    assert!(
        pool.findings[0].contains("these pools: team, gpu"),
        "{pool:?}"
    );
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::AddClusterPool);
}

/// The operator refuses for good a Claim made within its settle time of the policy on claims
/// (`operator/src/admission.rs`, #3854), so a pool is added only once the policy is in force.
fn policy_in_force_in(seconds: u64, pools: &[&str]) -> ClusterFacts {
    let mut facts = operator_runs(pools);
    if let Some(Ok(installed)) = facts.installed.as_mut() {
        installed.claims_in_force_in = Some(seconds);
    }
    facts
}

#[test]
fn a_pool_is_added_only_once_the_policy_on_claims_is_in_force() {
    let facts = on_a_cluster(policy_in_force_in(12, &["team"]));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    let pool = setup.step(StepId::Pool).unwrap();
    assert_eq!(pool.state, Attention, "{pool:?}");
    assert!(
        pool.next
            .as_ref()
            .is_none_or(|next| next.id != ActionId::AddClusterPool),
        "{pool:?}"
    );
    assert!(pool.findings[0].contains("12 seconds"), "{pool:?}");

    // A Pool is made meanwhile: the policy holds Claims, not Pools.
    let empty = on_a_cluster(policy_in_force_in(12, &[]));
    let setup = of(Kind::Cluster, &empty, &chose("kind-team"));
    let pool = setup.step(StepId::Pool).unwrap();
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::CreateClusterPool);

    // In force: Add the pool here.
    let ready = on_a_cluster(policy_in_force_in(0, &["team"]));
    let setup = of(Kind::Cluster, &ready, &chose("kind-team"));
    let pool = setup.step(StepId::Pool).unwrap();
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::AddClusterPool);
}

#[test]
fn the_policy_on_claims_is_in_force_its_settle_time_after_the_later_of_it_and_its_binding() {
    let at = |text: &str| str::parse::<jiff::Timestamp>(text).unwrap();
    let policy = "2026-11-13T08:03:40Z";
    let binding = "2026-11-13T08:03:41Z";
    assert_eq!(
        in_force_in(policy, binding, at("2026-11-13T08:04:02Z")),
        Some(14)
    );
    assert_eq!(
        in_force_in(binding, policy, at("2026-11-13T08:04:02Z")),
        Some(14)
    );
    assert_eq!(
        in_force_in(policy, binding, at("2026-11-13T08:05:00Z")),
        Some(0)
    );
    assert_eq!(in_force_in("", binding, at("2026-11-13T08:05:00Z")), None);
}

#[test]
fn a_cluster_pool_not_marked_as_yours_asks_to_be_marked_before_any_sign_in() {
    let facts = Facts {
        pool: Some(a_cluster_pool(false, false, SignIns::NotYours)),
        ..on_a_cluster(operator_runs(&["team"]))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(setup.step(StepId::Pool).unwrap().state, Done);
    let sign_ins = setup.step(StepId::Signins).unwrap();
    assert_eq!(sign_ins.state, Current);
    assert!(
        sign_ins.findings[0].contains("isn't marked as your own"),
        "{sign_ins:?}"
    );
    assert_eq!(sign_ins.next.as_ref().unwrap().id, ActionId::MarkAsOwn);
}

/// **Sign-ins says a sleeping cluster runner is asleep and offers to wake it**, and one on its way
/// back is only asked again.
#[test]
fn sign_ins_offers_to_wake_a_sleeping_cluster_runner() {
    let with = |runner: Runner, sign_ins: SignIns| {
        let facts = Facts {
            pool: Some(PoolFacts {
                runner,
                ..a_cluster_pool(true, true, sign_ins)
            }),
            ..on_a_cluster(operator_runs(&["team"]))
        };
        let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
        setup.step(StepId::Signins).unwrap().clone()
    };
    let asleep = with(Runner::Asleep, SignIns::NotAsked);
    assert_eq!(asleep.state, Current, "{asleep:?}");
    assert!(asleep.findings[0].contains("is asleep"), "{asleep:?}");
    let next = asleep.next.as_ref().unwrap();
    assert_eq!(next.id, ActionId::WakeRunner);
    assert!(next.does.contains("your cluster"), "{next:?}");

    let back = with(Runner::Running, SignIns::ComingBack);
    assert!(back.findings[0].contains("is waking up"), "{back:?}");
    assert_eq!(back.next.as_ref().unwrap().id, ActionId::CheckAgain);
}

#[test]
fn a_cluster_pool_that_doesnt_mint_shows_the_opt_in_by_hand_and_never_a_vaults_key() {
    let facts = Facts {
        pool: Some(a_cluster_pool(true, false, SignIns::Read(Vec::new()))),
        ..on_a_cluster(operator_runs(&["team"]))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    let see = setup.step(StepId::Identity).unwrap().see.clone().unwrap();
    assert!(see.text.contains("mintInCluster\":true"), "{}", see.text);
    assert!(
        see.text.contains("<the key GitHub gave you>.pem"),
        "{}",
        see.text
    );
    assert!(!see.text.contains("purlis secret"), "{}", see.text);
    assert!(!see.text.contains("vault "), "{}", see.text);
    // One that mints already shows no opt-in.
    let minting = Facts {
        pool: Some(a_cluster_pool(true, true, SignIns::Read(Vec::new()))),
        ..facts
    };
    let setup = of(Kind::Cluster, &minting, &chose("kind-team"));
    assert!(setup.step(StepId::Identity).unwrap().see.is_none());
}

#[test]
fn a_cluster_pools_setup_is_on_the_cluster_kind_whatever_was_chosen() {
    let docker = Choices {
        kind: Some(Kind::Docker),
        ..Choices::default()
    };
    assert_eq!(
        kind_of(&docker, Engine::Ready, Some(true), &ClusterFacts::default()),
        Kind::Cluster
    );
    assert_eq!(
        kind_of(
            &chose("x"),
            Engine::Ready,
            Some(false),
            &ClusterFacts::default()
        ),
        Kind::Docker
    );
}

#[cfg(unix)]
#[test]
fn the_pool_made_names_its_image_by_digest_and_nothing_else() {
    let image = "ghcr.io/purlis/purlis-runner@sha256:".to_owned() + &"a".repeat(64);
    assert_eq!(
        pool_definition("team", &image),
        format!(
            "apiVersion: runners.purlis.dev/v1alpha1\nkind: Pool\nmetadata:\n  name: team\nspec:\n  image: {image}\n"
        )
    );
    let dir = tempfile::tempdir().unwrap();
    let kubectl = fresh_kind(dir.path());
    assert!(create_pool(&kubectl, "team", "ghcr.io/purlis/purlis-runner:latest", &[]).is_err());
    assert!(create_pool(&kubectl, "Team!", &image, &[]).is_err());
    // Nothing reached the cluster.
    assert!(!dir.path().join("ran").exists());
}

#[test]
fn a_new_setup_forgets_the_context_chosen_and_keeps_the_operators_image() {
    let config = tempfile::tempdir().unwrap();
    choose_cluster(config.path(), "kind-team").unwrap();
    let image = "ghcr.io/purlis/purlis-cluster-operator@sha256:".to_owned() + &"d".repeat(64);
    choose_operator_image(config.path(), Some(&image)).unwrap();
    start_adding(config.path()).unwrap();
    let choices = read_choices(config.path()).unwrap();
    assert_eq!(choices.kind, None);
    assert_eq!(choices.context, None);
    assert_eq!(choices.operator_image.as_deref(), Some(image.as_str()));
}

/// A teammate's cluster (#4495): purlis's definitions are served, and their sign-in can't read
/// the install, so nothing of it is known but that it is their team's.
fn joining(pools: Option<&[&str]>) -> ClusterFacts {
    ClusterFacts {
        chosen: Some("kind-team".into()),
        joining: true,
        pools: pools.map(|pools| pools.iter().map(|pool| (*pool).to_owned()).collect()),
        ..contexts(&["kind-team"], Some("kind-team"))
    }
}

#[test]
fn a_teammate_who_cannot_read_the_install_passes_check_and_install_with_no_admin_setting() {
    let setup = of(
        Kind::Cluster,
        &on_a_cluster(joining(Some(&["team"]))),
        &chose("kind-team"),
    );
    assert_eq!(states(&setup)[..4], [Done, Done, Done, Current]);
    let check = setup.step(StepId::Check).unwrap();
    assert!(check.findings[0].contains("your team"), "{check:?}");
    assert!(
        check.see.is_none(),
        "doctor's commands are an admin's: {check:?}"
    );
    let install = setup.step(StepId::Install).unwrap();
    assert_eq!(install.line.as_deref(), Some("Installed by your team"));
    assert!(install.parts.is_empty(), "{install:?}");
    assert!(install.undo.is_none(), "{install:?}");
    assert!(install.see.is_none(), "{install:?}");
    assert!(setup.contexts.joining);
    let pool = setup.step(StepId::Pool).unwrap();
    assert!(pool.findings[0].contains("the pool team"), "{pool:?}");
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::AddClusterPool);
    assert!(pool.see.is_none(), "making a Pool is an admin's: {pool:?}");
}

#[test]
fn a_teammate_who_cannot_list_the_pools_is_asked_for_the_name_their_admin_gave() {
    for pools in [None, Some(&[][..])] {
        let setup = of(
            Kind::Cluster,
            &on_a_cluster(joining(pools)),
            &chose("kind-team"),
        );
        let pool = setup.step(StepId::Pool).unwrap();
        assert_eq!(pool.state, Current);
        assert!(pool.findings[0].contains("pool's name"), "{pool:?}");
        assert_eq!(pool.next.as_ref().unwrap().id, ActionId::AddClusterPool);
    }
}

#[test]
fn a_teammate_is_shown_no_minting_opt_in() {
    let facts = Facts {
        pool: Some(a_cluster_pool(true, false, SignIns::Read(Vec::new()))),
        ..on_a_cluster(joining(None))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert!(setup.step(StepId::Identity).unwrap().see.is_none());
}

#[test]
fn a_kept_pool_whose_pool_names_a_key_never_vouched_for_asks_for_it_to_be_checked_again() {
    let named = "ed25519:".to_owned() + &"ab".repeat(32);
    let mut pool = a_cluster_pool(true, false, SignIns::Read(Vec::new()));
    let kept = pool.cluster.as_mut().unwrap();
    kept.now = crate::pools::PinNow::Changed {
        named: named.clone(),
    };
    let facts = Facts {
        pool: Some(pool),
        ..on_a_cluster(joining(None))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    let step = setup.step(StepId::Pool).unwrap();
    assert_eq!(step.state, Attention);
    assert!(
        step.findings[0].contains("another cluster operator key"),
        "{step:?}"
    );
    assert_eq!(step.next.as_ref().unwrap().id, ActionId::CheckKeyAgain);
    assert_eq!(setup.contexts.named_now.as_deref(), Some(named.as_str()));
    assert_eq!(setup.contexts.pinned.as_deref(), Some(PINNED));
    // Nothing after it reads as done while links to its runner are refused.
    assert_eq!(setup.at, Some(StepId::Pool));
    // The key the Pool names now is never shown before it is confirmed: not in what
    // `purlis pool setup --json` prints either, which is this setup serialised.
    let printed = serde_json::to_string(&setup).unwrap();
    assert!(
        !printed.contains(named.trim_start_matches("ed25519:")),
        "{printed}"
    );
    assert!(!printed.contains("named_now"), "{printed}");
}

#[test]
fn a_kept_pool_whose_pool_is_in_another_cluster_is_added_again_and_never_pinned_again() {
    let mut pool = a_cluster_pool(true, false, SignIns::Read(Vec::new()));
    pool.cluster.as_mut().unwrap().now = crate::pools::PinNow::OtherCluster;
    let facts = Facts {
        pool: Some(pool),
        ..on_a_cluster(operator_runs(&["team"]))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    let step = setup.step(StepId::Pool).unwrap();
    assert_eq!(step.state, Attention);
    assert!(step.findings[0].contains("another cluster"), "{step:?}");
    assert_eq!(step.next.as_ref().unwrap().id, ActionId::RemovePool);
    assert_eq!(setup.contexts.named_now, None);
}

#[test]
fn a_kept_pool_shows_the_key_pinned_here_for_teammates_to_check_theirs_against() {
    let facts = Facts {
        pool: Some(a_cluster_pool(true, false, SignIns::Read(Vec::new()))),
        ..on_a_cluster(operator_runs(&["team"]))
    };
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(setup.step(StepId::Pool).unwrap().state, Done);
    assert_eq!(setup.contexts.pinned.as_deref(), Some(PINNED));
    assert_eq!(setup.contexts.named_now, None);
}

/// A stand-in kubectl answering as a cluster purlis is installed on answers a teammate holding
/// the guide's rights alone: the definitions are served, and every read of the install, of
/// another namespace or of the list of pools is forbidden.
#[cfg(unix)]
fn teammates_kind(dir: &std::path::Path) -> Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    let ran = dir.join("ran");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"kind-team"}}],"current-context":"kind-team"}}' ;;
  *"api-resources --api-group runners.purlis.dev --output name") printf 'claims.runners.purlis.dev\npools.runners.purlis.dev\n' ;;
  *"auth can-i"*) echo no; exit 1 ;;
  *) echo 'Error from server (Forbidden): forbidden' >&2; exit 1 ;;
esac
"#,
            ran = ran.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Kubectl::at(script)
}

#[cfg(unix)]
#[test]
fn a_teammate_with_the_guides_rights_alone_is_read_as_joining_and_doctor_isnt_asked() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = teammates_kind(dir.path());
    let facts = super::read(Ok(&kubectl), Some("kind-team"), true, RUN_WITHIN);
    assert!(facts.joining, "{facts:?}");
    assert_eq!(facts.doctor, None);
    assert_eq!(facts.installed, None);
    assert_eq!(facts.pools, None);
    // The Pool step says the nodes weren't checked, and what it offers is as it was.
    let setup = of(Kind::Cluster, &on_a_cluster(facts), &chose("kind-team"));
    let pool = setup.step(StepId::Pool).unwrap();
    assert!(
        pool.findings
            .iter()
            .any(|said| said.contains("wasn't checked: your sign-in may not list nodes")),
        "{pool:?}"
    );
    assert_ne!(pool.state, Attention, "{pool:?}");
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::AddClusterPool);
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    assert!(!ran.contains("secret"), "{ran}");
    // A slow list of nodes can't cost the pools: they are asked for first.
    let asked = |what: &str| ran.find(what).unwrap_or_else(|| panic!("no {what}: {ran}"));
    assert!(
        asked("get pools.runners.purlis.dev") < asked("get nodes"),
        "{ran}"
    );
}

#[cfg(unix)]
#[test]
fn a_cluster_without_purlis_whose_install_cant_be_read_is_not_joining() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = teammates_kind(dir.path());
    // The definitions aren't served: discovery names nothing of the group.
    let script = std::fs::read_to_string(dir.path().join("kubectl")).unwrap();
    std::fs::write(
        dir.path().join("kubectl"),
        script.replace(
            r"printf 'claims.runners.purlis.dev\npools.runners.purlis.dev\n'",
            ":",
        ),
    )
    .unwrap();
    let facts = super::read(Ok(&kubectl), Some("kind-team"), true, RUN_WITHIN);
    assert!(!facts.joining, "{facts:?}");
    assert!(facts.doctor.is_some(), "doctor says what is lacking");
}

#[test]
fn a_kubeconfig_chosen_is_kept_beside_its_context_as_one_file() {
    let config = tempfile::tempdir().unwrap();
    let file = config.path().join("team.yaml");
    std::fs::write(&file, "apiVersion: v1\n").unwrap();
    choose_cluster_in(config.path(), Some(&file), "kind-team").unwrap();
    let choices = read_choices(config.path()).unwrap();
    assert_eq!(choices.kubeconfig.as_deref(), Some(file.as_path()));
    assert_eq!(choices.context.as_deref(), Some("kind-team"));
    let kept = crate::poolsetup::tests::the_draft_on_file(config.path());
    let mut keys: Vec<&String> = kept.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["cluster", "place", "started", "version"], "{kept}");
    assert_eq!(
        kept["cluster"],
        serde_json::json!({"context": "kind-team", "kubeconfig": file.display().to_string()})
    );
}

#[test]
fn a_kubeconfig_that_merges_files_or_isnt_a_file_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let one = config.path().join("a.yaml");
    std::fs::write(&one, "x").unwrap();
    // `KUBECONFIG=a:b` merges; setup never does (#7192).
    let merged = PathBuf::from(format!("{}:{}", one.display(), one.display()));
    assert!(choose_cluster_in(config.path(), Some(&merged), "kind-team").is_err());
    assert!(
        choose_cluster_in(config.path(), Some(Path::new("relative.yaml")), "kind-team").is_err()
    );
    assert!(
        choose_cluster_in(
            config.path(),
            Some(&config.path().join("missing.yaml")),
            "kind-team"
        )
        .is_err()
    );
    assert_eq!(read_choices(config.path()).unwrap(), Choices::default());
}

#[test]
fn the_kubeconfig_shown_is_the_one_chosen_else_the_homes_when_it_exists() {
    let home = tempfile::tempdir().unwrap();
    let mut choices = Choices::default();
    assert_eq!(kubeconfig_shown(&choices, Some(home.path())), None);
    std::fs::create_dir(home.path().join(".kube")).unwrap();
    std::fs::write(home.path().join(".kube/config"), "x").unwrap();
    assert_eq!(
        kubeconfig_shown(&choices, Some(home.path())),
        Some(home.path().join(".kube/config"))
    );
    choices.kubeconfig = Some(PathBuf::from("/elsewhere/team.yaml"));
    assert_eq!(
        kubeconfig_shown(&choices, Some(home.path())),
        Some(PathBuf::from("/elsewhere/team.yaml"))
    );
}

/// **A cluster whose nodes start no chat is said before a pool is made there**, on the Pool step
/// too: an operator installed already passes doctor by.
#[test]
fn the_pool_step_says_which_nodes_are_older_than_a_runner_needs() {
    let with = |kernels: doctor::Kernels, pools: &[&str]| {
        let facts = on_a_cluster(ClusterFacts {
            kernels: Some(kernels),
            ..operator_runs(pools)
        });
        let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
        setup.step(StepId::Pool).unwrap().clone()
    };
    for pools in [&[][..], &["team"][..]] {
        let every = with(
            doctor::Kernels::AllOlder("a (5.15.0-309.el8uek.x86_64)".into()),
            pools,
        );
        assert_eq!(every.state, Attention, "{every:?}");
        assert!(every.findings[0].contains("a (5.15.0-309"), "{every:?}");
        assert!(
            every.findings[0].contains("Linux 6.12 or later"),
            "{every:?}"
        );

        let some = with(
            doctor::Kernels::SomeOlder("b (5.15.0-309.el8uek.x86_64)".into()),
            pools,
        );
        assert_eq!(some.state, Current, "{some:?}");
        let said = some.findings.last().unwrap();
        assert!(
            said.contains("Runners need nodes with Linux 6.12"),
            "{said}"
        );
        assert!(said.contains("b (5.15.0-309"), "{said}");

        let hold = with(doctor::Kernels::Hold { nodes: 3 }, pools);
        assert_eq!(hold.findings.len(), 1, "{hold:?}");
    }
}

/// A note stops nothing: Check the cluster passes, and shows it as not checked.
#[test]
fn a_note_of_doctors_is_a_line_of_check_the_cluster_and_stops_nothing() {
    let report = doctor::Report {
        notes: vec!["Whether the nodes run Linux 6.12 or later wasn't checked".into()],
        ..nothing_installed()
    };
    let facts = on_a_cluster(chosen(report, empty_cluster()));
    let setup = of(Kind::Cluster, &facts, &chose("kind-team"));
    assert_eq!(setup.step(StepId::Check).unwrap().state, Done);
    let lines = super::checks_of(&facts);
    assert!(
        lines
            .iter()
            .any(|line| line.verdict == Verdict::Skip && line.title.contains("wasn't checked")),
        "{lines:?}"
    );
}

/// A stand-in kubectl whose context `team` is only in the kubeconfig at `file`, as where the
/// person's default kubeconfig lacks it (#11086): any other run fails as kubectl does.
#[cfg(unix)]
fn only_in(dir: &std::path::Path, file: &std::path::Path) -> Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  "--kubeconfig {file} "*) ;;
  *) echo 'error: context "team" does not exist' >&2; exit 1 ;;
esac
case "$*" in
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"team"}}],"current-context":"team"}}' ;;
  *"version --output json") printf '%s' '{{"serverVersion":{{"major":"1","minor":"36","gitVersion":"v1.36.4"}}}}' ;;
  *"auth can-i"*) echo yes ;;
  *"get namespaces --selector"*) printf '%s' '{{"items":[]}}' ;;
  *"get namespace kube-system"*) printf '%s' '{{"metadata":{{"uid":"5f0c1d2e-8a4b-4c1d-9e2f-3a5b7c9d1e0f"}}}}' ;;
  *"get pods --selector app.kubernetes.io/name="*) printf '%s' '{{"items":[{{"metadata":{{"name":"operator-1"}},"status":{{"containerStatuses":[{{"name":"operator","ready":true,"restartCount":0}}]}}}}]}}' ;;
  *" -f -"*) cat > /dev/null ;;
  *"get deployment/"*"--show-managed-fields"*) ;;
  *"get deployment/"*) printf '%s' '{up}' ;;
esac
exit 0
"#,
            ran = dir.join("ran").display(),
            file = file.display(),
            up = r#"{"status":{"replicas":1,"updatedReplicas":1,"availableReplicas":1}}"#,
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Kubectl::at(script)
}

/// A kubeconfig in `dir`, chosen on Where with its context `team`.
#[cfg(unix)]
fn a_file_chosen(dir: &std::path::Path) -> PathBuf {
    let file = dir.join("team.yaml");
    std::fs::write(&file, "apiVersion: v1\n").unwrap();
    choose_cluster_in(dir, Some(&file), "team").unwrap();
    file
}

#[cfg(unix)]
#[test]
fn each_part_of_the_install_reads_the_kubeconfig_chosen_on_where() {
    use crate::poolsetup::install::PartId;
    for part in PartId::ALL {
        let config = tempfile::tempdir().unwrap();
        let file = a_file_chosen(config.path());
        let image = format!("{}@sha256:{}", install::OPERATOR_REPOSITORY, "a".repeat(64));
        choose_operator_image(config.path(), Some(&image)).unwrap();
        let kubectl = only_in(config.path(), &file);
        install_part(config.path(), &kubectl, part).unwrap_or_else(|why| panic!("{part:?}: {why}"));
        // The key it made is kept with the cluster it was made in, asked of the same file.
        assert_eq!(
            keysmade::read(config.path())
                .unwrap()
                .into_iter()
                .map(|made| (made.context, made.cluster))
                .collect::<Vec<_>>(),
            (part == PartId::SigningKey)
                .then(|| (
                    "team".to_owned(),
                    "5f0c1d2e-8a4b-4c1d-9e2f-3a5b7c9d1e0f".to_owned()
                ))
                .into_iter()
                .collect::<Vec<_>>(),
            "{part:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn the_pool_is_made_through_the_kubeconfig_chosen_on_where() {
    let config = tempfile::tempdir().unwrap();
    let file = a_file_chosen(config.path());
    let kubectl = only_in(config.path(), &file);
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    create_cluster_pool(config.path(), &kubectl, "team", &image).unwrap();
}

#[cfg(unix)]
#[test]
fn the_recheck_for_the_admin_reads_the_kubeconfig_asked_about_even_once_a_new_setup_starts() {
    let config = tempfile::tempdir().unwrap();
    let file = a_file_chosen(config.path());
    let kubectl = only_in(config.path(), &file);
    admin::asked(config.path(), None, 1).unwrap();
    // A new setup forgets the file chosen, and the ask goes on.
    start_adding(config.path()).unwrap();
    assert_eq!(read_choices(config.path()).unwrap().kubeconfig, None);
    assert!(admin::recheck(config.path(), Ok(&kubectl), 2).unwrap());
}

/// What `kubectl` reads of a setup, or of the pool `pool`'s.
#[cfg(unix)]
fn read_through(config: &Path, kubectl: &Kubectl, pool: Option<&str>) -> Setup {
    let here = Here {
        config,
        plane: None,
        docker: None,
        engine: Err("no engine".into()),
        kubectl: Ok(kubectl),
    };
    crate::poolsetup::read(&here, pool).unwrap()
}

#[cfg(unix)]
#[test]
fn doctor_and_the_commands_by_hand_name_the_kubeconfig_chosen_on_where() {
    let config = tempfile::tempdir().unwrap();
    let file = a_file_chosen(config.path());
    let kubectl = only_in(config.path(), &file);
    let setup = read_through(config.path(), &kubectl, None);
    assert_eq!(setup.step(StepId::Where).unwrap().state, Done);
    assert_eq!(setup.step(StepId::Check).unwrap().state, Done, "{setup:?}");
    assert_eq!(
        setup.contexts.kubeconfig.as_deref(),
        Some(file.display().to_string().as_str())
    );
    let named = format!("kubectl --kubeconfig {}", file.display());
    let see = |id| setup.step(id).unwrap().see.as_ref().unwrap().text.clone();
    assert_eq!(see(StepId::Where), format!("{named} config get-contexts"));
    for id in [StepId::Check, StepId::Install] {
        let text = see(id);
        assert!(text.contains(&format!("{named} --context team ")), "{text}");
        assert!(!text.contains("kubectl --context"), "{text}");
    }
}

/// A pool here already signs in with its own copy of its context (#3292), whatever file the setup
/// under way chose.
#[cfg(unix)]
#[test]
fn a_kept_pools_setup_reads_the_kubeconfig_the_pool_keeps() {
    let config = tempfile::tempdir().unwrap();
    a_file_chosen(config.path());
    let copy = runners::kubeconfig_kept_at(config.path(), "kept");
    runners::keep_kubeconfig(config.path(), "kept", "{}").unwrap();
    let pool = runners::ClusterPool::new(
        "kept",
        &copy,
        "team",
        "kept",
        "purlis-ada",
        crate::clusterpool::PoolPin {
            key: crate::clusterpool::OperatorKey::of_public([7; 32]),
            cluster: "5f0c1d2e-8a4b-4c1d-9e2f-3a5b7c9d1e0f".into(),
        },
    )
    .unwrap();
    let locked = runners::lock(config.path());
    runners::record_cluster_pool_locked(config.path(), &pool, &locked).unwrap();
    // A pool is kept with its runner: one without is refused before its cluster is read.
    let device = |id: &str| purlis_session_protocol::hostlink::Pinned {
        device: id.into(),
        key: purlis_session_protocol::hostlink::LinkKey::generate()
            .unwrap()
            .public(),
    };
    let kept = runners::ClusterKept {
        name: "kept".into(),
        claimed: crate::clusterpool::Claimed {
            namespace: "purlis-ada".into(),
            name: "kept-1".into(),
            uid: "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60".into(),
            requester: "ada@example.com".into(),
        },
        pod: "kept-1".into(),
        pinned: device("01JB0RUNNER0000000000000000"),
        paired: 1_800_000_000,
        chat: None,
        of: None,
    };
    let ours = device("01JA0DESKT0P00000000000000");
    runners::keep_cluster_runner_locked(config.path(), &kept, &ours, &locked).unwrap();
    drop(locked);
    let kubectl = only_in(config.path(), &copy);
    let setup = read_through(config.path(), &kubectl, Some("kept"));
    assert_eq!(setup.contexts.names, ["team"]);
    assert_eq!(
        setup.contexts.kubeconfig.as_deref(),
        Some(copy.display().to_string().as_str())
    );
}

/// A stand-in kubectl in `folder`, on the context `team`, which signs in with `plugin`: it writes
/// down every run in `ran`.
#[cfg(unix)]
fn signing_in_with(folder: &Path, plugin: &Path, ran: &Path) -> Kubectl {
    let script = folder.join("kubectl");
    runnable_at(
        &script,
        &format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *"config view --minify"*) printf '%s' '{{"users":[{{"name":"ada","user":{{"exec":{{"command":"{plugin}"}}}}}}]}}' ;;
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"team"}}],"current-context":"team"}}' ;;
esac
exit 0
"#,
            ran = ran.display(),
            plugin = plugin.display(),
        ),
    );
    Kubectl::at(script)
}

#[cfg(unix)]
fn runnable_at(script: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(script, text).unwrap();
    std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What each step that reaches the cluster says when it runs through `kubectl`.
#[cfg(unix)]
fn every_step(config: &Path, kubectl: &Kubectl) -> Vec<(&'static str, String)> {
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let setup = read_through(config, kubectl, None);
    let said = setup
        .steps
        .iter()
        .find(|step| step.state == Attention)
        .map(|step| step.findings.join(" "))
        .unwrap_or_default();
    // The operator's part is its update too, where another one runs.
    let install = install::PartId::ALL
        .map(|part| (part.name(), install_part(config, kubectl, part)))
        .map(|(part, pressed)| (part, pressed.unwrap_err().to_string()));
    let made = create_cluster_pool(config, kubectl, "team", &image);
    admin::asked(config, None, 1).unwrap();
    assert!(!admin::recheck(config, Ok(kubectl), 2).unwrap());
    let others = [
        ("the read", said),
        ("making the pool", made.unwrap_err().to_string()),
    ];
    others.into_iter().chain(install).collect()
}

/// kubectl is checked before its first run, in every step (#11088).
#[cfg(unix)]
#[test]
fn no_step_runs_a_kubectl_that_everyone_can_change() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    a_file_chosen(config.path());
    let (open, ran) = (config.path().join("bin"), config.path().join("ran"));
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o757)).unwrap();
    // Anew for each step, as each finds this machine's.
    let kubectl = signing_in_with(&open, Path::new("/bin/sh"), &ran);
    for (step, said) in every_step(config.path(), &kubectl) {
        assert!(said.contains("chmod o-w "), "{step}: {said}");
    }
    assert!(!ran.exists(), "{:?}", std::fs::read_to_string(&ran));
}

/// So is the program the context signs in with, before the cluster is reached (#11088).
#[cfg(unix)]
#[test]
fn no_step_reaches_the_cluster_with_a_sign_in_program_that_everyone_can_change() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    a_file_chosen(config.path());
    let (open, ran) = (config.path().join("plugins"), config.path().join("ran"));
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o757)).unwrap();
    let plugin = open.join("oci");
    runnable_at(&plugin, "#!/bin/sh\n");
    let kubectl = signing_in_with(config.path(), &plugin, &ran);
    for (step, said) in every_step(config.path(), &kubectl) {
        assert!(
            said.contains(&plugin.display().to_string()),
            "{step}: {said}"
        );
        assert!(said.contains("chmod o-w "), "{step}: {said}");
    }
    let ran = std::fs::read_to_string(&ran).unwrap();
    assert!(ran.lines().all(|run| run.contains("config view")), "{ran}");
}

/// A context whose program the person hasn't said yes to is asked about on Where, and no step runs
/// anything on it but `kubectl config view`, which starts no program.
#[cfg(unix)]
#[test]
fn no_step_runs_anything_on_a_context_before_the_person_said_yes_to_its_program() {
    let config = tempfile::tempdir().unwrap();
    a_file_chosen(config.path());
    let (plugin, ran) = (config.path().join("oci"), config.path().join("ran"));
    runnable_at(&plugin, "#!/bin/sh\n");
    let kubectl = signing_in_with(config.path(), &plugin, &ran);
    for (step, said) in every_step(config.path(), &kubectl) {
        assert!(said.contains("signs in with a program"), "{step}: {said}");
    }
    let runs = std::fs::read_to_string(&ran).unwrap();
    assert!(
        runs.lines().all(|run| run.contains("config view")),
        "{runs}"
    );

    let setup = read_through(config.path(), &kubectl, None);
    assert_eq!(setup.at, Some(StepId::Where));
    let asks = setup.contexts.asks.expect("the question");
    assert_eq!(asks.program, plugin.display().to_string());

    // The yes names the program by its whole path, and nothing else.
    let at = Named::kept(config.path(), None).unwrap();
    let named = |program: &Path| {
        let code = &asks.code();
        signs_in_confirmed(
            config.path(),
            &kubectl,
            &at,
            crate::poolsetup::signin::Yes::Named { program, code },
        )
    };
    assert!(named(Path::new("/usr/bin/oci")).is_err());
    assert!(signs_in_asked(config.path(), &kubectl, &at).is_some());
    named(&plugin).unwrap();
    assert_eq!(signs_in_asked(config.path(), &kubectl, &at), None);

    std::fs::remove_file(&ran).unwrap();
    let setup = read_through(config.path(), &kubectl, None);
    assert_eq!(setup.contexts.asks, None);
    assert_eq!(setup.step(StepId::Where).unwrap().state, Done);
    let runs = std::fs::read_to_string(&ran).unwrap();
    assert!(
        runs.lines().any(|run| !run.contains("config view")),
        "the cluster is asked now: {runs}"
    );
}

/// The certificate is one of the parts: its file's contents, under a name that stays the same.
#[cfg(unix)]
#[test]
fn a_certificate_file_whose_contents_change_is_asked_about_again() {
    let config = tempfile::tempdir().unwrap();
    let (script, file) = (config.path().join("kubectl"), config.path().join("ca.pem"));
    let view = serde_json::json!({
        "clusters": [{"cluster": {
            "server": "https://10.0.0.1", "certificate-authority": file.display().to_string()
        }}],
        "users": [{"user": {"token": "made-up", "exec": {"command": "/bin/sh"}}}],
    });
    runnable_at(&script, &format!("#!/bin/sh\nprintf '%s' '{view}'\n"));
    let kubectl = Kubectl::at(script);
    let now = || wanted_by(&kubectl, "team").map(|wanted| wanted.unwrap());
    std::fs::write(&file, "ABC").unwrap();
    let before = now().unwrap();
    assert_eq!(
        before.certificate.as_deref(),
        Some("b5d4045c3f466fa91fe2cc6abe79232a1a57cdf104f7a26e716e0a1e2789df78")
    );
    std::fs::write(&file, "ABD").unwrap();
    let after = now().unwrap();
    assert_eq!(before.certificate_file, after.certificate_file);
    assert_ne!(before.certificate, after.certificate);
    // One that can't be read is no certificate the person could be shown.
    std::fs::remove_file(&file).unwrap();
    let why = now().unwrap_err().said();
    assert!(why.contains("ca.pem can't be read"), "{why}");
}

/// The kubeconfig a kubectl is pointed at is the one read, where the person chose none: the default
/// one in their home is never read in its place, and is only where a path it names is looked for.
#[cfg(unix)]
#[test]
fn a_kubectl_pointed_at_a_kubeconfig_is_read_as_it_is_pointed() {
    let config = tempfile::tempdir().unwrap();
    let script = config.path().join("kubectl");
    let runs = config.path().join("runs");
    let view = serde_json::json!({
        "clusters": [{"cluster": {"certificate-authority": "ca.pem"}}],
        "users": [{"user": {"exec": {"command": "/bin/sh"}}}],
    });
    let told = runs.display();
    runnable_at(
        &script,
        &format!("#!/bin/sh\necho \"$*\" >> '{told}'\nprintf '%s' '{view}'\n"),
    );
    let home = config.path().join("home");
    let (own, default) = (config.path().join("own"), home.join(".kube"));
    for (folder, holds) in [(&own, "ABC"), (&default, "ABD")] {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("ca.pem"), holds).unwrap();
    }
    let signs_in_by = |kubectl: &Kubectl| {
        let way = Way {
            kubeconfig: None,
            context: Some("team"),
            plugin_dir: None,
        };
        let wanted = reaching(config.path(), kubectl, way, Some(&home)).wanted;
        let asked = std::fs::read_to_string(&runs).unwrap();
        std::fs::remove_file(&runs).unwrap();
        (wanted.unwrap().certificate_file.unwrap(), asked)
    };

    let pointed = Kubectl::at(&script).with_kubeconfig(own.join("team.yaml"));
    let (file, asked) = signs_in_by(&pointed);
    assert_eq!(file, own.join("ca.pem").display().to_string());
    assert!(asked.contains("team.yaml"), "{asked}");
    assert!(!asked.contains(".kube"), "{asked}");

    let (file, asked) = signs_in_by(&Kubectl::at(&script));
    assert_eq!(file, default.join("ca.pem").display().to_string());
    assert!(!asked.contains("--kubeconfig"), "{asked}");
}

/// Only a plain file of a certificate's size is read, and no longer than it is given.
#[cfg(unix)]
#[test]
fn a_certificate_file_is_read_within_a_limit() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("ca.pem");
    let long = std::time::Duration::from_secs(30);
    let refused = |file: &Path, within| certificate_in(file, within).unwrap_err().to_string();
    std::fs::write(&file, vec![b'a'; 1_000_000]).unwrap();
    assert_eq!(certificate_in(&file, long).unwrap().len(), 1_000_000);
    std::fs::write(&file, vec![b'a'; 1_000_001]).unwrap();
    assert!(refused(&file, long).contains("too large"));
    assert!(refused(folder.path(), long).contains("isn't a file"));
    let pipe = folder.path().join("pipe");
    let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(&pipe));
    assert!(made.unwrap().success());
    assert!(refused(&pipe, long).contains("isn't a file"));
    assert!(refused(&file, std::time::Duration::ZERO).contains("too long"));
}

/// kubectl prints a certificate's path as the kubeconfig has it, and reads it from the kubeconfig's
/// own folder.
#[cfg(unix)]
#[test]
fn a_certificate_named_from_the_kubeconfigs_folder_is_read_there() {
    let config = tempfile::tempdir().unwrap();
    let script = config.path().join("kubectl");
    let view = serde_json::json!({
        "clusters": [{"cluster": {"certificate-authority": "certs/ca.pem"}}],
        "users": [{"user": {"exec": {"command": "/bin/sh"}}}],
    });
    runnable_at(&script, &format!("#!/bin/sh\nprintf '%s' '{view}'\n"));
    let file = config.path().join("certs").join("ca.pem");
    std::fs::create_dir(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "ABC").unwrap();
    let kubectl = Kubectl::at(&script).with_kubeconfig(config.path().join("team.yaml"));
    let wanted = wanted_by(&kubectl, "team").map(Option::unwrap).unwrap();
    assert_eq!(
        wanted.certificate_file.as_deref(),
        Some(&*file.display().to_string())
    );
    assert!(wanted.certificate.is_some());
    // With no kubeconfig named, no folder is guessed.
    assert!(wanted_by(&Kubectl::at(&script), "team").is_err());
}

/// A kubectl that never answers is ended: the question's own read has a time limit.
#[cfg(unix)]
#[test]
fn a_kubectl_that_never_answers_is_ended_as_the_sign_in_is_read() {
    let config = tempfile::tempdir().unwrap();
    let script = config.path().join("kubectl");
    runnable_at(&script, "#!/bin/sh\nexec sleep 600\n");
    let started = std::time::Instant::now();
    assert!(wanted_by(&Kubectl::at(script), "team").is_err());
    assert!(
        started.elapsed() < RUN_WITHIN * 4,
        "{:?}",
        started.elapsed()
    );
}

/// A command with a line break in it is refused where the context is chosen, with no question.
#[cfg(unix)]
#[test]
fn a_program_with_a_line_break_in_its_name_is_refused_with_no_question() {
    let config = tempfile::tempdir().unwrap();
    a_file_chosen(config.path());
    let ran = config.path().join("ran");
    let kubectl = signing_in_with(config.path(), Path::new("/opt/oci\\n/bin/sh"), &ran);
    let setup = read_through(config.path(), &kubectl, None);
    assert_eq!(setup.contexts.asks, None);
    let chose = setup.step(StepId::Where).unwrap();
    assert_eq!(chose.state, Attention, "{chose:?}");
    assert!(
        chose.findings[0].contains("its name has a line break in it"),
        "{chose:?}"
    );
    for (step, said) in every_step(config.path(), &kubectl) {
        assert!(said.contains("line break"), "{step}: {said}");
    }
    let runs = std::fs::read_to_string(&ran).unwrap();
    assert!(
        runs.lines().all(|run| run.contains("config view")),
        "{runs}"
    );
}

/// The kubeconfig names what is run, so one that everyone can change is refused as a program is.
#[cfg(unix)]
#[test]
fn no_step_reaches_the_cluster_by_a_kubeconfig_that_everyone_can_change() {
    use std::os::unix::fs::PermissionsExt;
    let config = tempfile::tempdir().unwrap();
    let file = a_file_chosen(config.path());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o646)).unwrap();
    let ran = config.path().join("ran");
    let kubectl = signing_in_with(config.path(), Path::new("/bin/sh"), &ran);
    for (step, said) in every_step(config.path(), &kubectl) {
        assert!(said.contains("purlis reads "), "{step}: {said}");
        assert!(said.contains("chmod o-w "), "{step}: {said}");
    }
    let runs = std::fs::read_to_string(&ran).unwrap();
    assert!(
        runs.lines().all(|run| run.contains("config view")),
        "{runs}"
    );
}

/// A cluster that doesn't answer in time is one purlis knows nothing of yet (#11087).
#[cfg(unix)]
#[test]
fn a_cluster_that_does_not_answer_in_time_is_never_said_to_lack_anything() {
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("kubectl");
    // Each lets a different part of the read answer, and the rest wait.
    for answers in ["nothing", "get|api-resources"] {
        runnable_at(
            &script,
            &format!(
                r#"#!/bin/sh
case "$*" in
  *"config view"*) printf '%s' '{{"contexts":[{{"name":"team"}}],"current-context":"team"}}'; exit 0 ;;
esac
case "$3" in
  {answers}) exit 0 ;;
esac
exec sleep 60
"#
            ),
        );
        let facts = read_within(
            Ok(&Kubectl::at(&script)),
            Some("team"),
            true,
            Duration::from_secs(2),
            Duration::from_secs(4),
        );
        assert!(facts.no_answer, "{answers}: {facts:?}");
        assert_eq!(facts.doctor, None, "{answers}");
        let setup = of(Kind::Cluster, &on_a_cluster(facts), &chose("team"));
        let check = setup.step(StepId::Check).unwrap();
        assert_eq!(check.state, Attention, "{check:?}");
        assert!(
            check.findings[0].contains("didn't answer in time"),
            "{check:?}"
        );
        assert!(!check.findings[0].contains("lacks"), "{check:?}");
        assert!(check.checks.is_empty(), "{check:?}");
        assert_eq!(
            check.next.as_ref().map(|next| next.id),
            Some(ActionId::CheckAgain)
        );
    }
}

/// A run that signs in first has longer (#11087), and an answer that didn't come names the sign-in.
#[test]
fn a_run_that_signs_in_with_a_program_has_longer_and_no_answer_names_the_program() {
    let plugin = PluginFacts {
        command: "oci".into(),
        env: Vec::new(),
        found: Some("/opt/homebrew/bin".into()),
    };
    let through = |plugin| Reaching {
        kubectl: Kubectl::at("kubectl"),
        plugin,
        never: None,
        wanted: None,
        kubeconfig: None,
        config: PathBuf::new(),
    };
    assert_eq!(through(Ok(None)).within(), RUN_WITHIN);
    assert_eq!(
        through(Ok(Some(plugin.clone()))).within(),
        SIGNING_IN_WITHIN
    );
    let facts = ClusterFacts {
        no_answer: true,
        plugin: Some(plugin),
        ..contexts(&["team"], Some("team"))
    };
    let said = check_reading(&on_a_cluster(facts)).findings.join(" ");
    assert!(said.contains("signs in with oci"), "{said}");
}

/// The kubectl used is named where an earlier one isn't used (#11088).
#[test]
fn check_the_cluster_says_which_kubectl_is_used_and_why_not_the_one_before() {
    let facts = ClusterFacts {
        kubectl_used: Some(("/usr/bin/kubectl".into(), vec!["/opt is open".into()])),
        ..contexts(&["team"], Some("team"))
    };
    let checks = checks_of(&on_a_cluster(facts));
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert_eq!(
        checks[0].title,
        "purlis uses the kubectl at /usr/bin/kubectl"
    );
    assert_eq!(checks[0].more.as_deref(), Some("/opt is open"));
}

/// A stand-in kubectl in `dir` on a cluster that has the Pool `there` and nothing else of its name:
/// it makes one only with `create`, and keeps what it was handed in `handed`.
#[cfg(unix)]
fn with_the_pool(dir: &Path, there: Option<&serde_json::Value>) -> Kubectl {
    if let Some(there) = there {
        std::fs::write(dir.join("pool"), there.to_string()).unwrap();
    }
    let script = stand_in::program(
        dir,
        "kubectl",
        &format!(
            r#"#!/bin/sh
cd '{dir}' || exit 9
case "$*" in
  "create -f -")
    cat > handed
    if [ -e pool ]; then
      echo 'Error from server (AlreadyExists): pools.runners.purlis.dev "team" already exists' >&2
      exit 1
    fi
    if [ -e races ]; then
      mv races pool
      echo 'Error from server (AlreadyExists): pools.runners.purlis.dev "team" already exists' >&2
      exit 1
    fi
    if [ -e lands ]; then mv lands pool; echo 'the answer was lost' >&2; exit 1; fi
    if [ -e refuses ]; then cat refuses >&2; exit 1; fi ;;
  "get pools.runners.purlis.dev team --ignore-not-found --output json") [ -e pool ] && cat pool ;;
  *) echo "unexpected: $*" >&2; exit 3 ;;
esac
exit 0
"#,
            dir = dir.display()
        ),
    );
    Kubectl::at(script)
}

#[cfg(unix)]
#[test]
fn a_pool_that_is_there_is_never_changed_and_is_said_with_whose_it_is() {
    const CLUSTER: &str = "5f0c1d2e-8a4b-4c1d-9e2f-3a5b7c9d1e0f";
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let theirs = format!("registry.example.com/runner@sha256:{}", "b".repeat(64));
    let there = serde_json::json!({
        "kind": "Pool", "metadata": {"name": "team"},
        "spec": {"image": theirs}, "status": {"cluster": CLUSTER},
    });
    let pool_of = |cluster: &str| {
        let pin = crate::clusterpool::PoolPin {
            key: crate::clusterpool::OperatorKey::of_public([7; 32]),
            cluster: cluster.into(),
        };
        let file = Path::new("/nowhere/kubeconfig");
        crate::runners::ClusterPool::new("mine", file, "oke", "team", "ada", pin).unwrap()
    };

    let dir = tempfile::tempdir().unwrap();
    let kubectl = with_the_pool(dir.path(), Some(&there));
    let refused = |kept: &[crate::runners::ClusterPool]| {
        create_pool(&kubectl, "team", &image, kept)
            .unwrap_err()
            .to_string()
    };
    let said = refused(&[]);
    assert!(said.contains("has a pool named team already"), "{said}");
    assert!(said.contains("registry.example.com/runner"), "{said}");
    assert!(!dir.path().join("handed").exists(), "nothing was asked for");
    assert!(
        refused(&[pool_of(CLUSTER)]).contains("Your pool mine on this machine uses it"),
        "{said}"
    );
    // A pool here of the same name in another cluster isn't it.
    let another = pool_of("00000000-8a4b-4c1d-9e2f-3a5b7c9d1e0f");
    assert!(refused(&[another]).contains("No pool on this machine uses it"));

    // Where there is none, it is made, and another refusal is said in the cluster's words.
    let dir = tempfile::tempdir().unwrap();
    let kubectl = with_the_pool(dir.path(), None);
    create_pool(&kubectl, "team", &image, &[]).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("handed")).unwrap(),
        pool_definition("team", &image)
    );
    std::fs::write(dir.path().join("refuses"), "a policy says no").unwrap();
    let said = create_pool(&kubectl, "team", &image, &[])
        .unwrap_err()
        .to_string();
    assert!(said.contains("a policy says no"), "{said}");
}

/// A create that failed here and was taken there isn't said to have made nothing.
#[cfg(unix)]
#[test]
fn a_pool_the_cluster_took_without_an_answer_is_said_to_be_there() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = with_the_pool(dir.path(), None);
    std::fs::write(dir.path().join("lands"), r#"{"kind": "Pool"}"#).unwrap();
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let said = create_pool(&kubectl, "team", &image, &[])
        .unwrap_err()
        .to_string();
    assert!(said.contains("the answer was lost"), "{said}");
    assert!(said.contains("has a pool named team now"), "{said}");
    assert!(!said.contains("nothing was made"), "{said}");
}

/// One that somebody else made between the look and the create isn't said to be this run's, and one
/// that doesn't say its cluster yet isn't said to be no pool's here.
#[cfg(unix)]
#[test]
fn a_pool_made_by_somebody_else_meanwhile_is_said_as_one_that_was_there() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = with_the_pool(dir.path(), None);
    let theirs = format!("registry.example.com/runner@sha256:{}", "b".repeat(64));
    let there = serde_json::json!({"kind": "Pool", "spec": {"image": theirs}});
    std::fs::write(dir.path().join("races"), there.to_string()).unwrap();
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let said = create_pool(&kubectl, "team", &image, &[])
        .unwrap_err()
        .to_string();
    assert!(said.contains("nothing was made"), "{said}");
    assert!(said.contains("registry.example.com/runner"), "{said}");
    assert!(!said.contains("may have made"), "{said}");
    assert!(said.contains("can't tell whether"), "{said}");
    assert!(!said.contains("No pool on this machine"), "{said}");
}
