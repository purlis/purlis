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
    /// Closed as it ends, however it ends.
    ended: watch::Receiver<()>,
}

impl Making {
    /// The run going now, else one `begin` starts for `needs` bytes.
    fn joined(self: &Arc<Self>, needs: u64, begin: impl FnOnce(Ends)) -> Run {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(run) = &*now {
            return run.clone();
        }
        let (ends, ended) = watch::channel(());
        let run = Run { needs, ended };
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

/// Says over the link that asked that room is being made, until dropped.
struct Says<'a> {
    host: &'a Hosting,
    link: u64,
}

impl<'a> Says<'a> {
    fn to(host: &'a Hosting, peer: &Peer) -> Option<Says<'a>> {
        (peer.version() >= session::MAKES_ROOM).then(|| {
            let link = peer.link();
            host.tell_one_link(link, Pushed::MakingRoom { going: true });
            Says { host, link }
        })
    }
}

impl Drop for Says<'_> {
    fn drop(&mut self) {
        self.host
            .tell_one_link(self.link, Pushed::MakingRoom { going: false });
    }
}

impl Hosting {
    /// **Room for `start`, or why it is refused**: a chat's, in a project this host keeps for its
    /// desktop. Asked before anything of the start is made.
    pub(crate) async fn makes_room_for_a_start(
        &self,
        start: &StartProgram,
        project: Option<&Path>,
        peer: &Peer,
    ) -> Result<(), Refusal> {
        if start.kind != ProgramKind::Harness || !project.is_some_and(|at| self.keeps(at)) {
            return Ok(());
        }
        self.makes_room(None, peer).await
    }

    /// **Room for `needs` bytes on this host's disk, made where there is none**, or the refusal
    /// `peer` is told. A host that clears nothing refuses nothing here.
    pub(crate) async fn makes_room(&self, needs: Option<u64>, peer: &Peer) -> Result<(), Refusal> {
        let (Some(clears), Some(projects)) = (self.clears(), self.projects()) else {
            return Ok(());
        };
        let bytes = needs.unwrap_or(0);
        if clears.short(&projects, bytes).is_none() {
            return Ok(());
        }
        let _says = Says::to(self, peer);
        let until = Instant::now() + self.making_room_within();
        let mut ran: Option<Run> = None;
        let short = loop {
            let Some(short) = clears.short(&projects, bytes) else {
                return Ok(());
            };
            // A run for as much, or one that left the disk below its floor, cleared all that may
            // go for this ask too.
            if ran
                .as_ref()
                .is_some_and(|ran| ran.needs >= bytes || short.below_floor)
                || Instant::now() >= until
            {
                break short;
            }
            let mut run = self.making().joined(bytes, |ends| {
                self.clears_on_its_own_thread(&clears, bytes, until, ends)
            });
            // Closed is its only word, so an error is its end.
            let _ = tokio::time::timeout_at(until, run.ended.changed()).await;
            ran = Some(run);
        };
        let holders = holders_by(&*clears, &projects, until).await;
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
        if next >= until {
            return Vec::new();
        }
        tokio::time::sleep_until(next).await;
    };
    holders.retain(|one| one.bytes > 0 && one.kind != HolderKind::Unknown);
    holders.sort_by_key(|one| std::cmp::Reverse(one.bytes));
    holders.truncate(session::MOST_HOLDERS);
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
