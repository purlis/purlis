// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The look, through a stand-in kubectl that answers as a cluster does. What a real kubectl and
//! a real cluster answer is `tests/it/pool_setup_on_a_kind_cluster.rs`'s to prove.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use super::*;
use crate::poolsetup::install::OPERATOR_REPOSITORY;

const CLUSTER: &str = "5f0c1d2e-8a4b-4c1d-9e2f-3a5b7c9d1e0f";
const VERSION: &str = "runners.purlis.dev/purlis-version";

/// Everything the three parts apply, written out here from the manifests.
const SHIPPED: [(PartId, &str, &str, &str); 38] = {
    use PartId::{Definitions as D, Operator as O, Upstream as U};
    const CRD: &str = "CustomResourceDefinition";
    const POLICY: &str = "ValidatingAdmissionPolicy";
    const BINDING: &str = "ValidatingAdmissionPolicyBinding";
    const SANDBOX: &str = "agent-sandbox-system";
    const SYSTEM: &str = "purlis-system";
    [
        (U, "Namespace", "", SANDBOX),
        (U, CRD, "", "sandboxclaims.extensions.agents.x-k8s.io"),
        (U, CRD, "", "sandboxes.agents.x-k8s.io"),
        (U, CRD, "", "sandboxtemplates.extensions.agents.x-k8s.io"),
        (U, CRD, "", "sandboxwarmpools.extensions.agents.x-k8s.io"),
        (U, "ServiceAccount", SANDBOX, "agent-sandbox-controller"),
        (U, "ClusterRole", "", "agent-sandbox-controller"),
        (U, "ClusterRole", "", "agent-sandbox-controller-extensions"),
        (U, "ClusterRoleBinding", "", "agent-sandbox-controller"),
        (
            U,
            "ClusterRoleBinding",
            "",
            "agent-sandbox-controller-extensions",
        ),
        (U, "Service", SANDBOX, "agent-sandbox-controller"),
        (U, "Deployment", SANDBOX, "agent-sandbox-controller"),
        (D, POLICY, "", "purlis-forge"),
        (D, POLICY, "", "purlis-claims-use-their-pool"),
        (
            D,
            POLICY,
            "",
            "purlis-operator-deletes-only-a-retained-claim",
        ),
        (
            D,
            POLICY,
            "",
            "purlis-only-the-operator-writes-a-claims-status",
        ),
        (D, POLICY, "", "purlis-runner-namespaces"),
        (
            D,
            POLICY,
            "",
            "purlis-operator-changes-only-a-sandboxs-mode",
        ),
        (D, POLICY, "", "purlis-operator-writes-only-a-runners-shape"),
        (D, POLICY, "", "purlis-operator-writes-what-its-pool-says"),
        (D, BINDING, "", "purlis-forge"),
        (D, BINDING, "", "purlis-claims-use-their-pool"),
        (
            D,
            BINDING,
            "",
            "purlis-operator-deletes-only-a-retained-claim",
        ),
        (
            D,
            BINDING,
            "",
            "purlis-only-the-operator-writes-a-claims-status",
        ),
        (D, BINDING, "", "purlis-runner-namespaces"),
        (
            D,
            BINDING,
            "",
            "purlis-operator-changes-only-a-sandboxs-mode",
        ),
        (
            D,
            BINDING,
            "",
            "purlis-operator-writes-only-a-runners-shape",
        ),
        (D, BINDING, "", "purlis-operator-writes-what-its-pool-says"),
        (D, CRD, "", "pools.runners.purlis.dev"),
        (D, CRD, "", "claims.runners.purlis.dev"),
        (O, "Namespace", "", SYSTEM),
        (O, "NetworkPolicy", SYSTEM, "purlis-cluster-operator"),
        (
            O,
            "NetworkPolicy",
            SYSTEM,
            "purlis-cluster-operator-network-try",
        ),
        (O, "ServiceAccount", SYSTEM, "purlis-cluster-operator"),
        (O, "ClusterRole", "", "purlis-cluster-operator"),
        (O, "ClusterRole", "", "purlis-runner-owner"),
        (O, "ClusterRoleBinding", "", "purlis-cluster-operator"),
        (O, "Service", SYSTEM, "purlis-cluster-operator-metrics"),
    ]
};

/// The operator's Deployment, apart: most tests change it.
const OPERATOR: (PartId, &str, &str, &str) = (
    PartId::Operator,
    "Deployment",
    "purlis-system",
    "purlis-cluster-operator",
);

fn image() -> String {
    format!("{OPERATOR_REPOSITORY}@sha256:{}", "a".repeat(64))
}

/// An object as the cluster answers it, held by the install's own apply.
fn object((_, kind, namespace, name): (PartId, &str, &str, &str)) -> Value {
    let mut object = json!({
        "apiVersion": "v1", "kind": kind,
        "metadata": {
            "name": name, "uid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60",
            "resourceVersion": "41", "generation": 1,
            "managedFields": [
                {"manager": "kubectl", "operation": "Apply", "fieldsV1": {"f:spec": {"f:it": {}}}},
                {"manager": "kube-controller-manager", "operation": "Update",
                 "subresource": "status", "fieldsV1": {"f:status": {"f:conditions": {}}}},
            ],
        },
        "spec": {"it": "as shipped"},
        "status": {"observedGeneration": 1},
    });
    if !namespace.is_empty() {
        object["metadata"]["namespace"] = namespace.into();
    }
    if kind == "Deployment" {
        let (container, image) = if name == "purlis-cluster-operator" {
            ("operator", image())
        } else {
            (
                name,
                format!(
                    "registry.k8s.io/agent-sandbox/agent-sandbox-controller:v1.0.6@{}",
                    doctor::CONTROLLER_DIGEST
                ),
            )
        };
        object["spec"]["template"] = json!({"spec": {"containers": [
            {"name": container, "image": image, "env": [{"name": "ONE", "value": "1"}]},
        ]}});
        object["status"]["readyReplicas"] = 1.into();
    }
    object
}

/// Everything there, as this build ships it.
fn installed() -> Vec<Value> {
    SHIPPED.into_iter().chain([OPERATOR]).map(object).collect()
}

fn find<'a>(objects: &'a mut [Value], kind: &str, name: &str) -> &'a mut Value {
    objects
        .iter_mut()
        .find(|one| one["kind"] == kind && one["metadata"]["name"] == name)
        .unwrap()
}

/// A cluster whose answers a test sets, each a file the stand-in prints.
struct Cluster {
    folder: tempfile::TempDir,
}

impl Cluster {
    /// One that is up, with `objects` on it, whose person may do all.
    fn with(objects: Vec<Value>) -> Cluster {
        let cluster = Cluster {
            folder: tempfile::tempdir().unwrap(),
        };
        let said = [
            (
                "view",
                json!({
                    "clusters": [{"cluster": {"server": "https://127.0.0.1:6443"}}],
                    "contexts": [{"context": {"namespace": "ada"}}],
                }),
            ),
            (
                "version",
                json!({"serverVersion": {"major": "1", "minor": "36+", "gitVersion": "v1.36.4"}}),
            ),
            (
                "whoami",
                json!({"status": {"userInfo": {"username": "ada@example.com"}}}),
            ),
        ];
        for (name, said) in said {
            cluster.says(name, &said.to_string());
        }
        cluster.may(|_, _, _, _| true);
        cluster.holds(objects);
        cluster.tries("all", installed());
        cluster.says(
            "nodes",
            "Node\tn1\tlinux\tarm64\t6.12.0-105.el9uek\tcri-o://1.36.1\t\n\
             StorageClass\toci-bv\t\t\t\t\ttrue\nStorageClass\tslow\t\t\t\t\t\n",
        );
        cluster.says(
            "secret",
            "purlis-cluster-operator-signing-key   Opaque   1   3d\n",
        );
        cluster.says("runners", &json!({"kind": "List", "items": []}).to_string());
        cluster.says("named", "");
        cluster
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn says(&self, name: &str, said: &str) {
        std::fs::write(self.at(name), said).unwrap();
        let _ = std::fs::remove_file(self.at(&format!("{name}.fails")));
    }

    /// The run fails with these words, after printing what it was set to.
    fn fails(&self, name: &str, why: &str) {
        std::fs::write(self.at(&format!("{name}.fails")), why).unwrap();
    }

    fn holds(&self, mut objects: Vec<Value>) {
        objects.push(json!({
            "kind": "Namespace", "metadata": {"name": "kube-system", "uid": CLUSTER},
        }));
        self.says(
            "there",
            &json!({"kind": "List", "items": objects}).to_string(),
        );
    }

    /// What a dry run of `of` answers: `all`, or one part alone.
    fn tries(&self, of: &str, objects: Vec<Value>) {
        let list = json!({"kind": "List", "items": objects});
        self.says(&format!("tried-{of}"), &list.to_string());
    }

    /// The rights, `may(verb, resource, namespace, name)`, one answer after another as `kubectl
    /// create` prints them. It answers more than is asked, so a test knows no question of ours.
    fn may(&self, may: impl Fn(&str, &str, &str, &str) -> bool) {
        const GROUPED: [(&str, &str); 17] = [
            ("", "namespaces"),
            ("", "nodes"),
            ("", "pods"),
            ("", "events"),
            ("", "secrets"),
            ("", "services"),
            ("", "serviceaccounts"),
            ("apps", "deployments"),
            ("networking.k8s.io", "networkpolicies"),
            ("storage.k8s.io", "storageclasses"),
            ("apiextensions.k8s.io", "customresourcedefinitions"),
            ("rbac.authorization.k8s.io", "clusterroles"),
            ("rbac.authorization.k8s.io", "clusterrolebindings"),
            (
                "admissionregistration.k8s.io",
                "validatingadmissionpolicies",
            ),
            (
                "admissionregistration.k8s.io",
                "validatingadmissionpolicybindings",
            ),
            ("runners.purlis.dev", "pools"),
            ("runners.purlis.dev", "claims"),
        ];
        let mut said = String::new();
        for (group, resource) in GROUPED {
            for verb in [
                "get", "list", "create", "patch", "delete", "use", "escalate", "bind",
            ] {
                for namespace in ["", "ada", "agent-sandbox-system", "purlis-system"] {
                    for name in ["", "team", "team-1", SIGNING_KEY_SECRET] {
                        let mut of = serde_json::Map::new();
                        for (field, value) in [
                            ("group", group),
                            ("resource", resource),
                            ("verb", verb),
                            ("namespace", namespace),
                            ("name", name),
                        ] {
                            if !value.is_empty() {
                                of.insert(field.into(), value.into());
                            }
                        }
                        let answer = json!({
                            "kind": "SelfSubjectAccessReview",
                            "spec": {"resourceAttributes": of},
                            "status": {"allowed": may(verb, resource, namespace, name)},
                        });
                        said.push_str(&format!("{answer:#}\n"));
                    }
                }
            }
        }
        self.says("rights", &said);
    }

    fn kubectl(&self) -> Kubectl {
        let text = format!(
            r#"#!/bin/sh
cd '{folder}' || exit 9
printf '%s\n' "$*" >> ran
say() {{
  [ -e "$1" ] && cat "$1"
  if [ -e "$1.fails" ]; then cat "$1.fails" >&2; exit 1; fi
  exit 0
}}
case "$*" in
  *"config view --minify --output json") say view ;;
  *"version --output json") say version ;;
  *"auth whoami"*) say whoami ;;
  *"create -f - --output json") cat > asked-rights; say rights ;;
  *"get -f - --ignore-not-found --show-managed-fields --output json") cat > asked-there; say there ;;
  *"get -f - --ignore-not-found --output json") cat > asked-named; say named ;;
  *"apply --server-side --dry-run=server --force-conflicts -f - --output json")
    cat > applied
    of=operator
    grep -q '^  name: pools.runners' applied && of=definitions
    if grep -q '^  name: sandboxes.agents' applied; then
      if [ "$of" = definitions ]; then of=all; else of=upstream; fi
    fi
    cp applied "applied-$of"
    say "tried-$of" ;;
  *"get secrets purlis-cluster-operator-signing-key --namespace purlis-system --ignore-not-found --no-headers") say secret ;;
  *"--output jsonpath="*) say nodes ;;
  *"runners.purlis.dev --all-namespaces --output json") say runners ;;
  *) echo "unexpected: $*" >&2; exit 3 ;;
esac
"#,
            folder = self.folder.path().display(),
        );
        // Written by a child, as it is run at once (`ETXTBSY`).
        let script = stand_in::program(self.folder.path(), "kubectl", &text);
        Kubectl::at(script).with_context("oke")
    }

    fn look(&self) -> Look {
        self.look_with(self.folder.path(), Some(&image()))
    }

    fn look_with(&self, config: &Path, image: Option<&str>) -> Look {
        read(
            &self.kubectl(),
            &With {
                config,
                desktop: Some(DESKTOP),
                image,
                run: Duration::from_secs(60),
            },
        )
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.at(name)).unwrap_or_default()
    }
}

const DESKTOP: &str = "01JA0DESKT0P00000000000000";

fn seen<'a>(look: &'a Look, kind: &str, name: &str) -> &'a Object {
    let mut all = look.parts.iter().flat_map(|part| &part.objects);
    all.find(|one| one.kind == kind && one.name == name)
        .unwrap()
}

fn every_trial(look: &Look) -> Vec<&Trial> {
    let all = look.parts.iter().flat_map(|part| &part.objects);
    all.map(|one| &one.trial).collect()
}

#[test]
fn a_whole_install_is_the_same_object_by_object_in_ten_runs_at_most() {
    let cluster = Cluster::with(installed());
    let look = cluster.look();
    let listed: Vec<(PartId, String, String, String)> = look
        .parts
        .iter()
        .flat_map(|part| part.objects.iter().map(move |one| (part.id, one)))
        .map(|(part, one)| {
            let namespace = one.namespace.clone().unwrap_or_default();
            (part, one.kind.clone(), namespace, one.name.clone())
        })
        .collect();
    let mut wanted: Vec<(PartId, String, String, String)> = SHIPPED
        .into_iter()
        .chain([OPERATOR])
        .map(|(part, kind, namespace, name)| (part, kind.into(), namespace.into(), name.into()))
        .collect();
    assert_eq!(listed.len(), wanted.len());
    wanted.retain(|one| !listed.contains(one));
    assert_eq!(wanted, []);
    for trial in every_trial(&look) {
        assert_eq!(*trial, Trial::Same);
    }
    assert_eq!(look.cluster, Answer::Told(CLUSTER.into()));
    assert_eq!(look.account, Answer::Told("ada@example.com".into()));
    assert_eq!(look.server.as_deref(), Some("https://127.0.0.1:6443"));
    assert_eq!(look.namespace, "ada");
    assert_eq!(look.signing_key, Answer::Told(true));
    assert_eq!(look.upstream, Answer::Told(Some(ImageNamed::ByDigest)));
    assert_eq!(look.in_the_way(), []);
    let ran = cluster.read("ran");
    assert!(ran.lines().count() <= 10, "{ran}");
    assert!(ran.lines().all(|line| line.starts_with("--context oke ")));
}

#[test]
fn nothing_is_applied_but_as_a_dry_run() {
    let cluster = Cluster::with(Vec::new());
    cluster.look();
    let ran = cluster.read("ran");
    for line in ran.lines() {
        let writes = ["apply", "create", "patch", "delete", "label", "replace"];
        let word = line
            .split_whitespace()
            .find(|word| writes.contains(word))
            .unwrap_or_default();
        match word {
            "" => {}
            "apply" => assert!(line.contains("--dry-run=server"), "{line}"),
            // The questions of the person's rights, and nothing else.
            "create" => {
                let asked: Value = serde_json::from_str(&cluster.read("asked-rights")).unwrap();
                let items = asked["items"].as_array().unwrap();
                assert!(
                    items
                        .iter()
                        .all(|one| one["kind"] == "SelfSubjectAccessReview")
                );
            }
            other => panic!("{other}: {line}"),
        }
    }
}

#[test]
fn an_edited_policy_is_seen_with_the_field_and_who_holds_it() {
    let name = "purlis-operator-writes-only-a-runners-shape";
    let mut there = installed();
    let policy = find(&mut there, "ValidatingAdmissionPolicy", name);
    policy["spec"]["it"] = "edited".into();
    policy["metadata"]["managedFields"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "manager": "kubectl-edit", "operation": "Update",
            "fieldsV1": {"f:spec": {"f:it": {}}},
        }));
    let look = Cluster::with(there).look();
    let seen_it = seen(&look, "ValidatingAdmissionPolicy", name);
    assert_eq!(
        seen_it.trial,
        Trial::Changes(vec![Change {
            field: "spec.it".into(),
            held_by: vec!["kubectl-edit".into()],
        }])
    );
    assert_eq!(
        seen_it.there.told().unwrap().as_ref().unwrap(),
        &There {
            other_managers: vec!["kubectl-edit".into()]
        }
    );
    // Its binding of the same name is another object.
    let binding = seen(&look, "ValidatingAdmissionPolicyBinding", name);
    assert_eq!(binding.trial, Trial::Same);
}

#[test]
fn a_field_an_older_purlis_applied_is_held_by_nobody_else() {
    let mut there = installed();
    let policy = find(&mut there, "ValidatingAdmissionPolicy", "purlis-forge");
    policy["spec"]["it"] = "older".into();
    policy["spec"]["gone"] = json!({"a": 1});
    let look = Cluster::with(there).look();
    let change = |field: &str| Change {
        field: field.into(),
        held_by: Vec::new(),
    };
    assert_eq!(
        seen(&look, "ValidatingAdmissionPolicy", "purlis-forge").trial,
        Trial::Changes(vec![change("spec.gone"), change("spec.it")])
    );
}

#[test]
fn an_image_set_by_hand_names_its_container_and_who_set_it() {
    let mut there = installed();
    let operator = find(&mut there, "Deployment", "purlis-cluster-operator");
    operator["spec"]["template"]["spec"]["containers"][0]["image"] =
        format!("{OPERATOR_REPOSITORY}@sha256:{}", "b".repeat(64)).into();
    operator["metadata"]["managedFields"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "manager": "kubectl-set", "operation": "Update",
            "fieldsV1": {"f:spec": {"f:template": {"f:spec": {"f:containers": {
                "k:{\"name\":\"operator\"}": {"f:image": {}}
            }}}}},
        }));
    let cluster = Cluster::with(there);
    let look = cluster.look();
    let changes = Trial::Changes(vec![Change {
        field: OPERATOR_IMAGE.into(),
        held_by: vec!["kubectl-set".into()],
    }]);
    assert_eq!(
        seen(&look, "Deployment", "purlis-cluster-operator").trial,
        changes
    );
    // A build that names no image has none to compare with.
    let look = cluster.look_with(cluster.folder.path(), None);
    assert_eq!(
        seen(&look, "Deployment", "purlis-cluster-operator").trial,
        Trial::Same
    );
}

#[test]
fn the_same_digest_from_a_mirror_is_the_same_image() {
    let mut there = installed();
    let operator = find(&mut there, "Deployment", "purlis-cluster-operator");
    operator["spec"]["template"]["spec"]["containers"][0]["image"] =
        format!("mirror.example.com/operator:1@sha256:{}", "a".repeat(64)).into();
    let look = Cluster::with(there).look();
    assert_eq!(
        seen(&look, "Deployment", "purlis-cluster-operator").trial,
        Trial::Same
    );
}

#[test]
fn a_bare_cluster_lacks_everything_and_is_tried_but_for_what_needs_a_namespace() {
    let cluster = Cluster::with(Vec::new());
    cluster.says("secret", "");
    let look = cluster.look();
    for one in look.parts.iter().flat_map(|part| &part.objects) {
        assert_eq!(one.there, Answer::Told(None), "{one:?}");
        let wanted = if one.namespace.is_some() {
            Trial::NotTried
        } else {
            Trial::Takes
        };
        assert_eq!(one.trial, wanted, "{one:?}");
    }
    assert_eq!(look.signing_key, Answer::Told(false));
    assert_eq!(look.operator, Answer::Told(None));
    assert_eq!(look.upstream, Answer::Told(None));
    assert_eq!(look.in_the_way(), []);
    let applied = cluster.read("applied");
    assert!(!applied.contains("\nkind: Deployment"));
    // A cluster without the definitions has none of their kinds, and isn't asked for them.
    assert!(!cluster.read("ran").contains("get pools"));
}

#[test]
fn a_sign_in_that_may_not_apply_is_told_so_and_not_that_a_thing_is_missing_or_fine() {
    let cluster = Cluster::with(installed());
    cluster.may(|verb, resource, _, _| {
        verb != "patch" || !resource.starts_with("validatingadmission")
    });
    let look = cluster.look();
    let policy = seen(&look, "ValidatingAdmissionPolicy", "purlis-forge");
    assert!(policy.there.told().unwrap().is_some());
    assert_eq!(policy.trial, Trial::NotAllowed);
    // What it may apply is still compared, and what is there needs no right to be made.
    let definition = seen(
        &look,
        "CustomResourceDefinition",
        "pools.runners.purlis.dev",
    );
    assert_eq!(definition.trial, Trial::Same);
    assert!(
        !cluster
            .read("applied")
            .contains("\nkind: ValidatingAdmissionPolicy")
    );
    assert_eq!(look.in_the_way(), []);
}

#[test]
fn a_sign_in_that_may_not_see_is_told_so_everywhere() {
    let cluster = Cluster::with(installed());
    cluster.may(|_, _, _, _| false);
    let look = cluster.look();
    for one in look.parts.iter().flat_map(|part| &part.objects) {
        assert_eq!(one.there, Answer::NotAllowed, "{one:?}");
        assert_eq!(one.trial, Trial::NotAllowed, "{one:?}");
    }
    assert_eq!(look.cluster, Answer::NotAllowed);
    assert_eq!(look.nodes, Answer::NotAllowed);
    assert_eq!(look.storage, Answer::NotAllowed);
    assert_eq!(look.signing_key, Answer::NotAllowed);
    assert_eq!(look.operator, Answer::NotAllowed);
    assert_eq!(look.upstream, Answer::NotAllowed);
    assert_eq!(look.leftovers, Answer::NotAllowed);
    // A runner needs a claim, whoever installed the rest.
    let in_the_way = look.in_the_way();
    let [InTheWay::MissingRights(missing)] = in_the_way.as_slice() else {
        panic!("{look:?}")
    };
    let missing: Vec<(&str, &str)> = missing
        .iter()
        .map(|right| (right.verb.as_str(), right.resource.as_str()))
        .collect();
    assert_eq!(missing, [("create", "claims"), ("get", "claims")]);
}

#[test]
fn a_failed_read_is_no_answer_and_never_that_nothing_is_there() {
    let cluster = Cluster::with(installed());
    let mut half = installed();
    half.truncate(12);
    cluster.holds(half);
    cluster.fails("there", "the connection was reset");
    cluster.fails("nodes", "the connection was reset");
    cluster.fails("secret", "the connection was reset");
    let look = cluster.look();
    let reset = "the connection was reset";
    // What was printed before it failed counts.
    let read = seen(&look, "Deployment", "agent-sandbox-controller");
    assert!(read.there.told().unwrap().is_some());
    let unread = seen(&look, "ValidatingAdmissionPolicy", "purlis-forge");
    assert_eq!(unread.there, Answer::NoAnswer(reset.into()));
    assert_eq!(look.operator, Answer::NoAnswer(reset.into()));
    assert_eq!(look.nodes, Answer::NoAnswer(reset.into()));
    assert_eq!(look.storage, Answer::NoAnswer(reset.into()));
    assert_eq!(look.signing_key, Answer::NoAnswer(reset.into()));
    assert_eq!(look.in_the_way(), []);
}

#[test]
fn a_cluster_that_does_not_answer_is_asked_once_and_nothing_is_said_of_it() {
    let cluster = Cluster::with(installed());
    cluster.says("version", r#"{"clientVersion":{"gitVersion":"v1.36.0"}}"#);
    cluster.fails("version", "no route to host");
    let look = cluster.look();
    let why = || "no route to host".to_owned();
    assert_eq!(look.version, Answer::NoAnswer(why()));
    assert_eq!(look.account, Answer::NoAnswer(why()));
    assert_eq!(look.leftovers, Answer::NoAnswer(why()));
    for trial in every_trial(&look) {
        assert_eq!(*trial, Trial::NoAnswer(why()));
    }
    assert_eq!(look.in_the_way(), [InTheWay::NoAnswer(why())]);
    assert_eq!(cluster.read("ran").lines().count(), 2);
}

#[test]
fn a_part_the_cluster_refuses_is_told_from_the_parts_it_takes() {
    let cluster = Cluster::with(Vec::new());
    let said = "admission webhook \"policy.example.com\" denied the request";
    cluster.tries("all", Vec::new());
    cluster.fails("tried-all", said);
    cluster.tries("upstream", installed());
    cluster.tries("definitions", installed());
    cluster.fails("tried-operator", said);
    let look = cluster.look();
    let trial = |kind, name| seen(&look, kind, name).trial.clone();
    assert_eq!(
        trial("ClusterRole", "purlis-runner-owner"),
        Trial::Refused(said.into())
    );
    assert_eq!(
        trial("ValidatingAdmissionPolicy", "purlis-forge"),
        Trial::Takes
    );
    assert_eq!(
        look.in_the_way(),
        [InTheWay::Refused {
            part: PartId::Operator,
            said: said.into()
        }]
    );
}

#[test]
fn a_dry_run_that_fails_as_the_link_goes_is_no_refusal() {
    let cluster = Cluster::with(Vec::new());
    for of in ["all", "upstream", "definitions", "operator"] {
        cluster.fails(&format!("tried-{of}"), "the connection was reset");
        cluster.says(&format!("tried-{of}"), "");
        cluster.fails(&format!("tried-{of}"), "the connection was reset");
    }
    // The person's name is asked for as the look starts, then again: the second gets no answer.
    let script = cluster.kubectl();
    let text = std::fs::read_to_string(script.program()).unwrap().replace(
        r#"*"auth whoami"*) say whoami ;;"#,
        r#"*"auth whoami"*) [ -e applied ] && { echo gone >&2; exit 1; }; say whoami ;;"#,
    );
    stand_in::program(cluster.folder.path(), "kubectl", &text);
    let look = read(
        &script,
        &With {
            config: cluster.folder.path(),
            desktop: None,
            image: None,
            run: Duration::from_secs(60),
        },
    );
    assert_eq!(
        seen(&look, "ClusterRole", "purlis-runner-owner").trial,
        Trial::NoAnswer("the connection was reset".into())
    );
    assert_eq!(look.in_the_way(), []);
}

#[test]
fn a_no_the_cluster_could_not_decide_is_no_answer() {
    let cluster = Cluster::with(installed());
    let undecided = json!({
        "spec": {"resourceAttributes": {"verb": "list", "resource": "nodes"}},
        "status": {"allowed": false, "evaluationError": "webhook timed out"},
    });
    cluster.says("rights", &undecided.to_string());
    let look = cluster.look();
    assert_eq!(
        look.rights.may("list", "", "nodes", None, None),
        Answer::NoAnswer("webhook timed out".into())
    );
    // One without an answer of its own isn't a no either, so it is still asked after.
    assert!(matches!(
        look.rights.may("get", "", "namespaces", None, None),
        Answer::NoAnswer(_)
    ));
    assert_eq!(look.cluster, Answer::Told(CLUSTER.into()));
}

#[test]
fn a_missing_right_is_in_the_way_only_of_what_is_missing() {
    let cluster = Cluster::with(Vec::new());
    cluster.says("secret", "");
    cluster.may(|verb, resource, _, _| {
        !(verb == "create" && ["clusterroles", "secrets"].contains(&resource))
    });
    let look = cluster.look();
    let in_the_way = look.in_the_way();
    let [InTheWay::MissingRights(missing)] = in_the_way.as_slice() else {
        panic!("{look:?}")
    };
    let missing: Vec<(&str, &str, Option<&str>)> = missing
        .iter()
        .map(|right| {
            let within = right.namespace.as_deref();
            (right.verb.as_str(), right.resource.as_str(), within)
        })
        .collect();
    assert_eq!(
        missing,
        [
            ("create", "clusterroles", None),
            ("create", "secrets", Some("purlis-system"))
        ]
    );
}

#[test]
fn a_node_is_never_said_to_hold_a_sandbox() {
    use Untried::{Kernel, Landlock, Runtime};
    let cluster = Cluster::with(installed());
    let holds = |system: &str, kernel: &str, runtime: &str| {
        cluster.says(
            "nodes",
            &format!("Node\tn1\t{system}\tamd64\t{kernel}\t{runtime}\t\n"),
        );
        cluster.look().nodes.told().unwrap()[0].holds.clone()
    };
    let untried = Holds::NotKnownUntilTried;
    assert_eq!(
        holds("linux", "6.12.0", "containerd://2.2.0"),
        untried(vec![Landlock])
    );
    assert_eq!(
        holds("linux", "6.12.0-105.el9uek", "cri-o://1.36.1"),
        untried(vec![Landlock, Runtime])
    );
    assert_eq!(
        holds("linux", "custom", "containerd://2.2.0"),
        untried(vec![Kernel, Landlock])
    );
    assert_eq!(
        holds("linux", "5.15.0-1064-oracle", "cri-o://1.36.1"),
        Holds::TooOld
    );
    assert_eq!(
        holds("windows", "10.0.26100", "containerd://2.2.0"),
        Holds::NotLinux
    );
}

#[test]
fn nodes_and_storage_say_what_they_are_and_when_none_will_do() {
    let cluster = Cluster::with(installed());
    let look = cluster.look();
    let nodes = look.nodes.told().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(
        (nodes[0].arch.as_str(), nodes[0].runtime.as_str()),
        ("arm64", "cri-o://1.36.1")
    );
    let class = |name: &str, default| StorageClass {
        name: name.into(),
        default,
    };
    assert_eq!(
        look.storage,
        Answer::Told(vec![class("oci-bv", true), class("slow", false)])
    );
    cluster.says(
        "nodes",
        "Node\tn1\tlinux\tamd64\t5.15.0\tcri-o://1.30\t\nNode\tw\twindows\tamd64\t10.0\tcontainerd://2\t\n",
    );
    cluster.says(
        "version",
        r#"{"serverVersion":{"major":"1","minor":"35","gitVersion":"v1.35.2"}}"#,
    );
    assert_eq!(
        cluster.look().in_the_way(),
        [
            InTheWay::OldKubernetes("v1.35.2".into()),
            InTheWay::OldKernels,
            InTheWay::NoStorage
        ]
    );
    // None now may be one soon.
    cluster.says("nodes", "StorageClass\toci-bv\t\t\t\t\ttrue\n");
    cluster.says(
        "version",
        r#"{"serverVersion":{"major":"1","minor":"36","gitVersion":"v1.36.0"}}"#,
    );
    assert_eq!(cluster.look().in_the_way(), []);
}

#[test]
fn an_operators_age_is_unknown_unless_it_tells_it() {
    let ours = crate::adopt::release_version();
    let age = |version: Option<&str>, digest: &str, set_by_hand: bool| {
        let mut there = installed();
        let operator = find(&mut there, "Deployment", "purlis-cluster-operator");
        operator["spec"]["template"]["spec"]["containers"][0]["image"] =
            format!("{OPERATOR_REPOSITORY}@sha256:{}", digest.repeat(64)).into();
        if let Some(version) = version {
            operator["metadata"]["annotations"] = json!({ VERSION: version });
        }
        if set_by_hand {
            operator["metadata"]["managedFields"]
                .as_array_mut()
                .unwrap()
                .push(json!({
                    "manager": "kubectl-set", "operation": "Update",
                    "fieldsV1": {"f:spec": {"f:template": {"f:spec": {"f:containers": {
                        "k:{\"name\":\"operator\"}": {"f:image": {}}
                    }}}}},
                }));
        }
        let look = Cluster::with(there).look();
        look.operator.told().unwrap().as_ref().unwrap().age
    };
    assert_eq!(age(None, "b", false), Age::Unknown);
    assert_eq!(age(Some("soon"), "b", false), Age::Unknown);
    assert_eq!(age(Some("0.0.1"), "b", false), Age::Older);
    assert_eq!(age(Some("999.0.0"), "b", false), Age::Newer);
    assert_eq!(age(Some(ours), "b", false), Age::Same);
    // An image set by hand isn't the version's beside it, unless it is this very one.
    assert_eq!(age(Some("0.0.1"), "b", true), Age::Unknown);
    assert_eq!(age(None, "a", false), Age::Same);
}

#[test]
fn another_agent_sandbox_is_in_the_way_and_the_same_by_its_tag_is_not() {
    let upstream = |image: &str| {
        let mut there = installed();
        let controller = find(&mut there, "Deployment", "agent-sandbox-controller");
        controller["spec"]["template"]["spec"]["containers"][0]["image"] = image.into();
        let look = Cluster::with(there).look();
        (*look.upstream.told().unwrap(), look.in_the_way())
    };
    let named = "registry.k8s.io/agent-sandbox/agent-sandbox-controller";
    assert_eq!(
        upstream(&format!("{named}:v1.0.6")),
        (Some(ImageNamed::ByTag), vec![])
    );
    assert_eq!(
        upstream(&format!("{named}:v1.0.7")),
        (Some(ImageNamed::Another), vec![InTheWay::AnotherUpstream])
    );
    // The same controller beside a changed definition is another release too.
    let mut there = installed();
    find(
        &mut there,
        "CustomResourceDefinition",
        "sandboxes.agents.x-k8s.io",
    )["spec"]["it"] = "another".into();
    assert_eq!(
        Cluster::with(there).look().in_the_way(),
        [InTheWay::AnotherUpstream]
    );
}

/// A pool kept in `config`, of the cluster's Pool `team`, with its claim `team-1`.
fn kept(config: &Path, cluster: &str) {
    use crate::clusterpool::{Claimed, OperatorKey, PoolPin};
    use crate::runners;
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let pin = PoolPin {
        key: OperatorKey::of_public([7; 32]),
        cluster: cluster.into(),
    };
    let copy = runners::kubeconfig_kept_at(config, "mine");
    let pool = runners::ClusterPool::new("mine", &copy, "oke", "team", "ada", pin).unwrap();
    let locked = runners::lock(config);
    runners::record_cluster_pool_locked(config, &pool, &locked).unwrap();
    let device = |id: &str| Pinned {
        device: id.into(),
        key: LinkKey::generate().unwrap().public(),
    };
    let kept = runners::ClusterKept {
        name: "mine".into(),
        claimed: Claimed {
            namespace: "ada".into(),
            name: "team-1".into(),
            uid: OUR_CLAIM.into(),
            requester: "ada@example.com".into(),
        },
        pod: "team-1".into(),
        pinned: device("01JB0RUNNER0000000000000000"),
        paired: 1_800_000_000,
        chat: None,
        of: None,
    };
    runners::keep_cluster_runner_locked(config, &kept, &device(DESKTOP), &locked).unwrap();
}

const OUR_CLAIM: &str = "11111111-0f43-4c2e-9d7a-1b2c3d4e5f60";
const ANOTHER_CLAIM: &str = "22222222-0f43-4c2e-9d7a-1b2c3d4e5f60";

fn pool(name: &str) -> Value {
    json!({"kind": "Pool", "metadata": {"name": name}})
}

fn claim(name: &str, uid: &str, desktop: &str) -> Value {
    let mark = crate::clusterpool::desktop_label(desktop);
    json!({"kind": "Claim", "metadata": {
        "namespace": "ada", "name": name, "uid": uid,
        "annotations": {crate::clusterpool::DESKTOP_ANNOTATION: mark},
    }})
}

fn list(items: &[Value]) -> String {
    json!({"kind": "List", "items": items}).to_string()
}

fn one_claim(there: Answer<bool>) -> Vec<(ClaimAt, Answer<bool>)> {
    vec![(at("team-1"), there)]
}

fn at(name: &str) -> ClaimAt {
    ClaimAt {
        namespace: "ada".into(),
        name: name.into(),
    }
}

#[test]
fn a_pool_and_a_claim_on_one_side_alone_are_seen_from_both() {
    let config = tempfile::tempdir().unwrap();
    kept(config.path(), CLUSTER);
    let cluster = Cluster::with(installed());
    let left = |items: &[Value]| {
        cluster.says("runners", &list(items));
        let look = cluster.look_with(config.path(), Some(&image()));
        look.leftovers.told().unwrap().clone()
    };
    // Both sides agree.
    let left_of = left(&[pool("team"), claim("team-1", OUR_CLAIM, DESKTOP)]);
    let recorded = Recorded {
        name: "mine".into(),
        pool: "team".into(),
        pool_there: Answer::Told(true),
        claims: one_claim(Answer::Told(true)),
    };
    assert_eq!(
        left_of,
        Leftovers {
            recorded: vec![recorded.clone()],
            pools_not_recorded: Answer::Told(vec![]),
            claims_not_recorded: Answer::Told(vec![]),
            claims_of_others: Answer::Told(0),
        }
    );
    // Gone from the cluster, and others there: a claim made again by the same name is another,
    // and another desktop's is none of ours.
    let left_of = left(&[
        pool("other"),
        claim("team-1", ANOTHER_CLAIM, DESKTOP),
        claim("theirs", "33333333-0f43-4c2e-9d7a-1b2c3d4e5f60", "another"),
    ]);
    assert_eq!(
        left_of,
        Leftovers {
            recorded: vec![Recorded {
                pool_there: Answer::Told(false),
                claims: one_claim(Answer::Told(false)),
                ..recorded
            }],
            pools_not_recorded: Answer::Told(vec!["other".into()]),
            claims_not_recorded: Answer::Told(vec![at("team-1")]),
            claims_of_others: Answer::Told(1),
        }
    );
}

#[test]
fn a_pool_of_another_cluster_is_no_leftover_of_this_one() {
    let config = tempfile::tempdir().unwrap();
    kept(config.path(), "00000000-8a4b-4c1d-9e2f-3a5b7c9d1e0f");
    let cluster = Cluster::with(installed());
    let look = cluster.look_with(config.path(), None);
    assert_eq!(look.leftovers.told().unwrap().recorded, []);
}

#[test]
fn a_sign_in_that_may_not_list_is_still_told_of_what_it_keeps() {
    let config = tempfile::tempdir().unwrap();
    kept(config.path(), CLUSTER);
    let cluster = Cluster::with(installed());
    // As the guide's teammate: one Pool by its name, and the claims of their own namespace.
    cluster.may(|verb, resource, namespace, name| match resource {
        "pools" => verb == "get" && name == "team",
        "claims" => verb != "list" && namespace == "ada",
        _ => verb == "get",
    });
    cluster.says("named", &list(&[pool("team")]));
    let look = |cluster: &Cluster| {
        let look = cluster.look_with(config.path(), None);
        look.leftovers.told().unwrap().clone()
    };
    let left = look(&cluster);
    assert_eq!(left.recorded[0].pool_there, Answer::Told(true));
    assert_eq!(left.recorded[0].claims, one_claim(Answer::Told(false)));
    assert_eq!(left.pools_not_recorded, Answer::NotAllowed);
    assert_eq!(left.claims_not_recorded, Answer::NotAllowed);
    assert_eq!(left.claims_of_others, Answer::NotAllowed);
    // No answer isn't gone.
    cluster.fails("named", "timed out");
    let left = look(&cluster);
    assert_eq!(left.recorded[0].pool_there, Answer::Told(true));
    assert_eq!(
        left.recorded[0].claims,
        one_claim(Answer::NoAnswer("timed out".into()))
    );
}

#[test]
fn no_answer_about_pools_is_no_leftover() {
    let config = tempfile::tempdir().unwrap();
    kept(config.path(), CLUSTER);
    let cluster = Cluster::with(installed());
    cluster.fails("runners", "timed out");
    let look = cluster.look_with(config.path(), None);
    let left = look.leftovers.told().unwrap();
    let why = || "timed out".to_owned();
    assert_eq!(left.recorded[0].pool_there, Answer::NoAnswer(why()));
    assert_eq!(left.pools_not_recorded, Answer::NoAnswer(why()));
    assert_eq!(left.claims_not_recorded, Answer::NoAnswer(why()));
    assert_eq!(left.claims_of_others, Answer::NoAnswer(why()));
}

/// The dry run applies what an install applies: the images by digest, and every object once.
#[test]
fn what_is_tried_is_what_an_install_applies() {
    let cluster = Cluster::with(installed());
    cluster.look();
    let applied = cluster.read("applied");
    assert_eq!(
        applied.matches("\nkind: ").count() + usize::from(applied.starts_with("kind: ")),
        SHIPPED.len() + 1
    );
    assert!(applied.contains(&format!("image: {}\n", image())));
    assert!(applied.contains(&format!(
        "agent-sandbox-controller:v1.0.6@{}\n",
        doctor::CONTROLLER_DIGEST
    )));
}

#[test]
fn what_is_left_when_the_time_is_up_has_no_answer_and_is_never_empty() {
    let config = tempfile::tempdir().unwrap();
    kept(config.path(), CLUSTER);
    let cluster = Cluster::with(installed());
    let kubectl = cluster.kubectl();
    let text = std::fs::read_to_string(kubectl.program()).unwrap();
    let slow = text.replace("cat > asked-there; say there", "exec sleep 600");
    assert_ne!(slow, text);
    stand_in::program(cluster.folder.path(), "kubectl", &slow);
    let with = With {
        config: config.path(),
        desktop: Some(DESKTOP),
        image: None,
        run: Duration::from_secs(60),
    };
    // Whichever run the time ends in, nothing from the slow one on is known.
    let look = read_within(&kubectl, &with, Duration::from_secs(3));
    for one in look.parts.iter().flat_map(|part| &part.objects) {
        assert!(matches!(one.there, Answer::NoAnswer(_)), "{one:?}");
        assert!(matches!(one.trial, Trial::NoAnswer(_)), "{one:?}");
    }
    assert!(matches!(look.cluster, Answer::NoAnswer(_)), "{look:?}");
    assert!(matches!(look.nodes, Answer::NoAnswer(_)), "{look:?}");
    assert!(matches!(look.storage, Answer::NoAnswer(_)), "{look:?}");
    assert!(matches!(look.signing_key, Answer::NoAnswer(_)), "{look:?}");
    assert!(matches!(look.operator, Answer::NoAnswer(_)), "{look:?}");
    assert!(matches!(look.leftovers, Answer::NoAnswer(_)), "{look:?}");
}

#[test]
fn a_right_that_may_not_be_asked_is_told_from_a_no() {
    let cluster = Cluster::with(installed());
    cluster.says("rights", "");
    cluster.fails(
        "rights",
        "Error from server (Forbidden): error when creating \"STDIN\": \
         selfsubjectaccessreviews.authorization.k8s.io is forbidden",
    );
    let look = cluster.look();
    let nodes = |look: &Look| look.rights.may("list", "", "nodes", None, None);
    assert_eq!(nodes(&look), Answer::NotAllowed);
    // It says nothing of what they may do, so all is still asked, and no right is said to miss.
    assert!(look.nodes.told().is_some());
    assert_eq!(look.in_the_way(), []);
    cluster.may(|_, resource, _, _| resource != "nodes");
    assert_eq!(nodes(&cluster.look()), Answer::Told(false));
    cluster.says("rights", "");
    cluster.fails("rights", "the connection was reset");
    assert_eq!(
        nodes(&cluster.look()),
        Answer::NoAnswer("the connection was reset".into())
    );
}

/// Whose each namespace is, agent-sandbox's then purlis's.
fn whose(look: &Look) -> [Answer<Option<Whose>>; 2] {
    let [upstream, system] = look.namespaces.as_slice() else {
        panic!("{:?}", look.namespaces)
    };
    assert_eq!(upstream.name, "agent-sandbox-system");
    assert_eq!(system.name, "purlis-system");
    [upstream.whose.clone(), system.whose.clone()]
}

fn told(whose: Whose) -> Answer<Option<Whose>> {
    Answer::Told(Some(whose))
}

/// A namespace with `labels`, and nothing on it but what `managers` hold: each a manager, its
/// operation and the label it holds.
fn namespace(name: &str, labels: Value, managers: &[(&str, &str, &str)]) -> Value {
    let held: Vec<Value> = managers
        .iter()
        .map(|(manager, operation, label)| {
            let label = format!("f:{label}");
            json!({
                "manager": manager, "operation": operation,
                "fieldsV1": {"f:metadata": {"f:labels": {label: {}}}},
            })
        })
        .collect();
    json!({"kind": "Namespace", "metadata": {
        "name": name, "labels": labels, "managedFields": held,
    }})
}

const NAME_LABEL: &str = "kubernetes.io/metadata.name";
const ENFORCE_LABEL: &str = "pod-security.kubernetes.io/enforce";

/// `purlis-system` as the guide's `kubectl create namespace` and `kubectl label` make it.
fn by_the_guide() -> Value {
    namespace(
        "purlis-system",
        json!({NAME_LABEL: "purlis-system", ENFORCE_LABEL: "restricted"}),
        &[
            ("kubectl-create", "Update", NAME_LABEL),
            ("kubectl-label", "Update", ENFORCE_LABEL),
        ],
    )
}

#[test]
fn a_namespace_the_install_made_or_the_guide_did_by_hand_is_ours() {
    // Applied by the install, which stopped before the key and the operator.
    let applied = namespace(
        "purlis-system",
        json!({ENFORCE_LABEL: "restricted"}),
        &[("kubectl", "Apply", ENFORCE_LABEL)],
    );
    let cluster = Cluster::with(vec![applied]);
    cluster.says("secret", "");
    assert_eq!(whose(&cluster.look())[1], told(Whose::Ours));

    // By the guide's commands, once the key is made.
    let cluster = Cluster::with(vec![by_the_guide()]);
    let look = cluster.look();
    assert_eq!(whose(&look), [Answer::Told(None), told(Whose::Ours)]);
    assert_eq!(look.in_the_way(), []);

    // By another tool, holding the chart's operator and agent-sandbox's release.
    let helm = |part, name| {
        let mut made = object((part, "Namespace", "", name));
        made["metadata"]["managedFields"] = json!([{
            "manager": "helm", "operation": "Update",
            "fieldsV1": {"f:metadata": {"f:labels": {}}},
        }]);
        made
    };
    let mut operator = object(OPERATOR);
    operator["metadata"]["labels"] = json!({
        "app.kubernetes.io/name": "purlis-cluster-operator",
        "app.kubernetes.io/part-of": "purlis",
        "app.kubernetes.io/managed-by": "Helm",
    });
    let controller = object((
        PartId::Upstream,
        "Deployment",
        "agent-sandbox-system",
        "agent-sandbox-controller",
    ));
    let cluster = Cluster::with(vec![
        helm(PartId::Operator, "purlis-system"),
        helm(PartId::Upstream, "agent-sandbox-system"),
        operator,
        controller,
    ]);
    cluster.says("secret", "");
    let look = cluster.look();
    assert_eq!(whose(&look), [told(Whose::Ours), told(Whose::Ours)]);
    assert_eq!(look.in_the_way(), []);
}

#[test]
fn a_namespace_somebody_else_made_is_in_the_way_with_who_holds_it() {
    let made = |name| {
        namespace(
            name,
            json!({NAME_LABEL: name}),
            &[("kubectl-create", "Update", NAME_LABEL)],
        )
    };
    let cluster = Cluster::with(vec![made("agent-sandbox-system"), made("purlis-system")]);
    cluster.says("secret", "");
    let look = cluster.look();
    let held_by = || vec!["kubectl-create".to_owned()];
    let theirs = || told(Whose::NotOurs { held_by: held_by() });
    assert_eq!(whose(&look), [theirs(), theirs()]);
    let in_the_way = |namespace: &str| InTheWay::NotOurs {
        namespace: namespace.into(),
        held_by: held_by(),
    };
    assert_eq!(
        look.in_the_way(),
        [
            in_the_way("agent-sandbox-system"),
            in_the_way("purlis-system")
        ]
    );
}

#[test]
fn a_namespace_that_does_not_tell_whose_it_is_is_unknown_and_not_in_the_way() {
    // The guide stopped before the key; and agent-sandbox's, whose manifest holds no field of it.
    let nobodys = namespace("agent-sandbox-system", json!({}), &[]);
    let cluster = Cluster::with(vec![nobodys, by_the_guide()]);
    cluster.says("secret", "");
    let look = cluster.look();
    assert_eq!(whose(&look), [told(Whose::Unknown), told(Whose::Unknown)]);
    assert_eq!(look.in_the_way(), []);

    // Whether the key is there got no answer, so it may be ours.
    let team = namespace(
        "purlis-system",
        json!({NAME_LABEL: "purlis-system"}),
        &[("kubectl-create", "Update", NAME_LABEL)],
    );
    let cluster = Cluster::with(vec![team]);
    cluster.says("secret", "");
    cluster.fails("secret", "the connection was reset");
    let look = cluster.look();
    assert_eq!(whose(&look)[1], told(Whose::Unknown));
    assert_eq!(look.in_the_way(), []);

    // One that may not be seen is that, and not unknown.
    cluster.may(|_, _, _, _| false);
    let not_allowed = || Answer::NotAllowed;
    assert_eq!(whose(&cluster.look()), [not_allowed(), not_allowed()]);
}

const NO_DRY_RUN: &str = "Error from server (BadRequest): error when patching \"STDIN\": \
     admission webhook \"old.example.com\" does not support dry run";

#[test]
fn a_webhook_that_takes_no_dry_run_is_no_refusal_and_hides_none() {
    let cluster = Cluster::with(installed());
    let denied = "Error from server (Forbidden): admission webhook \"policy.example.com\" denied \
                  the request: no";
    cluster.tries("all", Vec::new());
    cluster.fails("tried-all", &format!("{NO_DRY_RUN}\n{denied}"));
    cluster.tries("upstream", installed());
    // Once for each object, after a warning, and past what is shown of it.
    cluster.fails(
        "tried-definitions",
        &format!("Warning: an old version\n{NO_DRY_RUN}\n{NO_DRY_RUN}\n{NO_DRY_RUN}\n"),
    );
    cluster.fails("tried-operator", denied);
    let look = cluster.look();
    let trial = |kind, name| seen(&look, kind, name).trial.clone();
    assert_eq!(
        trial("ClusterRole", "agent-sandbox-controller"),
        Trial::Same
    );
    let Trial::CantBeTried(said) = trial("ValidatingAdmissionPolicy", "purlis-forge") else {
        panic!("{look:?}")
    };
    assert!(said.contains("old.example.com"), "{said}");
    assert!(matches!(
        trial("ClusterRole", "purlis-runner-owner"),
        Trial::Refused(_)
    ));
    let in_the_way = look.in_the_way();
    assert!(
        matches!(
            in_the_way.as_slice(),
            [InTheWay::Refused {
                part: PartId::Operator,
                ..
            }]
        ),
        "{in_the_way:?}"
    );

    // Beside it alone, nothing is in the way.
    cluster.tries("operator", installed());
    assert_eq!(cluster.look().in_the_way(), []);
}

#[test]
fn only_the_api_servers_own_words_say_a_webhook_takes_no_dry_run() {
    assert!(takes_no_dry_run(NO_DRY_RUN));
    assert!(takes_no_dry_run(
        "Error from server (BadRequest): admission webhook \"a\" does not support dry run"
    ));
    for other in [
        "",
        "Warning: admission webhook \"a\" does not support dry run",
        // A webhook's own refusal, whatever it says.
        "Error from server (BadRequest): admission webhook \"a\" denied the request: admission \
         webhook \"b\" does not support dry run",
        "Error from server (BadRequest): admission webhook \"a\" does not support dry run here",
        "Error from server (Forbidden): admission webhook \"a\" does not support dry run",
        "admission webhook \"a\" does not support dry run",
        // Beside another failure, the part has that one too.
        &format!("{NO_DRY_RUN}\nerror: the connection was reset"),
        &format!("{NO_DRY_RUN}\nError from server (Forbidden): no"),
    ] {
        assert!(!takes_no_dry_run(other), "{other}");
    }
}
