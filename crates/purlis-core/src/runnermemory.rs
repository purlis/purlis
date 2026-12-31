// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a runner's chats share its memory** (#10429): the session host watches the runner's
//! memory, and where it runs short ends the largest process of the chat furthest over its share.
//!
//! - **A chat's share** is the runner's limit, less a reserve ([`reserve`]), divided by the chats
//!   running. A chat may go past it while there is memory: one large link on a quiet runner
//!   builds.
//! - **Short** is less than the reserve left. Only then is anything ended, and only a process of
//!   a chat past its share. **A chat within its share is never touched**, whatever the runner has
//!   left: with every chat within its share, nothing is ended here.
//! - **The harness is never what is ended**, nor purlis's own wrap round it: the chat goes on, and
//!   is told which process went and why.
//!
//! **It is a watcher and not a wall.** A container's cgroups are read-only to the host, which is
//! no root (ADR 0078), so no chat has a limit the kernel keeps. A process that takes the whole
//! reserve between two looks still meets the kernel's own out-of-memory killer, which
//! [`KILLED_FIRST`] points at a chat's processes before the host.

use std::collections::{HashMap, HashSet};

/// Whose a process is: chat `chat` of the project whose hook channel is numbered `house`.
pub use crate::buildslots::Owner;

/// What every process of a chat adds to its `oom_score_adj`, which each it starts inherits: the
/// kernel, out of memory, then ends one of theirs before the session host.
pub const KILLED_FIRST: i32 = 500;

// Only a unix host says its chats beside another.
#[cfg_attr(not(unix), allow(dead_code))]
mod beside;
mod system;
pub use system::System;
mod watch;
pub use watch::{Ended, Event, Watch};
mod sharing;
pub use sharing::{Sharing, Tell, told};

const MIB: u64 = 1024 * 1024;

/// **What is kept free of the runner's `limit`**: a tenth, at least 256 MiB and at most 4 GiB.
/// Room for what several compilers take between two looks.
pub fn reserve(limit: u64) -> u64 {
    (limit / 10).clamp(256 * MIB, 4096 * MIB).min(limit / 2)
}

/// One process, as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// When it started, in the kernel's ticks since it booted: with the pid, which process it is.
    pub started: u64,
    /// Its program's name, as the kernel keeps it.
    pub name: String,
    /// The memory that comes back when it ends: what is its own, never a file's pages.
    pub bytes: u64,
    /// Whether another process may hold some of that too, so that `bytes` counts it in both.
    pub shares: bool,
}

/// **A chat's program, as its host started it**: its pid, and when it started, since a pid is given
/// to another program once it is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Leader {
    pub pid: u32,
    pub started: u64,
}

/// The runner's memory at one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    /// The most the runner may use.
    pub limit: u64,
    /// What it uses and could not give back: never what the kernel holds of files.
    pub used: u64,
}

impl Memory {
    /// Whether less than the reserve is left.
    pub fn is_short(self) -> bool {
        self.limit.saturating_sub(self.used) < reserve(self.limit)
    }

    /// Each of `chats` chats' share.
    pub fn share(self, chats: usize) -> u64 {
        let chats = u64::try_from(chats.max(1)).unwrap_or(u64::MAX);
        (self.limit - reserve(self.limit)) / chats
    }
}

/// A process to end, and why, in numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Over {
    pub owner: Owner,
    pub process: Process,
    /// What the chat's processes held together.
    pub chat: u64,
    pub share: u64,
    /// How many chats were running, on every host here.
    pub chats: usize,
}

/// **What is ended now**, of `chats` (each with its program) and `processes`, with `others` chats
/// running on other hosts here: nothing unless the runner is short, and nothing of a chat within
/// its share. **Only a chat whose program runs has a share**: one that has gone makes no other
/// chat's smaller. Where the chat furthest over has nothing that may be ended, the next has.
pub fn over(
    memory: Memory,
    chats: &[(Owner, Leader)],
    others: usize,
    processes: &[Process],
) -> Option<Over> {
    if !memory.is_short() {
        return None;
    }
    let trees = Trees::of(processes);
    let running: Vec<(Owner, Tree)> = chats
        .iter()
        .filter_map(|(owner, leader)| Some((*owner, trees.under(*leader)?)))
        .collect();
    let chats = running.len() + others;
    let share = memory.share(chats);
    running
        .into_iter()
        .filter_map(|(owner, tree)| {
            let chat = tree.bytes();
            if chat <= share {
                return None;
            }
            Some(Over {
                owner,
                process: tree.largest_it_started()?.clone(),
                chat,
                share,
                chats,
            })
        })
        .max_by_key(|over| over.chat)
}

/// Every process, by the one that started it.
pub(crate) struct Trees<'a> {
    by_pid: HashMap<u32, &'a Process>,
    children: HashMap<u32, Vec<&'a Process>>,
}

/// A chat's processes: its program's first, then all under it.
pub(crate) struct Tree<'a>(Vec<&'a Process>);

impl<'a> Trees<'a> {
    pub(crate) fn of(processes: &'a [Process]) -> Trees<'a> {
        let mut children: HashMap<u32, Vec<&Process>> = HashMap::new();
        for process in processes {
            children.entry(process.parent).or_default().push(process);
        }
        Trees {
            by_pid: processes.iter().map(|one| (one.pid, one)).collect(),
            children,
        }
    }

    /// The processes of the chat whose program is `leader`; `None` where it has gone, whatever has
    /// its number since.
    pub(crate) fn under(&self, leader: Leader) -> Option<Tree<'a>> {
        let first = *self.by_pid.get(&leader.pid)?;
        if first.started != leader.started {
            return None;
        }
        let mut all = vec![first];
        let mut seen = HashSet::from([leader.pid]);
        let mut at = 0;
        while let Some(process) = all.get(at) {
            let under = self.children.get(&process.pid).into_iter().flatten();
            all.extend(under.filter(|one| seen.insert(one.pid)));
            at += 1;
        }
        Some(Tree(all))
    }
}

impl<'a> Tree<'a> {
    pub(crate) fn bytes(&self) -> u64 {
        self.0.iter().map(|one| one.bytes).sum()
    }

    pub(crate) fn all(&self) -> &[&'a Process] {
        &self.0
    }

    /// The largest process the chat's harness started: never the harness, nor purlis's own wrap
    /// round it. **Under a wrap, the harness is the first process the wrap started**: whatever
    /// else is right under it is what the harness left running, which the wrap took in.
    fn largest_it_started(&self) -> Option<&'a Process> {
        let leader = self.0.first()?;
        let harness = (leader.name == WRAP)
            .then(|| {
                let under = self.0.iter().filter(|one| one.parent == leader.pid);
                under.min_by_key(|one| one.started).map(|one| one.pid)
            })
            .flatten();
        self.0
            .iter()
            .skip(1)
            .filter(|one| Some(one.pid) != harness && one.bytes > 0)
            .max_by_key(|one| one.bytes)
            .copied()
    }
}

/// The name of purlis's own wrap round a chat's harness, as the kernel keeps it.
const WRAP: &str = "purlis";

/// **The most memory this machine lets purlis and its chats use**, in bytes, on Linux: the
/// container's limit where that is less than the machine has. `None` anywhere else.
pub fn limit() -> Option<u64> {
    System::this().limit()
}

#[cfg(test)]
mod tests;
