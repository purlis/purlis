// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A cluster pool, added and removed from the window** (#3292, spec #2041): a Pool of purlis's
//! cluster operator in a team's cluster, reached through this machine's own `kubectl`, found by
//! its absolute path ([`kubectl`]) and pointed at the kubeconfig and context the pool names on
//! every run. Every rule is the core's ([`purlis_core::pools::add_cluster`],
//! [`purlis_core::clusterpool`]); this says what is kept and does what the person pressed.
//!
//! Adding one is two presses in the Add a pool dialog: **Check its key** reads the cluster
//! operator key the cluster's Pool names ([`cluster_pool_key`]), which the dialog shows for the
//! person to check against the one their cluster's admin gives them; **Add pool** pins exactly
//! that key, refused where the Pool names another by then, and claims, pairs and keeps its
//! runner ([`add_cluster_pool`]). The window's alone (`ui::WINDOW_ONLY`), as a Docker pool is.

use std::path::{Path, PathBuf};

use purlis_core::clusterpool::Kubectl;
use purlis_core::driver::{Driver as _, Here, OnACluster, Place, Starting};
use purlis_core::runners::{ClusterKept, ClusterPool};

use crate::dockerpools::PoolLink;
use crate::runnerlinks::{ToARunner, here_in};

/// One cluster pool, as its row draws it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ClusterPoolRow {
    pub name: String,
    /// The kubeconfig's context its kubectl is pointed at.
    pub context: String,
    /// The cluster's Pool its runner is claimed from.
    pub pool: String,
    /// The namespace its claim is made in.
    pub namespace: String,
    /// The cluster operator key pinned as it was added, spelled `ed25519:<64 hex>`.
    pub operator_key: String,
    /// Whether the person marked it as their own (#4071).
    pub owned: bool,
    /// Whether its cluster enforces network policies, as its runner last found it.
    pub network: crate::poolsetuptab::PoolSetupCheck,
}

/// `pool`, kept under `config`, as its row draws it.
pub fn row(config: &Path, pool: &ClusterPool) -> ClusterPoolRow {
    ClusterPoolRow {
        name: pool.name().to_owned(),
        context: pool.context().to_owned(),
        pool: pool.pool().to_owned(),
        namespace: pool.namespace().to_owned(),
        operator_key: pool.operator().spelled(),
        owned: pool.owned(),
        network: crate::poolsetuptab::PoolSetupCheck::of(
            &purlis_core::poolsetup::cluster::network_check(purlis_core::networktry::said_of(
                config, pool,
            )),
        ),
    }
}

/// The contexts of a kubeconfig, as the Add a pool dialog offers them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ClusterContexts {
    /// The kubeconfig read, by its absolute path.
    pub kubeconfig: String,
    pub contexts: Vec<String>,
    /// The context it is on, where it names one.
    pub current: Option<String>,
}

/// What Check its key read of a cluster's Pool.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ClusterPoolKey {
    /// The cluster operator key the Pool's status names, spelled as it gives it: only once it is
    /// confirmed (#4495), by the key pasted from the admin, or as the one this setup made.
    pub key: Option<String>,
    /// Whether this machine made that key in this Pool setup, so no paste is asked for (#4495).
    pub made_here: bool,
    /// Whether the key pasted is the Pool's, where one was pasted (#4495).
    pub matches: Option<bool>,
    /// The namespace the context names, where the pool's claim would be made.
    pub namespace: String,
}

/// A cluster pool as the person typed it, with the key they checked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct ClusterPoolAdding {
    pub name: String,
    /// The kubeconfig, by its path; empty or none is kubectl's own default, `~/.kube/config`.
    pub kubeconfig: Option<String>,
    pub context: String,
    /// The cluster's Pool.
    pub pool: String,
    /// The cluster operator key the person pasted, as their cluster's admin gave it (#4495).
    /// None only where this machine made the signing key in this Pool setup.
    pub pasted: Option<String>,
    /// The longest wait for its runner to be vouched for, in minutes, where the person raised it
    /// after an add that ran out (spec #4275): saved to the pool. None is purlis's default.
    pub vouch_wait: Option<u32>,
}

/// **This machine's `kubectl`, by its absolute path** (#3292,
/// [`Kubectl::on_this_machine`]): where its installers put it, else an absolute folder of the
/// window's `PATH`; its caches kept in a folder of purlis's under `config`
/// ([`purlis_core::runners::kubectl_cache`]).
pub fn kubectl(config: &Path) -> Result<Kubectl, String> {
    purlis_core::pools::kubectl_here(config)
}

/// **The context and the cluster's Pool, held to what purlis names to kubectl** (#3292), before
/// kubectl runs: a context that cannot read as a flag, and a Pool named as Kubernetes names it.
pub fn usable(context: &str, pool: &str) -> Result<(), String> {
    if !purlis_core::clusterpool::is_context(context.trim()) {
        return Err(format!(
            "\"{}\" is not a kubeconfig context purlis can name. Choose one of the kubeconfig's \
             contexts.",
            context.trim()
        ));
    }
    if !purlis_core::clusterpool::is_subdomain(pool.trim()) {
        return Err(format!(
            "\"{}\" is not a cluster pool's name. Write it as your cluster's admin gives it: \
             lower-case letters, digits, dashes and dots.",
            pool.trim()
        ));
    }
    Ok(())
}

fn home() -> Option<PathBuf> {
    purlis_core::envvar::var_os("HOME").map(PathBuf::from)
}

/// **The kubeconfig `typed` names**, by its absolute path: kubectl's own default,
/// `~/.kube/config`, where nothing is typed, and `~/` read as the home folder. Never one taken
/// from an environment: the pool names it on every run.
pub fn kubeconfig_of(typed: Option<&str>, home: Option<&Path>) -> Result<PathBuf, String> {
    let typed = typed.map(str::trim).filter(|typed| !typed.is_empty());
    let no_home = || "There is no home folder to find the kubeconfig in.".to_owned();
    let path = match typed {
        None => home.ok_or_else(no_home)?.join(".kube/config"),
        Some(typed) => match typed.strip_prefix("~/") {
            Some(rest) => home.ok_or_else(no_home)?.join(rest),
            None => PathBuf::from(typed),
        },
    };
    if !path.is_absolute() {
        return Err(format!(
            "\"{}\" is not a kubeconfig purlis can name: give its absolute path",
            path.display()
        ));
    }
    Ok(path)
}

fn config_root() -> Result<PathBuf, String> {
    purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine to keep a pool in.".to_owned())
}

/// [`cluster_contexts`], with `kubectl`.
pub fn contexts_with(kubectl: &Kubectl, kubeconfig: &Path) -> Result<ClusterContexts, String> {
    let (contexts, current) = kubectl
        .clone()
        .with_kubeconfig(kubeconfig)
        .contexts()
        .map_err(|why| crate::devices::shown_safely_within(&why.to_string(), MOST_OF_A_REFUSAL))?;
    Ok(ClusterContexts {
        kubeconfig: kubeconfig.display().to_string(),
        contexts,
        current,
    })
}

/// **The contexts of the kubeconfig `kubeconfig` names** (#3292), as kubectl lists them.
#[tauri::command]
#[specta::specta]
pub async fn cluster_contexts(kubeconfig: Option<String>) -> Result<ClusterContexts, String> {
    crate::answer(
        "cluster_contexts",
        "reading the kubeconfig's contexts",
        move || {
            let path = kubeconfig_of(kubeconfig.as_deref(), home().as_deref())?;
            contexts_with(&kubectl(&config_root()?)?, &path)
        },
    )
    .await
}

/// Where a chat's runner has got to, as the window waiting on it says it (#3709).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RunnerStage {
    /// The stage, in the words the person reads.
    pub said: String,
    /// One line more about it.
    pub more: String,
    /// The cluster's own words for why it waits, where it gave them.
    pub cluster_said: Option<String>,
}

/// **Where the runner a chat in `workspace` of the project at `root` starts on has got to**
/// (#3709), where its `start` chose where it runs or its levels say (#4536): nothing where it
/// runs here, on a Docker pool, or on a runner not on its way.
pub fn stage_of(
    root: &Path,
    workspace: Option<&str>,
    start: Option<&purlis_core::machine::StartChoice>,
) -> Result<Option<RunnerStage>, String> {
    let config = config_root()?;
    let Some(pool) = purlis_core::pools::chat_place(&config, root, workspace, start)?.pool else {
        return Ok(None);
    };
    let Ok(Some((cluster, kept))) = purlis_core::runners::cluster_runner_for(&config, &pool) else {
        return Ok(None);
    };
    // Held to a time: the window asks again after each answer.
    let kubectl =
        cluster.kubectl(&kubectl(&config)?.within(purlis_core::pools::VOUCHED_NOW_WITHIN));
    let stage = kubectl.claim_stage(&kept.claimed.namespace, &kept.claimed.name);
    Ok(stage.map(|stage| RunnerStage {
        said: stage.said.to_owned(),
        more: stage.more.to_owned(),
        cluster_said: stage
            .cluster_said
            .map(|said| crate::devices::shown_safely(&said)),
    }))
}

/// **A start waiting for the pool `pool`'s runner, whose link is down** (#7187): the pane's
/// "Waiting for <pool> — <reason>", with the Cancel the picker already has. `None` where `pool`'s
/// link is not down.
///
/// `cluster_wait` is a cluster pool's `vouchWait` (#4403): its start waits that long for the
/// cluster to vouch for the runner, not 30 seconds, and the pane says so, as a step of its own
/// that is never silent.
pub fn waiting_for_link(
    pool: &str,
    down: &[crate::reconnecting::RunnerLinkDown],
    cluster_wait: Option<std::time::Duration>,
) -> Option<RunnerStage> {
    let down = down.iter().find(|one| one.pool == pool)?;
    let why = crate::devices::shown_safely(&down.why);
    let why = why.trim_end_matches('.');
    Some(match cluster_wait {
        None => RunnerStage {
            said: format!("Waiting for {pool} — {why}"),
            more: "purlis keeps linking to it. Cancel stops waiting; after 30 seconds the start \
                   ends with this reason, with Try now and Check pool."
                .to_owned(),
            cluster_said: None,
        },
        Some(wait) => RunnerStage {
            said: format!("Waiting for the cluster to vouch for {pool}'s runner — {why}"),
            more: format!(
                "purlis keeps linking to it. Cancel stops waiting; the start ends with this \
                 reason after {}, this pool's vouch wait, with Try now and Check pool.",
                wait_said(wait)
            ),
            cluster_said: None,
        },
    })
}

/// A wait, in the largest whole unit: 45 seconds, 1 minute, 10 minutes.
fn wait_said(wait: std::time::Duration) -> String {
    let secs = wait.as_secs();
    if secs >= 60 && secs.is_multiple_of(60) {
        purlis_core::counts::counted(secs / 60, "minute", "minutes")
    } else {
        purlis_core::counts::counted(secs, "second", "seconds")
    }
}

/// **A start on pool `pool`'s runner, which is linked, and taking a while** (#7187): nothing on
/// the remote path is silent for more than 30 seconds, so the pane says what it waits on and
/// when it gives up.
pub fn waiting_on_runner(pool: &str) -> RunnerStage {
    RunnerStage {
        said: format!("Waiting for {pool}'s runner"),
        more: "It is starting the chat. A start that takes more than 3 minutes ends, saying \
               which step it was on."
            .to_owned(),
        cluster_said: None,
    }
}

/// **What a start in `root`'s `workspace` is waiting on** (#3709, #7187): a pool whose link is
/// down first, then where a cluster's runner has got to, then, for any other pool, that its
/// runner is starting the chat. Nothing where the chat runs on this machine.
pub fn stage_while_waiting(
    root: &Path,
    workspace: Option<&str>,
    start: Option<&purlis_core::machine::StartChoice>,
    down: &[crate::reconnecting::RunnerLinkDown],
) -> Result<Option<RunnerStage>, String> {
    let config = config_root()?;
    let Some(pool) = purlis_core::pools::chat_place(&config, root, workspace, start)?.pool else {
        return Ok(None);
    };
    // A cluster pool waits for the cluster to vouch for its runner as long as the person set.
    let cluster_wait = purlis_core::runners::cluster_pools(&config)
        .ok()
        .and_then(|pools| {
            pools
                .iter()
                .find(|one| one.name() == pool)
                .map(ClusterPool::vouch_wait)
        });
    if let Some(stage) = waiting_for_link(&pool, down, cluster_wait) {
        return Ok(Some(stage));
    }
    Ok(Some(
        stage_of(root, workspace, start)?.unwrap_or_else(|| waiting_on_runner(&pool)),
    ))
}

/// **Where the runner of a chat being started has got to** (#3709), read from the cluster, for the
/// window's Start while it waits. Nothing where there is no stage to say; for a pool whose link is
/// down, that it is waited for (#7187).
#[tauri::command]
#[specta::specta]
pub async fn runner_stage(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: Option<String>,
    runs_on: Option<crate::RunsOnPick>,
) -> Result<Option<RunnerStage>, String> {
    let held = planes.held(&plane)?;
    let start = runs_on.map(crate::RunsOnPick::choice).transpose()?;
    let down = held.chats().sessions().runners_down();
    crate::answer(
        "runner_stage",
        "reading where the runner has got to",
        move || stage_while_waiting(held.root(), workspace.as_deref(), start.as_ref(), &down),
    )
    .await
}

/// **A runner of the cluster pool `pool` for the chat `chat` alone** (#3818), made now or already
/// made, waiting for it for at most the pool's `vouchWait`, its work going back to `of` (#4569).
/// Answers the name a link reaches it by.
pub fn fresh_runner(
    config: &Path,
    pool: &str,
    chat: &str,
    of: purlis_core::runners::FreshOf,
) -> Result<String, String> {
    let keyring = purlis_core::linkkey::this_builds_keyring(config);
    let desktop = purlis_core::linkkey::desktop(config, &*keyring)
        .map_err(|why| why.to_string())?
        .pinned();
    let desktop = &desktop;
    OnACluster::of(here_in(config), pool)
        .start(&Starting::New { chat, of, desktop })
        .map(|started| started.place.name())
        .map_err(|why| why.to_string())
}

/// This machine, its `kubectl` the one given.
fn through(config: &Path, kubectl: &Kubectl) -> Here {
    let kubectl = kubectl.clone();
    Here {
        kubectl: std::sync::Arc::new(move || Ok(kubectl.clone())),
        ..here_in(config)
    }
}

/// The fresh runner of the chat `chat` goes, with its claim ([`Driver::stop`]); nothing where it
/// has none.
///
/// [`Driver::stop`]: purlis_core::driver::Driver::stop
fn let_go_of(
    config: &Path,
    kubectl: &Kubectl,
    chat: &str,
) -> Result<(), purlis_core::runners::Refused> {
    let Some((pool, kept)) = purlis_core::runners::fresh_runner_of(config, chat)? else {
        return Ok(());
    };
    OnACluster::of(through(config, kubectl), pool.name()).stop(&Place::on_a_cluster(&kept))
}

/// **The fresh Claims of this desktop that a crash left with no record go** (#4569), off the
/// window: [`purlis_core::pools::sweep_orphan_fresh_claims`].
pub fn sweep_orphan_claims(config: &Path) {
    let swept = kubectl(config).and_then(|kubectl| {
        let keyring = purlis_core::linkkey::this_builds_keyring(config);
        let desktop = purlis_core::linkkey::desktop(config, &*keyring)
            .map_err(|why| why.to_string())?
            .pinned();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        purlis_core::pools::sweep_orphan_fresh_claims(config, &kubectl, &desktop.device, now)
            .map_err(|why| why.to_string())
    });
    match swept {
        Ok(deleted) if !deleted.is_empty() => tracing::info!(
            "purlis: deleted fresh claims no record held, left by a crash: {}",
            deleted.join(", ")
        ),
        Ok(_) => {}
        Err(why) => tracing::info!("purlis: claims no record holds were not swept: {why}"),
    }
}

/// How a chat's fresh runner's end came out (#4569).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreshEnd {
    /// It went: its work was proved here, or the person discarded it.
    Went,
    /// It stays, with its record, and `why` says what is not here. `gone` where its cluster says
    /// its runner is gone already, with what it held: the record stays until the person forgets
    /// it, so that is never silent.
    Kept { why: Vec<String>, gone: bool },
}

/// **The chat `chat` ended, and `missing` says what of its fresh runner's work is not here**
/// (#3818, #4569): none only on proof, or where nothing is asked for (a start that failed, or the
/// person's Discard). Only then does the runner go. Otherwise its claim stays with its record,
/// for Fetch again, the sweep or Discard, and the window says so.
///
/// `proved` where `missing` is a proof's: then the operator's word is read again, since a proof
/// is trusted only while that word holds. Where it no longer does, the runner may have been
/// suspended and started again with an empty home, which would prove nothing.
pub fn fresh_runner_ended(config: &Path, chat: &str, missing: &[String], proved: bool) -> FreshEnd {
    let kubectl = match kubectl(config) {
        Ok(kubectl) => kubectl,
        Err(why) => {
            return FreshEnd::Kept {
                why: missing
                    .iter()
                    .cloned()
                    .chain([format!("purlis could not reach its cluster: {why}")])
                    .collect(),
                gone: false,
            };
        }
    };
    if !missing.is_empty() {
        // Never given up on the cluster's word alone: the person forgets it.
        let gone = matches!(
            purlis_core::pools::fresh_runner_lost(config, &kubectl, chat),
            Ok(true)
        );
        tracing::warn!(
            "purlis: a chat's fresh runner stays, since its work is not all here: {}",
            missing.join(" ")
        );
        return FreshEnd::Kept {
            why: missing.to_vec(),
            gone,
        };
    }
    if proved {
        let pool = purlis_core::runners::fresh_runner_of(config, chat)
            .ok()
            .flatten()
            .map(|(pool, _)| pool);
        let word = pool.map_or_else(
            || Err("its pool is not on this machine".to_owned()),
            |pool| operators_word(config, &pool),
        );
        if let Some(kept) = kept_without_the_word(word) {
            return kept;
        }
    }
    match let_go_of(config, &kubectl, chat) {
        Ok(()) => FreshEnd::Went,
        Err(why) => {
            tracing::warn!("purlis: a chat's fresh runner stays for now: {why}");
            FreshEnd::Kept {
                why: vec![release_failed_said(proved, &why.to_string())],
                gone: false,
            }
        }
    }
}

/// What a release that failed says (#5393): that all the runner's work is here only where a proof
/// said so, and not for a runner the person discarded, whatever it holds.
fn release_failed_said(proved: bool, why: &str) -> String {
    if proved {
        format!("Its work is all here, but its claim could not be deleted: {why}")
    } else {
        format!("It was to go, but its claim could not be deleted: {why}")
    }
}

/// **A proof is trusted only while the operator's word holds** (D-4569-18): where it no longer
/// does, the runner is kept, with why.
fn kept_without_the_word(word: Result<(), String>) -> Option<FreshEnd> {
    word.err().map(|why| FreshEnd::Kept {
        why: vec![format!(
            "Its work looks all here, but purlis trusts that only while its cluster operator says \
             it keeps such a runner through idle, and now {why}."
        )],
        gone: false,
    })
}

/// **Why a short task on the cluster pool `pool` stays on the pool's own runner**, where it does
/// (#4569): only an operator whose signed word, holding now, says it keeps a fresh Claim's runner
/// through idle holds a task's commits while its desktop is away. Not knowing is a no.
pub fn why_no_fresh_runner(config: &Path, pool: &ClusterPool) -> Option<String> {
    no_fresh_runner_said(pool.name(), operators_word(config, pool))
}

/// **Whether the operator of `pool` says now that a fresh runner stays** (#4569), read each time
/// it counts: at a start, and again before a fresh runner is let go of on proof.
pub fn operators_word(config: &Path, pool: &ClusterPool) -> Result<(), String> {
    let kubectl = kubectl(config)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    purlis_core::pools::fresh_runners_stay(pool, &kubectl, now).map_err(|why| why.to_string())
}

/// **Why a short task of the project at `root` stays on pool `pool`'s own runner, where its folder
/// is no git repository** (D-4569-21): only a repository's files can be proved home, so what a
/// task wrote outside its clones there could never be, and its runner would go with it.
pub fn no_fresh_runner_for_the_project(root: &Path, pool: &str) -> Option<String> {
    (!purlis_core::codelink::a_repository(root)).then(|| {
        format!(
            "This task runs on pool {pool}'s own runner, since this project's folder is not a git \
             repository, so purlis could not check that a runner of its own holds nothing the \
             project lacks before letting it go."
        )
    })
}

/// [`why_no_fresh_runner`], of what its operator answered.
fn no_fresh_runner_said(pool: &str, stays: Result<(), String>) -> Option<String> {
    stays.err().map(|why| {
        format!(
            "This task runs on pool {pool}'s own runner, since {why}, so a runner of its own \
             might not keep the task's work. Update the operator, or check that it runs, to \
             change that."
        )
    })
}

/// **A fresh runner of the pool `name` that still holds a chat's work**, its chat's id, where
/// there is one: a pool's removal would delete it with no fetch (#4569). A cluster that does not
/// answer holds up nothing here, and [`purlis_core::pools::remove_cluster`] leaves its Claim.
fn a_fresh_runner_at_work(config: &Path, kubectl: &Kubectl, name: &str) -> Option<String> {
    purlis_core::runners::fresh_runners(config)
        .unwrap_or_default()
        .into_iter()
        .filter(|kept| kept.name == name)
        .filter_map(|kept| kept.chat)
        .find(|chat| {
            matches!(
                purlis_core::pools::fresh_runner_lost(config, kubectl, chat),
                Ok(false)
            )
        })
}

/// [`cluster_pool_key`], with `kubectl`.
pub fn key_with(
    config: &Path,
    kubectl: &Kubectl,
    kubeconfig: &Path,
    context: &str,
    pool: &str,
    pasted: Option<&str>,
) -> Result<ClusterPoolKey, String> {
    let pointed = with_its_plugin(config, kubectl, kubeconfig, context, home().as_deref())?;
    let said =
        |why: purlis_core::clusterpool::Refused| crate::devices::shown_safely(&why.to_string());
    let pin = pointed.pool_pin(pool.trim()).map_err(said)?;
    let namespace = pointed.namespace().map_err(said)?;
    Ok(key_shown(config, context, &pin, pasted, namespace))
}

/// **What Check its key says of the key the Pool names (`pin`, with its cluster)** (#4495): the
/// key itself only once it is confirmed, by `pasted` or as the one this setup made on `context`
/// in that cluster, so the box for the admin's key is never filled from the cluster's own word.
fn key_shown(
    config: &Path,
    context: &str,
    pin: &purlis_core::clusterpool::PoolPin,
    pasted: Option<&str>,
    namespace: String,
) -> ClusterPoolKey {
    let key = &pin.key;
    let made_here = purlis_core::poolsetup::made_here(config, context.trim(), pin);
    let matches = pasted
        .filter(|pasted| !pasted.trim().is_empty())
        .map(|pasted| {
            purlis_core::clusterpool::OperatorKey::from_pasted(pasted).is_ok_and(|one| &one == key)
        });
    ClusterPoolKey {
        key: (made_here || matches == Some(true)).then(|| key.spelled()),
        made_here,
        matches,
        namespace,
    }
}

/// **Check its key**: the cluster operator key the cluster's Pool `pool` names, through
/// `context` of `kubeconfig`, for the person to check before the pool is added (#3292).
#[tauri::command]
#[specta::specta]
pub async fn cluster_pool_key(
    kubeconfig: Option<String>,
    context: String,
    pool: String,
    pasted: Option<String>,
) -> Result<ClusterPoolKey, String> {
    crate::answer(
        "cluster_pool_key",
        "reading the cluster operator's key",
        move || {
            usable(&context, &pool)?;
            let path = kubeconfig_of(kubeconfig.as_deref(), home().as_deref())?;
            let config = config_root()?;
            key_with(
                &config,
                &kubectl(&config)?,
                &path,
                &context,
                &pool,
                pasted.as_deref(),
            )
        },
    )
    .await
}

/// **Adds a cluster pool on this machine** (#3292): pins the key the person checked, claims a
/// runner of the cluster's Pool, waits for its operator to vouch for it, pairs it and keeps it.
/// What fails is taken back.
#[tauri::command]
#[specta::specta]
pub async fn add_cluster_pool(
    app: tauri::AppHandle,
    adding: ClusterPoolAdding,
) -> Result<ClusterPoolRow, crate::poolprofiles::LimitRefused> {
    let added = crate::answer("add_cluster_pool", "adding a cluster pool", move || {
        Ok(crate::poolprofiles::offering_limits(|| {
            usable(&adding.context, &adding.pool)?;
            let config = config_root()?;
            let within = vouch_wait_of(&adding)?;
            add_on(
                &config,
                &kubectl(&config)?,
                &adding,
                home().as_deref(),
                within,
            )
        }))
    })
    .await?;
    // Every window asks again which chats run on an older sandbox: one started before the add
    // holds none of the programs the pool runs until it restarts (#1750).
    if added.is_ok() {
        let _ = tauri::Emitter::emit(&app, CLUSTER_POOL_ADDED, ());
    }
    added
}

/// The event an added cluster pool raises, on which each window asks again which chats run on
/// an older sandbox (#1750).
pub const CLUSTER_POOL_ADDED: &str = "cluster-pool-added";

/// How long adding this pool waits for the operator: the value it was raised to, checked as any
/// other, or purlis's default. Only the wait changes: the operator's vouching is asked for all
/// the same.
fn vouch_wait_of(adding: &ClusterPoolAdding) -> Result<std::time::Duration, String> {
    let limit = purlis_core::poollimits::LimitId::VouchWait.limit();
    let minutes = adding.vouch_wait.map_or(limit.default, u64::from);
    limit.check(minutes, None)?;
    limit
        .unit
        .as_time(minutes)
        .ok_or_else(|| format!("{} is a length of time", limit.plain))
}

/// **`kubectl`, with the credential plugin `context` of `kubeconfig` signs in with** (#7192):
/// found in a usual install folder, or in the one the person named in Pool setup, its folder alone
/// joins the `PATH` of every run, and so of the plugin path the pool keeps. Refused, saying what
/// puts it right, where someone else can change kubectl or the plugin (#11088), and where the
/// person hasn't said yes to the plugin ([`sign_in_program`]).
fn with_its_plugin(
    config: &Path,
    kubectl: &Kubectl,
    kubeconfig: &Path,
    context: &str,
    home: Option<&Path>,
) -> Result<Kubectl, String> {
    let named = purlis_core::poolsetup::read_choices(config)
        .ok()
        .and_then(|choices| choices.plugin_dir);
    let way = purlis_core::poolsetup::cluster::Way {
        kubeconfig: Some(kubeconfig),
        context: Some(context),
        plugin_dir: named.as_deref(),
    };
    purlis_core::poolsetup::cluster::reaching(config, kubectl, way, home)
        .on(context)
        // Whole: the command that puts it right is its end.
        .map_err(|why| crate::devices::shown_safely_within(&why.to_string(), MOST_OF_A_REFUSAL))
}

/// Text of a sign-in program, and what of it isn't sent.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SignInProgramText {
    pub text: String,
    /// Whether a value follows that only [`sign_in_program_value`] answers.
    pub hidden: bool,
    /// Whether that value holds more than one word.
    pub several: bool,
    /// Whether a user name or password inside an address is left out of the text.
    pub left_out: bool,
    /// Whether the text is only the start of it, which [`sign_in_program_value`] answers whole.
    pub cut: bool,
}

/// Where in a sign-in program's question a value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SignInProgramPlace {
    /// Among its arguments.
    Argument,
    /// Among its variables.
    Variable,
    /// Among the cluster details it is handed.
    Detail,
}

impl From<&purlis_core::poolsetup::signin::Shown> for SignInProgramText {
    fn from(shown: &purlis_core::poolsetup::signin::Shown) -> SignInProgramText {
        SignInProgramText {
            text: shown.text.clone(),
            hidden: shown.hidden,
            several: shown.several,
            left_out: shown.left_out,
            cut: shown.cut,
        }
    }
}

/// A variable a sign-in program is handed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SignInProgramVariable {
    pub name: String,
    pub value: SignInProgramText,
}

/// **The program a context signs in with, as the person is asked about it**: nothing runs on the
/// context until they say yes. Values that may be a credential aren't in it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SignInProgram {
    /// Names exactly this question, for the yes to it.
    pub id: String,
    pub context: String,
    /// The kubeconfig file it is in.
    pub kubeconfig: String,
    /// The program's whole path.
    pub program: String,
    pub arguments: Vec<SignInProgramText>,
    pub variables: Vec<SignInProgramVariable>,
    pub server: Option<SignInProgramText>,
    pub proxy: Option<SignInProgramText>,
    /// Whether the server is reached without encryption.
    pub unencrypted: bool,
    /// The file the server's certificate is checked against.
    pub certificate_file: Option<String>,
    /// The SHA-256 of that certificate, in hex.
    pub certificate: Option<String>,
    /// The name the server's certificate is checked for, where it isn't the server's own.
    pub certificate_name: Option<String>,
    /// Whether the server's certificate isn't checked.
    pub unchecked: bool,
    /// Whom the cluster is asked to take the person for, each as the kubeconfig names it.
    pub acts_as: Vec<String>,
    /// Whether the program may ask the person itself, as the kubeconfig says it.
    pub interactive_mode: Option<String>,
    /// What the program is handed about its cluster beyond how it is reached. Null where it is
    /// handed nothing of its cluster.
    pub cluster_details: Option<Vec<SignInProgramVariable>>,
    /// What changed since the last yes: `kubeconfig`, `context`, `program`, `arguments`,
    /// `variables`, `server`, `proxy`, `certificate-file`, `certificate`, `certificate-name`,
    /// `certificate-check`, `acts-as`, `interactive-mode` or `cluster-details`. Empty where there
    /// was none.
    pub changed: Vec<String>,
}

/// What [`sign_in_program`] answers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SignInProgramAsked {
    /// None where there is nothing to ask.
    pub asks: Option<SignInProgram>,
}

impl From<&purlis_core::poolsetup::signin::Question> for SignInProgram {
    fn from(asked: &purlis_core::poolsetup::signin::Question) -> SignInProgram {
        let named = |one: &purlis_core::poolsetup::signin::Variable| SignInProgramVariable {
            name: one.name.clone(),
            value: SignInProgramText::from(&one.value),
        };
        SignInProgram {
            id: asked.id.clone(),
            context: asked.context.clone(),
            kubeconfig: asked.kubeconfig.clone(),
            program: asked.program.clone(),
            arguments: asked
                .arguments
                .iter()
                .map(SignInProgramText::from)
                .collect(),
            variables: asked.variables.iter().map(named).collect(),
            server: asked.server.as_ref().map(SignInProgramText::from),
            proxy: asked.proxy.as_ref().map(SignInProgramText::from),
            certificate_file: asked.certificate_file.clone(),
            certificate: asked.certificate.clone(),
            certificate_name: asked.certificate_name.clone(),
            unchecked: asked.unchecked,
            acts_as: asked.acts_as.clone(),
            interactive_mode: asked.interactive_mode.clone(),
            unencrypted: asked.unencrypted,
            cluster_details: asked
                .cluster_details
                .as_ref()
                .map(|details| details.iter().map(named).collect()),
            changed: asked
                .changed
                .iter()
                .filter_map(|part| serde_json::to_value(part).ok())
                .filter_map(|part| part.as_str().map(str::to_owned))
                .collect(),
        }
    }
}

/// The context a question is about: the pool `pool`'s own copy, else `context` of `kubeconfig`.
fn asked_of(
    config: &Path,
    pool: Option<&str>,
    kubeconfig: Option<&str>,
    context: &str,
) -> Result<purlis_core::poolsetup::Named, String> {
    if pool.is_some() {
        return purlis_core::poolsetup::Named::kept(config, pool).map_err(|why| why.to_string());
    }
    let file = kubeconfig_of(kubeconfig, home().as_deref())?;
    purlis_core::poolsetup::Named::of(config, Some(file), context.trim())
        .map_err(|why| why.to_string())
}

/// **The program a context signs in with, where the person hasn't said yes to it**: the cluster
/// pool `pool`'s, else `context` of `kubeconfig`. It reads the kubeconfig, and runs nothing on the
/// cluster.
#[tauri::command]
#[specta::specta]
pub async fn sign_in_program(
    pool: Option<String>,
    kubeconfig: Option<String>,
    context: String,
) -> Result<SignInProgramAsked, String> {
    crate::answer(
        "sign_in_program",
        "reading how a context signs in",
        move || {
            let config = config_root()?;
            let at = asked_of(&config, pool.as_deref(), kubeconfig.as_deref(), &context)?;
            let asks = purlis_core::poolsetup::signs_in_asked(&config, &kubectl(&config)?, &at);
            Ok(SignInProgramAsked {
                asks: asks.as_ref().map(SignInProgram::from),
            })
        },
    )
    .await
}

/// **The person's yes to the program a context signs in with**, on their own press, to the
/// question `id` they were shown. The window's alone (`ui::WINDOW_ONLY`): no chat says it for them.
#[tauri::command]
#[specta::specta]
pub async fn sign_in_program_confirm(
    pool: Option<String>,
    kubeconfig: Option<String>,
    context: String,
    id: String,
) -> Result<(), String> {
    crate::answer(
        "sign_in_program_confirm",
        "keeping your answer",
        move || {
            let config = config_root()?;
            let at = asked_of(&config, pool.as_deref(), kubeconfig.as_deref(), &context)?;
            purlis_core::poolsetup::signs_in_confirmed(
                &config,
                &kubectl(&config)?,
                &at,
                purlis_core::poolsetup::signin::Yes::Shown(&id),
            )
            .map_err(|why| crate::devices::shown_safely_within(&why.to_string(), MOST_OF_A_REFUSAL))
        },
    )
    .await
}

/// **One value the question `id` didn't show**, on the person's press of Show beside it: the
/// one at `at` of its `place`. It is whole: only an address has its user name and password left
/// out, and says so. The window's alone, and its answer is
/// never logged or kept.
#[tauri::command]
#[specta::specta]
pub async fn sign_in_program_value(
    pool: Option<String>,
    kubeconfig: Option<String>,
    context: String,
    id: String,
    place: SignInProgramPlace,
    at: u32,
) -> Result<SignInProgramText, String> {
    crate::answer(
        "sign_in_program_value",
        "reading one value of a kubeconfig",
        move || {
            use purlis_core::poolsetup::signin::Which;
            let config = config_root()?;
            let named = asked_of(&config, pool.as_deref(), kubeconfig.as_deref(), &context)?;
            // One past counting is no value of the question's, which the core says.
            let at = usize::try_from(at).unwrap_or(usize::MAX);
            let which = match place {
                SignInProgramPlace::Argument => Which::Argument(at),
                SignInProgramPlace::Variable => Which::Variable(at),
                SignInProgramPlace::Detail => Which::Detail(at),
            };
            purlis_core::poolsetup::signs_in_value(&config, &kubectl(&config)?, &named, &id, which)
                .map(|shown| SignInProgramText::from(&shown))
                .map_err(|why| why.to_string())
        },
    )
    .await
}

/// The most of a refusal to run kubectl that the window is told.
const MOST_OF_A_REFUSAL: usize = 1000;

/// **The person gives the cluster pool `name` a changed kubeconfig, or another context of it**
/// (#10265): kept only where it reaches the same Pool, in the cluster and under the operator key
/// the pool pins ([`purlis_core::pools::reach_cluster_by`]). The window's alone: no chat reaches it.
#[tauri::command]
#[specta::specta]
pub async fn set_cluster_pool_context(
    app: tauri::AppHandle,
    name: String,
    kubeconfig: Option<String>,
    context: String,
) -> Result<(), String> {
    crate::answer(
        "set_cluster_pool_context",
        "checking the cluster a pool signs in to",
        move || {
            let (config, home, context) = (config_root()?, home(), context.trim());
            let kubeconfig = kubeconfig_of(kubeconfig.as_deref(), home.as_deref())?;
            if !purlis_core::clusterpool::is_context(context) {
                return Err(format!(
                    "\"{context}\" is not a kubeconfig context purlis can name. Write one of the \
                     kubeconfig's contexts."
                ));
            }
            let kubectl = with_its_plugin(
                &config,
                &kubectl(&config)?,
                &kubeconfig,
                context,
                home.as_deref(),
            )?;
            purlis_core::pools::reach_cluster_by(&config, &kubectl, &name, &kubeconfig, context)
                .map_err(|why| crate::devices::shown_safely(&why.to_string()))
        },
    )
    .await?;
    // The programs it holds may be others: a chat started before holds none of them (#1750).
    let _ = tauri::Emitter::emit(&app, CLUSTER_POOL_ADDED, ());
    Ok(())
}

/// [`add_cluster_pool`], on `config` with `kubectl`, waiting at most `within` for the operator.
pub fn add_on(
    config: &Path,
    kubectl: &Kubectl,
    adding: &ClusterPoolAdding,
    home: Option<&Path>,
    within: std::time::Duration,
) -> Result<ClusterPoolRow, String> {
    let kubeconfig = kubeconfig_of(adding.kubeconfig.as_deref(), home)?;
    let kubectl = &with_its_plugin(config, kubectl, &kubeconfig, adding.context.trim(), home)?;
    let pointed = kubectl
        .clone()
        .pointed_at(&kubeconfig, adding.context.trim());
    let said =
        |why: purlis_core::clusterpool::Refused| crate::devices::shown_safely(&why.to_string());
    // The key and cluster the Pool names now: pinned only where the key is the one pasted from
    // the cluster's admin, however it was copied, or the one this setup made (#4495). The core's
    // add asks it, before anything is kept or claimed.
    let pin = pointed.pool_pin(adding.pool.trim()).map_err(said)?;
    let namespace = pointed.namespace().map_err(said)?;
    let pool = ClusterPool::new(
        adding.name.trim(),
        &kubeconfig,
        adding.context.trim(),
        adding.pool.trim(),
        &namespace,
        pin,
    )
    .map_err(|why| why.to_string())?;
    let pool = match adding.vouch_wait {
        Some(minutes) => pool.with_limit(
            purlis_core::poollimits::LimitId::VouchWait,
            u64::from(minutes),
        ),
        None => pool,
    };
    let desktop =
        purlis_core::linkkey::desktop(config, &*purlis_core::linkkey::this_builds_keyring(config))?
            .pinned();
    OnACluster::adding(
        through(config, kubectl),
        pool.clone(),
        adding.pasted.as_deref(),
        within,
    )
    .prepare(&desktop)
    .map_err(|why| add_refused(adding.name.trim(), within, &why))?;
    Ok(row(config, &pool))
}

/// The most characters of a refused add's reason the window is shown (#11092): room for the
/// operator's refusal with every label and annotation it names, which a row's cap would cut.
const MOST_REFUSAL_SHOWN: usize = 2000;

/// What a refused add says, whole up to [`MOST_REFUSAL_SHOWN`]: only one the wait itself ended
/// offers to raise it (#4398), as this machine's own loop found it, never from the cluster's words.
fn add_refused(
    name: &str,
    within: std::time::Duration,
    why: &purlis_core::runners::Refused,
) -> String {
    let said = crate::devices::shown_safely_within(&why.to_string(), MOST_REFUSAL_SHOWN);
    if matches!(why, purlis_core::runners::Refused::WaitRanOut(_)) {
        ran_out_vouching(name, within, &said)
    } else {
        said
    }
}

/// An add that ran out of the wait `within` (spec #4275).
fn ran_out_vouching(name: &str, within: std::time::Duration, said: &str) -> String {
    let limit = purlis_core::poollimits::LimitId::VouchWait.limit();
    let minutes = within.as_secs().div_ceil(60);
    let hit = limit.waited(minutes, None);
    format!("{said} {}", purlis_core::poollimits::hit_on(name, hit))
}

/// **The person marks the cluster pool `name` as their own, or takes the mark back** (#4071, the
/// person's ruling of 2026-10-30). The window's alone (`ui::WINDOW_ONLY`): no chat, Pool or
/// operator reaches it. Taken back, every login opted in on the pool is forgotten, so a later
/// mark asks about each again.
#[tauri::command]
#[specta::specta]
pub async fn set_cluster_pool_owned(
    planes: tauri::State<'_, crate::planes::Planes>,
    name: String,
    owned: bool,
) -> Result<(), String> {
    let held = planes.every_held();
    crate::answer(
        "set_cluster_pool_owned",
        "marking a cluster pool",
        move || {
            purlis_core::runners::set_cluster_owned(&config_root()?, &name, owned)
                .map_err(|why| why.to_string())?;
            if !owned {
                let logins = crate::chatbrowsers::forget_pool_logins_in(&held, &name);
                crate::poolprofiles::cancel_sign_ins_on(&name);
                logins?;
            }
            Ok(())
        },
    )
    .await
}

/// The event every window reads its pools again on, once a cluster pool's runner has tried whether
/// network policies are enforced.
pub const POOL_NETWORK_CHECKED: &str = "pool-network-checked";

/// **Check again: the cluster pool `name`'s own runner tries whether network policies are enforced
/// now**, and what it found is kept for every place that shows it. Refused, with why, where the
/// runner doesn't pass a link's own check. The window's alone (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn check_cluster_pool_network(name: String) -> Result<(), String> {
    crate::answer(
        "check_cluster_pool_network",
        "checking network policies",
        move || {
            let config = config_root()?;
            // Whole: what puts it right is its end.
            purlis_core::networktry::again(&config, &kubectl(&config)?, &name)
                .map_err(|why| crate::devices::shown_safely_within(&why, MOST_OF_A_REFUSAL))
        },
    )
    .await
}

/// The event a pool's beginning to mint without asking raises its Notice on (#4442).
pub const POOL_MINTS_WITHOUT_ASKING: &str = "pool-mints-without-asking";

/// [`pools_minting_without_asking`], on `config`.
fn minting_without_asking(config: &Path) -> Result<Vec<String>, String> {
    Ok(purlis_core::runners::cluster_pools(config)
        .map_err(|why| why.to_string())?
        .iter()
        .filter(|pool| pool.mint_notice_due())
        .map(|pool| pool.name().to_owned())
        .collect())
}

/// **The cluster pools whose Pool began minting without asking, for the person to be told** (#4442,
/// the person's ruling of 2026-11-01): one Notice for each change. It holds and refuses nothing, as
/// the admin's opt-in stands. The window's alone (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pools_minting_without_asking() -> Result<Vec<String>, String> {
    crate::answer(
        "pools_minting_without_asking",
        "reading the pools that mint without asking",
        move || minting_without_asking(&config_root()?),
    )
    .await
}

/// **The person put away the Notice of [`pools_minting_without_asking`] for pool `name`** (#4442).
/// The window's alone (`ui::WINDOW_ONLY`): a chat that could press it could hide the Notice.
#[tauri::command]
#[specta::specta]
pub async fn put_away_pool_minting_notice(
    app: tauri::AppHandle,
    name: String,
) -> Result<(), String> {
    crate::answer(
        "put_away_pool_minting_notice",
        "putting away a pool's notice",
        move || {
            purlis_core::runners::put_away_mint_notice(&config_root()?, &name)
                .map_err(|why| why.to_string())
        },
    )
    .await?;
    // Every window reads it again, so none keeps what was put away.
    let _ = tauri::Emitter::emit(&app, POOL_MINTS_WITHOUT_ASKING, ());
    Ok(())
}

/// **Removes the cluster pool `name`** on `config` (#3292): this machine out of its runner's
/// peers over a link of its own while it answers, then its claim deleted, and with it its runner.
///
/// The pool is forgotten here whatever the cluster answers, and what may be left there is said,
/// with how to delete it: a missing kubectl, a cluster that does not answer or a claim that is
/// not this desktop's never keeps it on this machine.
pub fn remove_on(config: &Path, name: &str) -> Result<Option<String>, String> {
    let kubectl = kubectl(config).ok();
    let device =
        purlis_core::linkkey::kept(config, &*purlis_core::linkkey::this_builds_keyring(config))
            .ok()
            .map(|desktop| desktop.pinned().device);
    let unpair = |pool: &ClusterPool, kept: &ClusterKept| {
        let kubectl = kubectl
            .as_ref()
            .ok_or_else(|| "purlis found no kubectl on this machine".to_owned())?;
        let to = ToARunner::of_cluster(config, kubectl, pool, kept)?;
        crate::runnerlinks::unpair(&to)
    };
    if let Some(at_work) = kubectl
        .as_ref()
        .and_then(|kubectl| a_fresh_runner_at_work(config, kubectl, name))
    {
        tracing::info!("purlis: chat {at_work} keeps pool {name} from being removed");
        return Err(format!(
            "A task on pool {name} has a runner of its own, and its work has not come back. \
             Close the task, or open its project so purlis can fetch it, then remove the pool."
        ));
    }
    let left = purlis_core::pools::remove_cluster(
        config,
        kubectl.as_ref(),
        name,
        device.as_deref(),
        Some(&unpair),
    );
    // The core may forget the pool and still fail: what was let for it ends either way.
    crate::runnerdispatches::pool_gone(name);
    let left = left.map_err(|why| crate::dockerpools::refused_said(&why.to_string()))?;
    crate::notheld::recheck(config);
    Ok(crate::dockerpools::left_said(left))
}

/// **Where the cluster pool `name`'s runner stands** on `config` (#3292): its cluster operator
/// key changed, its runner's key changed, or one link made and let go of.
pub fn link_on(config: &Path, name: &str) -> Result<PoolLink, String> {
    let (pool, kept) = purlis_core::runners::cluster_runner_for(config, name)
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("no cluster pool named {name} is on this machine"))?;
    let kubectl = kubectl(config)?;
    let to = ToARunner::of_cluster(config, &kubectl, &pool, &kept)?;
    link_through(config, &kubectl, name, || {
        crate::runnerlinks::link_state(&to)
    })
}

/// [`link_on`], with `kubectl` (found on this machine): the check every link makes first
/// ([`purlis_core::pools::before_cluster_link`]), said as the row draws it, then `link` where it
/// passes.
pub fn link_through(
    config: &Path,
    kubectl: &Kubectl,
    name: &str,
    link: impl FnOnce() -> Result<PoolLink, String>,
) -> Result<PoolLink, String> {
    use purlis_core::clusterpool::Refused;
    let now = crate::sandboxing::now_secs();
    match purlis_core::pools::before_cluster_link(config, kubectl, name, now) {
        Err(Refused::OperatorKeyChanged { .. }) => Ok(PoolLink::OperatorKeyChanged),
        Err(Refused::KeyChanged { .. }) => Ok(PoolLink::KeyChanged),
        Err(why) => Ok(PoolLink::Down {
            why: crate::devices::shown_safely(&why.to_string()),
        }),
        Ok(()) => link(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
