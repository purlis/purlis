// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A clone's history from the forge, before its send** (#9364; D4 and D4.0 of #9337). Where
//! every condition holds, the runner's host is asked to fetch the commits this desktop proves it
//! holds, and the send that follows leaves out what came. **Nothing here fails a send**: a
//! condition not met, or a fetch that did not work, leaves the code to the link.
//!
//! **Kept for the app's run**: what each forge said of whether a repository is public, asked
//! again after a fetch of it that did not work; and each (pool, host) a fetch failed for, which
//! the forge stays off for during [`OFF_AFTER_A_FAILURE`], or until the pool's code settings
//! change. A download over the pool's code size is no failure: it goes over the link, with no
//! larger limit offered, and the link's send offers one only where it is over too.
//!
//! **Every fetch leaves a line** in this desktop's log when it ends ([`line`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use purlis_core::codelink::choice::{self, Asked, OverLink};
use purlis_core::codelink::{self, wants};
use purlis_core::forge::confirmed::{self, ConfirmedRepo};
use purlis_core::forge::pin::{Pin, PolicyPin, pinned_forge};
use purlis_core::forge::publicread::{self, Seen};
use purlis_core::poolcode;
use purlis_core::settings::workspace::code_from_forge;
use purlis_session_protocol::session::{self, Ability, Command, ForgeWant, Refusal};

use crate::hostedsessions::HostLink;

/// **How long a forge stays off for a (pool, host) after a failure** (D4.7): long enough that
/// the starts of one sitting do not each wait for the same failure, short enough that a forge
/// back again is used the same day.
const OFF_AFTER_A_FAILURE: Duration = Duration::from_secs(15 * 60);

/// What a link knows of the choice ([`HostLink::forge_asks`]).
pub(crate) struct Asks {
    pub(crate) pool: String,
    /// The runner this link reached, by its name in the pool.
    pub(crate) runner: Option<String>,
    /// Where this machine keeps the pool, its code settings and the confirmed repositories.
    pub(crate) config: PathBuf,
    /// Whether the pool's link leaves this machine.
    pub(crate) leaves_this_machine: bool,
    /// Largest code sent to a runner, in bytes.
    pub(crate) most_bytes: u64,
    /// Longest code send: the fetch's own clock, before the link's starts.
    pub(crate) within: Duration,
}

/// **What one fetch may bring and take**: a share of the pool's Largest code sent to a runner
/// and Longest code send, which the fetches of one send divide between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bound {
    pub(super) most_bytes: u64,
    pub(super) within: Duration,
}

/// The world past the desktop, as the choice asks it.
pub(super) trait Outside {
    fn seen(&self, repo: &ConfirmedRepo) -> Seen;
    fn fetch(
        &self,
        address: &str,
        wants: &[ForgeWant],
        bases: &[String],
        bound: Bound,
    ) -> Result<Vec<ForgeWant>, Refusal>;
}

struct Linked<'a> {
    link: &'a HostLink,
    project: &'a str,
    rel: &'a str,
}

impl Outside for Linked<'_> {
    fn seen(&self, repo: &ConfirmedRepo) -> Seen {
        publicread::read(repo.kind, &repo.host, &repo.path)
    }

    fn fetch(
        &self,
        address: &str,
        wants: &[ForgeWant],
        bases: &[String],
        bound: Bound,
    ) -> Result<Vec<ForgeWant>, Refusal> {
        let mut id = [0u8; 8];
        getrandom::fill(&mut id).map_err(|_| Refusal {
            code: session::NOT_STARTED.to_owned(),
            why: "this machine has no randomness to name the fetch with".to_owned(),
            data: None,
        })?;
        self.link.fetch_forge(
            Command::FetchForge {
                project: self.project.to_owned(),
                repo: self.rel.to_owned(),
                address: address.to_owned(),
                wants: wants.to_vec(),
                bases: bases.to_vec(),
                most_bytes: bound.most_bytes,
                within_secs: bound.within.as_secs(),
                send_id: u64::from_le_bytes(id),
                waits: false,
            },
            bound.within,
        )
    }
}

type Public = HashMap<(String, String), Seen>;
/// When each failure's time off ends, and when the pools' code settings were then written.
type Unreached = HashMap<(String, String), (Instant, Option<SystemTime>)>;

fn public() -> std::sync::MutexGuard<'static, Public> {
    static SEEN: std::sync::LazyLock<Mutex<Public>> = std::sync::LazyLock::new(Mutex::default);
    SEEN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn unreached() -> std::sync::MutexGuard<'static, Unreached> {
    static SEEN: std::sync::LazyLock<Mutex<Unreached>> = std::sync::LazyLock::new(Mutex::default);
    SEEN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// When the pools' code settings were last written.
fn settings_written(config: &Path) -> Option<SystemTime> {
    std::fs::metadata(purlis_core::machine::dir(config).join(poolcode::FILE))
        .and_then(|file| file.modified())
        .ok()
}

/// What the forge says of `repo`, asked once a run where it says either.
fn seen(outside: &dyn Outside, repo: &ConfirmedRepo) -> Seen {
    let key = (repo.host.clone(), repo.path.clone());
    if let Some(seen) = public().get(&key) {
        return seen.clone();
    }
    let seen = outside.seen(repo);
    if seen != Seen::Unknown {
        public().insert(key, seen.clone());
    }
    seen
}

/// **The line a fetch leaves** (D6.14): where it went, what was asked, what the runner's clone
/// holds of it and how it ended. A commit is named by its id, and nothing is a secret.
fn line(
    asks: &Asks,
    address: &str,
    wants: &[ForgeWant],
    ended: &Result<Vec<ForgeWant>, Refusal>,
) -> String {
    let oids = |wants: &[ForgeWant]| {
        let oids: Vec<&str> = wants.iter().map(|want| want.oid.as_str()).collect();
        if oids.is_empty() {
            "none".to_owned()
        } else {
            oids.join(" ")
        }
    };
    let (held, outcome) = match ended {
        Ok(held) => (oids(held), "answered".to_owned()),
        Err(why) => ("none".to_owned(), format!("{}: {}", why.code, why.why)),
    };
    format!(
        "purlis: forge fetch on pool {} runner {} of {address}: asked {}, held {held}, {outcome}",
        asks.pool,
        asks.runner.as_deref().unwrap_or("unnamed"),
        oids(wants),
    )
}

/// One clone's send, as the choice reads it.
pub(super) struct Clone_<'a> {
    pub(super) repo: &'a Path,
    pub(super) branch: &'a str,
    pub(super) confirmed: &'a [ConfirmedRepo],
    pub(super) now: Instant,
}

/// **The commits the runner's clone took from the forge**, or why the code goes over the link:
/// every condition that needs the forge, the sizing, then the fetch of the tips and, for a tip
/// the forge did not serve, of where the branch and it last met.
pub(super) fn history(
    asks: &Asks,
    clone: &Clone_<'_>,
    have: &[String],
    pin: &dyn Pin,
    outside: &dyn Outside,
) -> Result<Vec<String>, OverLink> {
    let upstream = wants::upstream_url(clone.repo, clone.branch);
    let picked =
        wants::picked(clone.confirmed, upstream.as_deref()).ok_or(OverLink::NoConfirmedRepo)?;
    let (host, port) = confirmed::address_of(&picked.host);
    if pinned_forge(pin, &host, port).is_some() {
        return Err(OverLink::HostPinned);
    }
    let reached = (asks.pool.clone(), picked.host.clone());
    let written = settings_written(&asks.config);
    if unreached()
        .get(&reached)
        .is_some_and(|(until, then)| clone.now < *until && *then == written)
    {
        return Err(OverLink::Unreachable);
    }
    let off = (clone.now + OFF_AFTER_A_FAILURE, written);
    let Seen::Public { default_branch } = seen(outside, picked) else {
        return Err(OverLink::NotKnownPublic);
    };
    let address = wants::address_of(picked).ok_or(OverLink::NoConfirmedRepo)?;
    let bounds = poolcode::read(&asks.config)
        .forge_bounds(&asks.pool)
        .ok_or(OverLink::PoolSaysLink)?;
    let tips = wants::tip_wants(clone.repo, clone.branch, default_branch.as_deref())
        .map_err(|_| OverLink::NothingProven)?;
    let bases = choice::weigh(
        clone.repo,
        clone.branch,
        have,
        &tips,
        bounds,
        asks.most_bytes,
    )
    .map_err(|_| OverLink::NothingProven)??;

    let ask = |wants: &[ForgeWant], bound: Bound| {
        let ended = outside
            .fetch(address.url(), wants, &bases, bound)
            .and_then(|held| {
                wants::answered(wants, held).map_err(|why| Refusal {
                    code: String::new(),
                    why: why.to_string(),
                    data: None,
                })
            });
        tracing::info!("{}", line(asks, address.url(), wants, &ended));
        ended.map_err(|why| {
            if why.code == session::OVER_SIZE {
                return OverLink::OverSize;
            }
            // A drop of this window's own is no failure of the forge's.
            if why.code != session::NOT_STARTED {
                unreached().insert(reached.clone(), off);
                // Whether it is still public is asked again.
                public().remove(&(picked.host.clone(), picked.path.clone()));
            }
            OverLink::FetchFailed
        })
    };
    let started = Instant::now();
    let mut held = ask(
        &tips,
        Bound {
            most_bytes: asks.most_bytes,
            within: asks.within,
        },
    )?;
    let meets = wants::base_wants(clone.repo, clone.branch, &tips, &held)
        .map_err(|_| OverLink::NothingProven)?;
    // The second ask gets what the first left of the bytes and the time, so the two together
    // stay within the pool's code size and send time; with too little left, it is not made.
    if !meets.is_empty() {
        let taken: Vec<&str> = held.iter().map(|want| want.oid.as_str()).collect();
        let left = Bound {
            most_bytes: choice::brought(clone.repo, &taken, &bases)
                .map_or(0, |brought| asks.most_bytes.saturating_sub(brought)),
            within: asks.within.saturating_sub(started.elapsed()),
        };
        if left.most_bytes > 0 && left.within >= Duration::from_secs(1) {
            held.extend(ask(&meets, left)?);
        }
    }
    if held.is_empty() {
        unreached().insert(reached, off);
        public().remove(&(picked.host.clone(), picked.path.clone()));
        return Err(OverLink::Unreachable);
    }
    unreached().remove(&reached);
    Ok(held.into_iter().map(|want| want.oid).collect())
}

/// **Before the send of the clone `repo` at `rel`**: where its history comes from the forge, adds
/// to `have` what the runner's clone now holds of it. The project's own repository goes over the
/// link.
pub(super) fn first(
    link: &HostLink,
    project: &str,
    root: &Path,
    rel: &str,
    repo: &Path,
    branch: Option<&str>,
    have: &mut Vec<String>,
) {
    let Some(workspace) = rel
        .strip_prefix("workspaces/")
        .and_then(|rest| rest.split('/').next())
    else {
        return;
    };
    let Some(asks) = link.forge_asks() else {
        return;
    };
    let mut asked = Asked {
        source: poolcode::read(&asks.config).code_source(&asks.pool).acts,
        link_leaves_this_machine: asks.leaves_this_machine,
        runner_fetches: true,
        from_forge: code_from_forge(root, workspace).allows(),
    };
    // The runner is asked only where nothing on this desktop has ruled the forge out.
    let mut chosen = choice::may(asked);
    if chosen.is_ok() {
        match link.heads_held(project, rel) {
            Ok(Some(held)) => {
                asked.runner_fetches = held.abilities.contains(&Ability::FetchForge);
                have.clear();
                have.extend(
                    held.heads
                        .into_iter()
                        .map(|one| one.oid)
                        .filter(|oid| codelink::a_held_commit(repo, oid)),
                );
            }
            _ => asked.runner_fetches = false,
        }
        chosen = choice::may(asked);
    }
    let taken = chosen.and_then(|()| {
        // A clone on no branch has nothing to weigh or to want.
        let branch = branch
            .map(str::to_owned)
            .or_else(|| codelink::current_branch(repo))
            .ok_or(OverLink::NothingProven)?;
        let confirmed =
            confirmed::repos_of_clone(&asks.config, repo).map_err(|_| OverLink::NoConfirmedRepo)?;
        let linked = Linked {
            link,
            project,
            rel,
        };
        history(
            &asks,
            &Clone_ {
                repo,
                branch: &branch,
                confirmed: &confirmed,
                now: Instant::now(),
            },
            have,
            &PolicyPin::of(root),
            &linked,
        )
    });
    match taken {
        Ok(oids) => have.extend(oids),
        // A pool on its default says nothing: it asked for the link.
        Err(OverLink::PoolSaysLink) => {}
        Err(why) => tracing::info!(
            "purlis: {} goes over the link: {}",
            super::shown(rel),
            why.said()
        ),
    }
}

#[cfg(all(test, unix))]
mod tests;
