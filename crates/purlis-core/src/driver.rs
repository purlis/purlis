// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where chats run, behind one interface** (#10264, rulings 13 and 15 on #7180): a [`Driver`]
//! makes one pool's machine ready, gives a chat a [`Place`] there and says how that place is
//! reached. What runs in the place, and all that holds it, is above: sessions, the sandbox
//! policy, the push gate and the window know a place and the link to it, never its driver.
//!
//! - **Three drivers today**: [`OnDocker`], Docker on this machine or another; [`OnACluster`], a
//!   team's cluster; and [`OnSshHost`], a machine reached over SSH, with no container.
//! - **A place is reached through a command** ([`Attachment`], ADR 0078 §2), its standard input
//!   and output the link's bytes. The link's own keys say who is at the other end, so a driver
//!   gives reachability and never identity.
//! - **Files move over that link, whatever the driver** ([`crate::codelink`]): a branch folder
//!   goes in and work comes out on the link's own streams, so a driver has no verb for it, and
//!   nothing it could do differently.
//! - **A driver reads the pool as it is kept now** (`runners.json`) at each call, and finds its
//!   program (`docker`, `kubectl`) only where a call needs it ([`Here`]).
//!
//! A driver is done when it passes the conformance suite, which runs on Docker and on an SSH host
//! (`tests/it/every_driver_passes_one_conformance_suite.rs`): the cluster has no rig there yet.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::hostlink::{BeforeEachChecked, Pinned, Prepare};

use crate::clusterpool::Kubectl;
use crate::dockerpool::{Docker, Image};
use crate::runners::{self, ClusterKept, ClusterPool, FreshOf, HostKept, Kept, Refused};

mod cluster;
mod docker;
mod ssh_host;

pub use cluster::{OnACluster, a_cluster_runner_runs, not_checked};
pub use docker::{
    CHECK_WITHIN, OnDocker, a_remote_docker_runner_runs, checked_or_woken, hours_seen,
    not_checked_as,
};
pub use ssh_host::{Asset, FindAsset, OnSshHost};

/// **One pool's machine, and the places chats have on it.** Every call may wait on the machine,
/// so none is made on a thread that draws.
pub trait Driver: Send + Sync {
    /// **Makes the machine ready for chats of the desktop `desktop`**: what runs there is made,
    /// paired and kept. One kept already is left as it is, and what fails is taken back.
    fn prepare(&self, desktop: &Pinned) -> Result<(), Refused>;

    /// **Gives a chat its place**, made for it alone or shared as the driver has it, and starts
    /// one again that the machine put to sleep.
    fn start(&self, chat: &Starting<'_>) -> Result<Started, Refused>;

    /// **How `place` is reached** by the desktop whose device id is `device`. Nothing is
    /// connected yet, and only this place is ever reached: one replaced since is refused.
    fn attach(&self, place: &Place, asleep: Asleep, device: &str) -> Result<Attachment, String>;

    /// **Every place kept on this machine**, one that takes no new chat among them. Wakes none.
    fn list(&self) -> Result<Vec<Listed>, Refused>;

    /// **Whether `place` runs now**, asked of its machine without waking it. `false` where the
    /// machine does not say so in time.
    fn runs(&self, place: &Place) -> bool;

    /// **The chat that had `place` ended**: a place made for it alone goes, with what it holds,
    /// so its work is home first. A shared one stays, for the other chats there.
    fn stop(&self, place: &Place) -> Result<(), Refused>;

    /// **Moves the machine to `to`, side by side**: new chats start on it, and running ones end
    /// where they are. The place new chats get, or none where nothing moved.
    fn update(&self, to: &Release<'_>, desktop: &Pinned) -> Result<Option<Place>, Refused>;
}

/// This machine, as a driver finds what it needs here: its config home, and its programs, each
/// looked for as it is needed.
#[derive(Clone)]
pub struct Here {
    pub config: PathBuf,
    pub docker: Find<Docker>,
    pub kubectl: Find<Kubectl>,
}

impl Here {
    /// This machine for a driver that runs neither `docker` nor `kubectl`: a native SSH host's.
    pub fn with_no_program(config: &Path) -> Here {
        Here {
            config: config.to_path_buf(),
            docker: Arc::new(|| Err("a native SSH host is not reached through docker".to_owned())),
            kubectl: Arc::new(
                || Err("a native SSH host is not reached through kubectl".to_owned()),
            ),
        }
    }

    /// This machine for a Docker pool's driver, by a caller that has found `docker` already.
    pub fn with_docker(config: &Path, docker: &Docker) -> Here {
        let docker = docker.clone();
        Here {
            config: config.to_path_buf(),
            docker: Arc::new(move || Ok(docker.clone())),
            kubectl: Arc::new(|| Err("a Docker pool is not reached through kubectl".to_owned())),
        }
    }
}

/// How a program of this machine is found, or why it is not, in words a person reads.
pub type Find<T> = Arc<dyn Fn() -> Result<T, String> + Send + Sync>;

/// **Where a chat runs**: a runner of a pool, known by the key it was pinned with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub pool: String,
    pub runner: String,
    pub pinned: Pinned,
    /// The chat this place is for alone, by its stable id; none on a shared one.
    pub chat: Option<String>,
}

impl Place {
    /// The place on the Docker runner `kept`.
    pub fn on_docker(kept: &Kept) -> Place {
        Place {
            pool: kept.pool().to_owned(),
            runner: kept.name().to_owned(),
            pinned: kept.pinned.clone(),
            chat: None,
        }
    }

    /// The place on the cluster runner `kept`.
    pub fn on_a_cluster(kept: &ClusterKept) -> Place {
        Place {
            pool: kept.name.clone(),
            runner: kept.runner_name(),
            pinned: kept.pinned.clone(),
            chat: kept.chat.clone(),
        }
    }

    /// The place on the native SSH host's runner `kept`: one version of purlis there.
    pub fn on_ssh_host(kept: &HostKept) -> Place {
        Place {
            pool: kept.name.clone(),
            runner: kept.runner_name(),
            pinned: kept.pinned.clone(),
            chat: None,
        }
    }

    /// `<pool>/<runner>`, which no other place on this machine is called.
    pub fn name(&self) -> String {
        format!("{}/{}", self.pool, self.runner)
    }

    /// **The name a link to it reports**, with the key it was pinned with, so a link made to a
    /// runner since replaced never reads as the one kept now ([`Kept::reached`]).
    pub fn reached(&self) -> String {
        runners::reached_name(&self.pool, &self.runner, &self.pinned)
    }
}

/// What a chat needs a place for.
#[derive(Debug, Clone)]
pub enum Starting<'a> {
    /// The chat `chat`, by its stable id, which has no place yet. Its work goes back to `of`.
    New {
        chat: &'a str,
        of: FreshOf,
        desktop: &'a Pinned,
    },
    /// One that goes to a place it knows.
    At(&'a Place),
}

/// The place a chat was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub place: Place,
    /// How long the start waits for a place that is on its way back; none where it is there.
    pub waits: Option<Duration>,
}

/// What a link does with a place its machine put to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asleep {
    /// Starts it again: a chat needs it.
    Wake,
    /// Leaves it: a look, a poll or a stop never wakes one (#2051).
    Leave,
}

/// **The command whose standard input and output reach a place**, and what goes with each run.
pub struct Attachment {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Made before every connection: a refusal runs nothing.
    pub check: BeforeEachChecked,
    /// What each run is given.
    pub prepare: Prepare,
    /// The longest the check and what it prepares may take, where the driver bounds them as one.
    pub within: Option<Duration>,
    /// Who must be at the other end.
    pub pinned: Pinned,
}

/// A place a driver keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub place: Place,
    pub state: State,
}

/// What a driver says of a place as it lists it, without waiting on more than one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Runs,
    /// It is stopped, so nothing runs there.
    Asleep,
    /// Its machine was not asked ([`Driver::runs`] asks).
    NotAsked,
    /// Its machine was asked and did not say, and why.
    Unknown(String),
}

/// **What a machine is moved to**, as what runs its chats is delivered there. A driver given the
/// other's moves nothing.
#[derive(Clone, Copy)]
pub enum Release<'a> {
    /// The image a purlis release names, for a machine that runs containers.
    Image {
        kind: crate::runnerimage::Kind,
        image: &'a Image,
        /// Moves only a machine that does not already do what this desktop asks (#10066).
        only_where_needed: bool,
    },
    /// The purlis of `version` itself, for a machine that runs chats without one (#10269).
    /// `asset` is asked only where the machine moves.
    Purlis {
        version: &'a str,
        asset: &'a FindAsset,
    },
}

/// **The driver and the place a link that names `name` reaches** (#3292, #2865): a pool's name,
/// or `<pool>/<runner>` for one that drains or is a chat's own.
pub fn reach(here: &Here, name: &str) -> Result<(Box<dyn Driver>, Place), String> {
    if let Some((pool, kept)) = cluster_reached(&here.config, name)? {
        let place = Place::on_a_cluster(&kept);
        return Ok((Box::new(OnACluster::of(here.clone(), pool.name())), place));
    }
    if let Some((pool, kept)) =
        runners::host_runner_for(&here.config, name).map_err(|why| why.to_string())?
    {
        let place = Place::on_ssh_host(&kept);
        return Ok((Box::new(OnSshHost::of(here.clone(), pool.name())), place));
    }
    let (kept, _) = runners::reachable(&here.config, name).map_err(|why| why.to_string())?;
    let place = Place::on_docker(&kept);
    Ok((Box::new(OnDocker::of(here.clone(), &place.pool)), place))
}

/// **A driver for every pool with a runner kept on this machine**, Docker's first. Cluster pools
/// that cannot be read are left out and said, so a stop still reaches Docker's.
pub fn every(here: &Here) -> Result<Vec<Box<dyn Driver>>, Refused> {
    let mut pools: Vec<String> = Vec::new();
    for kept in runners::read(&here.config)? {
        if !pools.iter().any(|pool| pool == kept.pool()) {
            pools.push(kept.pool().to_owned());
        }
    }
    let docker = pools
        .into_iter()
        .map(|pool| Box::new(OnDocker::of(here.clone(), &pool)) as Box<dyn Driver>);
    let clusters = runners::cluster_pools(&here.config)
        .unwrap_or_else(|why| {
            tracing::warn!("purlis: the cluster pools kept here could not be read: {why}");
            Vec::new()
        })
        .into_iter()
        .map(|pool| Box::new(OnACluster::of(here.clone(), pool.name())) as Box<dyn Driver>);
    let hosts = runners::host_pools(&here.config)
        .unwrap_or_default()
        .into_iter()
        .map(|pool| Box::new(OnSshHost::of(here.clone(), pool.name())) as Box<dyn Driver>);
    Ok(docker.chain(clusters).chain(hosts).collect())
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
        return runners::cluster_runner_for(config, name).map_err(|why| why.to_string());
    }
    match runners::cluster_runner_for(config, pool).map_err(|why| why.to_string())? {
        Some((pool, kept)) if kept.name == runner => Ok(Some((pool, kept))),
        Some(_) => Err(format!(
            "cluster pool {pool} has no runner {runner} on this machine, so nothing was reached"
        )),
        None => Ok(None),
    }
}

/// What a call says of a place its pool keeps no more.
fn not_kept(place: &Place) -> String {
    format!(
        "this link was made for a runner pool {} no longer keeps",
        place.pool
    )
}

#[cfg(test)]
mod tests;
