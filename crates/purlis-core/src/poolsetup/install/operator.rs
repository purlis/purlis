// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The cluster operator a cluster has, and the one this purlis installs**: which image that is,
//! whether the one there may be updated, and the wait until it really runs.
//!
//! The Deployment is annotated with the version that applied it ([`VERSION_ANNOTATION`]). Whoever
//! may change the Deployment may change that too, so it chooses words and offers, and nothing of
//! trust.

use serde_json::Value;

use super::{OPERATOR_REPOSITORY, ROLLOUT, SET_IMAGE_MANAGER, is_by_digest};
use crate::poolsetup::cluster::{OPERATOR_DEPLOYMENT, SYSTEM_NAMESPACE};
use crate::runners::Refused;

/// The version of purlis that applied the operator, on its Deployment.
pub const VERSION_ANNOTATION: &str = "runners.purlis.dev/purlis-version";

/// How long the operator must go on running, once it is up, to count as ready: one that can't
/// start (no signing key, no API server) ends within a second or two.
const STEADY: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 0 } else { 10 });

/// The most of a cluster's own reason that is shown.
const MOST_OF_A_REASON: usize = 600;

/// One run of kubectl: what it is for, its words, and what it is handed.
pub(super) type Run<'a> = dyn Fn(&str, &[&str], Option<&str>) -> Result<String, Refused> + 'a;

/// **The image the operator is installed from**: the release's, from the mirror the person named
/// where that holds the same digest; else, in a build that names none, the one they named. So a
/// digest typed for an earlier build never goes with this one's files.
#[must_use]
pub fn image_for(chosen: Option<&str>) -> Option<&str> {
    picked(
        named_by_the_release(option_env!("PURLIS_OPERATOR_IMAGE")),
        chosen,
    )
}

/// `said`, where it is purlis's own operator by its digest. Anything else counts as none.
fn named_by_the_release(said: Option<&str>) -> Option<&str> {
    said.filter(|image| is_by_digest(image) && repository(image) == OPERATOR_REPOSITORY)
}

fn picked<'a>(release: Option<&'a str>, chosen: Option<&'a str>) -> Option<&'a str> {
    match release {
        Some(release) => chosen
            .filter(|chosen| same_image(chosen, release))
            .or(Some(release)),
        None => chosen,
    }
}

fn repository(image: &str) -> &str {
    image.split_once('@').map_or(image, |(name, _)| name)
}

/// Whether two images are the same by digest, wherever each is pulled from.
pub(super) fn same_image(one: &str, other: &str) -> bool {
    is_by_digest(one)
        && is_by_digest(other)
        && one.split_once('@').map(|(_, digest)| digest)
            == other.split_once('@').map(|(_, digest)| digest)
}

/// **The operator a cluster has**, running or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub image: String,
    /// The version of purlis that applied it, where its Deployment says.
    pub version: Option<String>,
    /// Whether it is the Deployment purlis's manifest makes, and only the install's own commands
    /// set its image.
    pub by_the_install: bool,
    /// Whether its image was set by `kubectl set image`.
    pub set_by_hand: bool,
}

impl Found {
    /// The operator of `deployment`, read with its managed fields, where it has a container.
    #[must_use]
    pub fn of(deployment: &Value) -> Option<Found> {
        let text = |at: &str| deployment.pointer(at).and_then(Value::as_str);
        let containers = deployment
            .pointer("/spec/template/spec/containers")?
            .as_array()?;
        let named = containers
            .iter()
            .find(|one| one.get("name").and_then(Value::as_str) == Some("operator"));
        let image = named.or(containers.first())?.get("image")?.as_str()?;
        let field =
            "/fieldsV1/f:spec/f:template/f:spec/f:containers/k:{\"name\":\"operator\"}/f:image";
        let owners: Vec<(&str, &str)> = deployment
            .pointer("/metadata/managedFields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|entry| entry.pointer(field).is_some())
            .map(|entry| {
                let said = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default();
                (said("manager"), said("operation"))
            })
            .collect();
        let set = (SET_IMAGE_MANAGER, "Update");
        let manifest = named.is_some()
            && text("/metadata/labels/app.kubernetes.io~1name") == Some(OPERATOR_DEPLOYMENT)
            && text("/metadata/labels/app.kubernetes.io~1part-of") == Some("purlis")
            && text("/spec/template/spec/serviceAccountName") == Some(OPERATOR_DEPLOYMENT)
            && text("/metadata/annotations/meta.helm.sh~1release-name").is_none();
        Some(Found {
            image: image.to_owned(),
            version: text("/metadata/annotations/runners.purlis.dev~1purlis-version")
                .map(str::to_owned),
            by_the_install: manifest
                && !owners.is_empty()
                && owners
                    .iter()
                    .all(|one| *one == set || *one == ("kubectl", "Apply")),
            set_by_hand: owners.contains(&set),
        })
    }

    /// Whether a newer purlis than this one applied it.
    #[must_use]
    pub fn newer(&self) -> bool {
        self.version
            .as_deref()
            .is_some_and(|theirs| crate::runnerimage::behind(ours(), theirs))
    }

    /// Its age, in words: from the version it says, or that it can't be told.
    #[must_use]
    pub fn age(&self) -> String {
        match &self.version {
            Some(version) if semver::Version::parse(version).is_ok() => {
                format!("purlis {} installed it", crate::shown::short(version))
            }
            _ => "it doesn't say which purlis installed it, so its age can't be told".to_owned(),
        }
    }

    /// **Why this purlis leaves it as it is, though `image` is another**: a newer purlis installed
    /// it, or it isn't purlis's own install. An image of a repository that is neither purlis's nor
    /// `image`'s is somebody's own choice, unless purlis's install applied it.
    #[must_use]
    pub fn left_alone(&self, image: Option<&str>) -> Option<String> {
        if self.newer() {
            return Some(format!(
                "It's newer than this purlis, {}: {}. Update purlis to change it",
                ours(),
                self.age()
            ));
        }
        let from = repository(&self.image);
        let known = from == OPERATOR_REPOSITORY
            || image.is_some_and(|image| repository(image) == from)
            || (self.version.is_some() && !self.set_by_hand);
        (!self.by_the_install || !known).then(|| {
            "It wasn't put there by purlis's own install, so whoever installed it updates it"
                .to_owned()
        })
    }
}

/// This build's version, as its operator is annotated.
pub(super) fn ours() -> &'static str {
    crate::adopt::release_version()
}

/// `manifest` with this version on its Deployment: `None` where it doesn't hold one place for it.
pub(super) fn with_version(manifest: &str) -> Option<String> {
    let deployment = "\nkind: Deployment\nmetadata:\n";
    (manifest.matches(deployment).count() == 1).then(|| {
        manifest.replace(
            deployment,
            &format!(
                "{deployment}  annotations:\n    {VERSION_ANNOTATION}: \"{}\"\n",
                ours()
            ),
        )
    })
}

/// The operator's Deployment with who holds each field, where there is one.
pub(super) fn there(run: &Run<'_>) -> Result<Option<Value>, Refused> {
    let there = run(
        "read the operator that is there",
        &[
            "--namespace",
            SYSTEM_NAMESPACE,
            "get",
            &format!("deployment/{OPERATOR_DEPLOYMENT}"),
            "--ignore-not-found",
            "--show-managed-fields",
            "--output",
            "json",
        ],
        None,
    )?;
    if there.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(&there)
        .map(Some)
        .map_err(|_| Refused::Other("kubectl get deployment did not answer JSON".to_owned()))
}

/// Refused where the operator `there` is left alone ([`Found::left_alone`]).
pub(super) fn may_change(there: Option<&Value>, image: Option<&str>) -> Result<(), Refused> {
    let Some(there) = there else { return Ok(()) };
    let why = match Found::of(there) {
        Some(found) => found.left_alone(image),
        None => Some("The operator that is there has no container purlis can read".to_owned()),
    };
    why.map_or(Ok(()), |why| {
        Err(Refused::Other(format!("nothing was applied. {why}.")))
    })
}

/// How the operator's pod stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stands {
    /// Ready: this pod, and how often it was started again.
    Ready(String, u64),
    /// Not, and the cluster's reason. `ended` is the pod, where the operator in it ended.
    Not { why: String, ended: Option<String> },
}

/// **Waits for the rollout, then for [`STEADY`] more** with the same pod up and not started again:
/// the operator has no readiness probe, so its pod is ready the moment its program starts. One
/// that isn't is refused with the cluster's reason, and its own last words where it ended.
pub(super) fn until_it_runs(run: &Run<'_>) -> Result<(), Refused> {
    let rolled = run(
        "see the operator start",
        &[
            "--namespace",
            SYSTEM_NAMESPACE,
            "rollout",
            "status",
            &format!("deployment/{OPERATOR_DEPLOYMENT}"),
            ROLLOUT,
        ],
        None,
    );
    let first = match (stands(run), &rolled) {
        (Ok(first), _) => first,
        // The rollout's own refusal says more than a second one.
        (Err(_), Err(_)) => return rolled.map(|_| ()),
        (Err(why), Ok(_)) => return Err(why),
    };
    let mut last = first.clone();
    if rolled.is_ok() && matches!(first, Stands::Ready(..)) {
        std::thread::sleep(STEADY);
        last = stands(run)?;
        if last == first {
            return Ok(());
        }
    }
    let (why, ended) = match (last, rolled) {
        (Stands::Not { why, ended }, _) => (why, ended),
        (Stands::Ready(pod, _), Ok(_)) => {
            ("it stopped and was started again".to_owned(), Some(pod))
        }
        (Stands::Ready(..), Err(why)) => (why.to_string(), None),
    };
    let said = ended
        .and_then(|pod| last_words(run, &pod))
        .map_or_else(String::new, |said| format!(" It said: {said}"));
    Err(Refused::Other(format!(
        "the operator is installed, and it isn't ready: {}.{said} You can try again: what is \
         there stays.",
        why.trim_end_matches('.')
    )))
}

/// How the operator's pod stands, or why its Deployment has none.
fn stands(run: &Run<'_>) -> Result<Stands, Refused> {
    let listed = run(
        "look at the operator's pod",
        &[
            "--namespace",
            SYSTEM_NAMESPACE,
            "get",
            "pods",
            "--selector",
            &format!("app.kubernetes.io/name={OPERATOR_DEPLOYMENT}"),
            "--output",
            "json",
        ],
        None,
    )?;
    let listed: Value = serde_json::from_str(&listed)
        .map_err(|_| Refused::Other("kubectl get pods did not answer JSON".to_owned()))?;
    if let Some(stands) = of_pods(&listed) {
        return Ok(stands);
    }
    let why = there(run)?
        .as_ref()
        .and_then(|there| condition(there, "ReplicaFailure", "True"))
        .unwrap_or_else(|| "the cluster hasn't made its pod yet".to_owned());
    Ok(Stands::Not { why, ended: None })
}

/// The message of `object`'s condition `kind`, where it stands at `status`.
fn condition(object: &Value, kind: &str, status: &str) -> Option<String> {
    let is = |one: &Value, field: &str, value: &str| {
        one.get(field).and_then(Value::as_str) == Some(value)
    };
    object
        .pointer("/status/conditions")?
        .as_array()?
        .iter()
        .find(|one| is(one, "type", kind) && is(one, "status", status))?
        .get("message")?
        .as_str()
        .map(|message| crate::shown::readable(message, MOST_OF_A_REASON))
}

/// How the pod of `listed` that is neither going away nor over stands: `None` where there is none.
fn of_pods(listed: &Value) -> Option<Stands> {
    let not = |why: String| Stands::Not { why, ended: None };
    let pod = listed.get("items")?.as_array()?.iter().find(|pod| {
        let phase = pod.pointer("/status/phase").and_then(Value::as_str);
        pod.pointer("/metadata/deletionTimestamp").is_none()
            && !matches!(phase, Some("Failed" | "Succeeded"))
    })?;
    let name = pod.pointer("/metadata/name")?.as_str()?.to_owned();
    let container = pod
        .pointer("/status/containerStatuses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|one| one.get("name").and_then(Value::as_str) == Some("operator"));
    let Some(container) = container else {
        return Some(not(condition(pod, "PodScheduled", "False").map_or_else(
            || "its pod is starting".to_owned(),
            |why| format!("no node takes its pod: {why}"),
        )));
    };
    let starts = container
        .get("restartCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if container.get("ready") == Some(&Value::Bool(true)) {
        return Some(Stands::Ready(name, starts));
    }
    if starts > 0 || container.pointer("/state/terminated").is_some() {
        return Some(Stands::Not {
            why: "it starts and stops again".to_owned(),
            ended: Some(name),
        });
    }
    let waiting = |field: &str| {
        container
            .pointer(&format!("/state/waiting/{field}"))
            .and_then(Value::as_str)
            .map(|said| crate::shown::readable(said, MOST_OF_A_REASON))
    };
    Some(not(match (waiting("reason"), waiting("message")) {
        (Some(reason), Some(message)) => format!("{reason}: {message}"),
        (Some(reason), None) if reason != "ContainerCreating" => reason,
        _ => "its pod is being made, and its image may still be downloading".to_owned(),
    }))
}

/// The last line the operator in `pod` printed, without its colours, where it can be read.
fn last_words(run: &Run<'_>, pod: &str) -> Option<String> {
    let said = run(
        "read what the operator said",
        &["--namespace", SYSTEM_NAMESPACE, "logs", pod, "--tail=1"],
        None,
    )
    .ok()?;
    // `ESC [ … m` is a colour: what follows each one is the text.
    let mut parts = said.trim().split('\u{1b}');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push_str(part.split_once('m').map_or("", |(_, rest)| rest));
    }
    (!plain.is_empty()).then(|| crate::shown::readable(&plain, MOST_OF_A_REASON))
}

#[cfg(test)]
pub(super) mod tests;
