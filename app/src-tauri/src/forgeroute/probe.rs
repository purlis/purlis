// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Probe on a pool's runner, as Try it runs it** (#8288, PR 2; ADR 0128 as amended
//! 2026-12-05): the desktop makes the route for the one repository the Probe pushes to, hands it
//! to the runner on the Probe's start, waits for the Probe's end, and reads its exit as two lines,
//! `gh` and `git push`. Nothing it prints is read (ADR 0076).
//!
//! **The Probe's route is held for as long as the Probe runs, and no longer**: it is let go of
//! when the Probe ends, when its start is refused and when it is cancelled, because the guard of
//! its run is dropped on every way out of [`ForgeRoutes::probe_a_pool_runner`].
//!
//! **Tier** (ADR 0069): nothing is stored. A Probe lives for seconds.

use std::path::Path;

use purlis_session_protocol::probe::Reading;

use super::{ForgeRoutes, RunnerPeer, forwarded};
use crate::host::{ProbeOutcome, ProbeRun};

/// Where Try it runs a Probe: the project, the pool and what of the pool's workspace it uses.
pub struct ProbeAsk<'a> {
    /// The project's folder on this desktop.
    pub project: &'a Path,
    /// The pool whose runner runs it.
    pub pool: &'a str,
    /// The workspace's name, and its folder on this desktop: the Probe's clone is a folder
    /// inside it.
    pub workspace: &'a str,
    pub workspace_dir: &'a Path,
    /// The profile whose sandbox and sign-in the Probe runs on.
    pub profile: &'a str,
}

/// Why a Probe was not run, or did not say anything of the forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChecked {
    /// No clone of the workspace has a remote on a forge this desktop serves.
    NoClone,
    /// The pool's runner is on the token connection it had before: it is not paired with this
    /// desktop, or has no route for the repository.
    TokenConnection,
    /// The runner is paired, and no route could be made for the repository: the forge did not
    /// answer for it, or it is not one this desktop serves now.
    NoRoute,
    /// The runner's purlis is before the one that runs a Probe.
    HostBefore,
    /// The runner refused it, or could not be reached, in its own words.
    Refused(String),
    /// It ran and did not say, or could not be set up (a kill, a signal, a runner that went).
    Reading(Reading),
}

/// How a Probe came out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probed {
    /// It ended with an exit that says something of the forge: `gh` and `git push` against the
    /// repository `repo`, as `owner/name`.
    Read { reading: Reading, repo: String },
    /// Nothing of the forge was proved.
    NotChecked(NotChecked),
    /// The person cancelled it.
    Cancelled,
}

impl ForgeRoutes {
    /// **Runs a Probe on pool `ask.pool`'s runner and reads how it ended** (#8288, PR 2).
    /// `peer` is the runner this desktop is paired with for the pool, none where it is on the
    /// token connection it had. `run` starts the Probe it is handed and waits for it
    /// ([`crate::host::SessionHost::run_probe`]).
    ///
    /// The route is made for the first clone of the workspace a forge serves, for that one
    /// repository, and is the guard of the Probe's run: it is let go of on every way out.
    pub fn probe_a_pool_runner(
        &self,
        peer: Option<RunnerPeer>,
        ask: &ProbeAsk<'_>,
        run: impl FnOnce(&ProbeRun) -> Result<ProbeOutcome, String>,
    ) -> Probed {
        // A pool on a token connection says so before it says what its workspace lacks: the
        // person cannot mend the second until the first is paired.
        // SWITCHED OFF (#8288): no clone is said first again
        let Some(target) = self.probe_target(ask.project, ask.workspace_dir) else {
            return Probed::NotChecked(NotChecked::NoClone);
        };
        let Some(peer) = peer else {
            return Probed::NotChecked(NotChecked::TokenConnection);
        };
        let (chat, run_id) = (purlis_core::reopen::mint(), purlis_core::reopen::mint());
        let route =
            match self.guard_probe_pool_runner(&peer, &chat, &run_id, ask.project, &target.repo) {
                Ok(Some(route)) => route,
                // The runner keeps the token connections it had for this repository: a Probe would
                // prove them, not the desktop's sign-in.
                Ok(None) => return Probed::NotChecked(NotChecked::NoRoute),
                Err(why) => return Probed::NotChecked(NotChecked::Refused(why)),
            };
        let (route, forge) = forwarded::read_into_its_start(route);
        let (Some(route), Some(forge)) = (route, forge) else {
            return Probed::NotChecked(NotChecked::NoRoute);
        };
        let probe = ProbeRun {
            pool: ask.pool.to_owned(),
            workspace: ask.workspace.to_owned(),
            clone: target.clone,
            profile: ask.profile.to_owned(),
            chat,
            run: run_id,
            forge,
        };
        let outcome = run(&probe);
        // Let go of on its end, its refusal and its cancel alike, before the answer is read.
        drop(route);
        match outcome {
            Ok(ProbeOutcome::Ended(reading)) => match reading {
                Reading::Passed | Reading::GhFailed | Reading::PushFailed => Probed::Read {
                    reading,
                    repo: target.repo.1,
                },
                Reading::NotSetUp | Reading::DidNotFinish => {
                    Probed::NotChecked(NotChecked::Reading(reading))
                }
            },
            Ok(ProbeOutcome::HostBefore) => Probed::NotChecked(NotChecked::HostBefore),
            Ok(ProbeOutcome::Cancelled) => Probed::Cancelled,
            Err(why) => Probed::NotChecked(NotChecked::Refused(why)),
        }
    }
}

/// [`ForgeRoutes::probe_a_pool_runner`] on this app's routes, for the pool's runner this
/// desktop is paired with at `config`. None where this app runs no forge routes.
pub fn probe_a_pool_runner(
    config: &Path,
    ask: &ProbeAsk<'_>,
    run: impl FnOnce(&ProbeRun) -> Result<ProbeOutcome, String>,
) -> Probed {
    let Some(routes) = super::routes() else {
        return Probed::NotChecked(NotChecked::TokenConnection);
    };
    let peer = super::pairings::pool_runner_of(config, ask.pool);
    routes.probe_a_pool_runner(peer, ask, run)
}
