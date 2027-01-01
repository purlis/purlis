// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The wait for a Deployment that was applied**: it is read every few seconds until its pods
//! run, and the wait **ends early where waiting mends nothing**: a pod the cluster refuses (a full
//! quota, a policy), an image name that is none, and a download that keeps failing. Each is said
//! with the cluster's own reason.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::operator::{MOST_OF_A_REASON, Run, condition};
use crate::runners::Refused;

/// How long a Deployment is waited for, as the install's docs wait.
const UP_TO: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 180 });

/// How often it is read.
const EVERY: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 5_000 });

/// How long a download must go on failing to end the wait: the cluster tries again by itself, and
/// one more try often does it.
const FAILED_DOWNLOAD: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 30_000 });

/// The Deployment that is waited for.
pub(super) struct Awaited<'a> {
    pub namespace: &'a str,
    pub deployment: &'a str,
    /// What its runs are for, in the words an error says them with.
    pub step: &'a str,
}

/// How a Deployment stands at one look.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stands {
    Up,
    /// Not up yet, with what the cluster says of it, where it says anything.
    Coming(Option<String>),
    /// An image isn't downloading.
    NotDownloading(String),
    /// The cluster makes no pod for it.
    NoPod(String),
    /// Nothing it waits for can come.
    Never(String),
}

/// **Waits until `of` runs as it was applied**, or says why it doesn't.
pub(super) fn until_up(run: &Run<'_>, of: &Awaited<'_>) -> Result<(), String> {
    let began = Instant::now();
    let mut failing: Option<Instant> = None;
    let mut no_pod = false;
    let mut unread = false;
    let mut last = None;
    loop {
        match stands(run, of) {
            Ok(Stands::Up) => return Ok(()),
            Ok(Stands::Never(why)) => return Err(why),
            // Said twice, since what an earlier try left may still stand at the first look.
            Ok(Stands::NoPod(why)) if no_pod => return Err(why),
            Ok(Stands::NoPod(why)) => {
                (no_pod, failing, unread) = (true, None, false);
                last = Some(why);
            }
            Ok(Stands::NotDownloading(why)) => {
                if failing.get_or_insert_with(Instant::now).elapsed() >= FAILED_DOWNLOAD {
                    return Err(why);
                }
                (no_pod, unread) = (false, false);
                last = Some(why);
            }
            Ok(Stands::Coming(why)) => {
                (no_pod, failing, unread) = (false, None, false);
                last = why;
            }
            // One read that fails is no answer about the Deployment.
            Err(why) if unread => return Err(why.to_string()),
            Err(_) => unread = true,
        }
        if began.elapsed() >= UP_TO {
            return Err(format!(
                "it wasn't up after {} minutes{}",
                UP_TO.as_secs() / 60,
                last.map_or_else(String::new, |why| format!(". The cluster says: {why}"))
            ));
        }
        std::thread::sleep(EVERY);
    }
}

fn stands(run: &Run<'_>, of: &Awaited<'_>) -> Result<Stands, Refused> {
    let read = |args: &[&str]| -> Result<Value, Refused> {
        let args = [&["--namespace", of.namespace, "get"][..], args].concat();
        serde_json::from_str(&run(of.step, &args, None)?).map_err(|_| {
            Refused::Other(format!(
                "kubectl couldn't {}: it did not answer JSON",
                of.step
            ))
        })
    };
    let named = format!("deployment/{}", of.deployment);
    let deployment = read(&[&named, "--output", "json"])?;
    if rolled_out(&deployment) {
        return Ok(Stands::Up);
    }
    if !seen(&deployment) {
        return Ok(Stands::Coming(None));
    }
    let Some(selector) = selector(&deployment) else {
        return Ok(Stands::Coming(None));
    };
    let pods = read(&["pods", "--selector", &selector, "--output", "json"])?;
    Ok(of_its_pods(&deployment, &pods))
}

/// Whether the cluster has acted on the Deployment as it is now, and not only as it was before.
fn seen(deployment: &Value) -> bool {
    number(deployment, "/status/observedGeneration") >= number(deployment, "/metadata/generation")
}

fn number(of: &Value, at: &str) -> u64 {
    of.pointer(at).and_then(Value::as_u64).unwrap_or(0)
}

/// Whether every pod is the one applied last, and available: what `kubectl rollout status` waits
/// for.
fn rolled_out(deployment: &Value) -> bool {
    let wanted = deployment
        .pointer("/spec/replicas")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    let updated = number(deployment, "/status/updatedReplicas");
    seen(deployment)
        && updated >= wanted
        && number(deployment, "/status/replicas") <= updated
        && number(deployment, "/status/availableReplicas") >= updated
}

/// The words that select the Deployment's pods, by its labels.
fn selector(deployment: &Value) -> Option<String> {
    let labels = deployment
        .pointer("/spec/selector/matchLabels")?
        .as_object()?;
    let words: Option<Vec<String>> = labels
        .iter()
        .map(|(name, value)| value.as_str().map(|value| format!("{name}={value}")))
        .collect();
    words
        .filter(|words| !words.is_empty())
        .map(|words| words.join(","))
}

/// How a Deployment that isn't up stands, by its own word and by the pods of `listed` that are of
/// the images it names now: one of an earlier image says nothing of this one.
fn of_its_pods(deployment: &Value, listed: &Value) -> Stands {
    let images = |of: &Value, at: &str| -> Vec<(String, String)> {
        let text = |one: &Value, field: &str| {
            one.get(field)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        items(of, at)
            .map(|one| (text(one, "name"), text(one, "image")))
            .collect()
    };
    let named = images(deployment, "/spec/template/spec/containers");
    let pods: Vec<&Value> = items(listed, "/items")
        .filter(|pod| {
            let phase = pod.pointer("/status/phase").and_then(Value::as_str);
            let has = images(pod, "/spec/containers");
            pod.pointer("/metadata/deletionTimestamp").is_none()
                && !matches!(phase, Some("Failed" | "Succeeded"))
                && named.iter().all(|one| has.contains(one))
        })
        .collect();
    let waiting = |reasons: &[&str]| {
        pods.iter()
            .flat_map(|pod| {
                items(pod, "/status/initContainerStatuses")
                    .chain(items(pod, "/status/containerStatuses"))
            })
            .filter_map(|container| container.pointer("/state/waiting"))
            .find_map(|waiting| {
                let text = |field: &str| waiting.get(field).and_then(Value::as_str);
                let reason = text("reason").filter(|reason| reasons.contains(reason))?;
                Some(text("message").map_or_else(
                    || reason.to_owned(),
                    |said| {
                        format!(
                            "{reason}: {}",
                            crate::shown::readable(said, MOST_OF_A_REASON)
                        )
                    },
                ))
            })
    };
    if let Some(why) = waiting(&["InvalidImageName"]) {
        return Stands::Never(why);
    }
    if let Some(why) = waiting(&["ErrImagePull", "ImagePullBackOff", "RegistryUnavailable"]) {
        return Stands::NotDownloading(why);
    }
    if pods.is_empty()
        && let Some(why) = condition(deployment, "ReplicaFailure", "True")
    {
        return Stands::NoPod(why);
    }
    Stands::Coming(
        pods.iter()
            .find_map(|pod| condition(pod, "PodScheduled", "False"))
            .map(|why| format!("no node takes its pod: {why}")),
    )
}

fn items<'a>(of: &'a Value, at: &str) -> impl Iterator<Item = &'a Value> {
    of.pointer(at)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(test)]
pub(in crate::poolsetup) mod tests;
