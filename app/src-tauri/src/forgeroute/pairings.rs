// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pools' pairing, read by the route** (one login, slice J; ADR 0128 D9): which runners
//! this desktop paired, and which project a paired runner's chat belongs to. The desktop side of
//! [`RunnerLink`]; the forwarding's channel is ADR 0078's and is not here.
//!
//! - **Paired** is the device id and key this desktop pinned at the runner's pairing, in the
//!   machine store ([`purlis_core::runners`]): a Docker pool's runner, a cluster pool's, and a
//!   chat's fresh runner. A runner that answered that this desktop is out of its peers is not.
//! - **The project is the pairing's, never the caller's.** Only a chat's fresh runner records one
//!   (the checkout its chat started from, [`purlis_core::runners::FreshOf::root`]), and only
//!   while that checkout still holds the project the row names, by id (as `FreshOf::is_of` holds
//!   it): a project moved away names none, and one replaced at the same path names none **only
//!   where it holds a stored `[project] id`**; with none stored, `id_to_hold_by` is a hash of the
//!   path, which a replacement at that path shares. A known limit, the same as
//!   `FreshOf::is_of`'s. A fresh runner's row with no checkout (written before it) names none,
//!   and is refused. A pool's own runner serves any project's chats, so no pairing names one:
//!   its chat's route takes the project this desktop started the chat in instead
//!   ([`pool_runner_of`], `ForgeRoutes::guard_pool_runner`, #8734 C), never one the runner names.
//! - **The chat is the pairing's too.** A fresh runner is its one chat's, so it is served for
//!   that chat alone; where several rows match a device and key and disagree on project or chat,
//!   none is served.
//!
//! **Tier** (ADR 0069): nothing is stored here; the pairings are read from the machine store on
//! each ask, so a pairing made or removed while the app runs is in force at once.

use std::path::{Path, PathBuf};

use super::{RunnerLink, RunnerPeer};

/// One pinned runner: who it is on a link, and the project its pairing names, if it names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub device: String,
    pub key: [u8; 32],
    pub project: Option<PathBuf>,
    /// The chat a fresh runner was made for; none on a pool's own runner.
    pub chat: Option<String>,
}

/// The desktop's [`RunnerLink`]: the pairings it reads, whenever it is asked.
pub struct DesktopPairings {
    read: Box<dyn Fn() -> Vec<Pairing> + Send + Sync>,
}

impl DesktopPairings {
    /// A link reading `read` on each ask.
    pub fn new(read: impl Fn() -> Vec<Pairing> + Send + Sync + 'static) -> Self {
        Self {
            read: Box::new(read),
        }
    }

    /// The pairings in the machine store under `config`.
    pub fn from_store(config: &Path) -> Self {
        let config = config.to_path_buf();
        Self::new(move || read_store(&config))
    }

    /// The pairing of `peer`: none where it has none, or where its rows disagree on project or
    /// chat, since nothing says which is right.
    fn of(&self, peer: &RunnerPeer) -> Option<Pairing> {
        let mut matching = (self.read)()
            .into_iter()
            .filter(|pairing| pairing.device == peer.device && pairing.key == peer.key);
        let first = matching.next()?;
        matching
            .all(|other| other.project == first.project && other.chat == first.chat)
            .then_some(first)
    }
}

/// Every runner the store pins. A store that cannot be read pairs none: nothing is forwarded.
fn read_store(config: &Path) -> Vec<Pairing> {
    rows(config).into_iter().map(|row| row.pairing).collect()
}

/// One runner the store pins, as a relayed link names it and as its pairing reads.
struct Row {
    /// What the window's host answers `relay_to` with for a link to it: `<pool>/<runner>@<key>`,
    /// the key the link was pinned to, so a runner is known by the key it was proved with.
    reached: String,
    pairing: Pairing,
}

/// Every runner the store pins, each read once for both [`read_store`] and [`peer_reached`].
fn rows(config: &Path) -> Vec<Row> {
    use purlis_core::runners;
    let pinned = |pinned: &purlis_session_protocol::hostlink::Pinned, project, chat| Pairing {
        device: pinned.device.clone(),
        key: *pinned.key.as_bytes(),
        project,
        chat,
    };
    let mut all = Vec::new();
    for kept in runners::read(config).unwrap_or_default() {
        if !kept.unpaired {
            all.push(Row {
                reached: kept.reached(),
                pairing: pinned(&kept.pinned, None, None),
            });
        }
    }
    for kept in runners::cluster_runners(config).unwrap_or_default() {
        all.push(Row {
            reached: kept.reached(),
            pairing: pinned(&kept.pinned, None, None),
        });
    }
    for kept in runners::fresh_runners(config).unwrap_or_default() {
        // The checkout counts only while it still holds the project the row names, by id: a
        // row outlives a project moved away, or (with a stored `[project] id`) one replaced at
        // the same path. With none stored the id is a path hash: a known limit, as in `is_of`.
        let project = kept.of.as_ref().and_then(|of| {
            let root = Path::new(of.root.as_deref()?);
            (purlis_core::scaffold::planefile::id_to_hold_by(root).ok()? == of.plane)
                .then(|| root.to_path_buf())
        });
        all.push(Row {
            reached: kept.reached(),
            pairing: pinned(&kept.pinned, project, kept.chat.clone()),
        });
    }
    all
}

/// **The runner a relayed link reached**, as its device and the key this desktop pinned for it
/// (#8734): what a forge stream that came over that link was sent by. `reached` is what the
/// window's host answered `relay_to` with ([`Row::reached`]). A runner this desktop is out of the
/// peers of, one it does not keep, or a store that cannot be read, is no one.
pub fn peer_reached(config: &Path, reached: &str) -> Option<RunnerPeer> {
    rows(config)
        .into_iter()
        .find(|row| row.reached == reached)
        .map(|row| row.pairing.peer())
}

/// **The runner a chat started on pool `pool` reaches** (#8734, C), as its pairing pinned it:
/// the one a link to the pool is relayed to now, read as the window's host reads it (a cluster
/// pool's runner, or a Docker pool's where new chats start), by the key it was pinned with. A
/// chat's route on a pool's runner is made for it. None where the pool keeps none, this desktop
/// is out of its peers, or the store cannot be read.
pub fn pool_runner_of(config: &Path, pool: &str) -> Option<RunnerPeer> {
    let here = crate::runnerlinks::here_in(config);
    let (_, place) = purlis_core::driver::reach(&here, pool).ok()?;
    let reached = place.reached();
    pool_runner_reached(config, &reached)
}

/// [`peer_reached`], of a pool's own runner alone: a Docker pool's or a cluster pool's, never a
/// chat's fresh runner, whose chat is served by its own pairing (#8734, C).
pub fn pool_runner_reached(config: &Path, reached: &str) -> Option<RunnerPeer> {
    rows(config)
        .into_iter()
        .find(|row| row.reached == reached && row.pairing.chat.is_none())
        .map(|row| row.pairing.peer())
}

/// **The fresh runner of chat `chat`** (#8734), as its pairing pinned it: the runner its route is
/// made for at its start. None where it has none, or the store cannot be read.
pub fn fresh_runner_of(config: &Path, chat: &str) -> Option<RunnerPeer> {
    let (_, kept) = purlis_core::runners::fresh_runner_of(config, chat).ok()??;
    Some(peer_of(&kept.pinned))
}

/// Who a runner the store pins is on a link.
fn peer_of(pinned: &purlis_session_protocol::hostlink::Pinned) -> RunnerPeer {
    RunnerPeer {
        device: pinned.device.clone(),
        key: *pinned.key.as_bytes(),
    }
}

impl Pairing {
    /// Who it is on a link.
    fn peer(&self) -> RunnerPeer {
        RunnerPeer {
            device: self.device.clone(),
            key: self.key,
        }
    }
}

impl RunnerLink for DesktopPairings {
    fn paired(&self, peer: &RunnerPeer) -> bool {
        self.of(peer).is_some()
    }

    fn project_of(&self, peer: &RunnerPeer, chat: &str, _run: &str) -> Option<PathBuf> {
        let pairing = self.of(peer)?;
        // The runner is its chat's alone: another chat's name is not its own.
        (pairing.chat.as_deref() == Some(chat))
            .then_some(pairing.project)
            .flatten()
    }
}

#[cfg(test)]
pub(crate) mod tests;
