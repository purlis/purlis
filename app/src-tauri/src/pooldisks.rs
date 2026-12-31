// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each pool's disk, looked at in the background** (#10756, D-DISK-13): what its page, its row and
//! the one Notice of a low disk say is `purlis_core::pooldisk`'s; this reads both halves of it.
//!
//! - **The runner's half** comes over a link the window keeps already, and none is opened for it: a
//!   link wakes a suspended runner (#2051). A pool with none is asked once it has one.
//! - **The engine's half**, its older runners' homes and the runner images, is read through its
//!   `docker`. One on another machine is reached only while the pool is linked, and a cluster's is
//!   not this desktop's to read.
//! - **At most every ten minutes for each pool, and never while every window is hidden.** A runner
//!   that has only begun to measure is asked again a minute later, and an older runner that came or
//!   went is looked for at once: neither makes the runner measure sooner.
//! - On a thread of its own ([`keep_looking`]), so no send, start or page waits for it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_core::pooldisk::{EnginesPart, Reading, RunnersPart};

use crate::hostedsessions::Connection;
use crate::runnerlinks::Machine;

/// How often it is seen whether a pool is due.
const TICKS_EVERY: Duration = Duration::from_secs(15);

/// How soon a runner that has begun to measure is asked what it found.
const MEASURED_WITHIN: Duration = Duration::from_secs(60);

/// Where a pool's engine is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EngineAt {
    ThisMachine,
    AnotherMachine,
    /// A cluster's, which this desktop does not read.
    ACluster,
    /// A machine without Docker.
    Nowhere,
}

/// A pool this machine keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pool {
    pub(crate) name: String,
    pub(crate) disk: String,
    pub(crate) engine: EngineAt,
    /// Its older runners, by name.
    pub(crate) older: Vec<String>,
}

/// What a look reads through.
pub(crate) trait Places {
    /// Whether every window is hidden, so nobody would see what is read.
    fn hidden(&self) -> bool;
    fn pools(&self) -> Result<Vec<Pool>, String>;
    fn keeps_a_link_to(&self, pool: &str) -> bool;
    fn runner(&self, pool: &str) -> RunnersPart;
    fn engine(&self, pool: &str) -> EnginesPart;
}

/// A pool's last look.
struct Looked {
    /// When both halves were.
    whole: Instant,
    /// When its runner was asked.
    asked: Instant,
    linked: bool,
    measuring: bool,
    older: Vec<String>,
}

/// What is due of a pool.
#[derive(PartialEq, Eq)]
enum Due {
    Whole,
    /// Its runner's half: the engine's was read lately.
    Runner,
    Nothing,
}

/// **When each pool was looked at.**
pub(crate) struct Looks {
    every: Duration,
    pools: BTreeMap<String, Looked>,
}

impl Default for Looks {
    fn default() -> Looks {
        Looks {
            every: purlis_core::sweep::Limits::default().measure_closed_every,
            pools: BTreeMap::new(),
        }
    }
}

impl Looks {
    /// **Looks at each pool that is due** at `now`, `at` seconds since the epoch, handing each
    /// reading to `tell`. Answers the pools this machine keeps, or `None` where they can't be read or
    /// every window is hidden.
    pub(crate) fn look(
        &mut self,
        places: &dyn Places,
        now: Instant,
        at: u64,
        tell: &mut dyn FnMut(&str, Reading),
    ) -> Option<Vec<String>> {
        if places.hidden() && at == u64::MAX {
            return None;
        }
        let pools = match places.pools() {
            Ok(pools) => pools,
            Err(why) => {
                tracing::debug!("purlis: no pool's disk was looked at: {why}");
                return None;
            }
        };
        self.pools
            .retain(|name, _| pools.iter().any(|pool| pool.name == *name));
        for pool in &pools {
            let linked = places.keeps_a_link_to(&pool.name);
            let due = self.due(pool, linked, now);
            if due == Due::Nothing {
                continue;
            }
            let runner = match linked {
                true => places.runner(&pool.name),
                false if pool.engine == EngineAt::ThisMachine => places.runner(&pool.name),
                false => RunnersPart::NotLinked,
            };
            let engine = match pool.engine {
                EngineAt::Nowhere => EnginesPart::NoEngine,
                EngineAt::ACluster => places.engine(&pool.name),
                EngineAt::AnotherMachine if !linked && due == Due::Runner => EnginesPart::NotRead,
                _ if due == Due::Runner => EnginesPart::NotRead,
                _ => places.engine(&pool.name),
            };
            let measuring = matches!(&runner, RunnersPart::Said(said) if said.holders.is_none());
            let whole = match self.pools.get(&pool.name) {
                Some(was) if due == Due::Runner => was.whole,
                _ => now,
            };
            self.pools.insert(
                pool.name.clone(),
                Looked {
                    whole,
                    asked: now,
                    linked,
                    measuring,
                    older: pool.older.clone(),
                },
            );
            tell(
                &pool.name,
                Reading {
                    disk: pool.disk.clone(),
                    runner,
                    engine,
                    at,
                },
            );
        }
        Some(pools.into_iter().map(|pool| pool.name).collect())
    }

    fn due(&self, pool: &Pool, linked: bool, now: Instant) -> Due {
        let Some(was) = self.pools.get(&pool.name) else {
            return Due::Whole;
        };
        let since = |then: Instant| now.saturating_duration_since(then);
        if since(was.whole) >= self.every / 2 || was.older.len() < pool.older.len() {
            return Due::Whole;
        }
        // Another machine's engine was not reached while there was no link.
        if linked && !was.linked {
            return match pool.engine {
                EngineAt::AnotherMachine => Due::Whole,
                _ => Due::Runner,
            };
        }
        if linked && was.measuring && since(was.asked) >= MEASURED_WITHIN * 4 {
            return Due::Runner;
        }
        Due::Nothing
    }
}

/// This machine's pools, the window's links and the pools' engines.
struct Here {
    config: PathBuf,
    connection: Arc<Connection>,
}

impl Places for Here {
    fn hidden(&self) -> bool {
        crate::measure::shown().every_hidden()
    }

    fn pools(&self) -> Result<Vec<Pool>, String> {
        use purlis_core::runners;
        let said = |why: runners::Refused| why.to_string();
        let kept = runners::draining(&self.config).map_err(said)?;
        let pool = |name: &str, engine: EngineAt| Pool {
            name: name.to_owned(),
            disk: purlis_core::pooldisk::disk_of(&self.config, name),
            engine,
            older: kept
                .iter()
                .filter(|one| one.pool() == name)
                .map(|one| one.name().to_owned())
                .collect(),
        };
        let docker = runners::pools(&self.config).map_err(said)?;
        let clusters = runners::cluster_pools(&self.config).map_err(said)?;
        let hosts = runners::host_pools(&self.config).map_err(said)?;
        Ok(docker
            .iter()
            .map(|one| {
                let at = match one.on_another_machine() {
                    true => EngineAt::AnotherMachine,
                    false => EngineAt::ThisMachine,
                };
                pool(one.name(), at)
            })
            .chain(
                clusters
                    .iter()
                    .map(|one| pool(one.name(), EngineAt::ACluster)),
            )
            .chain(hosts.iter().map(|one| pool(one.name(), EngineAt::Nowhere)))
            .collect())
    }

    fn keeps_a_link_to(&self, pool: &str) -> bool {
        self.connection.keeps_a_link_to(pool)
    }

    fn runner(&self, pool: &str) -> RunnersPart {
        self.connection.pools_disk_held(pool)
    }

    fn engine(&self, pool: &str) -> EnginesPart {
        match Machine::here(&self.config).and_then(|here| here.for_pool(pool)) {
            Ok(machine) => purlis_core::pooldisk::engines_part(&self.config, &machine.docker, pool),
            Err(why) => {
                tracing::debug!("purlis: the engine of pool {pool} was not read: {why}");
                EnginesPart::NotRead
            }
        }
    }
}

/// **Looks for as long as the app runs.** A failed look is said and survived.
pub(crate) fn keep_looking(app: tauri::AppHandle) {
    use tauri::Manager;
    let spawned = std::thread::Builder::new()
        .name("purlis-pool-disk".into())
        .spawn(move || {
            let mut looks = Looks::default();
            loop {
                std::thread::sleep(TICKS_EVERY);
                let Some(host) = app.try_state::<crate::sessionhost::SessionHost>() else {
                    continue;
                };
                let Some(config) = purlis_core::machine::config_root() else {
                    continue;
                };
                let here = Here {
                    config,
                    connection: host.connection(),
                };
                let looked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let at = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_secs());
                    let kept = looks.look(&here, Instant::now(), at, &mut |pool, reading| {
                        purlis_core::pooldisk::read(pool, reading);
                    });
                    if let Some(kept) = kept {
                        purlis_core::pooldisk::keep_only(&kept);
                    }
                }));
                if looked.is_err() {
                    tracing::warn!("purlis: a look at the pools' disks failed, and is made again");
                }
            }
        });
    if let Err(why) = spawned {
        tracing::warn!("purlis: the pools' disks are not looked at: {why}");
    }
}

#[cfg(test)]
mod tests;
