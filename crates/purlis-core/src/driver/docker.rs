// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Docker, on this machine or another, as a driver** (#10264): one runner container a pool,
//! which every chat of the pool shares, reached through `docker exec -i` (ADR 0078 §2). A pool on
//! another machine is the same but for the engine each run of `docker` is pointed at (ADR 0123).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::hostlink::{NotChecked, Pinned, Prepared};

use super::{
    Asleep, Attachment, Driver, Here, Listed, Place, Release, Started, Starting, State, not_kept,
};
use crate::dockerpool::{Docker, Gone, Made, Missing, Ran};
use crate::pools;
use crate::runners::{self, Kept, Pool, Refused};
use crate::sshroute;

/// **How long the check before each link to a Docker runner may take** (ADR 0078, amended
/// 2026-11-17): its runs of `docker` (over the pool's SSH forward, for a pool on another machine,
/// which may be opened again) and the start of a runner stopped or suspended. One that takes
/// longer refuses the link, saying so.
pub const CHECK_WITHIN: Duration = Duration::from_secs(60);

/// A Docker pool's driver.
pub struct OnDocker {
    here: Here,
    pool: String,
    /// The pool to make, where it is not kept yet, and `docker` pointed at its engine.
    adding: Option<(Pool, Docker)>,
}

impl OnDocker {
    /// The driver of the pool kept as `pool`.
    pub fn of(here: Here, pool: &str) -> OnDocker {
        OnDocker {
            here,
            pool: pool.to_owned(),
            adding: None,
        }
    }

    /// The driver of `pool`, which [`Driver::prepare`] adds on `engine`: `docker` pointed at the
    /// pool's engine already ([`sshroute::pool::docker_of`]), so whoever adds it says in words of
    /// its own why one was not reached.
    pub fn adding(here: Here, pool: Pool, engine: Docker) -> OnDocker {
        OnDocker {
            here,
            pool: pool.name().to_owned(),
            adding: Some((pool, engine)),
        }
    }

    /// This machine's `docker`, pointed at the pool's engine.
    fn docker(&self) -> Result<Docker, String> {
        sshroute::pool::docker_of_named(&self.here.config, &(self.here.docker)()?, &self.pool)
    }

    /// The runner at `place`, as it is kept now.
    fn kept(&self, place: &Place) -> Result<Kept, String> {
        runners::named(&self.here.config, &place.runner)
            .map_err(|why| why.to_string())?
            .filter(|kept| kept.pool() == place.pool && kept.pinned == place.pinned)
            .ok_or_else(|| not_kept(place))
    }

    /// **[`Driver::attach`] to the runner `kept`**, by the desktop whose device id is `device`.
    pub fn attach_kept(
        &self,
        kept: &Kept,
        asleep: Asleep,
        device: &str,
    ) -> Result<Attachment, String> {
        // A pool on another machine is reached through its own SSH forward (#6266): each run of
        // `docker` for it is pointed at the forward's socket, which the check before every
        // connection opens again where it dropped, its engine checked against the pin first
        // (ADR 0123 §8). A dropped forward drops the link, and the reconnect comes back here.
        // A Podman pool's runs are Podman's own client's, and its check reads its runtime config
        // there over the pinned SSH (#6269); a pool over Docker's TLS API is pointed at its route
        // (#6267): the same `docker` the pool's other runs are given.
        // Where it can't be pointed there the link is refused: never this machine's engine.
        let config = &self.here.config;
        let local = (self.here.docker)()?;
        let remote = sshroute::pool::is_remote(config, kept.pool());
        let docker = sshroute::pool::docker_for_kept_link(config, &local, kept.pool())?;
        // A runner made before names carried a desktop's tag is adopted at its next link (#7192):
        // its container renamed, so another desktop on the engine takes a name of its own. A
        // refusal leaves it as it is, and the link goes on by the container's id.
        let kept = pools::adopt_at_link(config, &docker, kept, device).unwrap_or_else(|why| {
            tracing::warn!("purlis: runner {} was not adopted: {why}", kept.name());
            kept.clone()
        });
        let program = docker.program().to_path_buf();
        let args = kept.made.connect_args();
        let pinned = kept.pinned.clone();
        let preparing = docker.clone();
        let forwarding = remote.then(|| (local, kept.pool().to_owned()));
        let config = config.clone();
        Ok(Attachment {
            program,
            args,
            // The container is checked as it was made before every connection (ADR 0078 as
            // amended 2026-10-17, item 2): anything else refuses the link and runs nothing.
            check: Arc::new(move || {
                // The `docker` the engine's check went through checks the container too: on a
                // cold link it hands on the daemon's options its `docker info` read (#7862).
                let through;
                let checking = match &forwarding {
                    Some((local, pool)) => {
                        // A machine that answers and refuses is not dialled again on a timer
                        // (#7187): the link says why once, and Check pool says what changed.
                        through = sshroute::pool::docker_of_named_in_state(&config, local, pool)
                            .map_err(|(why, state)| not_checked_as(why, state))?;
                        &through
                    }
                    None => &docker,
                };
                let checked = checked_or_woken(checking, &config, &kept, asleep == Asleep::Wake);
                // A refusal of a container Docker no longer lists is a runner removed outside
                // purlis, never linked to again on its own (#4149).
                // On another engine it may be there still: the link keeps trying, so it comes
                // back once Docker points back (#4166).
                let made_on = kept.engine.as_deref();
                checked.map_err(|why| match checking.missing(&kept.made, made_on) {
                    Ok(Some(Missing::Removed(gone))) => NotChecked::Gone(gone_said(&kept, gone)),
                    Ok(Some(Missing::OnAnotherEngine)) => {
                        NotChecked::Unreachable(on_another_engine_said(&kept))
                    }
                    _ => NotChecked::Unreachable(why.0),
                })
            }),
            // Each run of `docker exec` is given what every run of `docker` is: a checked copy
            // of Docker's settings and the engine pinned (#2752).
            prepare: Arc::new(move || {
                let (env, cleared, held) = preparing.prepared().map_err(|why| why.0)?.into_parts();
                Ok(Prepared { env, cleared, held })
            }),
            within: Some(CHECK_WITHIN),
            pinned,
        })
    }
}

impl Driver for OnDocker {
    /// Adds the pool and makes its one runner, on its own engine ([`pools::add`]).
    fn prepare(&self, desktop: &Pinned) -> Result<(), Refused> {
        let config = &self.here.config;
        let Some((pool, engine)) = &self.adding else {
            return runners::runner_for(config, &self.pool).map(drop);
        };
        pools::add(config, engine, pool, desktop).map(drop)
    }

    /// Every chat shares the pool's runner, whose link wakes it, so a start waits for nothing.
    fn start(&self, chat: &Starting<'_>) -> Result<Started, Refused> {
        let place = match chat {
            Starting::New { .. } => {
                Place::on_docker(&runners::runner_for(&self.here.config, &self.pool)?)
            }
            Starting::At(place) => (*place).clone(),
        };
        Ok(Started { place, waits: None })
    }

    fn attach(&self, place: &Place, asleep: Asleep, device: &str) -> Result<Attachment, String> {
        self.attach_kept(&self.kept(place)?, asleep, device)
    }

    /// Each runner's container looked at once, and when it ran written as it is read (#3492).
    fn list(&self) -> Result<Vec<Listed>, Refused> {
        let mut kept = runners::read(&self.here.config)?;
        kept.retain(|kept| kept.pool() == self.pool);
        if kept.is_empty() {
            return Ok(Vec::new());
        }
        let docker = self.docker();
        let state = |kept: &Kept| {
            let ran = match &docker {
                Ok(docker) => docker.ran(&kept.made).map_err(|why| why.0),
                Err(why) => Err(why.clone()),
            };
            match ran {
                Ok(ran) => {
                    hours_seen(&self.here.config, kept, ran);
                    if ran.running {
                        State::Runs
                    } else {
                        State::Asleep
                    }
                }
                Err(why) => State::Unknown(why),
            }
        };
        Ok(kept
            .iter()
            .map(|kept| Listed {
                place: Place::on_docker(kept),
                state: state(kept),
            })
            .collect())
    }

    fn runs(&self, place: &Place) -> bool {
        let Ok(kept) = self.kept(place) else {
            return false;
        };
        // A pool on this machine asks its own engine, whose inspect is held to `READS_WITHIN`: a
        // Docker still starting after the restart is waited for, as it always was.
        if !sshroute::pool::is_remote(&self.here.config, &self.pool) {
            return self
                .docker()
                .is_ok_and(|docker| matches!(docker.running(&kept.made), Ok(true)));
        }
        let reach = OnDocker::of(self.here.clone(), &self.pool);
        a_remote_docker_runner_runs(move || reach.docker(), kept.made)
    }

    /// Nothing: the runner is every chat's.
    fn stop(&self, _place: &Place) -> Result<(), Refused> {
        Ok(())
    }

    /// Makes a runner of the release's image beside the pool's, which drains
    /// ([`pools::follow_as`]).
    fn update(&self, to: &Release<'_>, desktop: &Pinned) -> Result<Option<Place>, Refused> {
        let Release::Image {
            kind,
            image,
            only_where_needed,
        } = *to
        else {
            return Ok(None);
        };
        let docker = self.docker().map_err(Refused::Other)?;
        let moves = if only_where_needed {
            pools::follow_when_needed_as
        } else {
            pools::follow_as
        };
        let config = &self.here.config;
        let moved = moves(kind, config, &docker, &self.pool, image, desktop)?;
        Ok(moved.as_ref().map(Place::on_docker))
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
) -> Result<(), crate::dockerpool::Refused> {
    let wakes = wakes
        && runners::named(config, kept.name())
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
pub fn hours_seen(config: &Path, kept: &Kept, ran: Ran) {
    let now = runners::now();
    if let Err(why) = crate::runnerhours::seen(config, kept.pool(), kept.name(), ran, now) {
        tracing::warn!("purlis: {why}");
    }
}

/// **A runner removed outside purlis, in words a person reads** (#4149): and whether its home
/// volume, and with it its sign-ins and kept work, went too.
fn gone_said(kept: &Kept, gone: Gone) -> String {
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
fn on_another_engine_said(kept: &Kept) -> String {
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
pub fn not_checked_as(why: String, state: sshroute::connect::RemoteState) -> NotChecked {
    use sshroute::connect::RemoteState;
    match state {
        RemoteState::HostKeyChanged => NotChecked::HostKeyChanged(why),
        state if state.retries() => NotChecked::Unreachable(why),
        _ => NotChecked::Refused(why),
    }
}

/// [`Driver::runs`] for the Docker runner made as `made` on another machine, on the engine `reach`
/// answers: **held to [`pools::VOUCHED_NOW_WITHIN`]** (#8519), as a cluster runner's check is
/// ([`super::a_cluster_runner_runs`]). Its pool is reached through its forward, which opens, checks
/// the pin and looks for why it failed, each with a wait of its own, so the whole check is held to
/// one time rather than each step. An engine that does not answer in it counts as a runner that
/// does not run, so it is not asked, and a restart's put back does not wait on it.
///
/// **The check is let go of, not ended**, once its time is up: it goes on, on a thread of its
/// own, until its own waits end. A forward it opens late is the pool's one forward, held as any
/// reach's is, so the pool's next reach uses it rather than opening another.
pub fn a_remote_docker_runner_runs(
    reach: impl FnOnce() -> Result<Docker, String> + Send + 'static,
    made: Made,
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
    answered
        .recv_timeout(pools::VOUCHED_NOW_WITHIN)
        .unwrap_or(false)
}
