// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the window says of a pool's disk** (#10756, D-DISK-13, `docs/disk.md`): how much is free,
//! what holds the rest by kind, and the one Notice while it is low.
//!
//! - **Two halves.** The runner's host says its own part over the link ([`DiskHeld`]); the desktop
//!   reads older runners and images from the engine. Either may be missing.
//! - **A part that was never read says so** ([`NOT_READ`]), never a size of nothing. A kind that
//!   holds nothing is not listed. **One read before and not now keeps its number and says when it was
//!   read**, for as long as the app runs: a pool that lost its link, and one kind a later look could
//!   not measure.
//! - **Low and almost full** go by the disk's size, as the Mac's do ([`Pressure::next`]).
//! - **One Notice for one disk**: pools on one engine share theirs, and one of them that had no room
//!   for a send or a start has the more serious Notice ([`crate::poolroom`]), so this one is not
//!   given.
//!
//! Plain Rust that reads no disk, no engine and no clock: the app hands it each reading.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use purlis_session_protocol::session::{DiskHeld, HolderKind};

use crate::dockerpool::{Docker, Refused};
use crate::poolsetup::doctoring::and_listed;
use crate::reposmodel::Pressure;
use crate::sweep::Limits;
use crate::taskdisk::free_said;

/// What a part that could not be read says.
pub const NOT_READ: &str = "not read";

const BEING_MEASURED: &str = "being measured";

/// Readings at most this many seconds apart are of one look, which asks a runner again while it
/// measures.
const ONE_LOOK: u64 = 5 * 60;

/// **The runner's half**, as a look found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnersPart {
    Said(DiskHeld),
    /// Its version does not say it: from before 1.142.
    OlderVersion,
    /// The window keeps no link to it now, and makes none to ask.
    NotLinked,
    /// Its link is up, and it did not answer.
    NotAnswered,
}

/// **The engine's half**, in bytes, each `None` where it could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnginesPart {
    Read {
        /// The pool's older runners' homes.
        older: Option<u64>,
        /// The runner images purlis knows of there.
        images: Option<u64>,
    },
    /// The engine is not this desktop's to read, a cluster's, or did not answer.
    NotRead,
    /// A machine without Docker: it has neither.
    NoEngine,
}

/// One look at a pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Which disk it is: the same for two pools on one engine.
    pub disk: String,
    pub runner: RunnersPart,
    pub engine: EnginesPart,
    /// When it was read, in seconds since the epoch.
    pub at: u64,
}

/// **A pool's disk, as its page says it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// What is free of how much, and whether that is low.
    pub free: String,
    /// What holds the rest: the largest first, then what is not known.
    pub rows: Vec<Row>,
    /// Why the runner's half is missing, or is from before.
    pub why: Option<String>,
    /// When the runner last said its half, in seconds since the epoch, where it did.
    pub at: Option<u64>,
    /// A few words for the pool's line in the list, while it is low.
    pub low: Option<LowWords>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub said: String,
    /// When it was read, where the page's other numbers are newer.
    pub at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowWords {
    pub said: String,
    pub almost_full: bool,
}

/// Where a low disk's Notice leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// The pool's older runners, each of which can be removed there.
    OlderRunners,
    Pool,
}

/// **A low disk, as its one Notice says it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Low {
    /// Every pool on it.
    pub pools: Vec<String>,
    pub said: String,
    pub almost_full: bool,
    pub shows: Shows,
    /// The pool its way out leads to: the one the largest holder is of.
    pub pool: String,
    /// Which fall of this process it is: a Notice put away stays so until a later one.
    pub fall: u32,
    /// When what is free was read, where no runner on that disk said it at its last look.
    pub at: Option<u64>,
}

/// What holds a disk, by kind, in the order equal and unread ones are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    BuildOutputs,
    BranchFolders,
    /// The same with their build outputs, whose own size is not known.
    WholeBranchFolders,
    Caches,
    Repositories,
    Profiles,
    OlderRunners,
    Images,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::BuildOutputs => "Build outputs",
            Kind::BranchFolders => "Branch folders",
            Kind::WholeBranchFolders => "Branch folders, with their build outputs",
            Kind::Caches => "Caches",
            Kind::Repositories => "Repositories",
            Kind::Profiles => "Conversations and sign-ins",
            Kind::OlderRunners => "Older runners",
            Kind::Images => "Runner images",
        }
    }
}

/// How much one kind holds, as far as it is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowSize {
    /// How many bytes, and when they were read.
    Bytes(u64, u64),
    Measuring,
    NotRead,
}

/// What a disk was at its last reading, for its Notice.
#[derive(Debug, Clone)]
struct Fallen {
    pressure: Pressure,
    free: u64,
    /// When that was read.
    at: u64,
    /// What was free as `fall` was counted.
    told: u64,
    fall: u32,
}

/// How a pool's runner answered its last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastAnswer {
    Said,
    OlderVersion,
    NotLinked,
    Nothing,
}

/// How a pool's engine answered its last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Engine {
    Asked,
    None,
}

/// **What is known of one pool's disk**: each part as it was read last, with when.
#[derive(Debug, Clone)]
struct Known {
    disk: String,
    runner: LastAnswer,
    engine: Engine,
    /// What is free, of how much, and when that was read.
    free: Option<(u64, u64, u64)>,
    /// Each kind the runner said, in bytes, and when.
    kinds: Vec<(HolderKind, u64, u64)>,
    /// The runner has begun to measure and said nothing of any kind yet.
    measuring: bool,
    older: Option<(u64, u64)>,
    images: Option<(u64, u64)>,
}

impl Known {
    fn none(disk: String) -> Known {
        Known {
            disk,
            runner: LastAnswer::NotLinked,
            engine: Engine::Asked,
            free: None,
            kinds: Vec::new(),
            measuring: false,
            older: None,
            images: None,
        }
    }

    /// Takes in what `now` read; what it did not read stays as it was.
    fn takes(&mut self, now: Reading) {
        let at = now.at;
        self.runner = match now.runner {
            RunnersPart::Said(said) => {
                if let Some((free, size)) = said.free.zip(said.size).filter(|(_, size)| *size > 0) {
                    self.free = Some((free, size, at));
                }
                self.measuring = said.holders.is_none();
                if said.holders.is_some() {
                    self.kinds
                        .retain(|(kind, ..)| *kind == HolderKind::BuildOutputs);
                }
                for one in said.holders.unwrap_or_default() {
                    self.kinds.retain(|(kind, ..)| *kind != one.kind);
                    self.kinds.push((one.kind, one.bytes, at));
                }
                LastAnswer::Said
            }
            RunnersPart::OlderVersion if at == 0 => LastAnswer::OlderVersion,
            RunnersPart::OlderVersion => LastAnswer::Nothing,
            RunnersPart::NotLinked => {
                self.kinds.clear();
                LastAnswer::NotLinked
            }
            RunnersPart::NotAnswered => LastAnswer::Nothing,
        };
        self.engine = match now.engine {
            EnginesPart::Read { older, images } => {
                self.older = older.map(|bytes| (bytes, at)).or(self.older);
                self.images = images.map(|bytes| (bytes, at)).or(self.images);
                Engine::Asked
            }
            EnginesPart::NotRead => Engine::Asked,
            EnginesPart::NoEngine => Engine::None,
        };
    }

    fn of(&self, wanted: HolderKind) -> Option<(u64, u64)> {
        self.kinds
            .iter()
            .find(|(kind, ..)| *kind == wanted)
            .map(|(_, bytes, at)| (*bytes, *at))
    }

    /// When the runner last said anything of its disk.
    fn runner_at(&self) -> Option<u64> {
        let kinds = self.kinds.iter().map(|(.., at)| *at);
        kinds.chain(self.free.map(|(.., at)| at)).max()
    }

    /// What holds it: the largest first, then what is being measured, then what was not read. A kind
    /// that holds nothing is left out.
    fn sizes(&self) -> Vec<(Kind, RowSize)> {
        let read = |read: Option<(u64, u64)>| {
            read.map_or(RowSize::Bytes(0, 0), |(bytes, at)| {
                RowSize::Bytes(bytes, at)
            })
        };
        let mut all = if self.kinds.is_empty() {
            // The runner names the rest once it says anything of them.
            let size = match !self.measuring && self.runner == LastAnswer::Said {
                true => RowSize::Measuring,
                false => RowSize::NotRead,
            };
            vec![
                (Kind::BuildOutputs, size),
                (Kind::BranchFolders, size),
                (Kind::Caches, size),
            ]
        } else {
            let (folders, outputs) = (
                self.of(HolderKind::BranchFolders),
                self.of(HolderKind::BuildOutputs),
            );
            // A runner says its branch folders with the build outputs in them.
            let folders = match (folders, outputs) {
                (Some((all, at)), Some((outputs, then))) => {
                    // Two readings, or folders that changed under one: no size is made up of them.
                    let rest = Some(all.saturating_sub(outputs)).filter(|_| at >= then);
                    let size = rest.map_or(RowSize::Measuring, |rest| RowSize::Bytes(rest, at));
                    (Kind::BranchFolders, size)
                }
                (Some((all, at)), None) if all > 0 => {
                    (Kind::WholeBranchFolders, RowSize::Bytes(all, at))
                }
                (folders, _) => (Kind::BranchFolders, read(folders)),
            };
            vec![
                (Kind::BuildOutputs, read(outputs)),
                folders,
                (Kind::Caches, read(self.of(HolderKind::Caches))),
                (Kind::Repositories, read(self.of(HolderKind::Repositories))),
                (Kind::Profiles, read(self.of(HolderKind::Profiles))),
            ]
        };
        if self.engine == Engine::Asked {
            all.push((Kind::OlderRunners, read(self.older)));
            all.push((Kind::Images, read(self.images)));
        }
        all.retain(|(_, size)| !matches!(size, RowSize::Bytes(0, _)));
        all.sort_by_key(|(_, size)| match size {
            RowSize::Bytes(168_000_000_000, _) => (0, std::cmp::Reverse(1)),
            RowSize::Bytes(bytes, _) => (0, std::cmp::Reverse(*bytes)),
            RowSize::Measuring => (1, std::cmp::Reverse(0)),
            RowSize::NotRead => (2, std::cmp::Reverse(0)),
        });
        all
    }
}

/// **Every pool's disk, as it was read last.**
#[derive(Debug, Default)]
pub struct Disks {
    limits: Limits,
    pools: BTreeMap<String, Known>,
    fallen: BTreeMap<String, Fallen>,
    falls: u32,
}

impl Disks {
    /// **Pool `pool`'s disk was looked at.** What could not be read stays as it was read before, on
    /// the same disk.
    pub fn read(&mut self, pool: &str, mut now: Reading) {
        now.disk = format!("{}:{pool}", now.disk);
        if let RunnersPart::Said(said) = &now.runner
            && let (Some(free), Some(size)) = (said.free, said.size)
        {
            self.fell(&now.disk, free, size, now.at);
        }
        let mut known = self
            .pools
            .remove(pool)
            .filter(|was| was.disk == now.disk)
            .unwrap_or_else(|| Known::none(now.disk.clone()));
        known.takes(now);
        self.pools.insert(pool.to_owned(), known);
        self.forget_disks();
    }

    /// Only `pools` are kept on this machine: nothing is said of any other.
    pub fn keep_only(&mut self, pools: &[String]) {
        self.pools
            .retain(|pool, _| pools.contains(pool) || !pool.is_empty());
        self.forget_disks();
    }

    fn forget_disks(&mut self) {
        let pools = &self.pools;
        self.fallen
            .retain(|disk, _| pools.values().any(|one| one.disk == *disk));
    }

    fn fell(&mut self, disk: &str, free: u64, size: u64, at: u64) {
        // A filesystem of no size answered no figure.
        if size == 0 {
            return;
        }
        let was = self.fallen.get(disk);
        let before = was.map_or(Pressure::Off, |one| one.pressure.clone());
        drop(before);
        let pressure = Pressure::next(free, size, &Pressure::Off, &self.limits);
        if !pressure.is_on() {
            self.fallen.remove(disk);
            return;
        }
        let step = self.limits.on_disk(size).step;
        let same = was
            .filter(|one| pressure != Pressure::Floor || one.told > self.limits.on_disk(size).floor)
            .filter(|one| free > one.told.saturating_sub(step));
        let (fall, told) = match same {
            Some(one) => (one.fall, one.told),
            None => {
                self.falls = self.falls.wrapping_add(1);
                (self.falls, free)
            }
        };
        self.fallen.insert(
            disk.to_owned(),
            Fallen {
                pressure,
                free,
                at,
                told,
                fall,
            },
        );
    }

    /// **What the page of `pool` says**, once it was looked at.
    pub fn shown(&self, pool: &str) -> Option<Shown> {
        let known = self.pools.get(pool)?;
        let fallen = self.fallen.get(&known.disk);
        let almost_full = fallen.is_some_and(|one| one.pressure == Pressure::Floor);
        let at = known.runner_at();
        let free = known.free.map(|(free, size, _)| {
            let low = match fallen {
                None => "",
                Some(_) if almost_full => ", almost full",
                Some(_) => ", low",
            };
            format!("{} of {}{low}", free_said(free), free_said(size))
        });
        let why = match known.runner {
            LastAnswer::Said => None,
            LastAnswer::OlderVersion => {
                Some("this runner's version does not say what holds its disk.")
            }
            LastAnswer::NotLinked => Some("purlis has no link to this runner now."),
            LastAnswer::Nothing => {
                Some("purlis asked this runner about its disk, and it did not answer.")
            }
        };
        let of_engine = known.older.into_iter().chain(known.images);
        let newest = of_engine.map(|(_, at)| at).chain(at).max();
        let rows = known.sizes().into_iter().map(|(kind, size)| {
            // The page says once when a runner with no link was read, and not again on each row.
            let newest = match kind {
                Kind::OlderRunners | Kind::Images => newest,
                _ => at,
            };
            let (said, at) = match size {
                RowSize::Bytes(bytes, at) => (free_said(bytes), Some(at)),
                RowSize::Measuring => (BEING_MEASURED.to_owned(), None),
                RowSize::NotRead => (NOT_READ.to_owned(), None),
            };
            Row {
                label: kind.label().to_owned(),
                said,
                at: at.filter(|at| newest.is_some_and(|newest| newest - at > ONE_LOOK)),
            }
        });
        Some(Shown {
            free: free.unwrap_or_else(|| match known.runner {
                LastAnswer::Said => "0 GB".to_owned(),
                _ => NOT_READ.to_owned(),
            }),
            rows: rows.collect(),
            why: why.map(str::to_owned),
            at: newest,
            low: fallen.map(|one| LowWords {
                said: format!(
                    "Disk {}, {} free",
                    if almost_full { "almost full" } else { "low" },
                    free_said(one.free)
                ),
                almost_full,
            }),
        })
    }

    /// **Each low disk, once**, but for one that a pool of `no_room` is on: that pool's own Notice
    /// says it.
    pub fn low(&self, no_room: &[String]) -> Vec<Low> {
        self.fallen
            .iter()
            .filter_map(|(disk, fallen)| {
                let on_it = || self.pools.iter().filter(|(_, one)| one.disk == *disk);
                let pools: Vec<String> = on_it().map(|(pool, _)| pool.clone()).collect();
                if pools.is_empty() && no_room.is_empty() {
                    return None;
                }
                let mut largest: Option<(&String, Kind, u64)> = None;
                for (pool, known) in on_it() {
                    if let Some((kind, RowSize::Bytes(bytes, _))) = known.sizes().first().copied()
                        && largest.is_none_or(|(_, _, most)| bytes > most)
                    {
                        largest = Some((pool, kind, bytes));
                    }
                }
                let almost_full = fallen.pressure == Pressure::Floor;
                let mut said = format!(
                    "Disk is {} on {}: {} free.",
                    if almost_full { "almost full" } else { "low" },
                    and_listed(&pools),
                    free_said(fallen.free)
                );
                if let Some((_, kind, bytes)) = largest {
                    said.push_str(&format!(" {} hold {}.", kind.label(), free_said(bytes)));
                }
                if largest.is_none() {
                    said.push_str(" Nothing holds it.");
                }
                Some(Low {
                    said,
                    almost_full,
                    shows: match largest {
                        Some((_, Kind::Images, _)) => Shows::OlderRunners,
                        _ => Shows::Pool,
                    },
                    pool: largest.map_or_else(
                        || pools.first().cloned().unwrap_or_default(),
                        |(pool, ..)| pool.clone(),
                    ),
                    fall: fallen.fall,
                    at: on_it()
                        .all(|(_, one)| one.runner == LastAnswer::OlderVersion)
                        .then_some(fallen.at),
                    pools,
                })
            })
            .collect()
    }
}

/// **What pool `pool`'s engine, reached by `docker`, says of its disk.**
#[must_use]
pub fn engines_part(config: &Path, docker: &Docker, pool: &str) -> EnginesPart {
    let older = older_homes(config, docker, pool);
    let images = crate::pulledimages::held_on(config, docker);
    for why in [older.as_ref().err(), images.as_ref().err()]
        .into_iter()
        .flatten()
    {
        tracing::debug!("purlis: part of the disk of pool {pool} was not read: {why}");
    }
    EnginesPart::Read {
        older: older.ok(),
        images: images.ok(),
    }
}

/// What the homes of `pool`'s older runners hold together. Refused where the size of one is not
/// known: the others' sum would be too small.
fn older_homes(config: &Path, docker: &Docker, pool: &str) -> Result<u64, Refused> {
    let older: Vec<String> = crate::runners::draining(config)
        .map_err(|why| Refused(why.to_string()))?
        .iter()
        .filter(|one| one.pool() == pool)
        .map(|one| one.made.runner.volume())
        .collect();
    if older.is_empty() {
        return Ok(0);
    }
    let held = docker.homes_held()?;
    older
        .iter()
        .map(|home| held.get(home).copied().flatten())
        .sum::<Option<u64>>()
        .ok_or_else(|| Refused("the engine did not say what an older runner's home holds".into()))
}

/// **Which disk pool `pool` is on** ([`Reading::disk`]): its engine's, as this machine's own records
/// name it, so no engine is asked; its own where they name none, as for a cluster pool.
#[must_use]
pub fn disk_of(config: &Path, pool: &str) -> String {
    match crate::pulledimages::engine_of(config, pool) {
        Ok(Some(engine)) => format!("engine:{engine}"),
        _ => format!("pool:{pool}"),
    }
}

/// This process's.
static DISKS: OnceLock<Mutex<Disks>> = OnceLock::new();

/// Who is told each time what is said of them changes.
static TELL: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

fn disks() -> MutexGuard<'static, Disks> {
    DISKS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// **Tells the window with `tell` each time a pool's disk was read.** Set once; a later call
/// changes nothing.
pub fn telling(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TELL.set(tell);
}

fn changed(change: impl FnOnce(&mut Disks)) {
    change(&mut disks());
    if let Some(tell) = TELL.get() {
        tell();
    }
}

/// [`Disks::read`], of this process's.
pub fn read(pool: &str, now: Reading) {
    changed(|disks| disks.read(pool, now));
}

/// [`Disks::keep_only`], of this process's. Nothing is told where each pool read is kept still.
pub fn keep_only(pools: &[String]) {
    if disks().pools.keys().any(|pool| !pools.contains(pool)) {
        changed(|disks| disks.keep_only(pools));
    }
}

/// Pool `pool` is removed: nothing more is said of its disk.
pub fn forget(pool: &str) {
    changed(|disks| {
        let rest: Vec<String> = disks
            .pools
            .keys()
            .filter(|one| *one != pool)
            .cloned()
            .collect();
        disks.keep_only(&rest);
    });
}

/// [`Disks::shown`], of this process's.
#[must_use]
pub fn shown(pool: &str) -> Option<Shown> {
    disks().shown(pool)
}

/// Every pool that was looked at, by name, with what its page says.
#[must_use]
pub fn every() -> Vec<(String, Shown)> {
    let disks = disks();
    let names = disks.pools.keys();
    names
        .filter_map(|pool| Some((pool.clone(), disks.shown(pool)?)))
        .collect()
}

/// **Each low disk to give a Notice of now**: none that a pool with no room is on
/// ([`crate::poolroom::found_now`]).
#[must_use]
pub fn low_now() -> Vec<Low> {
    let no_room: Vec<String> = crate::poolroom::found_now()
        .into_iter()
        .map(|one| one.pool)
        .collect();
    disks().low(&no_room)
}

#[cfg(test)]
mod tests;
