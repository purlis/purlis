// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whose a namespace is that an install uses**: the install's, or somebody else's of the same
//! name. A cluster set up by hand from docs/cluster-operator.md is no stranger's, and there the
//! person makes `purlis-system` themselves, so what it holds is asked before who made it.

use serde_json::Value;

use super::{Answer, OPERATOR_DEPLOYMENT, SYSTEM_NAMESPACE, compare, name_of};

/// A namespace an install uses, and whose it is where it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    pub name: String,
    pub whose: Answer<Option<Whose>>,
}

/// **Whose a namespace is**, as far as reading tells. It guards against a name taken by chance:
/// whoever means to look like an install can.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    /// The install applied it, or it holds what an install puts there.
    Ours,
    /// Neither, and these hold its fields.
    NotOurs { held_by: Vec<String> },
    /// It can't be told: what it holds couldn't be read, nobody is said to hold it, or it is as
    /// the guide's first commands leave it.
    Unknown,
}

/// The label an install gives `purlis-system`, by its manifest and by the guide's own command.
const ENFORCE: &str = "pod-security.kubernetes.io/enforce";

/// Who the cluster says the guide's `kubectl create namespace` and `kubectl label` are.
const THE_GUIDE: [&str; 2] = ["kubectl-create", "kubectl-label"];

/// Whose `namespace` is, where `holds` is whether what an install puts in it is there.
pub(super) fn whose(namespace: &Value, holds: &Answer<bool>) -> Whose {
    if *holds == Answer::Told(true) || applied_by_the_install(namespace) {
        return Whose::Ours;
    }
    if *holds != Answer::Told(false) {
        return Whose::Unknown;
    }
    let held_by = compare::other_managers(namespace);
    if held_by.is_empty() || begun_by_the_guide(namespace, &held_by) {
        return Whose::Unknown;
    }
    Whose::NotOurs { held_by }
}

/// Whether the install's apply holds the label its manifest gives `purlis-system`. agent-sandbox's
/// manifest gives its namespace nothing but a name, so nothing on that one tells.
fn applied_by_the_install(namespace: &Value) -> bool {
    name_of(namespace) == Some(SYSTEM_NAMESPACE)
        && compare::install_holds(
            namespace,
            &["f:metadata", "f:labels", &format!("f:{ENFORCE}")],
        )
}

fn begun_by_the_guide(namespace: &Value, held_by: &[String]) -> bool {
    let enforced = namespace
        .pointer("/metadata/labels")
        .and_then(|labels| labels.get(ENFORCE))
        .and_then(Value::as_str);
    name_of(namespace) == Some(SYSTEM_NAMESPACE)
        && enforced == Some("restricted")
        && held_by.iter().all(|one| THE_GUIDE.contains(&one.as_str()))
}

/// Whether `deployment` is purlis's operator, by its manifest or by the chart: both label it so.
pub(super) fn is_the_operator(deployment: &Value) -> bool {
    let label = |name: &str| {
        deployment
            .pointer("/metadata/labels")
            .and_then(|labels| labels.get(name))
            .and_then(Value::as_str)
    };
    label("app.kubernetes.io/name") == Some(OPERATOR_DEPLOYMENT)
        && label("app.kubernetes.io/part-of") == Some("purlis")
}

/// Whether one of two things is there: a no only where both answered it.
pub(super) fn either(one: Answer<bool>, other: Answer<bool>) -> Answer<bool> {
    match (one, other) {
        (Answer::Told(true), _) | (_, Answer::Told(true)) => Answer::Told(true),
        (Answer::Told(false), other) | (other, _) => other,
    }
}
