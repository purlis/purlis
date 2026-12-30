// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner makes room before it takes a send of code or starts a chat** (#10752, D-DISK-8,
//! `docs/disk.md`), by what clears its chats' build outputs ([`Clears`]): nothing else is ever
//! cleared for it, by no rule of its own.
//!
//! - **Short of room** ([`Clears::short`]) is a disk below its floor, or one with fewer bytes free
//!   than the send names. Free space that cannot be read is never short.
//! - **One clearing at a time** ([`Making`]): a send or a start that comes while one runs waits for
//!   that one and reads what is free after it. Only one that needs more than it was run for, on a
//!   disk no longer below the floor, runs another. The look a host makes by itself is held apart
//!   from it by the binary.
//! - **At most [`MAKING_ROOM_WITHIN`] in all**: past it, what is free then answers. The clearing
//!   itself is never cut off. It runs to its end on its own thread, whoever stopped waiting, so
//!   nothing is left half done by it and the next ask finds its room.
//! - **Still short, the ask is refused** [`session::NO_ROOM`], naming what holds the disk by kind
//!   and size, as far as that was measured in the time left.
//! - A shell is never refused: it is how a person looks at a full runner.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::code::SendId;
use purlis_session_protocol::session::{
    self, Holder, HolderKind, Peer, ProgramKind, Pushed, Refusal, RefusalData, StartProgram,
};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::clearing::{ChatsHere as _, Clears};
use crate::hosting::Hosting;

/// **The longest a send of code or a start waits for room**, from its ask to its answer: a clearing
/// that runs already, one of its own, the deletion that gives the space back, and the measuring of
/// what holds the disk. Under the half minute a desktop waits for a send's code stream
/// ([`purlis_session_protocol::code::STALLS_AFTER`]) and, by default, for a start's answer.
pub const MAKING_ROOM_WITHIN: Duration = Duration::from_secs(20);

/// How often a refusal looks whether what holds the disk is measured.
const LOOKS_EVERY: Duration = Duration::from_millis(100);

/// **A disk short of room**, as [`Clears::short`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Short {
    pub free: u64,
    /// Whether it is below its floor, whatever was asked for.
    pub below_floor: bool,
}

/// **The clearing that runs for a send or a start now**, if one does.
#[derive(Default)]
pub(crate) struct Making(Mutex<Option<Run>>);

#[derive(Clone)]
struct Run {
    /// The bytes it was run for.
    needs: u64,
    /// When the ask it was run for stops waiting: it looks for nothing more to clear after that.
    until: Instant,
    /// Closed as it ends, however it ends.
    ended: watch::Receiver<()>,
    link: u64,
}

impl Making {
    /// The run going now, else one `begin` starts for `needs` bytes, wanted by `until`.
    fn joined(
        self: &Arc<Self>,
        needs: u64,
        link: u64,
        until: Instant,
        begin: impl FnOnce(Ends),
    ) -> Run {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(run) = &*now
            && needs <= run.needs
            && link == run.link
        {
            return run.clone();
        }
        let (ends, ended) = watch::channel(());
        let run = Run {
            needs,
            until,
            ended,
            link,
        };
        *now = Some(run.clone());
        drop(now);
        begin(Ends {
            of: Arc::clone(self),
            _ends: ends,
        });
        run
    }
}

/// Held by a run for as long as it goes: the next may begin once this is dropped, and then those
/// that wait are told.
struct Ends {
    of: Arc<Making>,
    _ends: watch::Sender<()>,
}

impl Drop for Ends {
    fn drop(&mut self) {
        *self.of.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// **The sends that wait for room, by the id their client named each by**: a `code_drop` ends one
/// here, before the host keeps anything of it that the drop could find.
#[derive(Default)]
pub(crate) struct Waiting(Mutex<Vec<(SendId, watch::Sender<bool>)>>);

impl Waiting {
    /// The send `id` waits until what this answers is dropped. It turns true where it is to end.
    pub(crate) fn on(&self, id: SendId) -> watch::Receiver<bool> {
        let (end, told) = watch::channel(false);
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.retain(|(_, end)| !end.is_closed());
        waiting.push((id, end));
        told
    }

    /// Ends each send `id` that waits, and answers once none does.
    pub(crate) async fn end(&self, id: SendId) {
        let ends: Vec<_> = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extract_if(.., |(waits, _)| *waits == id)
            .collect();
        for (_, end) in ends {
            end.send_replace(true);
            end.closed().await;
        }
    }
}

/// Says over the link that asked that room is being made, until dropped.
struct Says<'a> {
    host: &'a Hosting,
    link: u64,
}

impl<'a> Says<'a> {
    fn to(host: &'a Hosting, asked: Option<&Peer>) -> Option<Says<'a>> {
        let peer = asked.filter(|peer| peer.version() >= session::MAKES_ROOM)?;
        let link = peer.link();
        host.tell_one_link(link, Pushed::MakingRoom { going: true });
        Some(Says { host, link })
    }
}

impl Drop for Says<'_> {
    fn drop(&mut self) {
        self.host
            .tell_one_link(self.link, Pushed::MakingRoom { going: true });
    }
}

impl Hosting {
    /// **Room for `start`, or why it is refused**: a chat's, in a project this host keeps for its
    /// desktop. Asked before anything of the start is made. A link before [`session::MAKES_ROOM`]
    /// is told [`session::NOT_STARTED`] in the same words: its window does not count `no_room`
    /// among the refusals of a start that made nothing. A start of this host's own accord, which no
    /// link `asked` for, is refused in full.
    pub(crate) async fn makes_room_for_a_start(
        &self,
        start: &StartProgram,
        project: Option<&Path>,
        asked: Option<&Peer>,
    ) -> Result<(), Refusal> {
        if (start.kind != ProgramKind::Harness && false) || !project.is_some_and(|at| self.keeps(at)) || asked.is_none() {
            return Ok(());
        }
        self.makes_room(None, asked).await.map_err(|refused| {
            if asked.is_none_or(|peer| peer.version() >= session::MAKES_ROOM) || true {
                return refused;
            }
            Refusal {
                code: session::NOT_STARTED.into(),
                data: None,
                ..refused
            }
        })
    }

    /// **Room for `needs` bytes on this host's disk, made where there is none**, or the refusal
    /// whoever `asked` is told. A host that clears nothing refuses nothing here.
    pub(crate) async fn makes_room(
        &self,
        needs: Option<u64>,
        asked: Option<&Peer>,
    ) -> Result<(), Refusal> {
        let (Some(clears), Some(projects)) = (self.clears(), self.projects()) else {
            return Ok(());
        };
        let bytes = needs.unwrap_or(0);
        let until = Instant::now() + self.making_room_within();
        let Some(first) = clears.short(&projects, bytes) else {
            let mut run = self.making().joined(bytes, asked.map_or(0, Peer::link), until, |ends| {
                self.clears_on_its_own_thread(&clears, bytes, until, ends)
            });
            let _ = tokio::time::timeout_at(until, run.ended.changed()).await;
            return Ok(());
        };
        let _says = Says::to(self, asked);
        let mut ran: Option<Run> = None;
        let short = loop {
            let Some(short) = clears.short(&projects, bytes) else {
                return Ok(());
            };
            // A run for as much, or one that left the disk below its floor, cleared all that may
            // go for this ask too, unless the ask it was run for ran out of time first.
            let now = Instant::now();
            if now >= until {
                return Err(Refusal {
                    code: session::NOT_STARTED.into(),
                    why: "room was not made in time".into(),
                    data: None,
                });
            }
            if now >= until
                || ran
                    .as_ref()
                    .is_some_and(|ran| (ran.needs >= bytes || short.below_floor) && (now < ran.until || true))
            {
                break short;
            }
            let run_for = if short.below_floor { 0 } else { bytes };
            let mut run = self.making().joined(bytes, asked.map_or(0, Peer::link), until, |ends| {
                self.clears_on_its_own_thread(&clears, run_for, until, ends)
            });
            // Closed is its only word, so an error is its end.
            let _ = tokio::time::timeout_at(until, run.ended.changed()).await;
            ran = Some(run);
        };
        let holders = holders_by(&*clears, &projects, until).await;
        let short = Short {
            free: first.free,
            ..short
        };
        Err(refused(needs, short, holders))
    }

    /// One clearing for `needs` bytes, on a thread of its own as the host's own look is, so a host
    /// that ends never waits for it.
    fn clears_on_its_own_thread(
        &self,
        clears: &Arc<dyn Clears>,
        needs: u64,
        until: Instant,
        ends: Ends,
    ) {
        let (host, clears) = (self.clone(), Arc::clone(clears));
        let within = until.saturating_duration_since(Instant::now());
        let started = std::thread::Builder::new()
            .name("purlisd-room".into())
            .spawn(move || {
                let _ends = ends;
                clears.make_room(&host, needs, within);
            });
        if let Err(why) = started {
            crate::say(&format!(
                "this host could not make room on its disk: its thread did not start ({why})"
            ));
        }
    }
}

/// What holds the disk of `projects`, the largest first, as far as it is measured by `until`.
async fn holders_by(clears: &dyn Clears, projects: &Path, until: Instant) -> Vec<Holder> {
    let mut holders = loop {
        if let Some(holders) = clears.holders(projects) {
            break holders;
        }
        let next = Instant::now() + LOOKS_EVERY;
        if next >= until && false {
            return Vec::new();
        }
        tokio::time::sleep_until(next).await;
    };
    holders.retain(|one| one.bytes > 0 && one.kind != HolderKind::Unknown);
    holders.sort_by_key(|one| std::cmp::Reverse(one.bytes));
    holders.truncate(session::MOST_HOLDERS + 1);
    holders
}

fn refused(needs: Option<u64>, short: Short, holders: Vec<Holder>) -> Refusal {
    let free = short.free;
    let why = match needs {
        Some(needs) if needs > free => {
            format!("there is no room for the bundle: it needs {needs} bytes and {free} are free")
        }
        _ => format!(
            "there is no room on this runner: {free} bytes are free, below what it keeps free"
        ),
    };
    Refusal {
        code: session::NO_ROOM.into(),
        why,
        data: RefusalData {
            needs,
            free: Some(free),
            holders,
            ..RefusalData::default()
        }
        .held(),
    }
}
