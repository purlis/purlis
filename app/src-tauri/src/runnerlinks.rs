// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How this desktop links to a pool's runner** (ADR 0078 §2 and §3, #2679): the runner kept
//! under the pool's name in `runners.json`, reached through the container preset
//! (`docker exec -i --user <uid>:<gid> <container> purlis bridge`), the container checked as it
//! was made before every connection, and linked with this desktop's link key against the key
//! pinned at the runner's pairing. Nothing here takes a name that is not kept
//! ([`purlis_core::runners::runner_for`]).
//!
//! The session host the window starts relays a window's link through it (`relay_to`,
//! [`relays_to`]).
//!
//! **A cluster pool's runner is reached through this machine's `kubectl`** (#3292,
//! [`ToARunner::of_cluster`]): `kubectl exec -i` into the pod its pairing named, pointed at the
//! pool's kubeconfig and context and handed no `KUBECONFIG` of this process's, after a check
//! before every connection that the cluster's Pool still names the operator key pinned as the
//! pool was added and that the operator still vouches for the pod and key the runner was paired
//! with ([`purlis_core::clusterpool::before_link`]). Either refused is told as a changed key, so
//! the window asks the person about it as it does for a Docker runner's.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::clusterpool::Kubectl;
use purlis_core::dockerpool::{Docker, Missing};
use purlis_core::pools::VOUCHED_NOW_WITHIN;
use purlis_core::profilestore::sign_in::callback::CARRIED_WITHIN;
use purlis_core::runners::{ClusterKept, ClusterPool, Kept};
use purlis_host::{CommandConnector, NotChecked};
use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};

/// What a link to one kept runner needs: its connector, this desktop's device id and key, and
/// the runner as it was pinned.
#[derive(Clone)]
pub struct ToARunner {
    connector: CommandConnector,
    device: String,
    key: LinkKey,
    pinned: Pinned,
    /// The pool it serves, named in what a link that is down says.
    pool: String,
    /// **How long this link waits for one answer**: its pool's "Longest wait for a runner's
    /// answer" as the link was made (#4470), so raising the limit moves it from the next link.
    answer: std::time::Duration,
    /// The pool's limits as the link was made: what a wait for an answer that runs out offers to
    /// raise it to (#8494).
    limits: purlis_core::poollimits::Chosen,
    /// Whether its link starts a suspended runner again ([`Self::of_kept_waking`]), as a test
    /// reads it.
    #[cfg(test)]
    wakes: bool,
}

/// Where this machine's runners are: its config home, its `docker` and the keyring its link
/// key is in.
#[derive(Clone)]
pub struct Machine {
    pub config: PathBuf,
    pub docker: Docker,
    pub keyring: Arc<dyn purlis_core::secrets::keyring::Store>,
}

impl Machine {
    /// This machine, as the window and its host find it: `config`, its `docker`, and this
    /// build's keyring.
    pub fn here(config: &Path) -> Result<Machine, String> {
        Ok(Machine {
            config: config.to_path_buf(),
            docker: docker()?,
            keyring: Arc::from(purlis_core::linkkey::this_builds_keyring(config)),
        })
    }

    /// This desktop on a link, its key as it is kept: never made here, so a key the keyring
    /// does not give is said rather than replaced with one no runner pinned.
    pub fn desktop(&self) -> Result<purlis_core::linkkey::Desktop, String> {
        purlis_core::linkkey::kept(&self.config, &*self.keyring)
    }

    /// **Whether the runner `kept`'s container runs**, as Docker says, writing when it ran as
    /// it is read (#3492, [`purlis_core::runnerhours::seen`]). What could not be written is
    /// said, and the answer stands.
    pub fn running(&self, kept: &Kept) -> Result<bool, purlis_core::dockerpool::Refused> {
        self.ran(kept).map(|ran| ran.running)
    }

    /// [`Self::running`], with when it last started and stopped.
    pub fn ran(
        &self,
        kept: &Kept,
    ) -> Result<purlis_core::dockerpool::Ran, purlis_core::dockerpool::Refused> {
        let ran = self
            .for_pool(kept.pool())
            .map_err(purlis_core::dockerpool::Refused)?
            .docker
            .ran(&kept.made)?;
        hours_seen(&self.config, kept, ran);
        Ok(ran)
    }

    /// This desktop as a pool is added: its key made where it keeps none.
    pub fn desktop_made(&self) -> Result<purlis_core::linkkey::Desktop, String> {
        purlis_core::linkkey::desktop(&self.config, &*self.keyring)
    }

    /// **This machine, its `docker` pointed at pool `pool`'s engine** (#6266): itself for a pool
    /// on this machine; for a pool on another machine, through its SSH forward, opened again
    /// where it dropped, once its engine answers with the pinned id. Refused in Pool setup's
    /// words where it doesn't.
    pub fn for_pool(&self, pool: &str) -> Result<Machine, String> {
        Ok(Machine {
            docker: purlis_core::sshroute::pool::docker_of_named(&self.config, &self.docker, pool)?,
            ..self.clone()
        })
    }
}

/// **`kept`'s container checked as it was made, and started again first where `wakes`** (#2051):
/// one whose sign-ins were carried off, or kept no more, is never started again, and when it ran
/// is written as it is read before its start, then its start (#3492). What a link and Pool setup's
/// Wake the runner both do.
pub fn checked_or_woken(
    docker: &Docker,
    config: &Path,
    kept: &Kept,
    wakes: bool,
) -> Result<(), purlis_core::dockerpool::Refused> {
    let wakes = wakes
        && purlis_core::runners::named(config, kept.name())
            .ok()
            .flatten()
            .is_some_and(|now| !now.carried);
    if !wakes {
        return docker.check(&kept.made);
    }
    docker.resumed(&kept.made).map(|resumed| {
        hours_seen(config, kept, resumed.before);
        if resumed.started
            && let Ok(ran) = docker.ran(&kept.made)
        {
            hours_seen(config, kept, ran);
        }
    })
}

/// Writes when `kept` ran, as Docker's `ran` says (#3492); what could not be written is said.
fn hours_seen(config: &Path, kept: &Kept, ran: purlis_core::dockerpool::Ran) {
    let now = crate::sandboxing::now_secs();
    if let Err(why) = purlis_core::runnerhours::seen(config, kept.pool(), kept.name(), ran, now) {
        tracing::warn!("purlis: {why}");
    }
}

impl ToARunner {
    /// The runner kept for `pool` on `machine`: only one this machine paired and keeps, and
    /// never one draining (#2749).
    #[cfg(test)]
    pub fn of(machine: &Machine, pool: &str) -> Result<ToARunner, String> {
        let kept = purlis_core::runners::runner_for(&machine.config, pool)
            .map_err(|why| why.to_string())?;
        ToARunner::of_kept(machine, &kept)
    }

    /// The runner `kept`, as `machine` keeps it: a draining one too, which keeps its chats
    /// until each ends (#2749).
    ///
    /// **A suspended runner is left as it is** (#2051): a check, a poll, an unpairing or a stop
    /// never wakes one; only the window's relayed link does ([`Self::of_kept_waking`]).
    pub fn of_kept(machine: &Machine, kept: &Kept) -> Result<ToARunner, String> {
        let desktop = machine.desktop()?;
        ToARunner::kept(kept, machine, desktop.into_identity(), false)
    }

    /// [`Self::of_kept`], **a suspended runner started again** as it is linked to (#2051): one a
    /// day without a link stopped its own container, which is checked as it was made before it
    /// starts. The window's relayed link alone: its chats are what the person asked for.
    pub fn of_kept_waking(machine: &Machine, kept: &Kept) -> Result<ToARunner, String> {
        let desktop = machine.desktop()?;
        ToARunner::kept(kept, machine, desktop.into_identity(), true)
    }

    /// Whether its link starts a suspended runner again ([`Self::of_kept_waking`]).
    #[cfg(test)]
    pub fn wakes(&self) -> bool {
        self.wakes
    }

    fn kept(
        kept: &Kept,
        machine: &Machine,
        desktop: Identity,
        resumes: bool,
    ) -> Result<ToARunner, String> {
        // A pool on another machine is reached through its own SSH forward (#6266): each run of
        // `docker` for it is pointed at the forward's socket, which the check before every
        // connection opens again where it dropped, its engine checked against the pin first
        // (ADR 0123 §8). A dropped forward drops the link, and the reconnect comes back here.
        // A Podman pool's runs are Podman's own client's, and its check reads its runtime config
        // there over the pinned SSH (#6269); a pool over Docker's TLS API is pointed at its route
        // (#6267): the same `docker` the pool's other runs are given.
        // Where it can't be pointed there the link is refused: never this machine's engine.
        let remote = purlis_core::sshroute::pool::is_remote(&machine.config, kept.pool());
        let local = machine.docker.clone();
        let docker = purlis_core::sshroute::pool::docker_for_kept_link(
            &machine.config,
            &local,
            kept.pool(),
        )?;
        // A runner made before names carried a desktop's tag is adopted at its next link (#7192):
        // its container renamed, so another desktop on the engine takes a name of its own. A
        // refusal leaves it as it is, and the link goes on by the container's id.
        let adopted =
            purlis_core::pools::adopt_at_link(&machine.config, &docker, kept, &desktop.device)
                .unwrap_or_else(|why| {
                    tracing::warn!("purlis: runner {} was not adopted: {why}", kept.name());
                    kept.clone()
                });
        let kept = &adopted;
        let made = kept.made.clone();
        let checking = docker.clone();
        let preparing = docker.clone();
        let forwarding = remote.then(|| (local, kept.pool().to_owned()));
        let (config, of) = (machine.config.clone(), kept.clone());
        let connector = CommandConnector::checked(
            docker.program().to_path_buf(),
            made.connect_args(),
            // The container is checked as it was made before every connection (ADR 0078 as
            // amended 2026-10-17, item 2): anything else refuses the link and runs nothing.
            Arc::new(move || {
                // The `docker` the engine's check went through checks the container too: on a
                // cold link it hands on the daemon's options its `docker info` read (#7862).
                let through;
                let checking = match &forwarding {
                    Some((local, pool)) => {
                        // A machine that answers and refuses is not dialled again on a timer
                        // (#7187): the link says why once, and Check pool says what changed.
                        through = purlis_core::sshroute::pool::docker_of_named_in_state(
                            &config, local, pool,
                        )
                        .map_err(|(why, state)| not_checked_as(why, state))?;
                        &through
                    }
                    None => &checking,
                };
                let checked = checked_or_woken(checking, &config, &of, resumes);
                // A refusal of a container Docker no longer lists is a runner removed outside
                // purlis, never linked to again on its own (#4149).
                // On another engine it may be there still: the link keeps trying, so it comes
                // back once Docker points back (#4166).
                checked.map_err(|why| match checking.missing(&made, of.engine.as_deref()) {
                    Ok(Some(Missing::Removed(gone))) => NotChecked::Gone(gone_said(&of, gone)),
                    Ok(Some(Missing::OnAnotherEngine)) => {
                        NotChecked::Unreachable(on_another_engine_said(&of))
                    }
                    _ => NotChecked::Unreachable(why.0),
                })
            }),
        )
        // Each run of `docker exec` is given what every run of `docker` is: a checked copy of
        // Docker's settings and the engine pinned (#2752).
        .preparing(Arc::new(move || {
            let (env, cleared, held) = preparing.prepared().map_err(|why| why.0)?.into_parts();
            Ok(purlis_host::Prepared { env, cleared, held })
        }))
        .within(CHECK_WITHIN);
        let limits = purlis_core::runners::chosen_limits_of(&machine.config, kept.pool())
            .unwrap_or_default();
        Ok(ToARunner {
            connector,
            device: desktop.device,
            key: desktop.key,
            pinned: kept.pinned.clone(),
            pool: kept.pool().to_owned(),
            answer: purlis_core::runners::answer_wait_in(&limits),
            limits,
            #[cfg(test)]
            wakes: resumes,
        })
    }

    /// **The cluster pool `pool`'s runner `kept`**, as this machine keeps it under `config`,
    /// reached through `kubectl` (#3292). Linking to it never starts anything: a claim's runner
    /// is the cluster's to run.
    pub fn of_cluster(
        config: &Path,
        kubectl: &Kubectl,
        pool: &ClusterPool,
        kept: &ClusterKept,
    ) -> Result<ToARunner, String> {
        let keyring = purlis_core::linkkey::this_builds_keyring(config);
        let desktop = purlis_core::linkkey::kept(config, &*keyring)?.into_identity();
        let checking = (
            config.to_path_buf(),
            kubectl.clone(),
            kept.link_name(),
            kept.reached(),
        );
        let kubectl = pool.kubectl(kubectl);
        let preparing = kubectl.clone();
        let connector = CommandConnector::checked(
            kubectl.program().to_path_buf(),
            // In its requester's own runner namespace, which every statement it is linked on
            // names (#2055).
            kubectl.connect_args(
                &purlis_core::clusterpool::runner_namespace(&kept.claimed.requester),
                &kept.pod,
            ),
            // Before every connection: the pin as it is kept now, followed through a roll and
            // kept again, and the runner vouched for (#3305), still the one this link is for.
            Arc::new(move || {
                let (config, kubectl, name, reached) = &checking;
                let now = crate::sandboxing::now_secs();
                purlis_core::pools::before_cluster_link_to(config, kubectl, name, reached, now)
                    .map_err(not_checked)
            }),
        )
        // Each run of `kubectl exec` is given what every run of this kubectl is (#3292).
        .preparing(Arc::new(move || {
            let (env, cleared) = preparing.environment();
            Ok(purlis_host::Prepared {
                env,
                cleared,
                held: Box::new(()),
            })
        }));
        let limits =
            purlis_core::runners::chosen_limits_of(config, pool.name()).unwrap_or_default();
        Ok(ToARunner {
            connector,
            device: desktop.device,
            key: desktop.key,
            pinned: kept.pinned.clone(),
            pool: pool.name().to_owned(),
            answer: purlis_core::runners::answer_wait_in(&limits),
            limits,
            #[cfg(test)]
            wakes: false,
        })
    }

    /// A link kept to the runner for as long as what it answers is held
    /// ([`hostlink::keep_linked`]).
    ///
    /// **Try now forgets what the forward remembers of its failure** (#7187): a click dials
    /// at once, and the 5 to 120 second wait is for purlis's own tries only.
    pub fn keep(&self) -> hostlink::Links {
        let pool = self.pool.clone();
        let links = hostlink::keep_linked(
            self.connector.clone(),
            Handshake::THIS_BUILD,
            Identity {
                device: self.device.clone(),
                key: self.key.clone(),
            },
            self.pinned.clone(),
            Liveness::default(),
        )
        .with_try_now(move || purlis_core::sshroute::pool::try_now(&pool));
        // Where it stands, for `purlis pool status` and the status bar (#7865).
        crate::poolstatus::kept().keeping(&self.pool, &links);
        links
    }
}

/// **A runner removed outside purlis, in words a person reads** (#4149): and whether its home
/// volume, and with it its sign-ins and kept work, went too.
pub fn gone_said(kept: &Kept, gone: purlis_core::dockerpool::Gone) -> String {
    let home = if gone.home_kept {
        "its home volume is still there, and a runner made again takes its sign-ins"
    } else {
        "its home volume went too, and with it the sign-ins kept there"
    };
    format!(
        "pool {}'s runner {} was removed outside purlis: Docker has no container {}; {home}",
        kept.pool(),
        kept.name(),
        kept.made.container.short()
    )
}

/// **A runner made on another engine than Docker reaches now, in words a person reads** (#4166).
pub fn on_another_engine_said(kept: &Kept) -> String {
    format!(
        "Docker points at another engine than the one pool {}'s runner {} was made on; point \
         Docker back at that engine",
        kept.pool(),
        kept.name()
    )
}

/// **A forward's failure, said to the link by the state it puts the pool in** (#7187): a
/// machine that does not answer is tried again; one that answers and refuses, or whose key or
/// engine changed, is not.
pub fn not_checked_as(
    why: String,
    state: purlis_core::sshroute::connect::RemoteState,
) -> NotChecked {
    use purlis_core::sshroute::connect::RemoteState;
    match state {
        RemoteState::HostKeyChanged => NotChecked::HostKeyChanged(why),
        state if state.retries() => NotChecked::Unreachable(why),
        _ => NotChecked::Refused(why),
    }
}

/// **A cluster runner's check, said to the link** (#3292): a changed runner key or a changed
/// cluster operator key is a changed key, which the window asks the person about.
pub fn not_checked(why: purlis_core::clusterpool::Refused) -> NotChecked {
    use purlis_core::clusterpool::Refused;
    match why {
        Refused::KeyChanged { .. } | Refused::OperatorKeyChanged { .. } => {
            NotChecked::KeyChanged(why.to_string())
        }
        Refused::NotVouched(_) | Refused::WaitRanOut(_) | Refused::Other(_) => {
            NotChecked::Unreachable(why.to_string())
        }
    }
}

/// **The cluster runner a link that names `name` reaches** (#3292): the runner of the cluster
/// pool `name`, or `<pool>/<runner>` naming that same one. `None` where no cluster pool is
/// called so, for a Docker pool's name to be looked up instead.
pub fn cluster_reached(
    config: &Path,
    name: &str,
) -> Result<Option<(ClusterPool, ClusterKept)>, String> {
    let (pool, runner) = name.split_once('/').unwrap_or((name, name));
    // A chat's own fresh runner, named whole (#3709).
    if runner.starts_with("fresh-") {
        return purlis_core::runners::cluster_runner_for(config, name)
            .map_err(|why| why.to_string());
    }
    match purlis_core::runners::cluster_runner_for(config, pool).map_err(|why| why.to_string())? {
        Some((pool, kept)) if kept.name == runner => Ok(Some((pool, kept))),
        Some(_) => Err(format!(
            "cluster pool {pool} has no runner {runner} on this machine, so nothing was reached"
        )),
        None => Ok(None),
    }
}

/// **Whether pool `pool`'s runner runs now**, read without waking it (#8485): a Docker runner's
/// container runs, or a cluster runner is not idle. A restart asks a pool no chat came back on
/// only where it does, since a link starts a suspended runner (#2051) and waits on an idle one.
/// `false` where that cannot be read.
pub fn runs_now(config: &Path, pool: &str) -> bool {
    match cluster_reached(config, pool) {
        Ok(Some((cluster, kept))) => {
            return crate::clusterpools::kubectl(config).is_ok_and(|kubectl| {
                a_cluster_runner_runs(
                    &cluster.kubectl(&kubectl),
                    &kept.claimed.namespace,
                    &kept.claimed.name,
                )
            });
        }
        Ok(None) => {}
        Err(_) => return false,
    }
    let Ok(kept) = purlis_core::runners::runner_for(config, pool) else {
        return false;
    };
    // A pool on this machine asks its own engine, whose inspect is held to `READS_WITHIN`: a
    // Docker still starting after the restart is waited for, as it always was.
    if !purlis_core::sshroute::pool::is_remote(config, pool) {
        return docker()
            .and_then(|here| purlis_core::sshroute::pool::docker_of_named(config, &here, pool))
            .is_ok_and(|docker| matches!(docker.running(&kept.made), Ok(true)));
    }
    let (config, pool) = (config.to_path_buf(), pool.to_owned());
    a_remote_docker_runner_runs(
        move || {
            docker().and_then(|here| {
                purlis_core::sshroute::pool::docker_of_named(&config, &here, &pool)
            })
        },
        kept.made,
    )
}

/// [`runs_now`] for the Docker runner made as `made` on another machine, on the engine `reach`
/// answers: **held to [`VOUCHED_NOW_WITHIN`]** (#8519), as a cluster runner's check is
/// ([`a_cluster_runner_runs`]). Its pool is reached through its forward, which opens, checks the
/// pin and looks for why it failed, each with a wait of its own, so the whole check is held to
/// one time rather than each step. An engine that does not answer in it counts as a runner that
/// does not run, so it is not asked, and a restart's put back does not wait on it.
///
/// **The check is let go of, not ended**, once its time is up: it goes on, on a thread of its
/// own, until its own waits end. A forward it opens late is the pool's one forward, held as any
/// reach's is, so the pool's next reach uses it rather than opening another.
pub(crate) fn a_remote_docker_runner_runs(
    reach: impl FnOnce() -> Result<Docker, String> + Send + 'static,
    made: purlis_core::dockerpool::Made,
) -> bool {
    let (answer, answered) = std::sync::mpsc::channel();
    let asked = std::thread::Builder::new()
        .name("purlis-runs-now".into())
        .spawn(move || {
            let runs = reach().is_ok_and(|docker| matches!(docker.running(&made), Ok(true)));
            let _ = answer.send(runs);
        });
    if let Err(why) = asked {
        tracing::warn!("purlis: whether a runner runs could not be checked: {why}");
        return false;
    }
    answered.recv_timeout(VOUCHED_NOW_WITHIN).unwrap_or(false)
}

/// [`runs_now`] for the cluster runner of Claim `namespace`/`name`, through `kubectl`: **held to
/// [`VOUCHED_NOW_WITHIN`]** (#8508), as every kubectl read before a link is, and as a remote
/// Docker runner's whole check is ([`a_remote_docker_runner_runs`]). A cluster that does not
/// answer in it counts as a runner that does not run, so it is not asked, and a restart's put
/// back does not wait on it.
pub(crate) fn a_cluster_runner_runs(kubectl: &Kubectl, namespace: &str, name: &str) -> bool {
    let kubectl = kubectl.clone().within(VOUCHED_NOW_WITHIN);
    matches!(kubectl.is_idle(namespace, name), Ok(false))
}

/// **The draining runners of `pool` a window's restart asks for the chats it left** (#4271), each
/// as `<pool>/<runner>`. Only one that runs: a link wakes a suspended runner (#2051), which holds
/// no chat. None whose drain began, which takes no link or has no chat left. Why, for one that
/// can't be told, which says nothing of the chats it may run (#4590).
///
/// **Asked of the pool's own engine** (#6266, 2026-11-26), as the drain asks it: a pool on another
/// machine is reached through its forward, and this machine's Docker answers *No such container*
/// for each of its runners, which made every fetch of the pool fail and so no draining runner of
/// it ever go.
pub fn draining_to_ask(config: &Path, pool: &str) -> Vec<Result<String, String>> {
    // None of that pool drains: a machine with no Docker has nothing to say of it.
    if purlis_core::runners::draining(config)
        .is_ok_and(|draining| draining.iter().all(|kept| kept.pool() != pool))
    {
        return Vec::new();
    }
    let docker =
        docker().and_then(|here| purlis_core::sshroute::pool::docker_of_named(config, &here, pool));
    match docker {
        Ok(docker) => draining_to_ask_on(&docker, config, pool),
        Err(why) => vec![Err(why)],
    }
}

/// [`draining_to_ask`], through `docker`: **each runner checked at once** (2026-11-26), so a slow
/// or gone one adds its own wait, never the sum of all of theirs, to the restart, fetch or record
/// that asks.
pub(crate) fn draining_to_ask_on(
    docker: &Docker,
    config: &Path,
    pool: &str,
) -> Vec<Result<String, String>> {
    let draining = match purlis_core::runners::draining(config) {
        Ok(draining) => draining,
        Err(why) => return vec![Err(why.to_string())],
    };
    let asked: Vec<Kept> = draining
        .into_iter()
        .filter(|kept| kept.pool() == pool)
        .filter(|kept| !kept.unpaired && !kept.carried && !kept.carry_failed)
        .collect();
    std::thread::scope(|scope| {
        let checks: Vec<_> = asked
            .iter()
            .map(|kept| (kept, scope.spawn(|| docker.running(&kept.made))))
            .collect();
        checks
            .into_iter()
            .filter_map(|(kept, check)| match check.join() {
                Ok(Ok(true)) => Some(Ok(format!("{}/{}", kept.pool(), kept.name()))),
                Ok(Ok(false)) => None,
                Ok(Err(why)) => Some(Err(why.to_string())),
                Err(_) => Some(Err(format!(
                    "whether runner {} runs could not be read",
                    kept.name()
                ))),
            })
            .collect()
    })
}

/// This machine's `docker`, where the window's `PATH` or Docker's installers put it.
pub fn docker() -> Result<Docker, String> {
    let path = purlis_core::envvar::var("PATH");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    Docker::on_this_machine(path.as_deref(), home.as_deref()).map_err(|why| why.0)
}

/// **What the session host the window starts relays a window's link with** (`relay_to`, 1.33):
/// a link kept to the runner of the pool the window names, read from `config_root` as each
/// `relay_to` is taken, so a pool added or removed since is as it is now.
pub fn relays_to(config_root: PathBuf) -> purlis_host::RelaysTo {
    let docker = {
        let config_root = config_root.clone();
        relaying(move || Machine::here(&config_root))
    };
    // A cluster pool's runner, through kubectl (#3292); a Docker pool's otherwise.
    Arc::new(move |pool: &str| {
        let (cluster, kept) = match reaches(&config_root, pool)? {
            Reaches::Cluster(cluster) => *cluster,
            Reaches::Docker(_) => return docker(pool),
        };
        let to = ToARunner::of_cluster(
            &config_root,
            &crate::clusterpools::kubectl(&config_root)?,
            &cluster,
            &kept,
        )?;
        let resolved = kept.reached();
        Ok((Arc::new(move || to.keep()) as purlis_host::Keep, resolved))
    })
}

/// **The runner a link that names `name` reaches** (#3292, #2865, #8734): a cluster pool's
/// runner, or a chat's own, where one is kept under that name, and a Docker pool's runner
/// otherwise ([`purlis_core::runners::reachable`]). What [`relays_to`] relays a link to, and what
/// a chat's forge route on that runner is made for (`forgeroute::pairings::pool_runner_of`), so
/// the two never disagree.
pub fn reaches(config: &Path, name: &str) -> Result<Reaches, String> {
    match cluster_reached(config, name)? {
        Some((cluster, kept)) => Ok(Reaches::Cluster(Box::new((cluster, kept)))),
        None => docker_reaches(config, name).map(|kept| Reaches::Docker(Box::new(kept))),
    }
}

/// What [`reaches`] answers.
pub enum Reaches {
    Cluster(Box<(ClusterPool, ClusterKept)>),
    Docker(Box<Kept>),
}

impl Reaches {
    /// The name a link to it reports, with the key it was pinned with.
    pub fn reached(&self) -> String {
        match self {
            Reaches::Cluster(cluster) => cluster.1.reached(),
            Reaches::Docker(kept) => kept.reached(),
        }
    }
}

/// A Docker pool's runner a link that names `name` reaches ([`reaches`]).
fn docker_reaches(config: &Path, name: &str) -> Result<Kept, String> {
    purlis_core::runners::reachable(config, name)
        .map(|(kept, _)| kept)
        .map_err(|why| why.to_string())
}

/// [`relays_to`], on the machine `machine` answers as each `relay_to` is taken.
pub fn relaying(
    machine: impl Fn() -> Result<Machine, String> + Send + Sync + 'static,
) -> purlis_host::RelaysTo {
    Arc::new(move |pool: &str| {
        let machine = machine()?;
        // A pool's runner, or one of its runners that drains (`<pool>/<runner>`, #2865).
        let kept = docker_reaches(&machine.config, pool)?;
        // A runner of another version than this desktop's is said, every time (#2749), unless it
        // keeps this build's runner contract, as a runner an update kept does (#10066).
        if let Some(behind) = behind(&machine, &kept) {
            tracing::warn!("purlis: pool {pool}: {behind}");
        }
        // With the key the link is pinned to, so the window knows the runner by the key it was
        // proved with (#8734).
        let resolved = kept.reached();
        let to = ToARunner::of_kept_waking(&machine, &kept)?;
        // Only ever this runner: a pool moved after an update, or a runner made again, leaves this
        // link where it was until it ends (#4168), and what comes next is relayed anew to the
        // runner kept then.
        Ok((Arc::new(move || to.keep()) as purlis_host::Keep, resolved))
    })
}

/// **Asks for a cluster pool's idle runner to run again** (#3980), as a chat starts on it, and
/// answers how long that start waits for it (#4403). A Docker pool's runner is started by its link,
/// and asks nothing here: its link's own check waits for its start.
pub fn runs_again(config_root: PathBuf) -> purlis_host::RunsAgain {
    Arc::new(move |pool: &str| {
        let Ok(Some((_, kept))) = cluster_reached(&config_root, pool) else {
            return None;
        };
        let kubectl = crate::clusterpools::kubectl(&config_root).ok()?;
        purlis_core::pools::run_cluster_runner_again(&config_root, &kubectl, &kept.link_name())
    })
}

/// **Every runner this machine keeps, as the session host's kill switch reaches them** (#2051,
/// ADR 0078 §7): each `<pool>/<runner>` kept under `config_root`, a draining one among them, with
/// a link kept to it as a relayed window's is, or why there is none. Read as each stop is sent.
pub fn every_runner(config_root: PathBuf) -> purlis_host::EveryRunner {
    Arc::new(move || {
        let kept = match purlis_core::runners::read(&config_root) {
            Ok(kept) => kept,
            Err(why) => {
                tracing::warn!("purlis: the runners this machine keeps could not be read: {why}");
                return Vec::new();
            }
        };
        let machine = Machine::here(&config_root);
        // A cluster pool's runner, through kubectl (#3292): nothing of it is suspended here.
        let clusters = cluster_runners_to_stop(&config_root);
        kept.iter()
            .filter_map(|kept| {
                let name = format!("{}/{}", kept.pool(), kept.name());
                let keep = match &machine {
                    Err(why) => Err(why.clone()),
                    Ok(machine) => match machine.running(kept) {
                        // Suspended: nothing runs there, and it is not woken to be stopped. A
                        // link made to it later carries the stop first while this machine is
                        // stopped.
                        Ok(false) => return None,
                        Ok(true) => ToARunner::of_kept(machine, kept),
                        Err(why) => Err(why.0),
                    },
                }
                .map(|to| Arc::new(move || to.keep()) as purlis_host::Keep);
                Some((name, keep))
            })
            .chain(clusters)
            .collect()
    })
}

/// Every cluster pool's runner kept under `config_root`, as the kill switch reaches it (#3292).
fn cluster_runners_to_stop(config_root: &Path) -> Vec<(String, Result<purlis_host::Keep, String>)> {
    let pools = purlis_core::runners::cluster_pools(config_root).unwrap_or_default();
    let mut kept = purlis_core::runners::cluster_runners(config_root).unwrap_or_default();
    // Each chat's own runner too (#3818).
    kept.extend(purlis_core::runners::fresh_runners(config_root).unwrap_or_default());
    let kubectl = crate::clusterpools::kubectl(config_root);
    kept.iter()
        .filter_map(|kept| {
            let pool = pools.iter().find(|pool| pool.name() == kept.name)?;
            let keep = kubectl
                .clone()
                .and_then(|kubectl| ToARunner::of_cluster(config_root, &kubectl, pool, kept))
                .map(|to| Arc::new(move || to.keep()) as purlis_host::Keep);
            Some((format!("{}/{}", pool.name(), kept.runner_name()), keep))
        })
        .collect()
}

/// **Which runner the session host the window starts relays to drains** (#2865): one reached as
/// `<pool>/<runner>`, which keeps its chats and starts no new one. Read from `config_root` as
/// each `relay_to` is taken.
pub fn drains_to(config_root: PathBuf) -> purlis_host::DrainsTo {
    Arc::new(move |name: &str| drains(&config_root, name))
}

/// **Whether the runner `<pool>/<runner>` kept under `config_root` takes no new chat** (#2865):
/// only a runner of that pool kept here and not draining takes one. A file that cannot be read,
/// a runner not kept, a name of another shape and one that drains all refuse it.
fn drains(config_root: &Path, name: &str) -> bool {
    let Some((pool, runner)) = name.split_once('/') else {
        return true;
    };
    // A cluster pool's one runner never drains (#3292).
    if let Ok(clusters) = purlis_core::runners::cluster_runners(config_root)
        && clusters
            .iter()
            .any(|kept| kept.name == pool && kept.name == runner)
    {
        return false;
    }
    // Nor does a chat's own runner: it ends with its chat (#3709).
    if let Ok(fresh) = purlis_core::runners::fresh_runners(config_root)
        && fresh.iter().any(|kept| kept.link_name() == name)
    {
        return false;
    }
    match purlis_core::runners::read(config_root) {
        Ok(kept) => !kept
            .iter()
            .any(|kept| kept.pool() == pool && kept.name() == runner && !kept.draining),
        Err(_) => true,
    }
}

/// **What this desktop's version is**, as its own `purlis --version` would say it: the
/// version its release stamped it with (#2749).
pub fn desktop_version() -> &'static str {
    purlis_core::adopt::release_version()
}

/// **How `kept`'s version stands against this desktop's** (#2749), in a sentence, where it is
/// another, or could not be read; `None` where it is this desktop's own, or another whose image
/// says this build's runner contract, which an update keeps and purlis drives as its own
/// (#10066).
pub fn behind(machine: &Machine, kept: &Kept) -> Option<String> {
    how_it_stands(
        kept.name(),
        version_of(machine, kept),
        || contract_of(machine, kept),
        desktop_version(),
    )
}

/// **[`behind`]'s answer for runner `name`**, whose purlis is `theirs` and whose image says the
/// runner contract `contract` asks, where this desktop runs `ours`. The contract is asked only of
/// a runner of another version.
fn how_it_stands(
    name: &str,
    theirs: Result<String, String>,
    contract: impl FnOnce() -> Option<String>,
    ours: &str,
) -> Option<String> {
    match theirs {
        Ok(theirs) if theirs == ours => None,
        Ok(_) if contract().is_some_and(|said| said == purlis_core::runnerimage::contract()) => {
            None
        }
        Ok(theirs) => Some(format!(
            "runner {name} runs purlis {theirs}, and this desktop runs {ours}"
        )),
        Err(why) => Some(format!(
            "runner {name}'s version could not be read, so it may not run this desktop's {ours}: \
             {why}"
        )),
    }
}

/// **The runner contract `kept`'s image says** (#10066), read once for each image and kept for
/// the rest of this run, as [`version_of`] is: an image by digest says one. `None` where it says
/// none, or could not be asked.
fn contract_of(machine: &Machine, kept: &Kept) -> Option<String> {
    let image = kept.made.runner.image();
    once_for("runner contract", image.as_str(), || {
        let said = machine
            .for_pool(kept.pool())?
            .docker
            .runner_contract(image)
            .map_err(|why| why.0)?;
        Ok(said.unwrap_or_default())
    })
    .ok()
    .filter(|said| !said.is_empty())
}

/// **The version `kept`'s runner runs**, read once for each container and image and kept for the
/// rest of this run (#2749): a container runs one image by digest, so what it says does not
/// change, and a link need not ask it again. What could not be read is asked again next time.
pub fn version_of(machine: &Machine, kept: &Kept) -> Result<String, String> {
    once_for(
        kept.made.container.as_str(),
        kept.made.runner.image().as_str(),
        || {
            machine
                .for_pool(kept.pool())?
                .docker
                .version_of(&kept.made)
                .map_err(|why| why.0)
        },
    )
}

/// What `read` says of the container `container` of `image`, read the first time it answers
/// and kept from then on; one that could not be read is read again next time.
fn once_for(
    container: &str,
    image: &str,
    read: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};
    static READ: Mutex<Option<HashMap<(String, String), String>>> = Mutex::new(None);
    let key = (container.to_owned(), image.to_owned());
    let kept = READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|read| read.get(&key).cloned());
    if let Some(kept) = kept {
        return Ok(kept);
    }
    let version = read()?;
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key, version.clone());
    Ok(version)
}

/// **How many chats still run on the runner `to`** (#2749, #2865): what a draining runner waits
/// on before it is removed. One link, made and let go of; a runner that does not answer is not
/// known to be idle.
pub fn chats_on(to: &ToARunner) -> Result<u32, String> {
    count_of(listed(to))
}

/// **How many programs a runner's list holds that have not ended**, or why there is no list, in
/// words shown safely (#2052): what the drain and the removal of a pool say.
pub fn count_of(
    listed: Result<Vec<crate::devices::ListedProgram>, crate::dockerpools::PoolLink>,
) -> Result<u32, String> {
    use crate::dockerpools::PoolLink;
    match listed {
        Ok(listed) => Ok(
            u32::try_from(listed.iter().filter(|program| !program.ended).count())
                .unwrap_or(u32::MAX),
        ),
        Err(
            PoolLink::Down { why } | PoolLink::Refused { why } | PoolLink::HostKeyChanged { why },
        ) => Err(crate::devices::shown_safely(&why)),
        Err(PoolLink::KeyChanged) => {
            Err("the runner answered with another key than the one pinned for it".to_owned())
        }
        Err(PoolLink::OperatorKeyChanged) => Err(
            "the cluster now names another cluster operator key than the one pinned for it"
                .to_owned(),
        ),
        Err(PoolLink::Suspended) => Err("the runner is suspended".to_owned()),
        Err(PoolLink::Removed { .. }) => Err("the runner was removed outside purlis".to_owned()),
        Err(PoolLink::OnAnotherEngine) => {
            Err("Docker points at another engine than the one the runner was made on".to_owned())
        }
        Err(PoolLink::PinChanged { change }) => Err(change.said),
        Err(PoolLink::Linked) => Err("the runner did not list".to_owned()),
    }
}

/// **Runs `then` on the first link to `to`**, on a runtime of its own, waiting at most its pool's
/// wait for an answer for `then`: a link that is up, or why there is none. Where that wait runs
/// out it says so as a start does, and offers to raise it ([`answer_late`], #8494).
fn on_one_link<T>(
    to: &ToARunner,
    then: impl AsyncFnOnce(
        Result<purlis_session_protocol::session::Client, hostlink::Down>,
    ) -> Result<T, String>,
) -> Result<T, String> {
    on_one_link_within(to, HeldTo::ThePoolsWait, then)
}

/// **What a link's `then` is held to** (#8494): the pool's wait for one answer, which offers to
/// be raised where it runs out, or a wait of purlis's own, which says [`LATE`] and offers
/// nothing, since raising the limit would not move it.
#[derive(Debug, Clone, Copy)]
enum HeldTo {
    ThePoolsWait,
    Ours(std::time::Duration),
}

/// [`on_one_link`], waiting as `held` says for `then`.
fn on_one_link_within<T>(
    to: &ToARunner,
    held: HeldTo,
    then: impl AsyncFnOnce(
        Result<purlis_session_protocol::session::Client, hostlink::Down>,
    ) -> Result<T, String>,
) -> Result<T, String> {
    let to = to.clone();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|why| format!("the link could not be started: {why}"))?;
    runtime.block_on(async move {
        let step = purlis_session_protocol::steps::begin_in(
            purlis_session_protocol::steps::Name::FirstLink,
            &to.pool,
        );
        // The link's task is begun inside the step, so what it runs names it its parent.
        let mut links = step.inside(|| to.keep());
        // A link made anew: the connector's check of the container, `docker exec` of the
        // runner's `purlis bridge`, and the handshake, all within this.
        let linked = tokio::time::timeout(FIRST_LINK_WITHIN, links.next())
            .await
            .map_err(|_| LATE.to_owned())?;
        let client = match linked {
            Some(hostlink::Linked::Up(link)) => {
                step.done();
                Ok(purlis_session_protocol::session::Client::new(*link).0)
            }
            Some(hostlink::Linked::Down(down)) => Err(with_a_way_on(&to.pool, down)),
            None => return Err("the link to the runner ended".to_owned()),
        };
        let within = match held {
            HeldTo::ThePoolsWait => to.answer,
            HeldTo::Ours(within) => within,
        };
        tokio::time::timeout(within, then(client))
            .await
            .map_err(|_| match held {
                HeldTo::ThePoolsWait => answer_late(&to.pool, &to.limits, to.answer),
                HeldTo::Ours(_) => LATE.to_owned(),
            })?
    })
}

/// **A link that is down, with where the person looks next** (finding of 2026-11-17): a runner
/// that answers with another key is paired anew; one gone for good already says what to do; any
/// other is checked in Pool setup, which says what it finds.
fn with_a_way_on(pool: &str, mut down: hostlink::Down) -> hostlink::Down {
    if down.gone {
        return down;
    }
    let way_on = if down.host_key_changed {
        format!("Check pool {pool} in Pool setup, and trust it again if the change is expected")
    } else if down.key_changed {
        format!("To pair it again, remove pool {pool} in Pool setup and add it again")
    } else {
        format!("Check pool {pool} in Pool setup")
    };
    down.why = format!("{}. {way_on}", down.why.trim_end_matches('.'));
    down
}

/// **Takes this desktop out of the runner's peers over a link of its own** (`unpair`, 1.25), as
/// the person removes the pool: `Ok` once the runner answered, or why not. A runner that cannot
/// be linked, or whose key changed, is not unpaired; its peers go with its home volume.
pub fn unpair(to: &ToARunner) -> Result<(), String> {
    on_one_link(to, async |linked| match linked {
        Ok(client) => client.unpair().await.map_err(|why| why.to_string()),
        Err(down) => Err(down.why),
    })
    // What the removal says of it: shown safely, as every pool surface shows such words.
    .map_err(|why| crate::devices::shown_safely(&why))
}

/// What a runner listed: every repository it holds, and what it could not look through.
pub type Held = (Vec<purlis_core::codelink::held::Held>, Vec<String>);

/// **Every repository the runner `to` holds in the projects it keeps**, with what it could not
/// look through, as a draining runner is checked before it goes (ruled 2026-11-07): one link,
/// waiting as long as a fresh runner's proof does for the list. `None` from a runner too old to
/// list them (before 1.69), which a drain lets go of as it did before. Why not, shown safely,
/// where it did not list.
pub fn repos_held_on(to: &ToARunner) -> Result<Option<Held>, String> {
    use purlis_session_protocol::session::{Answer, Command, KNOWS_REPOS_HELD};
    let within = purlis_core::codelink::held::LOOK_WITHIN + to.answer;
    on_one_link_within(to, HeldTo::Ours(within), async |linked| {
        let client = linked.map_err(|down| down.why)?;
        if client.version() < KNOWS_REPOS_HELD {
            return Ok(None);
        }
        match client.call(Command::ReposHeld).await {
            Ok(Answer::ReposHeld { repos, unread }) => {
                Ok(Some((crate::runnercode::held_of(repos), unread)))
            }
            Ok(_) => Err("the runner did not say which repositories it holds".to_owned()),
            Err(why) => Err(refused_by_the_runner(&why)),
        }
    })
    .map_err(|why| crate::devices::shown_safely(&why))
}

/// **Which of `wants` the successor `to` is free to be seeded with** (#9359, D13): its host's
/// order of each repository is asked first, so one it takes a send of now (`busy`) or holds
/// already is left out. A successor that cannot be asked takes no send of ours, so all are named:
/// the seed leaves alone what is there, and publishes by one rename.
#[cfg(unix)]
pub fn free_to_seed(
    to: &ToARunner,
    wants: Vec<purlis_core::codelink::Want>,
) -> Vec<purlis_core::codelink::Want> {
    use purlis_session_protocol::session::{Answer, BUSY, Command};
    let within = purlis_core::codelink::held::LOOK_WITHIN + to.answer;
    let asked = on_one_link_within(to, HeldTo::Ours(within), async |linked| {
        let client = linked.map_err(|down| down.why)?;
        let mut free = Vec::new();
        for want in &wants {
            client
                .hold_project(&want.project, "")
                .await
                .map_err(|why| refused_by_the_runner(&why))?;
            let held = client
                .call(Command::HeadsHeld {
                    project: want.project.clone(),
                    repo: want.repo.clone(),
                    waits: true,
                })
                .await;
            let taken = match held {
                Ok(Answer::Code { heads, .. }) => !heads.is_empty(),
                Err(purlis_session_protocol::session::CallError::Refused(refusal)) => {
                    refusal.code == BUSY
                }
                _ => false,
            };
            if !taken {
                free.push(want.clone());
            }
        }
        Ok(free)
    });
    asked.unwrap_or_else(|why| {
        tracing::warn!(
            step = "code_seed",
            "purlis: the successor was not asked what it takes now: {}",
            crate::devices::shown_safely(&why)
        );
        wants.clone()
    })
}

/// **What the runner `to` holds that no fetch brings here** (ruled 2026-11-07), in sentences,
/// each project found among those this machine knows in `config`
/// ([`purlis_core::pools::left_beyond_a_fetch`]). Why, where it did not list.
pub fn left_on(to: &ToARunner, config: &std::path::Path) -> Result<Vec<String>, String> {
    left_of(
        repos_held_on(to)?,
        |held, unread| purlis_core::pools::left_beyond_a_fetch(config, held, unread),
        || left_on_a_runner_that_cannot_list(config, &to.pool),
    )
}

/// What `prove` finds of what a runner `listed`, or, from a runner too old to list what it holds,
/// what `unlisted` says may be on it.
pub(crate) fn left_of(
    listed: Option<Held>,
    prove: impl FnOnce(&[purlis_core::codelink::held::Held], &[String]) -> Result<Vec<String>, String>,
    unlisted: impl FnOnce() -> Result<Vec<String>, String>,
) -> Result<Vec<String>, String> {
    match listed {
        Some((held, unread)) => prove(&held, &unread),
        None => unlisted(),
    }
}

/// **What may be on a draining runner of `pool` too old to list what it holds** (before 1.69),
/// in sentences: each project that keeps a chat on the pool whose record can't say which runner
/// it is on ([`purlis_core::pools::chats_of_no_recorded_runner`]). A runner that lists says
/// whether that chat's work is on it, and its chat count whether one runs there; this one can't,
/// so the chat may have run and ended on it with its work not yet fetched, and it stays
/// (2026-11-26). Why, where this machine's records can't be read.
pub fn left_on_a_runner_that_cannot_list(
    config: &std::path::Path,
    pool: &str,
) -> Result<Vec<String>, String> {
    Ok(
        purlis_core::pools::chats_of_no_recorded_runner(config, pool)?
            .iter()
            .map(|owing| {
                format!(
                    "it is too old to list what it holds, and project {} keeps a chat on pool \
                     {pool} whose runner is not recorded, so that chat's work may be on it",
                    owing.plane.display()
                )
            })
            .collect(),
    )
}

/// **A profile a runner kept**: whether it is signed in there, and what it holds of its
/// settings since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileKept {
    pub standing: purlis_session_protocol::session::ProfileStanding,
    /// [`whole_kept`](purlis_core::profilestore::onrunner::whole_kept) of the settings the keep
    /// put in place of all it held, where the runner is of 1.99 or later and
    /// so starts a chat only where it still holds them (#7863). `None` for a keep that left them
    /// as they were, and from an older runner.
    pub held: Option<String>,
}

/// What a runner answered each profile it was asked to keep: [`ProfileKept`], or why it was not
/// kept.
pub type ProfilesKept = Vec<Result<ProfileKept, purlis_core::profilestore::onrunner::NotSent>>;

/// `why` a runner did not take a call: its own words marked as its and cut short, where it said.
fn refused_by_the_runner(why: &purlis_session_protocol::session::CallError) -> String {
    match why.refusal() {
        Some(refused) => said_by_the_runner(&refused.why),
        None => why.to_string(),
    }
}

/// **`sending`, kept over `client`'s link** (#4081): its batches first, each answered before the
/// next and each given the pool's wait for an answer, so a large profile is held to a runner that
/// keeps answering, within [`all_kept_within`]. The first refused stops them, and no keep is sent:
/// what the link staged is dropped there, so nothing of it is kept.
async fn keep_one(
    client: &purlis_session_protocol::session::Client,
    sending: purlis_core::profilestore::onrunner::ToKeep,
    answer: std::time::Duration,
) -> Result<ProfileKept, String> {
    let held = held_after(client.version(), &sending);
    let late = |_| ANSWER_LATE.to_owned();
    for batch in sending.batches {
        tokio::time::timeout(answer, client.stage_profile_settings(batch))
            .await
            .map_err(late)?
            .map_err(|why| refused_by_the_runner(&why))?;
    }
    // Keeping them writes every file, and asks the harness whether it is signed in.
    let (within, late) = if sending.profile.settings_staged.is_some() {
        (KEPT_WITHIN, LATE)
    } else {
        (answer, ANSWER_LATE)
    };
    let standing = tokio::time::timeout(within, client.keep_profile(sending.profile))
        .await
        .map_err(|_| late.to_owned())?
        .map_err(|why| refused_by_the_runner(&why))?;
    Ok(ProfileKept { standing, held })
}

/// **What a runner speaking `version` holds of a profile's settings once it keeps `sending`**
/// (#7863): [`whole_kept`](purlis_core::profilestore::onrunner::whole_kept), where the keep puts
/// its staged files in place of all it held and the runner is of 1.99 or later. `None`
/// otherwise, so no start on it skips the keep.
fn held_after(
    version: purlis_session_protocol::version::Version,
    sending: &purlis_core::profilestore::onrunner::ToKeep,
) -> Option<String> {
    if version < purlis_session_protocol::session::KNOWS_PROFILE_HELD
        || sending.profile.settings_staged.is_none()
    {
        return None;
    }
    Some(purlis_core::profilestore::onrunner::whole_kept(sending))
}

/// The most pages of what it holds a runner is asked for: more than the most files it holds take
/// on any sane list of paths, so one that keeps saying there are more has all the settings sent.
const MOST_HELD_PAGES: usize = 64;

/// **What the runner on `client` says it holds of `kept`** (`settings_held`, 1.61, #4088): nothing
/// from one before 1.61 or for a profile whose settings do not go, nothing from one that refuses
/// or whose pages do not go forward, so all the settings go. `Err` where it stopped answering.
async fn held_by(
    client: &purlis_session_protocol::session::Client,
    version: purlis_session_protocol::version::Version,
    kept: &purlis_core::profilestore::onrunner::Kept,
) -> Result<Vec<purlis_session_protocol::session::HeldSetting>, String> {
    use purlis_session_protocol::session::KNOWS_SETTINGS_HELD;
    if version < KNOWS_SETTINGS_HELD || kept.settings_in.is_none() {
        return Ok(Vec::new());
    }
    let mut held = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MOST_HELD_PAGES {
        let asked = client.settings_held(&kept.name, after.clone());
        let Ok((page, more)) = tokio::time::timeout(answer_wait(kept), asked)
            .await
            .map_err(|_| ANSWER_LATE.to_owned())?
        else {
            return Ok(Vec::new());
        };
        let forward = page.first().is_none_or(|first| {
            after
                .as_deref()
                .is_none_or(|after| first.path.as_str() > after)
        }) && page.windows(2).all(|two| two[0].path < two[1].path);
        if !forward || (more && page.is_empty()) {
            return Ok(Vec::new());
        }
        after = page.last().map(|last| last.path.clone()).or(after);
        held.extend(page);
        if held.len() > purlis_session_protocol::session::MOST_PROFILE_SETTINGS_FILES {
            return Ok(Vec::new());
        }
        if !more {
            return Ok(held);
        }
    }
    Ok(Vec::new())
}

/// **`kept`, kept by the runner on `client`, with only what differs from what it holds sent**
/// (#4088). What it said it holds decides what is sent and nothing more: refused, for whatever
/// reason, it is sent all the settings, which replace whatever it holds. Each keep is held to its
/// own time ([`keep_one`]).
async fn sent_what_differs(
    client: &purlis_session_protocol::session::Client,
    version: purlis_session_protocol::version::Version,
    kept: &purlis_core::profilestore::onrunner::Kept,
) -> Result<ProfileKept, purlis_core::profilestore::onrunner::NotSent> {
    let held = held_by(client, version, kept).await?;
    let sending = {
        let kept = kept.clone();
        read_off_the_link(move || {
            if held.is_empty() {
                for_a_runner_of(version, &kept)
            } else {
                purlis_core::profilestore::onrunner::in_batches_beside(
                    &as_its_runner_holds(version, &kept),
                    &held,
                )
            }
        })
        .await?
    };
    let only_changed = sending.profile.settings_changed.is_some();
    let wait = answer_wait(kept);
    let answer = keep_one(client, sending, wait).await;
    match answer {
        Err(why) if only_changed && !stopped_answering(&why) => {
            tracing::info!("purlis: a runner's keep of what changed was refused: {why}");
            let sending = {
                let kept = kept.clone();
                read_off_the_link(move || for_a_runner_of(version, &kept)).await?
            };
            Ok(keep_one(client, sending, wait).await?)
        }
        answer => Ok(answer?),
    }
}

/// **Has the runner keep each of this desktop's `profiles` over one link of its own**
/// (`keep_profile`, 1.43, #2049), in order: whether each is signed in there, or why the runner
/// did not keep it, its own words marked as its and cut short. `None` for a runner of a purlis
/// before 1.43, which is sent nothing and runs chats on profiles of its own. Each call is held to
/// its own time ([`keep_one`]), and all of them together to [`all_kept_within`].
pub fn keep_profiles(
    to: &ToARunner,
    profiles: Vec<purlis_core::profilestore::onrunner::Kept>,
) -> Result<Option<ProfilesKept>, String> {
    let within = all_kept_within(&profiles);
    on_one_link_within(to, HeldTo::Ours(within), async |linked| match linked {
        Ok(client) if !keeps_profiles(client.version()) => Ok(None),
        Ok(client) => {
            let version = client.version();
            let mut said = Vec::with_capacity(profiles.len());
            for kept in &profiles {
                let answer = sent_what_differs(&client, version, kept).await;
                let gone = matches!(&answer, Err(why) if stopped_answering(&why.said));
                said.push(answer);
                // A runner that stopped answering is asked nothing more.
                if gone {
                    break;
                }
            }
            Ok(Some(said))
        }
        Err(down) => Err(down.why),
    })
}

/// Why a browser's answer did not reach a runner before 1.59.
const OLDER_RUNNER: &str = "this pool's runner is older than this version of purlis, so your \
                            browser's answer could not reach it: update the pool, and try again";

/// **Hands the login waiting on the runner the redirect `target`, over one link of its own**
/// (`sign_in_redirect`, 1.59, #4044): `Ok` once the login took it, or why not, in words.
pub fn sign_in_redirect(to: &ToARunner, target: &str) -> Result<(), String> {
    use purlis_session_protocol::session::KNOWS_SIGN_IN_REDIRECT;
    on_one_link_within(
        to,
        HeldTo::Ours(CARRIED_WITHIN),
        async |linked| match linked {
            Ok(client) if client.version() < KNOWS_SIGN_IN_REDIRECT => Err(OLDER_RUNNER.to_owned()),
            Ok(client) => {
                client
                    .sign_in_redirect(target)
                    .await
                    .map_err(|why| match why.refusal() {
                        Some(refused) => said_by_the_runner(&refused.why),
                        None => why.to_string(),
                    })
            }
            Err(down) => Err(down.why),
        },
    )
}

/// **The runner's own sign-in, run over a link of its own to it** (1.79): the link proves the
/// runner by the key pinned for it, so the sign-in reaches that runner and no other, where a
/// `kubectl exec` reaches the pod of a name. What it prints comes back on pipes, and what is typed
/// to them goes to it, so it is driven as a login run here is
/// ([`purlis_core::profilestore::sign_in::driven::Started`]); it ends with the link. `Ok(None)`
/// from a runner before 1.79, which is signed in on as before; why not, in words, where the link
/// or the runner refused it.
pub fn sign_in_on(
    to: &ToARunner,
    start: purlis_session_protocol::session::SignInToStart,
) -> Result<Option<purlis_core::profilestore::sign_in::driven::Started>, String> {
    sign_in_over(to, start, FIRST_LINK_WITHIN, signing_in_over)
}

/// What a sign-in over the link tells the thread that asked of its start.
type SaidOfAStart = std::sync::mpsc::Sender<
    Result<Option<purlis_core::profilestore::sign_in::driven::Started>, Unstarted>,
>;

/// [`sign_in_on`], its link made by `over` within `first` on a thread of its own, and its start
/// heard here.
fn sign_in_over<Over>(
    to: &ToARunner,
    start: purlis_session_protocol::session::SignInToStart,
    first: std::time::Duration,
    over: impl FnOnce(ToARunner, purlis_session_protocol::session::SignInToStart, SaidOfAStart) -> Over
    + Send
    + 'static,
) -> Result<Option<purlis_core::profilestore::sign_in::driven::Started>, String>
where
    Over: std::future::Future<Output = ()>,
{
    let answer = to.answer;
    let (said, heard) = std::sync::mpsc::channel();
    let to_over = to.clone();
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(why) => {
                let _ = said.send(Err(Unstarted::from(format!(
                    "the link could not be started: {why}"
                ))));
                return;
            }
        };
        runtime.block_on(over(to_over, start, said));
    });
    heard
        // A moment past the thread's own deadlines, so its verdict, the pool's wait among them,
        // is what is said (#8494).
        .recv_timeout(sign_in_starts_within(first, answer) + HEARD_AFTER)
        .map_err(|_| LATE.to_owned())?
        .map_err(|unstarted| said_of_a_start(to, unstarted))
}

/// **Why a sign-in over the link did not start**, as its own thread tells it: in words, or the
/// pool's wait for the runner's answer to the start run out, which is said where the window's
/// attempt runs so the raise is offered there ([`answer_late`], #8494).
#[derive(Debug)]
enum Unstarted {
    Said(String),
    AnswerLate,
}

impl From<String> for Unstarted {
    fn from(why: String) -> Self {
        Self::Said(why)
    }
}

/// What a sign-in over the link to `to` that did not start says, on the thread that asked.
fn said_of_a_start(to: &ToARunner, unstarted: Unstarted) -> String {
    match unstarted {
        Unstarted::Said(why) => why,
        Unstarted::AnswerLate => answer_late(&to.pool, &to.limits, to.answer),
    }
}

/// What a sign-in over the link runs as, here: how it ended, once the link said so, and the word
/// to end it.
#[derive(Default)]
struct OverTheLink {
    ended: std::sync::Mutex<Option<Option<i32>>>,
    ending: std::sync::atomic::AtomicBool,
}

/// How long a sign-in over the link waits to start: the link's first word, up or down and why,
/// then the runner's answer to the start. Never shorter than the first word's own wait, or a link
/// that is down would be said as a runner that was late. `answer` is the pool's wait for one.
fn sign_in_starts_within(
    first: std::time::Duration,
    answer: std::time::Duration,
) -> std::time::Duration {
    first + answer
}

/// How long past a sign-in's own deadlines the asking thread waits to hear how its start went.
const HEARD_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

/// How long ending a sign-in over the link waits for the runner to say it ended.
const A_SIGN_IN_ENDS_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// A sign-in over the link, as the login it drives here sees it.
struct LinkProcess(Arc<OverTheLink>);

impl purlis_core::profilestore::sign_in::driven::Process for LinkProcess {
    fn try_wait(&mut self) -> std::io::Result<Option<Option<i32>>> {
        Ok(*self
            .0
            .ended
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    fn end(&mut self) {
        self.0
            .ending
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let until = std::time::Instant::now() + A_SIGN_IN_ENDS_WITHIN;
        while self.try_wait().ok().flatten().is_none() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
}

/// A sign-in's input, output and error output, each a pipe: its reading end, then its writing end.
type Pipe = (std::io::PipeReader, std::io::PipeWriter);

fn three_pipes() -> std::io::Result<(Pipe, Pipe, Pipe)> {
    Ok((std::io::pipe()?, std::io::pipe()?, std::io::pipe()?))
}

/// [`sign_in_on`]'s link: `said` is told how the start went, then this carries the sign-in until
/// it ends, is ended, or the link goes.
async fn signing_in_over(
    to: ToARunner,
    start: purlis_session_protocol::session::SignInToStart,
    said: SaidOfAStart,
) {
    let mut links = to.keep();
    let first = tokio::time::timeout(FIRST_LINK_WITHIN, links.next())
        .await
        .ok();
    // The sign-in ends with the link: these are held until it does.
    signing_in_on(to, first, start, said).await;
    drop(links);
}

/// [`signing_in_over`], from the link's `first` word: `None` where it did not come in time.
async fn signing_in_on(
    to: ToARunner,
    first: Option<Option<hostlink::Linked>>,
    start: purlis_session_protocol::session::SignInToStart,
    said: SaidOfAStart,
) {
    use purlis_session_protocol::session::{Client, KNOWS_SIGN_IN_OVER_THE_LINK};
    use std::io::{Read, Write};
    let refused = |why: purlis_session_protocol::session::CallError| match why.refusal() {
        Some(refused) => said_by_the_runner(&refused.why),
        None => why.to_string(),
    };
    let answer = to.answer;
    let client = match first.ok_or(()) {
        Ok(Some(hostlink::Linked::Up(link))) => Arc::new(Client::new(*link).0),
        Ok(Some(hostlink::Linked::Down(down))) => {
            let _ = said.send(Err(Unstarted::from(with_a_way_on(&to.pool, down).why)));
            return;
        }
        Ok(None) => {
            let _ = said.send(Err(Unstarted::from(
                "the link to the runner ended".to_owned(),
            )));
            return;
        }
        Err(_) => {
            let _ = said.send(Err(Unstarted::from(LATE.to_owned())));
            return;
        }
    };
    if client.version() < KNOWS_SIGN_IN_OVER_THE_LINK {
        let _ = said.send(Ok(None));
        return;
    }
    let sign_in = match tokio::time::timeout(answer, client.start_sign_in(start)).await {
        Ok(Ok(sign_in)) => sign_in,
        Ok(Err(why)) => {
            let _ = said.send(Err(Unstarted::from(refused(why))));
            return;
        }
        Err(_) => {
            let _ = said.send(Err(Unstarted::AnswerLate));
            return;
        }
    };
    let ((input, typed), (out, mut out_here), (err, mut err_here)) = match three_pipes() {
        Ok(pipes) => pipes,
        Err(why) => {
            let _ = client.end_sign_in(sign_in).await;
            let _ = said.send(Err(Unstarted::from(format!(
                "the sign-in's pipes could not be made: {why}"
            ))));
            return;
        }
    };
    let state = Arc::new(OverTheLink::default());
    let started = purlis_core::profilestore::sign_in::driven::Started {
        input: Box::new(typed),
        out: Box::new(out),
        err: Box::new(err),
        process: Box::new(LinkProcess(Arc::clone(&state))),
        pin: None,
    };
    if said.send(Ok(Some(started))).is_err() {
        let _ = client.end_sign_in(sign_in).await;
        return;
    }
    // What is typed is read off its pipe on a thread of its own, and goes on in order.
    let (typing, mut typed_here) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut input = input;
        let mut buffer = [0u8; 4096];
        loop {
            match input.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(read) => {
                    if typing.send(buffer[..read].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let typer = {
        let client = Arc::clone(&client);
        tokio::spawn(async move {
            while let Some(bytes) = typed_here.recv().await {
                if client.sign_in_input(sign_in, bytes).await.is_err() {
                    return;
                }
            }
        })
    };
    let code = loop {
        if state.ending.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = tokio::time::timeout(answer, client.end_sign_in(sign_in)).await;
            break None;
        }
        match tokio::time::timeout(answer, client.sign_in_next(sign_in)).await {
            Ok(Ok((out, err, ended))) => {
                let shown = out_here
                    .write_all(&out)
                    .and_then(|()| err_here.write_all(&err));
                if shown.is_err() {
                    let _ = tokio::time::timeout(answer, client.end_sign_in(sign_in)).await;
                    break None;
                }
                if let Some(ended) = ended {
                    break ended.code;
                }
            }
            // The link went, or the runner did not answer: the sign-in ended with it.
            Ok(Err(_)) | Err(_) => break None,
        }
    };
    typer.abort();
    // All it printed is on its pipes before it is said to have ended.
    drop((out_here, err_here));
    *state
        .ended
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(code);
}

/// **`kept`, as a runner speaking `version` is sent it**: with its settings, read now, only from
/// 1.50 (#3448). A runner before ignores them, so none is read for it, and nothing about them
/// can refuse a chat that starts on it: it keeps the settings it has, as before. A runner of 1.56
/// or later takes them in batches ([`purlis_core::profilestore::onrunner::in_batches`], #4081);
/// one between is sent what one `keep_profile` carries
/// ([`purlis_core::profilestore::onrunner::to_send`]). `Err`, in words, where its settings
/// cannot be sent.
pub fn for_a_runner_of(
    version: purlis_session_protocol::version::Version,
    kept: &purlis_core::profilestore::onrunner::Kept,
) -> Result<purlis_core::profilestore::onrunner::ToKeep, purlis_core::profilestore::onrunner::NotSent>
{
    use purlis_core::profilestore::onrunner::{ToKeep, in_batches, to_send};
    use purlis_session_protocol::session::{KNOWS_PROFILE_SETTINGS, KNOWS_SETTINGS_IN_BATCHES};
    if version >= KNOWS_SETTINGS_IN_BATCHES {
        return in_batches(&as_its_runner_holds(version, kept));
    }
    let profile = if version >= KNOWS_PROFILE_SETTINGS {
        to_send(kept)?
    } else {
        kept.clone().into()
    };
    Ok(ToKeep {
        profile,
        batches: Vec::new(),
    })
}

/// `kept`, held to what a runner speaking `version` stages: one before 1.64 stages no more than
/// it did, whatever its pool's limit says (spec #4275).
fn as_its_runner_holds(
    version: purlis_session_protocol::version::Version,
    kept: &purlis_core::profilestore::onrunner::Kept,
) -> purlis_core::profilestore::onrunner::Kept {
    let kept = kept.clone().on_a_runner_of(version);
    if version >= purlis_session_protocol::session::KNOWS_PROFILE_MCP_SERVERS {
        kept
    } else {
        kept.with_no_mcp_servers()
    }
}

/// **The session protocol version the runner `to` reaches speaks**, over one link of its own
/// (#4719): what a send to it is held to. It sends nothing.
pub fn version_over_a_link(
    to: &ToARunner,
) -> Result<purlis_session_protocol::version::Version, String> {
    on_one_link(to, async |linked| match linked {
        Ok(client) => Ok(client.version()),
        Err(down) => Err(down.why),
    })
}

/// Whether a runner speaking `version` keeps a desktop's profiles (`keep_profile`, 1.43).
pub fn keeps_profiles(version: purlis_session_protocol::version::Version) -> bool {
    version >= purlis_session_protocol::session::KNOWS_KEEP_PROFILE
}

/// **Has the runner `to` reaches forget this machine's profile `name`** (`forget_profile`, 1.52,
/// #4047), its folder and sign-in there with it. `None`, with nothing sent, from a runner from
/// 1.43 to before 1.52, which keeps it; one before 1.43 keeps no desktop's profile, so it has
/// nothing to forget.
pub fn forget_profile(to: &ToARunner, name: &str) -> Result<Option<()>, String> {
    let name = name.to_owned();
    on_one_link(to, async move |linked| match linked {
        Ok(client) if !keeps_profiles(client.version()) => Ok(Some(())),
        Ok(client) if !forgets_profiles(client.version()) => Ok(None),
        Ok(client) => {
            client
                .forget_profile(&name)
                .await
                .map(Some)
                .map_err(|why| match why.refusal() {
                    Some(refused) => said_by_the_runner(&refused.why),
                    None => purlis_core::shown::short(&why.to_string()),
                })
        }
        Err(down) => Err(down.why),
    })
}

/// **What a runner said of this machine's profiles it keeps** (#4060): the ones it keeps on,
/// by name, and each it was asked to forget: forgotten, or why not in words.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Listed {
    pub kept: Vec<String>,
    pub forgot: Vec<(String, Result<(), String>)>,
}

/// **Has the runner `to` reaches forget each of this machine's profiles it keeps but those
/// `keep` says to keep** (#4060), over one link of its own: it names the ones it keeps for this
/// machine (`kept_profiles`, 1.57), and each other one is forgotten as [`forget_profile`]
/// forgets it, its folder and sign-in there with it. `keep` is asked of each name just before
/// it is forgotten, so a profile a chat's start readies meanwhile is kept. A name that is not a
/// profile's name is passed over. `None`, with nothing forgotten, from a runner before 1.57,
/// which cannot say what it keeps.
pub fn forget_all_but(
    to: &ToARunner,
    keep: impl Fn(&str) -> bool + Send + 'static,
) -> Result<Option<Listed>, String> {
    let refused = |why: purlis_session_protocol::session::CallError| match why.refusal() {
        Some(refused) => said_by_the_runner(&refused.why),
        None => purlis_core::shown::short(&why.to_string()),
    };
    on_one_link(to, async move |linked| match linked {
        Ok(client) if client.version() < purlis_session_protocol::session::KNOWS_KEPT_PROFILES => {
            Ok(None)
        }
        Ok(client) => {
            let names = client.kept_profiles().await.map_err(refused)?;
            let mut listed = Listed::default();
            for name in names
                .into_iter()
                .filter(|name| purlis_core::profiles::name_ok(name))
            {
                if keep(&name) {
                    listed.kept.push(name);
                    continue;
                }
                let said = client.forget_profile(&name).await.map_err(refused);
                listed.forgot.push((name, said));
            }
            Ok(Some(listed))
        }
        Err(down) => Err(down.why),
    })
}

/// Whether a runner speaking `version` forgets a desktop's profile (`forget_profile`, 1.52).
pub fn forgets_profiles(version: purlis_session_protocol::version::Version) -> bool {
    version >= purlis_session_protocol::session::KNOWS_FORGET_PROFILE
}

/// A runner's own words refusing a profile, as the person reads them: marked as its, and cut
/// short.
pub fn said_by_the_runner(why: &str) -> String {
    format!("the runner says: {}", purlis_core::shown::short(why))
}

/// **Where the runner stands, as one link to it says** (#2679): linked with the key pinned for
/// it, refused for another key, or down and why.
pub fn link_state(to: &ToARunner) -> Result<crate::dockerpools::PoolLink, String> {
    use crate::dockerpools::PoolLink;
    on_one_link(to, async |linked| {
        Ok(match linked {
            Ok(_) => PoolLink::Linked,
            Err(down) => link_of(down),
        })
    })
    .map_err(|why| crate::devices::shown_safely(&why))
}

/// **Where a runner stands, as a link that is down says** (#2052): its key changed, or down, and
/// why, shown safely ([`crate::devices::shown_safely`]): the reason can carry what the runner's
/// container said.
pub fn link_of(down: hostlink::Down) -> crate::dockerpools::PoolLink {
    use crate::dockerpools::PoolLink;
    if down.key_changed {
        PoolLink::KeyChanged
    } else if down.host_key_changed {
        PoolLink::HostKeyChanged {
            why: crate::devices::shown_safely(&down.why),
        }
    } else if down.refused {
        PoolLink::Refused {
            why: crate::devices::shown_safely(&down.why),
        }
    } else {
        PoolLink::Down {
            why: crate::devices::shown_safely(&down.why),
        }
    }
}

/// **What the runner `to` holds, as its own list says** (#2052, the Devices view): one link, made
/// and let go of; or where the runner stands where it gave no list, as [`link_state`] says it.
pub fn listed(
    to: &ToARunner,
) -> Result<Vec<crate::devices::ListedProgram>, crate::dockerpools::PoolLink> {
    use crate::dockerpools::PoolLink;
    let listed = on_one_link(to, async |linked| {
        Ok(match linked {
            Ok(client) => match client.list().await {
                Ok(chats) => Ok(chats
                    .into_iter()
                    .map(|chat| crate::devices::ListedProgram {
                        browser: chat.kind
                            == Some(purlis_session_protocol::session::ProgramKind::Browser),
                        ended: chat.state == "ended",
                        id: chat.chat,
                        project: chat.project,
                        number: chat.number,
                    })
                    .collect()),
                // In purlis's words: the runner's own are never shown (#2052).
                Err(why) => Err(PoolLink::Down {
                    why: crate::devices::list_refused(&why),
                }),
            },
            Err(down) => Err(link_of(down)),
        })
    });
    match listed {
        Ok(listed) => listed,
        Err(why) => Err(PoolLink::Down {
            why: crate::devices::shown_safely(&why),
        }),
    }
}

/// **How long the check before each link to a Docker runner may take** (ADR 0078, amended
/// 2026-11-17): its runs of `docker` (over the pool's SSH forward, for a pool on another machine,
/// which may be opened again) and the start of a runner stopped or suspended. One that takes
/// longer refuses the link, saying so.
const CHECK_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// **How long a link made anew waits for its first word**, up or down and why: longer than the
/// check before it and the hello, handshake and session proof after it, each held to its own
/// deadline, so the link says why it is down before this runs out. A shorter wait ran out part
/// way through a handshake a slow check pushed late, said only that the runner was late, and
/// closed the stream under the runner, which then logged a handshake against another host.
const FIRST_LINK_WITHIN: std::time::Duration = std::time::Duration::from_secs(
    CHECK_WITHIN.as_secs() + 2 * purlis_session_protocol::version::HANDSHAKE_TIMEOUT.as_secs() + 10,
);

/// **`read`, off the thread the link's liveness runs on** (#4314): reading a profile near the top
/// of its limit takes longer than the far end waits on a silent link, which it then closes.
async fn read_off_the_link<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, purlis_core::profilestore::onrunner::NotSent> + Send + 'static,
) -> Result<T, purlis_core::profilestore::onrunner::NotSent> {
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|why| format!("the profile's settings could not be read: {why}"))?
}

/// What a call a runner did not answer in time says, where the wait is purlis's own.
pub(crate) const LATE: &str = "the runner did not answer in time";

/// What it says where the wait is the pool's limit: only this one offers to raise it. A runner's
/// own words are always marked as its ([`said_by_the_runner`]), so none of them is this.
pub(crate) const ANSWER_LATE: &str = "the runner did not answer within this pool's limit";

/// **What a wait of `waited` for one answer at pool `pool`'s limit says once it runs out**:
/// [`ANSWER_LATE`] and the limit's own sentence, with what to raise it to, and the hit kept for
/// the attempt, which the window offers to raise (spec #4275). A start's and a link's alike
/// (#8494), measured by purlis, never read from a runner's words.
pub(crate) fn answer_late(
    pool: &str,
    limits: &purlis_core::poollimits::Chosen,
    waited: std::time::Duration,
) -> String {
    use purlis_core::poollimits::LimitId;
    let hit = limits.waited(LimitId::AnswerWait, waited.as_secs(), None);
    format!(
        "{ANSWER_LATE}: {}",
        purlis_core::poollimits::hit_on(pool, hit)
    )
}

/// **`work`, whose failure is logged and passed over**, as an attempt of its own (#8494): a wait
/// of the pool's it ran out of is never offered beside a refusal it had no part in.
pub(crate) fn passed_over<T>(work: impl FnOnce() -> T) -> T {
    purlis_core::poollimits::attempt(work).0
}

/// Whether `why` is a runner that stopped answering, which is asked nothing more.
fn stopped_answering(why: &str) -> bool {
    why == LATE || why == ANSWER_LATE
}

/// The pool's limit on one answer, as this attempt read it (spec #4275): only the wait changes.
fn answer_wait(kept: &purlis_core::profilestore::onrunner::Kept) -> std::time::Duration {
    kept.limits
        .wait(purlis_core::poollimits::LimitId::AnswerWait)
        .unwrap_or(purlis_core::poollimits::ANSWER_WAIT)
}

/// How long a runner has to keep a profile's staged settings: it writes each of them.
const KEPT_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

/// How long one link waits for every profile it keeps, batches and all.
const ALL_KEPT_WITHIN: std::time::Duration = std::time::Duration::from_secs(600);

/// **How much time each MiB a profile may send gives its keep, in seconds** (#4314): twice what
/// was measured on debug builds of both ends through `docker exec` on a CI runner: 137 seconds for
/// 128 MiB, 1000 seconds for 999 MiB.
const SECONDS_KEPT_PER_MIB: u64 = 2;

/// **How long keeping `profiles` may take all told** (#4314, sorted by the spec's rule): not a
/// limit of its own, since a person should never have to reckon it: it follows what those
/// profiles may send, so any value of `profileSize` has the time to go, and a runner that stops
/// answering is still held to the wait on each batch and to this.
fn all_kept_within(profiles: &[purlis_core::profilestore::onrunner::Kept]) -> std::time::Duration {
    use purlis_core::poollimits::LimitId::ProfileSize;
    let mib: u64 = profiles
        .iter()
        .map(|kept| kept.limits.in_force(ProfileSize))
        .sum();
    ALL_KEPT_WITHIN.max(std::time::Duration::from_secs(
        mib.saturating_mul(SECONDS_KEPT_PER_MIB),
    ))
}

#[cfg(test)]
mod tests;
