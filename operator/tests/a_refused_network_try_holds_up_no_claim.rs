// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A person's runner namespace is made ready for their Claims whether or not the cluster lets the
//! operator make `purlis-network-try` there: that policy only tells whether network policies are
//! enforced. `purlis-deny-egress` is another matter: without it, nothing is made ready.

use http::{Method, Request, Response, StatusCode};
use k8s_openapi::api::admissionregistration::v1::{
    ValidatingAdmissionPolicyBinding, ValidatingAdmissionPolicyBindingSpec,
};
use kube::ResourceExt;
use kube::api::ObjectMeta;
use kube::client::Body;
use purlis_cluster_operator::person::{self, Quota};
use purlis_cluster_operator::{RUNNER_NAMESPACES_POLICY, runner_namespace_ready, shipped_policy};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

const REQUESTER: &str = "ada@example.com";
const OPERATOR_NAMESPACE: &str = "purlis-system";
const LONG_AGO: &str = "2026-01-01T00:00:00Z";
const MADE: &str = "2026-06-01T00:00:00Z";

/// An API server that keeps what it is given by its path, and refuses to make `refuses`.
#[derive(Clone)]
struct Server {
    held: Arc<Mutex<BTreeMap<String, Value>>>,
    refuses: &'static str,
}

impl Server {
    /// One where the policy on runner namespaces has long been in force.
    fn refusing(refuses: &'static str) -> Server {
        let made = |mut object: Value| {
            object["metadata"]["creationTimestamp"] = LONG_AGO.into();
            object["metadata"]["generation"] = 1.into();
            object
        };
        let policy =
            shipped_policy(RUNNER_NAMESPACES_POLICY, OPERATOR_NAMESPACE).expect("the policy");
        let binding = ValidatingAdmissionPolicyBinding {
            metadata: ObjectMeta {
                name: Some(RUNNER_NAMESPACES_POLICY.to_owned()),
                ..ObjectMeta::default()
            },
            spec: ValidatingAdmissionPolicyBindingSpec {
                policy_name: RUNNER_NAMESPACES_POLICY.to_owned(),
                validation_actions: vec!["Deny".to_owned()],
                ..ValidatingAdmissionPolicyBindingSpec::default()
            },
        };
        let at = |kind: &str| {
            format!("/apis/admissionregistration.k8s.io/v1/{kind}/{RUNNER_NAMESPACES_POLICY}")
        };
        let held = BTreeMap::from([
            (
                at("validatingadmissionpolicies"),
                made(serde_json::to_value(policy).expect("JSON")),
            ),
            (
                at("validatingadmissionpolicybindings"),
                made(serde_json::to_value(binding).expect("JSON")),
            ),
        ]);
        Server {
            held: Arc::new(Mutex::new(held)),
            refuses,
        }
    }

    fn answer(&self, method: &Method, path: &str, body: &[u8]) -> (u16, Value) {
        let status = |code: u16, reason: &str| {
            (
                code,
                json!({"kind": "Status", "apiVersion": "v1", "status": "Failure", "code": code,
                    "reason": reason, "message": format!("{path}: {reason}")}),
            )
        };
        let mut held = self.held.lock().expect("not poisoned");
        if *method == Method::GET {
            return match held.get(path) {
                Some(object) => (200, object.clone()),
                None => status(404, "NotFound"),
            };
        }
        let mut object: Value = serde_json::from_slice(body).expect("an object");
        let name = object["metadata"]["name"]
            .as_str()
            .expect("a name")
            .to_owned();
        if name == self.refuses {
            return status(403, "Forbidden");
        }
        object["metadata"]["uid"] = "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60".into();
        object["metadata"]["creationTimestamp"] = MADE.into();
        let at = if *method == Method::POST {
            format!("{path}/{name}")
        } else {
            path.to_owned()
        };
        held.insert(at, object.clone());
        (200, object)
    }

    fn client(&self) -> kube::Client {
        let server = self.clone();
        let service = tower::service_fn(move |request: Request<Body>| {
            let server = server.clone();
            async move {
                let (parts, body) = request.into_parts();
                let body = http_body_util::BodyExt::collect(body)
                    .await
                    .expect("a body")
                    .to_bytes();
                let (code, answer) = server.answer(&parts.method, parts.uri.path(), &body);
                Ok::<_, Infallible>(
                    Response::builder()
                        .status(StatusCode::from_u16(code).expect("a status"))
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::to_vec(&answer).expect("JSON")))
                        .expect("a response"),
                )
            }
        });
        kube::Client::new(service, OPERATOR_NAMESPACE)
    }

    /// The network policies it holds in the person's runner namespace.
    fn policies(&self) -> Vec<String> {
        let under = format!(
            "/apis/networking.k8s.io/v1/namespaces/{}/networkpolicies/",
            person::runner_namespace(REQUESTER)
        );
        let held = self.held.lock().expect("not poisoned");
        held.keys()
            .filter_map(|path| path.strip_prefix(&under).map(str::to_owned))
            .collect()
    }
}

#[tokio::test]
async fn a_namespace_is_ready_for_claims_though_the_try_is_refused() {
    let server = Server::refusing("purlis-network-try");
    let (namespace, _quota) =
        runner_namespace_ready(&server.client(), REQUESTER, &Quota::default())
            .await
            .expect("the refusal is not the claim's")
            .expect("it is theirs");
    assert_eq!(namespace.name_any(), person::runner_namespace(REQUESTER));
    assert_eq!(server.policies(), ["purlis-deny-egress"]);
}

#[tokio::test]
async fn both_policies_are_made_where_the_cluster_lets_them() {
    let server = Server::refusing("nothing");
    runner_namespace_ready(&server.client(), REQUESTER, &Quota::default())
        .await
        .expect("made")
        .expect("it is theirs");
    assert_eq!(
        server.policies(),
        ["purlis-deny-egress", "purlis-network-try"]
    );
}

#[tokio::test]
async fn a_namespace_whose_egress_policy_is_refused_is_not_ready() {
    let server = Server::refusing("purlis-deny-egress");
    assert!(
        runner_namespace_ready(&server.client(), REQUESTER, &Quota::default())
            .await
            .is_err()
    );
}
