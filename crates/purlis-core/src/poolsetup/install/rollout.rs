// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The wait for a Deployment that was applied**: it is read every few seconds until its pods
//! run, and the wait **ends early where waiting mends nothing**: a pod the cluster refuses (a full
//! quota, a policy), an image name that is none, and a download that failed again when the cluster
//! tried it again. Each is said with the cluster's own reason.
//!
//! **A download under way is never taken for a failed one.** While a cluster tries again, its pod
//! goes on showing that the try before failed (`ImagePullBackOff`), for as long as the download
//! takes. So how long that is shown says nothing: only a new failure after it does.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::operator::{MOST_OF_A_REASON, Run, condition};
use crate::runners::Refused;

/// How long a Deployment is waited for, as the install's docs wait.
const UP_TO: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 180 });

/// How often it is read.
const EVERY: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 5_000 });

/// What a container waits for from a failed download until the next try has ended, that try's own
/// download included.
const BETWEEN_TRIES: &str = "ImagePullBackOff";

/// The Deployment that is waited for.
pub(super) struct Awaited<'a> {
    pub namespace: &'a str,
    pub deployment: &'a str,
    /// What its runs are for, in the words an error says them with.
    pub step: &'a str,
    /// Whether the cluster refused its pod before the apply ([`refuses_its_pod`]). It tries again
    /// only after a delay that grows to minutes, and an apply that changes nothing doesn't hurry
    /// it, so what it says may be over, and ends no wait early.
    pub refused_before: bool,
}

/// Whether the cluster says it refuses the pod of `deployment`.
pub(super) fn refuses_its_pod(deployment: &Value) -> bool {
    condition(deployment, "ReplicaFailure", "True").is_some()
}

/// Why a wait ended without its Deployment up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NotUp {
    /// It isn't running, and why.
    Down(String),
    /// Whether it runs couldn't be read to the end of the wait, and why: nothing is said of it.
    Unread(String),
}

/// How a Deployment stands at one look.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stands {
    Up,
    /// Not up yet, with what the cluster says of it, where it says anything.
    Coming(Option<String>),
    /// The last try to download the image of `container` failed. `between_tries` once the cluster
    /// has gone on from that, so the next try may be under way.
    NotDownloading {
        container: String,
        between_tries: bool,
        why: String,
    },
    /// The cluster makes no pod for it.
    NoPod(String),
    /// Nothing it waits for can come.
    Never(String),
}

/// **Waits until `of` runs as it was applied**, or says why it doesn't.
pub(super) fn until_up(run: &Run<'_>, of: &Awaited<'_>) -> Result<(), NotUp> {
    let began = Instant::now();
    // The container last seen between two tries: its next failure is a second one.
    let mut failed_once: Option<String> = None;
    let mut no_pod = false;
    let mut last = None;
    loop {
        // Why this look read nothing, where it did.
        let unread: Option<String>;
        match stands(run, of) {
            Ok(Stands::Up) => return Ok(()),
            Ok(Stands::Never(why)) => return Err(NotUp::Down(why)),
            // Said twice, since what an earlier try left may still stand at the first look.
            Ok(Stands::NoPod(why)) if no_pod && !of.refused_before => {
                return Err(NotUp::Down(why));
            }
            Ok(Stands::NoPod(why)) => {
                (no_pod, unread) = (true, None);
                last = Some(why);
            }
            Ok(Stands::NotDownloading {
                container,
                between_tries,
                why,
            }) => {
                if between_tries {
                    failed_once = Some(container);
                } else if failed_once.as_ref() == Some(&container) {
                    return Err(NotUp::Down(why));
                }
                (no_pod, unread) = (false, None);
                last = Some(why);
            }
            Ok(Stands::Coming(why)) => {
                (no_pod, unread) = (false, None);
                last = why;
            }
            // A read that fails is no answer about the Deployment.
            Err(why) => unread = Some(why.to_string()),
        }
        if began.elapsed() >= UP_TO {
            if let Some(why) = unread {
                return Err(NotUp::Unread(why));
            }
            let said = last.map_or_else(String::new, |why| format!(". The cluster says: {why}"));
            let later = if no_pod && of.refused_before {
                ". It said so before this too. If you have mended it since, the cluster may take \
                 some minutes to try again"
            } else {
                ""
            };
            return Err(NotUp::Down(format!(
                "it wasn't up after {} minutes{}{later}",
                UP_TO.as_secs() / 60,
                said.trim_end_matches('.')
            )));
        }
        std::thread::sleep(EVERY);
    }
}

/// Whether `of` runs as it was applied, at one look.
pub(super) fn is_up(run: &Run<'_>, of: &Awaited<'_>) -> bool {
    matches!(stands(run, of), Ok(Stands::Up))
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
                    .map(|container| (*pod, container))
            })
            .find_map(|(pod, container)| {
                let text = |of: &Value, at: &str| {
                    of.pointer(at).and_then(Value::as_str).map(str::to_owned)
                };
                let reason = text(container, "/state/waiting/reason")
                    .filter(|reason| reasons.contains(&reason.as_str()))?;
                let why = text(container, "/state/waiting/message").map_or_else(
                    || reason.clone(),
                    |said| {
                        format!(
                            "{reason}: {}",
                            crate::shown::readable(&said, MOST_OF_A_REASON)
                        )
                    },
                );
                let named = [text(pod, "/metadata/name"), text(container, "/name")]
                    .map(Option::unwrap_or_default)
                    .join("/");
                Some((named, reason, why))
            })
    };
    if let Some((_, _, why)) = waiting(&["InvalidImageName"]) {
        return Stands::Never(why);
    }
    if let Some((container, reason, why)) =
        waiting(&["ErrImagePull", "RegistryUnavailable", BETWEEN_TRIES])
    {
        return Stands::NotDownloading {
            container,
            between_tries: reason == BETWEEN_TRIES,
            why,
        };
    }
    if pods.is_empty()
        && let Some(why) = condition(deployment, "ReplicaFailure", "True")
    {
        // A webhook that doesn't answer has refused nothing, and is often only starting: the words
        // are the API server's own, and decide only that the wait goes on.
        return if why.contains("failed calling webhook") {
            Stands::Coming(Some(why))
        } else {
            Stands::NoPod(why)
        };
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
