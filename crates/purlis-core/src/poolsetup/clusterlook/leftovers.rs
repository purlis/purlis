// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis left behind on a cluster, or here**: a pool or a claim this machine keeps that
//! the cluster doesn't have, and one the cluster has that this machine doesn't keep.

use serde_json::{Value, json};

use super::{Answer, Asking, Printed, Rights, listed_in, name_of};
use crate::clusterpool::{DESKTOP_ANNOTATION, desktop_label};
use crate::poolsetup::cluster::DEFINITIONS;
use crate::runners::{self, ClusterKept};

/// The API group of purlis's own kinds.
pub(super) const GROUP: &str = "runners.purlis.dev";

/// A Claim, by where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimAt {
    pub namespace: String,
    pub name: String,
}

/// A pool this machine keeps of the cluster looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// What it is called here.
    pub name: String,
    /// The cluster's Pool it is of, and whether the cluster has it.
    pub pool: String,
    pub pool_there: Answer<bool>,
    /// The claims kept here of it, its own and its chats', and whether the cluster has each. One
    /// of the same name made since is another claim.
    pub claims: Vec<(ClaimAt, Answer<bool>)>,
}

/// **What is recorded on one side alone.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftovers {
    pub recorded: Vec<Recorded>,
    /// The cluster's Pools no pool here is of: a team's, or one an earlier setup made.
    pub pools_not_recorded: Answer<Vec<String>>,
    /// The Claims with this desktop's own mark that aren't kept here, but for those going away.
    /// One being made now is among them.
    pub claims_not_recorded: Answer<Vec<ClaimAt>>,
    /// How many Claims there are besides: other people's, or another desktop's of this person. They
    /// are no leftovers, and nothing else is said of them.
    pub claims_of_others: Answer<usize>,
}

/// What this machine keeps of one cluster.
pub(super) struct Kept {
    pools: Vec<(runners::ClusterPool, Vec<ClusterKept>)>,
}

impl Kept {
    /// What is kept in `config`, of any cluster.
    pub(super) fn read(config: &std::path::Path) -> Result<Kept, String> {
        let why = |why: runners::Refused| why.to_string();
        let mut claims = runners::cluster_runners(config).map_err(why)?;
        claims.extend(runners::fresh_runners(config).map_err(why)?);
        let pools = runners::cluster_pools(config).map_err(why)?;
        Ok(Kept {
            pools: pools
                .into_iter()
                .map(|pool| {
                    let of = claims.iter().filter(|kept| kept.name == pool.name());
                    let of = of.cloned().collect();
                    (pool, of)
                })
                .collect(),
        })
    }

    /// Each kept thing the cluster is asked about by name: its resource, namespace and name.
    pub(super) fn named(&self) -> Vec<(&'static str, Option<&str>, &str)> {
        let pools = self
            .pools
            .iter()
            .map(|(pool, _)| ("pools", None, pool.pool()));
        let claims = self
            .pools
            .iter()
            .flat_map(|(_, claims)| claims)
            .map(|kept| {
                let claimed = &kept.claimed;
                (
                    "claims",
                    Some(claimed.namespace.as_str()),
                    claimed.name.as_str(),
                )
            });
        pools.chain(claims).collect()
    }

    fn on(self, cluster: &str) -> Kept {
        Kept {
            pools: self
                .pools
                .into_iter()
                .filter(|(pool, _)| pool.pin().is_ok_and(|pin| pin.cluster == cluster))
                .collect(),
        }
    }
}

/// One of purlis's two kinds on the cluster, as far as it was answered.
struct Kind {
    /// Every one of them, where they may be listed.
    all: Answer<Vec<Value>>,
    /// Those kept here, asked by name where they may not.
    named: Vec<Value>,
    /// What the run that asked by name said, where it failed.
    failed: Option<String>,
}

impl Kind {
    /// Whether the cluster has the one `is` says it is, which may be read or not as `may` says.
    fn has(&self, may: Answer<bool>, is: impl Fn(&Value) -> bool) -> Answer<bool> {
        match (&self.all, may) {
            (Answer::Told(all), _) => Answer::Told(all.iter().any(is)),
            (Answer::NoAnswer(why), _) => Answer::NoAnswer(why.clone()),
            (Answer::NotAllowed, Answer::Told(false) | Answer::NotAllowed) => Answer::NotAllowed,
            (Answer::NotAllowed, _) => match &self.failed {
                _ if self.named.iter().any(is) => Answer::Told(true),
                Some(why) => Answer::NoAnswer(why.clone()),
                None => Answer::Told(false),
            },
        }
    }
}

/// **Compares what is kept here of `cluster` with what it holds.** `defined` is whether it has
/// each of purlis's definitions, Pool then Claim: one without holds none of them.
pub(super) fn read(
    asking: &Asking<'_>,
    rights: &Rights,
    desktop: Option<&str>,
    kept: Kept,
    cluster: &str,
    defined: [Option<bool>; 2],
) -> Leftovers {
    let kept = kept.on(cluster);
    let may_list = |at: usize| rights.may("list", GROUP, ["pools", "claims"][at], None, None);
    let listable: Vec<usize> = (0..2)
        .filter(|at| defined[*at] != Some(false) && may_list(*at) != Answer::Told(false))
        .collect();
    let list = (!listable.is_empty()).then(|| {
        let kinds: Vec<&str> = listable.iter().map(|at| DEFINITIONS[*at]).collect();
        let kinds = kinds.join(",");
        asking.json(
            &["get", &kinds, "--all-namespaces", "--output", "json"],
            None,
        )
    });
    let by_name: Vec<Value> = kept
        .named()
        .into_iter()
        .filter(|(resource, namespace, name)| {
            let at = usize::from(*resource == "claims");
            defined[at] != Some(false)
                && !listable.contains(&at)
                && rights.may("get", GROUP, resource, *namespace, Some(name)) != Answer::Told(false)
        })
        .map(|(resource, namespace, name)| {
            let kind = if resource == "pools" { "Pool" } else { "Claim" };
            let mut metadata = json!({"name": name});
            if let Some(namespace) = namespace {
                metadata["namespace"] = namespace.into();
            }
            json!({"apiVersion": "runners.purlis.dev/v1alpha1", "kind": kind, "metadata": metadata})
        })
        .collect();
    let named = if by_name.is_empty() {
        Printed::default()
    } else {
        asking.json(
            &["get", "-f", "-", "--ignore-not-found", "--output", "json"],
            Some(&listed_in(by_name)),
        )
    };
    let kind = |at: usize| {
        let of = |printed: &Printed| -> Vec<Value> {
            let kind = ["Pool", "Claim"][at];
            let is = |one: &&Value| one.get("kind").and_then(Value::as_str) == Some(kind);
            printed.objects.iter().filter(is).cloned().collect()
        };
        let all = match &list {
            _ if defined[at] == Some(false) => Answer::Told(Vec::new()),
            Some(printed) if listable.contains(&at) => match &printed.failed {
                Some(why) => Answer::NoAnswer(why.clone()),
                None => Answer::Told(of(printed)),
            },
            _ => Answer::NotAllowed,
        };
        Kind {
            all,
            named: of(&named),
            failed: named.failed.clone(),
        }
    };
    let (pools, claims) = (kind(0), kind(1));
    let uid_of = |one: &Value| {
        let uid = one.pointer("/metadata/uid").and_then(Value::as_str);
        uid.map(str::to_owned)
    };
    let recorded = kept
        .pools
        .iter()
        .map(|(pool, of)| Recorded {
            name: pool.name().to_owned(),
            pool: pool.pool().to_owned(),
            pool_there: pools.has(
                rights.may("get", GROUP, "pools", None, Some(pool.pool())),
                |one| name_of(one) == Some(pool.pool()),
            ),
            claims: of
                .iter()
                .map(|kept| {
                    let claimed = &kept.claimed;
                    let (namespace, name) = (&claimed.namespace, &claimed.name);
                    let may = rights.may("get", GROUP, "claims", Some(namespace), Some(name));
                    let there = claims.has(may, |one| uid_of(one).as_ref() == Some(&claimed.uid));
                    let at = ClaimAt {
                        namespace: namespace.clone(),
                        name: name.clone(),
                    };
                    (at, there)
                })
                .collect(),
        })
        .collect();
    let label = desktop.map(desktop_label);
    let ours = |one: &Value| {
        let marked = one
            .pointer("/metadata/annotations")
            .and_then(|marks| marks.get(DESKTOP_ANNOTATION))
            .and_then(Value::as_str);
        label.is_some() && marked == label.as_deref()
    };
    let kept_uids: Vec<&String> = kept
        .pools
        .iter()
        .flat_map(|(_, claims)| claims)
        .map(|kept| &kept.claimed.uid)
        .collect();
    // The claims that stay and that nothing here is kept of.
    let unkept = claims.all.map(|all| {
        all.into_iter()
            .filter(|one| {
                one.pointer("/metadata/deletionTimestamp").is_none()
                    && uid_of(one).is_some_and(|uid| !kept_uids.contains(&&uid))
            })
            .collect::<Vec<_>>()
    });
    Leftovers {
        recorded,
        claims_of_others: unkept
            .clone()
            .map(|all| all.iter().filter(|one| !ours(one)).count()),
        pools_not_recorded: pools.all.map(|all| {
            all.iter()
                .filter_map(name_of)
                .filter(|name| crate::clusterpool::is_subdomain(name))
                .filter(|name| kept.pools.iter().all(|(pool, _)| pool.pool() != *name))
                .map(str::to_owned)
                .collect()
        }),
        claims_not_recorded: unkept.map(|all| {
            all.iter()
                .filter(|one| ours(one))
                .filter_map(|one| {
                    let namespace = one.pointer("/metadata/namespace")?.as_str()?;
                    Some(ClaimAt {
                        namespace: crate::shown::short(namespace),
                        name: crate::shown::short(name_of(one)?),
                    })
                })
                .collect()
        }),
    }
}
