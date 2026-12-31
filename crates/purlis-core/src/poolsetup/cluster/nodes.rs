// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a cluster's nodes run a kernel a runner's chats start on**, asked through the
//! person's own `kubectl` and said before a pool is made. A runner's container runs on its node's
//! kernel, and purlis's sandbox refuses every chat on one without Landlock version 6.

use purlis_cluster_doctor::{Kernels, Node, Unanswered};

use super::Asked;
use crate::clusterpool::Kubectl;
use crate::poolsetup::Reading;

/// What kubectl prints of each node, a line each: its name, system and kernel. Not the whole of a
/// node, which lists every image it holds.
const EACH: &str = "jsonpath={range .items[*]}{.metadata.name}{\"\\t\"}\
     {.status.nodeInfo.operatingSystem}{\"\\t\"}{.status.nodeInfo.kernelVersion}{\"\\n\"}{end}";

/// The cluster's nodes, as [`purlis_cluster_doctor::Cluster::nodes`] asks.
pub(super) fn listed(asked: &Asked<'_>) -> Result<Vec<Node>, Unanswered> {
    let answer = asked
        .kubectl
        .asked(&["get", "nodes", "--output", EACH], None)
        .map_err(|why| Unanswered::Failed(crate::shown::short(&why.to_string())))?;
    if !answer.ok {
        return Err(asked.failed("list", "nodes", None, answer.said));
    }
    let shown = |said: &str| crate::shown::one_line(said, 100);
    Ok(answer
        .printed
        .lines()
        .filter_map(|line| {
            let mut fields = line.split("\t");
            let name = fields.next().filter(|name| !name.is_empty())?;
            Some(Node {
                name: shown(name),
                system: shown(fields.next().unwrap_or_default()),
                kernel: shown(fields.next().unwrap_or_default()),
            })
        })
        .collect())
}

/// [`Kernels`] of the cluster `context` names.
pub(super) fn kernels(kubectl: &Kubectl, context: &str) -> Kernels {
    Kernels::of(listed(&Asked {
        kubectl,
        context,
        server: None,
    }))
}

/// Says in the Pool step's `reading` what `kernels` found, first where no node can run a runner.
/// The step's own button stays: a vendor's kernel may carry what a later version has.
pub(super) fn say(reading: &mut Reading, kernels: Option<&Kernels>) {
    let Some(kernels) = kernels else { return };
    let Some(said) = kernels.said().map(|said| format!("{said}.")) else {
        return;
    };
    if matches!(kernels, Kernels::AllOlder(_)) {
        reading.attention = true;
        reading.findings.insert(0, said);
    } else {
        reading.findings.push(said);
    }
}

#[cfg(test)]
mod tests;
