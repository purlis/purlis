// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a cluster pool's cluster enforces network policies**, as its own runner finds it.
//!
//! The operator's pod answers on two ports used for nothing else (`operator/src/networktry.rs`):
//! the runner's network policies allow [`ALLOWED_PORT`], and none names [`FORBIDDEN_PORT`]. The
//! desktop runs one fixed command in its own vouched runner, `purlis bridge --network-try
//! <address>`, which connects to the allowed one, the forbidden one and the allowed one again
//! ([`try_here`]). The desktop judges what it prints ([`judged`]), keeps the answer with its time
//! and what it is about, and words it for every place that shows it ([`said_of`]).
//!
//! **The answer only informs**: nothing opens, closes or loosens by it.
//!
//! It runs at a link to a runner not tried yet, or once the answer kept no longer counts
//! ([`at_a_link`]), and on Check again ([`again`]). A try that told nothing is made again at the
//! next runner's link, or at this one's after a while ([`TOLD_NOTHING_FOR`]). A link goes on where
//! the person was never asked about the program the pool signs in with
//! ([`crate::poolsetup::signin`]); a try waits for their yes.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::clusterpool::{Kubectl, PoolSeen};
use crate::runners::{self, ClusterPool, Locked};

/// The operator's port a runner's network policies allow. `operator/src/networktry.rs` serves it.
pub const ALLOWED_PORT: u16 = 8444;

/// The operator's port no network policy of a runner names, beside [`ALLOWED_PORT`].
pub const FORBIDDEN_PORT: u16 = 8445;

/// The bridge's word for the try, followed by the operator's address.
pub const WORD: &str = "--network-try";

/// The file under the config home each pool's last answer is kept in.
pub const FILE: &str = "network-checks.json";

/// How long an answer counts.
pub const COUNTS_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// How long a try that told nothing stands before the same runner's next link tries again.
const TOLD_NOTHING_FOR: Duration = Duration::from_secs(10 * 60);

/// How long one connection is waited for.
const CONNECTS_WITHIN: Duration = Duration::from_secs(3);

/// How long a new runner's policies may take to be applied before the next round.
const APPLIED_WITHIN: Duration = Duration::from_secs(5);

/// How many times the three connections are made at most.
const ROUNDS: usize = 3;

/// How long the desktop waits for the runner: every connection of every round at its longest is
/// 37 seconds with the waits between, and the rest is kubectl's.
const ANSWERS_WITHIN: Duration = Duration::from_secs(50);

/// How long reading the Pool may take.
const READ_WITHIN: Duration = Duration::from_secs(10);

/// The most read of what the runner prints.
const MOST_PRINTED: u64 = 1024;

/// One round's connections, in order: whether the allowed port, the forbidden one, and the
/// allowed one again each answered.
pub type Round = [bool; 3];

/// A round in which the allowed port answered both times and the forbidden one didn't.
const HELD: Round = [true, false, true];

/// A round in which both ports answered.
const NOT_HELD: Round = [true, true, true];

/// **What a Pool's status says of the operator pod that answers a try.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answering {
    /// The pod's uid.
    pub pod: String,
    /// Its address, where a try there would tell anything.
    pub address: Option<IpAddr>,
}

impl Answering {
    /// What `status`, a Pool's status, says: `None` from an operator older than the try, or where
    /// it isn't written as one writes it.
    pub(crate) fn from_status(status: &serde_json::Value) -> Option<Answering> {
        let said = status.get("networkTry")?;
        let pod = said.get("pod")?.as_str()?;
        let is_uid = (1..=64).contains(&pod.len())
            && pod.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        is_uid.then(|| Answering {
            pod: pod.to_owned(),
            address: said
                .get("address")
                .and_then(serde_json::Value::as_str)
                .and_then(address_of),
        })
    }
}

/// `text` as an address a try may be made at, spelled as an address alone: one in the private
/// ranges the operator names its own in (`LEFT_OUT_UPSTREAM` in `operator/src/networktry.rs`),
/// `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` and `fc00::/7`.
fn address_of(text: &str) -> Option<IpAddr> {
    text.parse::<IpAddr>()
        .ok()
        .map(|address| address.to_canonical())
        .filter(|address| match address {
            IpAddr::V4(address) => address.is_private(),
            IpAddr::V6(address) => address.is_unique_local(),
        })
}

/// **The try, on the runner**: what `purlis bridge --network-try <address>` prints, one line.
pub fn try_here(address: &str) -> Result<String, String> {
    let address =
        address_of(address).ok_or("the cluster operator's address is not one this runner tries")?;
    let rounds = tried(
        [ALLOWED_PORT, FORBIDDEN_PORT].map(|port| SocketAddr::new(address, port)),
        CONNECTS_WITHIN,
        APPLIED_WITHIN,
    );
    Ok(serde_json::json!({ "rounds": rounds }).to_string())
}

/// The rounds made at `[allowed, forbidden]`, until two in a row agree ([`judged`]) or there were
/// [`ROUNDS`]. After any round but [`HELD`], the policies have `applied` to be in force before the
/// next.
fn tried([allowed, forbidden]: [SocketAddr; 2], within: Duration, applied: Duration) -> Vec<Round> {
    let answers = |at: &SocketAddr| TcpStream::connect_timeout(at, within).is_ok();
    let mut rounds = Vec::with_capacity(ROUNDS);
    loop {
        let round = [answers(&allowed), answers(&forbidden), answers(&allowed)];
        rounds.push(round);
        if judged(&rounds).is_some() || rounds.len() == ROUNDS {
            return rounds;
        }
        if round != HELD {
            std::thread::sleep(applied);
        }
    }
}

/// **Whether the rounds find network policies enforced**, by the last two: both [`HELD`], or both
/// [`NOT_HELD`]. Anything else tells nothing: one connection lost on its way looks the same as one
/// a policy stopped, and a policy may be applied a moment late.
fn judged(rounds: &[Round]) -> Option<bool> {
    match *rounds {
        [.., HELD, HELD] => Some(true),
        [.., NOT_HELD, NOT_HELD] => Some(false),
        _ => None,
    }
}

/// Whether `why`, what a runner's command failed with, is a runner's `purlis` from before the try,
/// which doesn't know [`WORD`].
fn knows_no_try(why: &str) -> bool {
    why.contains(&format!("unexpected argument '{WORD}'"))
}

/// The rounds a runner printed, where they are written as [`try_here`] writes them.
fn printed(text: &str) -> Option<Vec<Round>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Printed {
        rounds: Vec<Round>,
    }
    serde_json::from_str::<Printed>(text.trim())
        .ok()
        .map(|printed| printed.rounds)
        .filter(|rounds| (1..=ROUNDS).contains(&rounds.len()))
}

/// What a try came to, as [`FILE`] keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Found {
    Enforced,
    NotEnforced,
    /// The connections told nothing, or the command didn't run.
    Unclear,
    /// The runner's `purlis` doesn't know the command.
    OlderRunner,
    /// The Pool names no operator pod: the operator, or its definitions, are from before the try.
    OlderOperator,
    /// The operator's address is one a try tells nothing at.
    Address,
    /// Nothing ran: the person hasn't said yes to the program the pool signs in with.
    Unasked,
    /// The Pool has since named another cluster or operator pod.
    Replaced,
}

/// One pool's last answer, and what it is about.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    found: Found,
    /// When, in seconds since the epoch.
    at: u64,
    /// The uid of the cluster's `kube-system` namespace.
    cluster: String,
    /// The operator pod's uid; empty from an operator that names none.
    operator: String,
    /// The runner that tried, as [`runners::ClusterKept::reached`] names it.
    runner: String,
}

impl Kept {
    /// Whether it still counts at `now`, for a pool whose cluster is `cluster`.
    fn counts(&self, cluster: Option<&str>, now: u64) -> bool {
        self.found != Found::Replaced
            && cluster == Some(self.cluster.as_str())
            && now
                .checked_sub(self.at)
                .is_some_and(|age| age <= COUNTS_FOR.as_secs())
    }

    /// Whether it told nothing, and `runner` may tell more at `now`: another runner, or the same
    /// one after [`TOLD_NOTHING_FOR`].
    fn told_nothing(&self, runner: &str, now: u64) -> bool {
        matches!(self.found, Found::Unclear | Found::OlderRunner)
            && (self.runner != runner || now.saturating_sub(self.at) >= TOLD_NOTHING_FOR.as_secs())
    }
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    version: u32,
    pools: BTreeMap<String, Kept>,
}

/// Every pool's last answer: none where the file is missing or not as purlis writes it, which
/// reads as no answer (ADR 0089) and is written whole by the next try.
fn kept(config_root: &Path) -> BTreeMap<String, Kept> {
    let path = crate::machine::dir(config_root).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) => {
            if why.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("purlis: {} could not be read: {why}", path.display());
            }
            return BTreeMap::new();
        }
    };
    match serde_json::from_str::<Written>(&text) {
        Ok(written) if written.version == 1 => written.pools,
        _ => {
            tracing::warn!("purlis: {} is not as purlis writes it", path.display());
            BTreeMap::new()
        }
    }
}

/// Writes `pools` as [`FILE`], or takes the file away where it holds none.
fn write(
    config_root: &Path,
    pools: BTreeMap<String, Kept>,
    _locked: &Locked,
) -> Result<(), String> {
    let home = crate::machine::dir(config_root);
    if pools.is_empty() {
        return match std::fs::remove_file(home.join(FILE)) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why.to_string()),
            _ => Ok(()),
        };
    }
    let text = serde_json::to_string_pretty(&Written { version: 1, pools })
        .map_err(|why| why.to_string())?;
    purlis_same_user::PrivateDirectory::open(&home)
        .and_then(|folder| folder.replace_file(FILE, format!("{text}\n").as_bytes()))
        .map_err(|why| why.to_string())
}

/// Keeps `answer` for the pool `name`, while it is still a pool of this machine, and tells the
/// window.
fn keep(config_root: &Path, name: &str, answer: Kept) -> Result<(), String> {
    {
        let locked = runners::lock(config_root);
        let still = runners::cluster_pools(config_root)
            .map_err(|why| why.to_string())?
            .iter()
            .any(|pool| pool.name() == name);
        if !still {
            return Ok(());
        }
        let mut pools = kept(config_root);
        pools.insert(name.to_owned(), answer);
        write(config_root, pools, &locked)?;
    }
    if let Some(tell) = TOLD.get() {
        tell();
    }
    Ok(())
}

/// Forgets the pool `name`'s answer, as the pool is removed.
pub(crate) fn forget_locked(config_root: &Path, name: &str, locked: &Locked) -> Result<(), String> {
    let mut pools = kept(config_root);
    match pools.remove(name) {
        Some(_) => write(config_root, pools, locked),
        None => Ok(()),
    }
}

/// What tells the window an answer moved.
static TOLD: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Tells the window with `tell` each time a pool's answer is kept anew.
pub fn telling(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TOLD.set(tell);
}

/// **Drops the pool `name`'s answer where `seen`, its Pool as read just now, is of another cluster
/// or operator pod** than the answer is about.
pub(crate) fn seen(config_root: &Path, name: &str, seen: &PoolSeen) {
    let Some(answer) = kept(config_root).remove(name) else {
        return;
    };
    let same = seen.cluster.as_deref() == Some(answer.cluster.as_str())
        && operator_of(seen) == answer.operator;
    if same || matches!(answer.found, Found::Replaced | Found::Unasked) {
        return;
    }
    let replaced = Kept {
        found: Found::Replaced,
        ..answer
    };
    if let Err(why) = keep(config_root, name, replaced) {
        tracing::warn!("purlis: pool {name}'s network check is kept, out of date: {why}");
    }
}

/// The operator pod `seen` names; empty from an operator that names none.
fn operator_of(seen: &PoolSeen) -> &str {
    seen.network_try
        .as_ref()
        .map_or("", |answering| answering.pod.as_str())
}

/// **Tries from the pool `name`'s runner at a link**, where its answer doesn't count any more or
/// this runner hasn't tried. For the runner a link's own check just passed; off the link's way.
pub(crate) fn at_a_link(config_root: &Path, kubectl: &Kubectl, name: &str) -> Result<(), String> {
    said_yes(config_root, kubectl, name)?;
    look(config_root, kubectl, name, false)
}

/// **Tries from the pool `name`'s runner now**, on Check again: only where the runner passes a
/// link's own check. One that doesn't, or no runner, leaves the answer as it is.
pub fn again(config_root: &Path, kubectl: &Kubectl, name: &str) -> Result<(), String> {
    let has_a_runner = runners::cluster_runner_for(config_root, name)
        .map_err(|why| why.to_string())?
        .is_some();
    if !has_a_runner {
        return Ok(());
    }
    said_yes(config_root, kubectl, name)?;
    let checked = kubectl.clone().within(READ_WITHIN);
    crate::pools::before_cluster_link(config_root, &checked, name, runners::now())
        .map_err(|why| why.to_string())?;
    look(config_root, kubectl, name, true)
}

/// Refused, with what to do, until the person said yes to the program the pool `name` signs in with.
/// It raises no question: the reason is kept as the pool's answer, unless it has one that counts.
fn said_yes(config_root: &Path, kubectl: &Kubectl, name: &str) -> Result<(), String> {
    let Err(held) = crate::poolsetup::pool_may_sign_in(config_root, kubectl, name) else {
        return Ok(());
    };
    if held.unasked
        && let Ok(Some((pool, runner))) = runners::cluster_runner_for(config_root, name)
        && let Ok(pin) = pool.pin()
        && !kept(config_root)
            .get(pool.name())
            .is_some_and(|last| last.counts(Some(&pin.cluster), runners::now()))
    {
        let unasked = Kept {
            found: Found::Unasked,
            at: runners::now(),
            cluster: pin.cluster,
            operator: String::new(),
            runner: runner.reached(),
        };
        keep(config_root, pool.name(), unasked)?;
    }
    Err(held.why.to_string())
}

/// The runners tried since this process started, each with the operator pod it tried: a pool with
/// several runners tries once from each.
static TRIED: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());

/// One try of a pool at a time.
fn turn(pool: &str) -> Arc<Mutex<()>> {
    static TURNS: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());
    TURNS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(pool.to_owned())
        .or_default()
        .clone()
}

fn look(config_root: &Path, kubectl: &Kubectl, name: &str, pressed: bool) -> Result<(), String> {
    let asked_at = runners::now();
    let Some((pool, runner)) =
        runners::cluster_runner_for(config_root, name).map_err(|why| why.to_string())?
    else {
        return Ok(());
    };
    let turn = turn(pool.name());
    let _mine = turn.lock().unwrap_or_else(|e| e.into_inner());

    let reached = pool.kubectl(kubectl);
    let read = reached
        .clone()
        .within(READ_WITHIN)
        .pool(pool.pool())
        .map_err(|why| why.to_string())?;
    seen(config_root, pool.name(), &read);
    let cluster = pool.pin().map_err(|why| why.to_string())?.cluster;
    if read.cluster.as_deref() != Some(cluster.as_str()) {
        return Ok(());
    }
    let tries = (runner.reached(), operator_of(&read).to_owned());
    let last = kept(config_root).remove(pool.name());
    let now = runners::now();
    let due = match &last {
        // Also one from a clock since set back, which would otherwise look newer than any press.
        Some(last) if !last.counts(Some(&cluster), now) => true,
        Some(last) if last.found == Found::Unasked => true,
        // One made while this press waited its turn is the answer it asked for.
        Some(last) if pressed => last.at < asked_at,
        Some(last) => {
            last.told_nothing(&tries.0, now)
                || (last.runner != tries.0
                    && !TRIED
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains(&tries))
        }
        None => true,
    };
    if !due {
        return Ok(());
    }

    let found = match &read.network_try {
        None => Found::OlderOperator,
        Some(Answering { address: None, .. }) => Found::Address,
        Some(Answering {
            address: Some(address),
            ..
        }) => {
            let namespace = crate::clusterpool::runner_namespace(&runner.claimed.requester);
            let args = reached.network_try_args(&namespace, &runner.pod, *address);
            match reached
                .within(ANSWERS_WITHIN)
                .run(&args, None, MOST_PRINTED)
            {
                Ok(text) => match printed(&text).as_deref().and_then(judged) {
                    Some(true) => Found::Enforced,
                    Some(false) => Found::NotEnforced,
                    None => Found::Unclear,
                },
                Err(why) => {
                    let why = why.to_string();
                    tracing::info!(
                        "purlis: pool {name}'s runner could not try the network: {}",
                        crate::shown::short(&why)
                    );
                    if knows_no_try(&why) {
                        Found::OlderRunner
                    } else {
                        Found::Unclear
                    }
                }
            }
        }
    };
    let answer = Kept {
        found,
        at: runners::now(),
        cluster,
        operator: tries.1.clone(),
        runner: tries.0.clone(),
    };
    TRIED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(tries);
    keep(config_root, pool.name(), answer)
}

/// Whether network policies are enforced, as far as purlis can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Enforced,
    NotEnforced,
    NotChecked,
}

/// **The answer in the words every place shows.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Said {
    pub answer: Answer,
    pub title: String,
    pub more: String,
}

impl Said {
    fn new(answer: Answer, title: &str, more: impl Into<String>) -> Said {
        Said {
            answer,
            title: title.to_owned(),
            more: more.into(),
        }
    }

    /// Before any runner has tried.
    #[must_use]
    pub fn not_yet() -> Said {
        Said::new(
            Answer::NotChecked,
            // ADR 0089: only a runner can tell, so before one there is no answer.
            "Network policies not checked yet",
            "purlis checks once a runner is up.",
        )
    }
}

/// **What the pool `pool`'s last answer says now**: read from this machine alone.
#[must_use]
pub fn said_of(config_root: &Path, pool: &ClusterPool) -> Said {
    let cluster = pool.pin().ok().map(|pin| pin.cluster);
    match kept(config_root).get(pool.name()) {
        None => Said::not_yet(),
        Some(last) => said(last, cluster.as_deref(), runners::now()),
    }
}

fn said(last: &Kept, cluster: Option<&str>, now: u64) -> Said {
    let not_checked =
        |more: &str| Said::new(Answer::NotChecked, "Network policies not checked", more);
    if !last.counts(cluster, now) {
        return not_checked(
            "The last answer is more than a day old, or about another cluster or operator pod. \
             Press Check again.",
        );
    }
    let when = match now.saturating_sub(last.at) {
        0..=89 => "just now".to_owned(),
        seconds => crate::cistate::ago(seconds),
    };
    match last.found {
        Found::Enforced => Said::new(
            Answer::Enforced,
            "Network policies are enforced",
            format!("Checked from a runner {when}."),
        ),
        Found::NotEnforced => Said::new(
            Answer::NotEnforced,
            "Network policies aren't enforced",
            format!(
                "The pool works, but this cluster doesn't apply purlis's network rules for its \
                 runners. Checked from a runner {when}."
            ),
        ),
        Found::OlderOperator => not_checked(
            "purlis's cluster operator, or its definitions, are older than this check. Update both, \
             then press Check again.",
        ),
        Found::OlderRunner => not_checked(
            "The pool's runner is older than this check. Ask whoever runs the cluster to update \
             the runner image its Pool names. The next runner then checks by itself.",
        ),
        Found::Unasked => not_checked(
            "This pool signs in with a program you haven't said purlis may run. Look at it in Pool \
             setup or in the pool's settings. Once you say yes, press Check again.",
        ),
        Found::Address => {
            not_checked("The operator's address on this cluster is one this check can't use.")
        }
        Found::Unclear | Found::Replaced => not_checked(
            "The try from a runner gave no clear answer. Press Check again to try once more.",
        ),
    }
}

#[cfg(test)]
mod tests;
