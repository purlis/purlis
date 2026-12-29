// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Build slots: one machine-wide limit on chats' heavy builds** (#9561,
//! `docs/design/build-slots.md`). This is the pool and the host's line (the design's part 1),
//! and the shim that asks for a slot ([`shim`], part 2).
//!
//! - **The pool** ([`Pool`]) is a value in the session host's memory, shared by every project
//!   the host holds, never written to disk. It has [`Shape::slots`] slots of [`Shape::width`]
//!   cores each, from the core count.
//! - **A lease is a connection** ([`Slots`]): a chat's `build_slot` line on its own hook socket,
//!   admitted by its token as every hook line is, hands the connection here. The host keeps it
//!   open, tells it its place and then its grant, and one thread polls every held and waiting
//!   connection. When the connection ends, as the kernel ends it when the asker exits or is
//!   killed, what it held is freed. A slot cannot leak.
//! - **Who goes next:** one slot per chat; the chat that has waited longest first, its age
//!   running from its first unmet request and kept across a re-ask within
//!   [`KEEPS_ITS_PLACE_FOR`]. Free slots are granted before anyone goes narrow: a chat that has
//!   waited [`WAITS_AT_MOST`] is told to build at once, [`NARROW`] wide, while fewer than
//!   [`Shape::most_overflowing`] do machine-wide, and its wait is then met, as by a grant.
//! - **Fails open, never wide** ([`Next::of`]): whatever the host answers, or fails to, the
//!   asker builds, and always under a width no greater than a slot's.
//! - **Counts only:** what a chat is told names no other chat.
//! - **The asker** is a chat's `cargo` shim, which runs `purlis build-slot` ([`shim`], part 2).

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[cfg(unix)]
mod held;
#[cfg(unix)]
pub use held::Slots;
#[cfg(unix)]
pub mod shim;

/// How wide a build runs that waited too long or was refused a place: 2, or a slot's width
/// where that is narrower.
pub const NARROW: usize = 2;

/// How long a chat waits for a slot before it builds at once, [`NARROW`] wide.
pub const WAITS_AT_MOST: Duration = Duration::from_secs(20 * 60);

/// How often a waiter is told its place again, changed or not (#9579's re-review): the shim
/// gives up only on the host's silence (`shim::QUIET_AT_MOST`), and a healthy host can hold a
/// build past [`WAITS_AT_MOST`] while every narrow seat is taken. The polling thread wakes at
/// least this often.
pub const SAYS_A_PLACE_AGAIN_EVERY: Duration = Duration::from_secs(60);

/// How long a chat with nothing waiting keeps its age: a command cut off at its timeout that
/// asks again within this keeps its place.
pub const KEEPS_ITS_PLACE_FOR: Duration = Duration::from_secs(2 * 60);

/// How many connections one chat may have waiting, or building past its wait, at once: a
/// quarter of the machine's, so no one chat fills the pool. A chat's 9th build waits as its
/// 2nd does.
pub const MOST_WAITING_FOR_A_CHAT: usize = MOST_WAITING / 4;

/// How many connections the pool holds waiting, or building past their wait, at once.
pub const MOST_WAITING: usize = 256;

/// The longest `build_slot` line read.
pub const A_LINE_IS_AT_MOST: usize = 512;

/// What a chat is told where it has too many waiting already, or the machine has.
pub const TOO_MANY_WAITING: &str = "too many builds are waiting for a slot";

/// What a chat is told where its line was longer than [`A_LINE_IS_AT_MOST`], or it wrote past
/// its line before it was answered.
pub const NOT_ONE_LINE: &str = "a build slot line is sent alone, and its answers waited for";

/// What a chat is told where nothing here keeps build slots.
pub const NOTHING_POOLS: &str = "this app keeps no build slots";

/// What one compiler of a heavy build is counted as taking (#10429): 2 GiB. Most take less, and
/// a few several times it, which no width answers: a runner's memory is shared by
/// [`crate::runnermemory`].
pub const A_COMPILER_TAKES: u64 = 2 * 1024 * 1024 * 1024;

/// **How many slots, and how wide**: `slots = max(1, cores / 4)`, `width = cores / slots`,
/// which gives 3 slots of 4 on 12 cores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub slots: usize,
    pub width: usize,
}

impl Shape {
    /// The shape for a machine of `cores` cores (at least 1).
    pub fn of(cores: usize) -> Shape {
        let cores = cores.max(1);
        let slots = (cores / 4).max(1);
        Shape {
            slots,
            width: cores / slots,
        }
    }

    /// **The shape for a machine of `cores` cores and `memory` bytes** (#10429): no wider than
    /// one compiler for each [`A_COMPILER_TAKES`] of it. By its cores alone where its memory is
    /// not known.
    pub fn holding(cores: usize, memory: Option<u64>) -> Shape {
        let compilers = memory.map_or(usize::MAX, |memory| {
            usize::try_from(memory / A_COMPILER_TAKES).unwrap_or(usize::MAX)
        });
        Shape::of(cores.min(compilers))
    }

    /// The shape for this machine, from `std::thread::available_parallelism` and, on Linux, the
    /// memory it may use ([`crate::runnermemory::limit`]).
    pub fn of_this_machine() -> Shape {
        Shape::holding(
            std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
            crate::runnermemory::limit(),
        )
    }

    /// How wide a build runs past its wait: [`NARROW`], or the slot's width where narrower.
    pub fn narrow(self) -> usize {
        NARROW.min(self.width).max(1)
    }

    /// **How many builds run past their wait at once, machine-wide**: as many as there are
    /// slots, one per chat. With them, the builds the host holds run at most
    /// `slots × width + slots × narrow` wide: 1½ the cores from 4 cores up (18 on 12), and
    /// below 4 cores at most twice the cores (2 on 1, 4 on 2, 5 on 3).
    pub fn most_overflowing(self) -> usize {
        self.slots
    }
}

/// **Whose a lease is**: chat `chat` of the project whose hook channel is numbered `house` in
/// this host. Chat numbers are a project's own, so the number alone names no chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Owner {
    pub house: u64,
    pub chat: u32,
}

/// The `build_slot` line: chat `chat` asks for a build slot for a build it labels `build_slot`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ask {
    pub chat: u32,
    pub build_slot: String,
}

/// **What a build is called**: one of a closed set, so nothing a chat wrote is ever shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Cargo(&'static str),
    /// Anything else.
    ABuild,
}

/// The cargo subcommands a slot is asked for, as the shim names them.
const CARGO_LABELS: &[&str] = &[
    "cargo build",
    "cargo check",
    "cargo test",
    "cargo bench",
    "cargo clippy",
    "cargo doc",
    "cargo rustc",
    "cargo rustdoc",
    "cargo fix",
    "cargo install",
    "cargo nextest",
    "cargo llvm-cov",
    "cargo miri",
];

impl Label {
    /// The label `said` names, or [`Label::ABuild`].
    pub fn of(said: &str) -> Label {
        CARGO_LABELS
            .iter()
            .find(|known| **known == said)
            .map_or(Label::ABuild, |known| Label::Cargo(known))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Label::Cargo(label) => label,
            Label::ABuild => "a build",
        }
    }
}

/// **One answer the host writes on a lease's connection**, one JSON line each.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Said {
    /// Waiting: `place` in line, `held` of `slots` slots held. Counts only.
    Place {
        place: usize,
        held: usize,
        slots: usize,
    },
    /// The slot is the asker's, `granted` cores wide, for as long as the connection is open.
    Granted { granted: usize },
    /// Waited [`WAITS_AT_MOST`]: build at once, `overflow` cores wide. The connection stays
    /// open, so the build is still known as one past its wait.
    Overflow { overflow: usize },
    /// Not taken (`refused` says why): build at once, `width` cores wide. The connection ends.
    Refused { refused: String, width: usize },
}

impl Said {
    /// The line written: JSON and a newline.
    pub fn line(&self) -> Vec<u8> {
        let mut line = serde_json::to_vec(self).unwrap_or_default();
        line.push(b'\n');
        line
    }
}

/// **What the asker does next**, read from a line the host answered ([`Next::of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Wait for the next line: `place` in line, `held` of `slots` held.
    Wait {
        place: usize,
        held: usize,
        slots: usize,
    },
    /// Build now, `width` cores wide, and say how it came to run ([`How`]).
    Run { width: usize, how: How },
}

/// How a build came to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// In a slot it holds.
    Slotted,
    /// Past its wait, narrow.
    Overflow,
    /// With no slot: the host refused it, was not there, or answered what this does not read.
    Unslotted,
}

impl Next {
    /// **What the asker does on `line`**, on a machine of `shape`. Fails open, never wide:
    /// any line this does not read (an older host's refusal of an unknown line, nonsense)
    /// builds at once a slot wide, and every width the host names is held to a slot's.
    pub fn of(line: &str, shape: Shape) -> Next {
        let capped = |width: usize, most: usize| width.clamp(1, most);
        match serde_json::from_str::<Said>(line.trim_end()) {
            Ok(Said::Place { place, held, slots }) => Next::Wait { place, held, slots },
            Ok(Said::Granted { granted }) => Next::Run {
                width: capped(granted, shape.width),
                how: How::Slotted,
            },
            Ok(Said::Overflow { overflow }) => Next::Run {
                width: capped(overflow, shape.narrow()),
                how: How::Overflow,
            },
            Ok(Said::Refused { width, .. }) => Next::Run {
                width: capped(width, shape.width),
                how: How::Unslotted,
            },
            Err(_) => Next::without_a_host(shape),
        }
    }

    /// **What the asker does with no host to ask**: no socket, one that would not connect, or a
    /// host that went and did not come back. It builds at once, a slot wide.
    pub fn without_a_host(shape: Shape) -> Next {
        Next::Run {
            width: shape.width,
            how: How::Unslotted,
        }
    }
}

/// **What the pool holds, in counts.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotCounts {
    pub slots: usize,
    pub held: usize,
    pub waiting: usize,
    pub overflow: usize,
}

/// One answer for one lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub lease: u64,
    pub said: Said,
}

struct Waiter {
    lease: u64,
    owner: Owner,
    label: Label,
}

/// A lease held, or building past its wait, and since when.
#[derive(Debug, Clone, Copy)]
struct Holding {
    owner: Owner,
    label: Label,
    since: Instant,
}

/// **Where a build stands in the pool**, as the window lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It holds a slot.
    Held,
    /// It builds at once, narrow, past its wait ([`WAITS_AT_MOST`]).
    Narrow,
    /// It waits, `place` in line.
    Waiting { place: usize },
}

/// **One build the pool holds or keeps waiting**, for the window's list (#9561): whose, what,
/// where it stands, and for how many whole seconds it has held, built narrow, or waited. A
/// waiter has waited from its chat's first unmet request, as its place is reckoned. Never told
/// to a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// Its lease: the pool's number for it, the same while it holds, builds narrow or waits.
    pub lease: u64,
    pub owner: Owner,
    pub label: Label,
    pub standing: Standing,
    pub for_secs: u64,
}

/// When a chat's wait began, and since when it has had nothing waiting.
#[derive(Debug, Clone, Copy)]
struct Age {
    since: Instant,
    idle_since: Option<Instant>,
}

/// **The pool itself**, with no sockets and no clock of its own: each call is told the time,
/// and answers what each lease is to be told. [`Slots`] carries it over connections.
pub struct Pool {
    shape: Shape,
    held: HashMap<u64, Holding>,
    /// In the order they came.
    waiting: Vec<Waiter>,
    overflow: HashMap<u64, Holding>,
    ages: HashMap<Owner, Age>,
    /// The place each waiter was last told, and when.
    places: HashMap<u64, (usize, Instant)>,
}

impl Pool {
    pub fn new(shape: Shape) -> Pool {
        Pool {
            shape,
            held: HashMap::new(),
            waiting: Vec::new(),
            overflow: HashMap::new(),
            ages: HashMap::new(),
            places: HashMap::new(),
        }
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// **`owner` asks for a slot on lease `lease`** (a number new to the pool) at `now`. What
    /// each lease is to be told, this one's answer among them. Where it is refused
    /// ([`Said::Refused`]), the pool does not keep it, and its connection is the caller's to end.
    pub fn ask(&mut self, lease: u64, owner: Owner, label: Label, now: Instant) -> Vec<Told> {
        self.forget_idle(now);
        let of_its = self
            .waiting
            .iter()
            .filter(|waiter| waiter.owner == owner)
            .count()
            + self.overflow.values().filter(|h| h.owner == owner).count();
        let all = self.waiting.len() + self.overflow.len();
        if of_its >= MOST_WAITING_FOR_A_CHAT || all >= MOST_WAITING {
            return vec![Told {
                lease,
                said: Said::Refused {
                    refused: TOO_MANY_WAITING.to_owned(),
                    width: self.shape.narrow(),
                },
            }];
        }
        self.ages
            .entry(owner)
            .and_modify(|age| age.idle_since = None)
            .or_insert(Age {
                since: now,
                idle_since: None,
            });
        self.waiting.push(Waiter {
            lease,
            owner,
            label,
        });
        self.settle(now)
    }

    /// **Lease `lease` ended**: its connection closed, or it was dropped. What it held is free.
    pub fn gone(&mut self, lease: u64, now: Instant) -> Vec<Told> {
        self.places.remove(&lease);
        let owner = if let Some(holding) = self.held.remove(&lease) {
            Some(holding.owner)
        } else if let Some(holding) = self.overflow.remove(&lease) {
            Some(holding.owner)
        } else if let Some(at) = self.waiting.iter().position(|w| w.lease == lease) {
            Some(self.waiting.remove(at).owner)
        } else {
            None
        };
        if let Some(owner) = owner {
            self.idle_if_nothing_waits(owner, now);
        }
        self.settle(now)
    }

    /// **`owner`'s chat ended**: every lease of its is dropped, whoever still holds the
    /// connection. The leases dropped, whose connections are the caller's to end, and what the
    /// others are to be told.
    pub fn chat_went(&mut self, owner: Owner, now: Instant) -> (Vec<u64>, Vec<Told>) {
        let mut dropped: Vec<u64> = Vec::new();
        self.held.retain(|lease, holding| {
            let its = holding.owner == owner;
            if its {
                dropped.push(*lease);
            }
            !its
        });
        self.overflow.retain(|lease, holding| {
            let its = holding.owner == owner;
            if its {
                dropped.push(*lease);
            }
            !its
        });
        self.waiting.retain(|waiter| {
            let its = waiter.owner == owner;
            if its {
                dropped.push(waiter.lease);
            }
            !its
        });
        for lease in &dropped {
            self.places.remove(lease);
        }
        self.ages.remove(&owner);
        (dropped, self.settle(now))
    }

    /// **What the time alone changes**: a waiter past [`WAITS_AT_MOST`] builds narrow.
    pub fn tick(&mut self, now: Instant) -> Vec<Told> {
        self.forget_idle(now);
        self.settle(now)
    }

    /// When [`Self::tick`] next has something to do: the first waiter's wait ends, or a place
    /// is due to be said again ([`SAYS_A_PLACE_AGAIN_EVERY`]). A wait's end is not due while
    /// [`Shape::most_overflowing`] build past their wait, nor for a chat one of whose builds
    /// does, which only an end can change: due in the past, the polling thread would spin
    /// (#10468).
    pub fn next_due(&self) -> Option<Instant> {
        let waits_end = (self.overflow.len() < self.shape.most_overflowing())
            .then(|| {
                self.waiting
                    .iter()
                    .filter(|waiter| !self.overflow.values().any(|h| h.owner == waiter.owner))
                    .filter_map(|waiter| self.ages.get(&waiter.owner))
                    .map(|age| age.since + WAITS_AT_MOST)
                    .min()
            })
            .flatten();
        let said_again = self
            .places
            .values()
            .map(|(_, said)| *said + SAYS_A_PLACE_AGAIN_EVERY)
            .min();
        waits_end.into_iter().chain(said_again).min()
    }

    /// Whether `lease` is held, waiting or building past its wait.
    pub fn keeps(&self, lease: u64) -> bool {
        self.held.contains_key(&lease)
            || self.overflow.contains_key(&lease)
            || self.waiting.iter().any(|waiter| waiter.lease == lease)
    }

    pub fn counts(&self) -> SlotCounts {
        SlotCounts {
            slots: self.shape.slots,
            held: self.held.len(),
            waiting: self.waiting.len(),
            overflow: self.overflow.len(),
        }
    }

    /// **Who holds and who waits, at `now`**: holders first, then builds past their wait, each
    /// longest first, then waiters in their places. For the window's list; never told to a
    /// chat.
    pub fn rows(&self, now: Instant) -> Vec<Row> {
        let for_secs = |since: Instant| now.saturating_duration_since(since).as_secs();
        let mut rows: Vec<Row> = Vec::new();
        for (holding, standing) in [
            (&self.held, Standing::Held),
            (&self.overflow, Standing::Narrow),
        ] {
            let mut these: Vec<(&u64, &Holding)> = holding.iter().collect();
            these.sort_by_key(|(lease, holding)| (holding.since, **lease));
            rows.extend(these.into_iter().map(|(lease, holding)| Row {
                lease: *lease,
                owner: holding.owner,
                label: holding.label,
                standing,
                for_secs: for_secs(holding.since),
            }));
        }
        for (at, (since, waiter)) in self.in_line(now).into_iter().enumerate() {
            rows.push(Row {
                lease: waiter.lease,
                owner: waiter.owner,
                label: waiter.label,
                standing: Standing::Waiting { place: at + 1 },
                for_secs: for_secs(since),
            });
        }
        rows
    }

    /// The waiters in their places: oldest chat first, then the order they came.
    fn in_line(&self, now: Instant) -> Vec<(Instant, &Waiter)> {
        let mut order: Vec<(Instant, usize, &Waiter)> = self
            .waiting
            .iter()
            .enumerate()
            .map(|(at, waiter)| (self.since(waiter.owner, now), at, waiter))
            .collect();
        order.sort_by_key(|(since, at, _)| (*since, *at));
        order
            .into_iter()
            .map(|(since, _, waiter)| (since, waiter))
            .collect()
    }

    fn idle_if_nothing_waits(&mut self, owner: Owner, now: Instant) {
        if !self.waiting.iter().any(|waiter| waiter.owner == owner)
            && let Some(age) = self.ages.get_mut(&owner)
        {
            age.idle_since.get_or_insert(now);
        }
    }

    fn forget_idle(&mut self, now: Instant) {
        self.ages.retain(|_, age| {
            age.idle_since
                .is_none_or(|idle| now.saturating_duration_since(idle) < KEEPS_ITS_PLACE_FOR)
        });
    }

    /// The age a waiter's chat has waited from; a chat with none is as young as `now`.
    fn since(&self, owner: Owner, now: Instant) -> Instant {
        self.ages.get(&owner).map_or(now, |age| age.since)
    }

    /// **`owner`'s wait is met at `now`**, by a grant or by going narrow: another build of its
    /// still waiting waits from now, and with none its age is let go.
    fn met(&mut self, owner: Owner, now: Instant) {
        if self.waiting.iter().any(|waiter| waiter.owner == owner) {
            if let Some(age) = self.ages.get_mut(&owner) {
                age.since = now;
            }
        } else {
            self.ages.remove(&owner);
        }
    }

    /// **Moves the pool on at `now`**: free slots to the oldest waiting chats that hold none,
    /// then past-wait waiters to overflow while there is room, and each waiter whose place
    /// changed told its new one. Granting first means a free slot is never passed over for a
    /// narrow build.
    fn settle(&mut self, now: Instant) -> Vec<Told> {
        let mut told = Vec::new();
        // Free slots, each to the oldest waiting chat that holds none: one slot per chat.
        while self.held.len() < self.shape.slots {
            let holding: Vec<Owner> = self.held.values().map(|holding| holding.owner).collect();
            let next = self
                .waiting
                .iter()
                .enumerate()
                .filter(|(_, waiter)| !holding.contains(&waiter.owner))
                .min_by_key(|(at, waiter)| (self.since(waiter.owner, now), *at))
                .map(|(at, _)| at);
            let Some(at) = next else { break };
            let waiter = self.waiting.remove(at);
            self.places.remove(&waiter.lease);
            self.held.insert(
                waiter.lease,
                Holding {
                    owner: waiter.owner,
                    label: waiter.label,
                    since: now,
                },
            );
            told.push(Told {
                lease: waiter.lease,
                said: Said::Granted {
                    granted: self.shape.width,
                },
            });
            self.met(waiter.owner, now);
        }
        // Past their wait, oldest chat first, one per chat: built narrow at once, while fewer
        // than `most_overflowing` do. The rest keep waiting, and their places.
        let room = self
            .shape
            .most_overflowing()
            .saturating_sub(self.overflow.len());
        let mut past: Vec<(Instant, usize, u64, Owner)> = self
            .waiting
            .iter()
            .enumerate()
            .map(|(at, waiter)| {
                (
                    self.since(waiter.owner, now),
                    at,
                    waiter.lease,
                    waiter.owner,
                )
            })
            .filter(|(since, ..)| now.saturating_duration_since(*since) >= WAITS_AT_MOST)
            .collect();
        past.sort_by_key(|(since, at, ..)| (*since, *at));
        // One narrow seat per chat: a chat's past-wait builds share its age, so without this
        // one chat could take every seat while another, past its wait too, kept waiting.
        let mut seated: Vec<Owner> = self
            .overflow
            .values()
            .map(|holding| holding.owner)
            .collect();
        let mut going: Vec<u64> = Vec::new();
        for (_, _, lease, owner) in past {
            if going.len() >= room {
                break;
            }
            if !seated.contains(&owner) {
                seated.push(owner);
                going.push(lease);
            }
        }
        let mut narrowed: Vec<Owner> = Vec::new();
        for lease in going {
            let Some(at) = self.waiting.iter().position(|waiter| waiter.lease == lease) else {
                continue;
            };
            let waiter = self.waiting.remove(at);
            self.places.remove(&waiter.lease);
            self.overflow.insert(
                waiter.lease,
                Holding {
                    owner: waiter.owner,
                    label: waiter.label,
                    since: now,
                },
            );
            told.push(Told {
                lease: waiter.lease,
                said: Said::Overflow {
                    overflow: self.shape.narrow(),
                },
            });
            if !narrowed.contains(&waiter.owner) {
                narrowed.push(waiter.owner);
            }
        }
        // Its chat's wait is met, as by a grant: a chat that keeps asking is not sent narrow
        // for ever, and takes a free slot when one comes.
        for owner in narrowed {
            self.met(owner, now);
        }
        // Places: oldest chat first, then the order they came.
        let order: Vec<u64> = self
            .in_line(now)
            .into_iter()
            .map(|(_, waiter)| waiter.lease)
            .collect();
        let held = self.held.len();
        for (place, lease) in order.into_iter().enumerate() {
            let place = place + 1;
            // Said where it changed, and again once a minute even where it did not: the shim
            // reads the host's silence as the host gone.
            let unchanged = self.places.get(&lease).is_some_and(|(said, at)| {
                *said == place && now.saturating_duration_since(*at) < SAYS_A_PLACE_AGAIN_EVERY
            });
            if !unchanged {
                self.places.insert(lease, (place, now));
                told.push(Told {
                    lease,
                    said: Said::Place {
                        place,
                        held,
                        slots: self.shape.slots,
                    },
                });
            }
        }
        told
    }
}

/// **The pool as the session host answers the window** (session protocol 1.112): its shape, and
/// each build with its project, chat, label, place and age ([`Slots::rows`]).
#[cfg(unix)]
pub fn listed(slots: &Slots) -> purlis_session_protocol::session::BuildSlots {
    use purlis_session_protocol::session::{BuildSlots, BuildStanding, SlottedBuild};
    let shape = slots.shape();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    BuildSlots {
        slots: count(shape.slots),
        width: count(shape.width),
        builds: slots
            .rows()
            .into_iter()
            .map(|(project, row)| {
                let (standing, place) = match row.standing {
                    Standing::Held => (BuildStanding::Held, None),
                    Standing::Narrow => (BuildStanding::Narrow, None),
                    Standing::Waiting { place } => (BuildStanding::Waiting, Some(count(place))),
                };
                SlottedBuild {
                    id: row.lease,
                    project,
                    chat: Some(row.owner.chat),
                    label: row.label.as_str().to_owned(),
                    standing,
                    place,
                    for_secs: row.for_secs,
                }
            })
            .collect(),
    }
}

/// **Where chat `chat` of `project` stands in line**, read from what the host answered
/// ([`listed`]): its best place among its builds that wait, and how many builds wait in all.
/// None where none of its builds waits.
pub fn place_of(
    slots: &purlis_session_protocol::session::BuildSlots,
    project: &str,
    chat: u32,
) -> Option<(u32, u32)> {
    use purlis_session_protocol::session::BuildStanding;
    let waiting = || {
        slots
            .builds
            .iter()
            .filter(|build| build.standing == BuildStanding::Waiting)
    };
    let place = waiting()
        .filter(|build| build.chat == Some(chat) && build.project.as_deref() == Some(project))
        .filter_map(|build| build.place)
        .min()?;
    let all = u32::try_from(waiting().count()).unwrap_or(u32::MAX);
    Some((place, all.max(place)))
}

/// **The chats of `project` that hold a slot or wait for one**, by number, as the host answered
/// ([`listed`]): a build of theirs runs, or is about to.
pub fn building(slots: &purlis_session_protocol::session::BuildSlots, project: &str) -> Vec<u32> {
    slots
        .builds
        .iter()
        .filter(|build| build.project.as_deref() == Some(project))
        .filter_map(|build| build.chat)
        .collect()
}

/// What hears a `build_slot` line where nothing keeps build slots: told so, a slot wide, and
/// closed. The asker builds at once.
pub fn unpooled() -> Leasing {
    Box::new(|_, connection| refuse(connection, NOTHING_POOLS, Shape::of_this_machine().width))
}

/// **What hears a `build_slot` line** once its chat's token has checked: the ask and its
/// connection, which is the lease. It returns at once.
#[cfg(unix)]
pub type Leasing = Box<dyn Fn(Ask, std::os::unix::net::UnixStream) + Send + Sync + 'static>;
#[cfg(not(unix))]
pub type Leasing = Box<dyn Fn(Ask, std::convert::Infallible) + Send + Sync + 'static>;

/// Tells `connection` it is refused, `width` wide, and closes it.
#[cfg(unix)]
pub fn refuse(mut connection: std::os::unix::net::UnixStream, why: &str, width: usize) {
    use std::io::Write as _;
    let _ = connection.set_nonblocking(true);
    let _ = connection.write_all(
        &Said::Refused {
            refused: why.to_owned(),
            width,
        }
        .line(),
    );
    let _ = connection.shutdown(std::net::Shutdown::Both);
}

#[cfg(not(unix))]
pub fn refuse(connection: std::convert::Infallible, _: &str, _: usize) {
    match connection {}
}

#[cfg(test)]
mod tests;
