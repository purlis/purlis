// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Pool setup's cluster path on a real cluster** (#4492, #4493, spec #4469): the state module
//! read against a kind cluster with nothing of purlis on it, through `kubectl` with the run's own
//! kubeconfig, as a person's own sign-in. Where is done on the context chosen, Check the cluster
//! is doctor's own report, and the set-up stands at Install, since only upstream agent-sandbox is
//! missing and the install adds it. Then Install's parts are pressed one after another, each
//! read back done, a signing key that is there is kept when its part runs again, and the
//! operator runs. Then the Pool step makes a Pool, of this build's runner image, and a Claim on
//! it becomes ready (#4494): what the window's Add the pool here claims, and pairs, after. Then
//! a teammate holding the guide's rights alone joins (#4495), and reads the key the admin sees.
//! The look (`clusterlook`) reads the same cluster at each stage: bare, with a
//! namespace somebody else made, installed, with one policy edited by another manager, with a
//! pool nothing here records, and as the teammate.
//!
//! It needs a bare cluster's context in `POOL_SETUP_TEST_CONTEXT`, the operator's image by its
//! digest in `POOL_SETUP_TEST_OPERATOR_IMAGE`, the runner image by its digest in
//! `POOL_SETUP_TEST_RUNNER_IMAGE`, its kubeconfig in `KUBECONFIG` and `kubectl` on
//! `PATH`: `operator/e2e/kind.sh` makes one, apart from the cluster
//! its other tests install by the chart, and runs this with `--ignored`. It is ignored anywhere
//! else, and fails when any is missing.

#![cfg(unix)]

use std::time::{Duration, Instant};

use purlis_core::clusterpool::{Keeping, Kubectl};
use purlis_core::poolsetup::clusterlook::{
    self, Age, Answer, Change, Holds, ImageNamed, InTheWay, Look, Trial, Untried, Whose,
};
use purlis_core::poolsetup::install::PartId;
use purlis_core::poolsetup::{self, CheckOf, Here, Kind, Setup, StepId, StepState, Verdict};

pub(crate) fn needed(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} names nothing: run operator/e2e/kind.sh"))
}

/// kubectl on `PATH`, on the run's own kubeconfig.
pub(crate) fn kubectl() -> Kubectl {
    let path = std::env::var("PATH").unwrap_or_default();
    let program = std::env::split_paths(&path)
        .map(|folder| folder.join("kubectl"))
        .find(|candidate| candidate.is_file())
        .expect("kubectl on PATH");
    Kubectl::at(program).with_kubeconfig(needed("KUBECONFIG"))
}

#[test]
#[ignore = "needs a bare kind cluster: operator/e2e/kind.sh runs it"]
fn a_bare_cluster_passes_the_check_then_is_installed_a_part_at_a_time() {
    purlis_core::unsteered!();
    let context = needed("POOL_SETUP_TEST_CONTEXT");
    let config = tempfile::tempdir().unwrap();
    poolsetup::choose_cluster(config.path(), &context).unwrap();
    let kubectl = kubectl();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("this test asks no Docker".into()),
        kubectl: Ok(&kubectl),
    };
    let setup = poolsetup::read(&here, None).unwrap();
    assert_eq!(setup.kind, Kind::Cluster, "{setup:#?}");
    let state = |id| setup.step(id).unwrap().state;
    assert_eq!(state(StepId::Where), StepState::Done, "{setup:#?}");
    assert_eq!(state(StepId::Check), StepState::Done, "{setup:#?}");
    assert_eq!(setup.at, Some(StepId::Install), "{setup:#?}");
    let check = setup.step(StepId::Check).unwrap();
    assert_eq!(check.line.as_deref(), Some("Ready for the install"));
    let lines: Vec<(Verdict, &str)> = check
        .checks
        .iter()
        .filter(|line| line.about == CheckOf::Cluster)
        .map(|line| (line.verdict, line.title.as_str()))
        .collect();
    assert!(
        lines.contains(&(
            Verdict::Todo,
            "upstream agent-sandbox v1.0.6: not installed"
        )),
        "{lines:?}"
    );
    assert!(
        lines.contains(&(Verdict::Ok, "Kubernetes v1.36.4")),
        "{lines:?}"
    );
    assert!(
        lines.contains(&(
            Verdict::Ok,
            "you may apply the install's cluster-scoped definitions"
        )),
        "{lines:?}"
    );

    a_look_at_a_bare_cluster_finds_nothing_and_nothing_in_the_way(&kubectl, &context);
    a_look_tells_whose_a_namespace_is_that_somebody_made(&kubectl, &context);

    // Install, a part at a time, each read back done before the next is offered.
    poolsetup::choose_operator_image(
        config.path(),
        Some(&needed("POOL_SETUP_TEST_OPERATOR_IMAGE")),
    )
    .unwrap();
    let part_done = |setup: &Setup, id: PartId| {
        setup
            .step(StepId::Install)
            .unwrap()
            .parts
            .iter()
            .find(|part| part.id == id)
            .is_some_and(|part| part.done)
    };
    let mut settles_at = None;
    for id in PartId::ALL {
        let before = poolsetup::read(&here, None).unwrap();
        assert!(
            !part_done(&before, id),
            "{id:?} was done before it ran: {before:#?}"
        );
        let offered = before
            .step(StepId::Install)
            .unwrap()
            .parts
            .iter()
            .find(|part| part.id == id);
        assert!(
            offered.unwrap().next.is_some(),
            "{id:?} has no button: {before:#?}"
        );
        poolsetup::install_part(config.path(), &kubectl, id)
            .unwrap_or_else(|why| panic!("{id:?}: {why}"));
        if id == PartId::Definitions {
            // The operator acts on no Claim made within 30 seconds of its policy's binding, and
            // Pool setup offers no Add the pool here until then (`CLAIMS_SETTLE`).
            settles_at =
                Some(Instant::now() + Duration::from_secs(poolsetup::cluster::CLAIMS_SETTLE + 1));
        }
        let after = poolsetup::read(&here, None).unwrap();
        assert!(
            part_done(&after, id),
            "{id:?} wasn't read done after it ran: {after:#?}"
        );
    }
    a_look_at_the_install_finds_it_the_same_and_sees_an_edited_policy(&kubectl, &context);
    // A key that is there is kept: the part runs again, and the Secret is the one made above.
    let made = secret_uid(&kubectl, &context);
    poolsetup::install_part(config.path(), &kubectl, PartId::SigningKey).unwrap();
    assert_eq!(
        secret_uid(&kubectl, &context),
        made,
        "the signing key was replaced"
    );
    // The operator is installed again over itself, then over one whose image was set by hand.
    poolsetup::install_part(config.path(), &kubectl, PartId::Operator).unwrap();
    let on = kubectl.clone().with_context(&context);
    const MANIFEST: &str = include_str!("../../../../operator/deploy/operator.yaml");
    let by_hand = || {
        on.asked(&["apply", "--server-side", "-f", "-"], Some(MANIFEST))
            .unwrap()
    };
    let applied = by_hand();
    assert!(applied.ok, "{applied:?}");
    // An image of purlis's own repository, as the setup set it before: this one needn't start.
    let image = format!(
        "operator={}@sha256:{}",
        poolsetup::install::OPERATOR_REPOSITORY,
        "a".repeat(64)
    );
    let set = on
        .asked(
            &[
                "--namespace",
                "purlis-system",
                "set",
                "image",
                "deployment/purlis-cluster-operator",
                &image,
            ],
            None,
        )
        .unwrap();
    assert!(set.ok, "{set:?}");
    let refused = by_hand();
    assert!(
        !refused.ok && refused.said.contains("kubectl-set"),
        "the image is held by kubectl set image: {refused:?}"
    );
    poolsetup::install_part(config.path(), &kubectl, PartId::Operator).unwrap();
    another_operator_is_updated_and_a_newer_one_is_left_alone(config.path(), &here, &context);

    let installed = poolsetup::read(&here, None).unwrap();
    assert_eq!(
        installed.step(StepId::Install).unwrap().state,
        StepState::Done,
        "{installed:#?}"
    );
    assert_eq!(
        installed.step(StepId::Check).unwrap().line.as_deref(),
        Some("purlis's cluster operator runs here")
    );
    assert_eq!(installed.at, Some(StepId::Pool), "{installed:#?}");

    // The Pool step: the cluster has no Pool, so it offers to make one, and then one to add.
    let pool_step = installed.step(StepId::Pool).unwrap();
    assert_eq!(
        pool_step.next.as_ref().map(|next| next.id),
        Some(poolsetup::ActionId::CreateClusterPool),
        "{installed:#?}"
    );
    poolsetup::create_cluster_pool(
        config.path(),
        &kubectl,
        "setup-team",
        &needed("POOL_SETUP_TEST_RUNNER_IMAGE"),
    )
    .unwrap();
    // A pool is added only once the policy on Claims is in force: the operator refuses for good a
    // Claim made within its settle time of it.
    if let Some(at) = settles_at {
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    }
    let with_a_pool = poolsetup::read(&here, None).unwrap();
    assert_eq!(
        with_a_pool.contexts.pools,
        ["setup-team"],
        "{with_a_pool:#?}"
    );
    assert_eq!(
        with_a_pool
            .step(StepId::Pool)
            .unwrap()
            .next
            .as_ref()
            .map(|next| next.id),
        Some(poolsetup::ActionId::AddClusterPool),
        "{with_a_pool:#?}"
    );

    // The look sees a Pool this machine keeps nothing of.
    let left = look(&kubectl, &context).leftovers;
    assert_eq!(
        left.told().map(|left| &left.pools_not_recorded),
        Some(&Answer::Told(vec!["setup-team".to_owned()])),
        "{left:#?}"
    );

    // A Claim on it, as this kubeconfig's user, becomes ready.
    let on = kubectl.clone().with_context(&context);
    let requester = on.whoami().unwrap();
    on.claim(
        "default",
        "setup-claim",
        "setup-team",
        &requester,
        Keeping::Fresh,
    )
    .unwrap();
    let waited = on
        .asked(
            &[
                "wait",
                "--for=condition=Ready",
                "claims.runners.purlis.dev/setup-claim",
                "--namespace",
                "default",
                "--timeout=300s",
            ],
            None,
        )
        .unwrap();
    assert!(
        waited.ok,
        "the Claim on Pool setup's pool never became ready: {} {:?}",
        waited.said,
        on.claim_said("default", "setup-claim")
    );

    // Only the context's name, the image and the made key's public half were kept.
    let kept = std::fs::read_dir(config.path()).unwrap().count();
    assert!(kept <= 1, "{kept} things kept");

    // This setup made the signing key, so its own Pool's key is pinned without a paste (#4495).
    let named = kubectl
        .clone()
        .with_context(&context)
        .pool_pin("setup-team")
        .unwrap();
    assert_eq!(
        poolsetup::confirm_key(config.path(), &context, &named, None).unwrap(),
        purlis_core::clusterpool::Confirmed::MadeHere
    );

    a_teammate_with_the_guides_rights_joins_and_reads_the_key_the_admin_sees(
        &kubectl,
        &context,
        "setup-team",
    );
}

/// A look at the cluster of `context`, as this machine with nothing kept.
fn look(kubectl: &Kubectl, context: &str) -> Look {
    let config = tempfile::tempdir().unwrap();
    let image = needed("POOL_SETUP_TEST_OPERATOR_IMAGE");
    clusterlook::read(
        &kubectl.clone().with_context(context),
        &clusterlook::With {
            config: config.path(),
            desktop: Some("01JA0DESKT0P00000000000000"),
            image: Some(&image),
            run: Duration::from_secs(30),
        },
    )
}

/// **A look at a bare cluster** finds nothing there, has the API server try what it can without
/// the namespaces, and leaves the cluster as bare as it was.
fn a_look_at_a_bare_cluster_finds_nothing_and_nothing_in_the_way(kubectl: &Kubectl, context: &str) {
    let seen = look(kubectl, context);
    let again = look(kubectl, context);
    for look in [&seen, &again] {
        for object in look.parts.iter().flat_map(|part| &part.objects) {
            assert_eq!(object.there, Answer::Told(None), "{object:?}");
            let wanted = if object.namespace.is_some() {
                Trial::NotTried
            } else {
                Trial::Takes
            };
            assert_eq!(object.trial, wanted, "{object:?}");
        }
        assert_eq!(look.signing_key, Answer::Told(false));
        assert_eq!(look.operator, Answer::Told(None));
        assert_eq!(whose(look), [&Answer::Told(None), &Answer::Told(None)]);
        assert_eq!(look.in_the_way(), [], "{look:#?}");
    }
    assert!(matches!(seen.cluster, Answer::Told(_)), "{seen:#?}");
    assert_eq!(
        seen.version.told().map(|version| version.supported),
        Some(Some(true)),
        "{seen:#?}"
    );
    for right in &seen.rights.0 {
        assert_eq!(right.answer, Answer::Told(true), "{right:?}");
    }
    // kind's node runs containerd, so only Landlock is left to try there.
    let nodes = seen.nodes.told().expect("the nodes");
    assert!(!nodes.is_empty());
    for node in nodes {
        assert_eq!(
            node.holds,
            Holds::NotKnownUntilTried(vec![Untried::Landlock]),
            "{node:?}"
        );
        assert!(!node.arch.is_empty(), "{node:?}");
    }
    let storage = seen.storage.told().expect("the storage classes");
    assert!(storage.iter().any(|class| class.default), "{storage:?}");
}

/// Whose agent-sandbox's namespace is, then purlis's.
fn whose(look: &Look) -> [&Answer<Option<Whose>>; 2] {
    let [upstream, system] = look.namespaces.as_slice() else {
        panic!("{look:#?}")
    };
    [&upstream.whose, &system.whose]
}

/// **A namespace of the name an install uses, made by somebody else**, is said to be, with who
/// made it. Labelled as the guide does, it may be the guide's. It is gone again after.
fn a_look_tells_whose_a_namespace_is_that_somebody_made(kubectl: &Kubectl, context: &str) {
    let on = kubectl.clone().with_context(context);
    let on = on.within(Duration::from_secs(120));
    let run = |args: &[&str]| {
        let answer = on.asked(args, None).unwrap();
        assert!(answer.ok, "{answer:?}");
    };
    run(&["create", "namespace", "purlis-system"]);
    let seen = look(kubectl, context);
    let held_by = vec!["kubectl-create".to_owned()];
    let theirs = Answer::Told(Some(Whose::NotOurs {
        held_by: held_by.clone(),
    }));
    assert_eq!(whose(&seen), [&Answer::Told(None), &theirs], "{seen:#?}");
    assert_eq!(
        seen.in_the_way(),
        [InTheWay::NotOurs {
            namespace: "purlis-system".into(),
            held_by,
        }]
    );
    run(&[
        "label",
        "namespace",
        "purlis-system",
        "pod-security.kubernetes.io/enforce=restricted",
    ]);
    let seen = look(kubectl, context);
    assert_eq!(whose(&seen)[1], &Answer::Told(Some(Whose::Unknown)));
    assert_eq!(seen.in_the_way(), [], "{seen:#?}");
    run(&["delete", "namespace", "purlis-system", "--wait"]);
}

/// **A look at what Install made** finds every object the same, by the API server's own dry run,
/// and one edited since with who holds the field.
fn a_look_at_the_install_finds_it_the_same_and_sees_an_edited_policy(
    kubectl: &Kubectl,
    context: &str,
) {
    let trials = |look: &Look, wanted: &Trial, but_for: Option<&str>| {
        for object in look.parts.iter().flat_map(|part| &part.objects) {
            if object.kind == "ValidatingAdmissionPolicyBinding"
                && Some(object.name.as_str()) == but_for
            {
                continue;
            }
            assert_eq!(object.trial, *wanted, "{object:?}");
        }
    };
    let seen = look(kubectl, context);
    trials(&seen, &Trial::Same, None);
    assert_eq!(seen.signing_key, Answer::Told(true));
    assert_eq!(seen.upstream, Answer::Told(Some(ImageNamed::ByDigest)));
    let operator = seen.operator.told().cloned().flatten().expect("operator");
    assert!(operator.ready, "{operator:?}");
    assert_eq!(operator.age, Age::Same);
    let ours = Answer::Told(Some(Whose::Ours));
    assert_eq!(whose(&seen), [&ours, &ours], "{seen:#?}");
    assert_eq!(seen.in_the_way(), [], "{seen:#?}");

    let edited = "purlis-forge";
    let on = kubectl.clone().with_context(context);
    let edit = |actions: &str| {
        let answer = on
            .asked(
                &[
                    "patch",
                    "validatingadmissionpolicybindings.admissionregistration.k8s.io",
                    edited,
                    "--type=merge",
                    "--field-manager=somebody",
                    "--patch",
                    &format!(r#"{{"spec":{{"validationActions":["{actions}"]}}}}"#),
                ],
                None,
            )
            .unwrap();
        assert!(answer.ok, "{answer:?}");
    };
    let binding = |look: &Look| {
        let mut all = look.parts.iter().flat_map(|part| &part.objects);
        all.find(|one| one.kind == "ValidatingAdmissionPolicyBinding" && one.name == edited)
            .unwrap()
            .clone()
    };
    edit("Audit");
    let seen = look(kubectl, context);
    trials(&seen, &Trial::Same, Some(edited));
    assert_eq!(
        binding(&seen).trial,
        Trial::Changes(vec![Change {
            field: "spec.validationActions".into(),
            held_by: vec!["somebody".into()],
        }])
    );
    // The dry run changed nothing: it is still edited, until it is put back.
    assert_eq!(binding(&look(kubectl, context)), binding(&seen));
    edit("Deny");
    let seen = look(kubectl, context);
    trials(&seen, &Trial::Same, None);
    let there = binding(&seen).there.told().cloned().flatten().unwrap();
    assert_eq!(there.other_managers, ["somebody"]);
}

/// **An operator of another image is offered an update, and takes it** (#11087): here one whose
/// image can't be pulled, as an attempt that never came up leaves it. One a newer purlis installed
/// is left as it is.
fn another_operator_is_updated_and_a_newer_one_is_left_alone(
    config: &std::path::Path,
    here: &Here<'_>,
    context: &str,
) {
    let kubectl = here.kubectl.unwrap();
    let on = kubectl.clone().with_context(context);
    let ran = |words: &[&str]| {
        let args = [&["--namespace", "purlis-system"], words].concat();
        let answer = on.asked(&args, None).unwrap();
        assert!(answer.ok, "kubectl {args:?}: {}", answer.said);
    };
    let deployment = "deployment/purlis-cluster-operator";
    let part = || {
        let setup = poolsetup::read(here, None).unwrap();
        let parts = &setup.step(StepId::Install).unwrap().parts;
        let operator = parts.iter().find(|part| part.id == PartId::Operator);
        operator.unwrap().clone()
    };
    let other = format!(
        "operator=ghcr.io/purlis/purlis-cluster-operator@sha256:{}",
        "1".repeat(64)
    );
    ran(&["set", "image", deployment, &other]);
    let offered = part().next.expect("the operator's part has a button");
    assert_eq!(offered.label, "Update the operator");
    poolsetup::install_part(config, kubectl, PartId::Operator)
        .unwrap_or_else(|why| panic!("the update: {why}"));
    let updated = part();
    assert!(updated.done && updated.next.is_none(), "{updated:#?}");

    let version = "runners.purlis.dev/purlis-version";
    let newer = format!("{version}=999.0.0");
    ran(&["annotate", "--overwrite", deployment, &newer]);
    let why = poolsetup::install_part(config, kubectl, PartId::Operator).unwrap_err();
    assert!(why.to_string().contains("Update purlis"), "{why}");
    ran(&["annotate", deployment, &format!("{version}-")]);
}

/// **A teammate joins** (#4495), on the cluster the admin just installed: a sign-in holding the
/// guide's rights alone (`get` and `use` on one Pool, Claims in a namespace of their own), as
/// `docs/cluster-pool-setup.md` grants them. Their Pool setup passes Check and Install as their
/// team's, asks doctor nothing, shows no admin's commands, asks for the pool's name since they
/// can't list the pools, and reads the same key through their sign-in as the admin sees through
/// theirs: the key the admin gives them, which pasted as an admin's chat wraps it, reads the same.
fn a_teammate_with_the_guides_rights_joins_and_reads_the_key_the_admin_sees(
    admin: &Kubectl,
    context: &str,
    pool: &str,
) {
    let on = admin.clone().with_context(context);
    let ran = |args: &[&str], input: Option<&str>| {
        let answer = on.asked(args, input).unwrap();
        assert!(answer.ok, "kubectl {args:?}: {}", answer.said);
        answer.printed
    };
    let (namespace, account) = ("setup-teammate", "teammate");
    let name = format!("system:serviceaccount:{namespace}:{account}");
    ran(&["create", "namespace", namespace], None);
    ran(
        &[
            "create",
            "serviceaccount",
            account,
            "--namespace",
            namespace,
        ],
        None,
    );
    let rights = format!(
        "apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata:
  name: purlis-pool-{pool}
rules:
  - apiGroups: [runners.purlis.dev]
    resources: [pools]
    resourceNames: [{pool}]
    verbs: [get, use]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRoleBinding
metadata:
  name: purlis-pool-{pool}-{namespace}
roleRef:
  apiGroup: rbac.authorization.k8s.io
  kind: ClusterRole
  name: purlis-pool-{pool}
subjects:
  - apiGroup: rbac.authorization.k8s.io
    kind: User
    name: {name}
---
apiVersion: rbac.authorization.k8s.io/v1
kind: Role
metadata:
  name: makes-claims
  namespace: {namespace}
rules:
  - apiGroups: [runners.purlis.dev]
    resources: [claims]
    verbs: [create, get, patch, delete]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: RoleBinding
metadata:
  name: makes-claims
  namespace: {namespace}
roleRef:
  apiGroup: rbac.authorization.k8s.io
  kind: Role
  name: makes-claims
subjects:
  - apiGroup: rbac.authorization.k8s.io
    kind: User
    name: {name}
"
    );
    ran(&["apply", "-f", "-"], Some(&rights));
    let token = ran(
        &[
            "create",
            "token",
            account,
            "--namespace",
            namespace,
            "--duration",
            "1h",
        ],
        None,
    );
    // The teammate's own kubeconfig: the cluster's server and authority, their token, their
    // namespace. Nothing of the admin's sign-in.
    let mut view: serde_json::Value = serde_json::from_str(&ran(
        &[
            "config",
            "view",
            "--minify",
            "--raw",
            "--flatten",
            "--output",
            "json",
        ],
        None,
    ))
    .unwrap();
    view["users"] = serde_json::json!([{"name": "teammate", "user": {"token": token.trim()}}]);
    view["contexts"] = serde_json::json!([{"name": "teammate", "context": {
        "cluster": view["clusters"][0]["name"], "user": "teammate", "namespace": namespace,
    }}]);
    view["current-context"] = "teammate".into();
    let theirs = tempfile::tempdir().unwrap();
    let kubeconfig = theirs.path().join("config");
    std::fs::write(&kubeconfig, view.to_string()).unwrap();
    let teammate = Kubectl::at(admin.program()).with_kubeconfig(&kubeconfig);

    let config = tempfile::tempdir().unwrap();
    poolsetup::choose_cluster(config.path(), "teammate").unwrap();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("this test asks no Docker".into()),
        kubectl: Ok(&teammate),
    };
    // The look says what this sign-in may not see, never that it is missing or fine.
    let seen = look(&teammate, "teammate");
    for object in seen.parts.iter().flat_map(|part| &part.objects) {
        assert_eq!(object.there, Answer::NotAllowed, "{object:?}");
        assert_eq!(object.trial, Trial::NotAllowed, "{object:?}");
    }
    assert_eq!(seen.signing_key, Answer::NotAllowed);
    assert_eq!(whose(&seen), [&Answer::NotAllowed, &Answer::NotAllowed]);
    assert_eq!(seen.nodes, Answer::NotAllowed);
    assert_eq!(seen.in_the_way(), [], "{seen:#?}");
    let setup = poolsetup::read(&here, None).unwrap();
    assert!(setup.contexts.joining, "{setup:#?}");
    for id in [StepId::Where, StepId::Check, StepId::Install] {
        assert_eq!(setup.step(id).unwrap().state, StepState::Done, "{setup:#?}");
    }
    let install = setup.step(StepId::Install).unwrap();
    assert_eq!(install.line.as_deref(), Some("Installed by your team"));
    assert!(install.parts.is_empty() && install.undo.is_none() && install.see.is_none());
    // Doctor was not asked: all that is said is whether network policies are enforced.
    let checks = &setup.step(StepId::Check).unwrap().checks;
    let about: Vec<_> = checks.iter().map(|line| line.about).collect();
    assert_eq!(about, [CheckOf::Network], "{checks:#?}");
    assert!(setup.contexts.pools.is_empty(), "{setup:#?}");
    assert_eq!(setup.at, Some(StepId::Pool), "{setup:#?}");
    assert_eq!(
        setup
            .step(StepId::Pool)
            .unwrap()
            .next
            .as_ref()
            .map(|next| next.id),
        Some(poolsetup::ActionId::AddClusterPool),
        "{setup:#?}"
    );

    // The key the admin gives: the signing key's own public half, read from its Secret as the
    // guide's step 6 reads it, never from the Pool's status, which is what it is checked against.
    let admins = signing_key_of_its_secret(&on);
    let read = teammate
        .clone()
        .with_context("teammate")
        .pool_pin(pool)
        .unwrap();
    assert_eq!(
        read.key, admins,
        "an honest operator's Pool names its signing key"
    );
    let hex = admins
        .spelled()
        .trim_start_matches("ed25519:")
        .to_uppercase();
    let pasted = format!("{}\n{}", &hex[..32], &hex[32..]);
    assert_eq!(
        purlis_core::clusterpool::OperatorKey::from_pasted(&pasted).unwrap(),
        read.key
    );
    // The teammate's machine made no key: nothing is pinned without the admin's, pasted (#4495).
    assert!(poolsetup::confirm_key(config.path(), "teammate", &read, None).is_err());
    assert_eq!(
        poolsetup::confirm_key(config.path(), "teammate", &read, Some(&pasted)).unwrap(),
        purlis_core::clusterpool::Confirmed::Pasted
    );

    // A forged status: someone who may write the Pool's status (here the admin, with the operator
    // stopped so it doesn't write it back) puts their own key there. The teammate reads that key
    // through their sign-in, and the admin's key, pasted, refuses it: nothing is pinned.
    ran(
        &[
            "scale",
            &format!("deployment/{}", poolsetup::cluster::OPERATOR_DEPLOYMENT),
            "--namespace",
            poolsetup::cluster::SYSTEM_NAMESPACE,
            "--replicas=0",
        ],
        None,
    );
    let stopped_by = Instant::now() + Duration::from_secs(120);
    while !ran(
        &[
            "get",
            "pods",
            "--selector",
            "app.kubernetes.io/name=purlis-cluster-operator",
            "--namespace",
            poolsetup::cluster::SYSTEM_NAMESPACE,
            "--output",
            "name",
        ],
        None,
    )
    .trim()
    .is_empty()
    {
        assert!(Instant::now() < stopped_by, "the operator never stopped");
        std::thread::sleep(Duration::from_secs(1));
    }
    let forged = purlis_core::clusterpool::OperatorKey::of_public([0x5a; 32]).spelled();
    ran(
        &[
            "patch",
            "pools.runners.purlis.dev",
            pool,
            "--subresource=status",
            "--type=merge",
            "--patch",
            &serde_json::json!({"status": {"signingKey": forged}}).to_string(),
        ],
        None,
    );
    let seen = teammate
        .clone()
        .with_context("teammate")
        .pool_pin(pool)
        .unwrap();
    assert_eq!(
        seen.key.spelled(),
        forged,
        "the teammate reads the forged key"
    );
    let why = poolsetup::confirm_key(config.path(), "teammate", &seen, Some(&pasted)).unwrap_err();
    assert!(why.to_string().contains("isn't the one"), "{why}");
}

/// **The cluster operator key as an admin reads it from its Secret** (#4495): `key.pem`'s public
/// half, through OpenSSL as the guide's step 6 has the admin read it, with the admin's sign-in.
fn signing_key_of_its_secret(admin: &Kubectl) -> purlis_core::clusterpool::OperatorKey {
    use base64::Engine as _;
    let answer = admin
        .asked(
            &[
                "get",
                "secret",
                "purlis-cluster-operator-signing-key",
                "--namespace",
                poolsetup::cluster::SYSTEM_NAMESPACE,
                "--output",
                "jsonpath={.data.key\\.pem}",
            ],
            None,
        )
        .unwrap();
    assert!(answer.ok, "{}", answer.said);
    let pem = base64::engine::general_purpose::STANDARD
        .decode(answer.printed.trim())
        .expect("the Secret's key.pem in base64");
    let mut openssl = purlis_core::forklock::spawn(
        std::process::Command::new("openssl")
            .args(["pkey", "-pubout", "-outform", "DER"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()),
    )
    .expect("openssl on PATH");
    std::io::Write::write_all(&mut openssl.stdin.take().unwrap(), &pem).unwrap();
    let der = openssl.wait_with_output().unwrap();
    assert!(der.status.success(), "openssl read no public key");
    let public: [u8; 32] = der.stdout[der.stdout.len() - 32..].try_into().unwrap();
    purlis_core::clusterpool::OperatorKey::of_public(public)
}

/// The signing key's Secret by its uid alone: what it holds is never asked.
fn secret_uid(kubectl: &Kubectl, context: &str) -> String {
    let answer = kubectl
        .clone()
        .with_context(context)
        .asked(
            &[
                "get",
                "secrets",
                "purlis-cluster-operator-signing-key",
                "--namespace",
                "purlis-system",
                "--output",
                "jsonpath={.metadata.uid}",
            ],
            None,
        )
        .unwrap();
    assert!(answer.ok, "{}", answer.said);
    answer.printed
}
