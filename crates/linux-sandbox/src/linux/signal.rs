// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's signals, where the kernel does not hold them** (ruling 10 on #7180, #10268).
//!
//! From Landlock [`crate::MIN_ABI`] the kernel keeps a chat from signalling a process outside its
//! sandbox. A native SSH host may run chats on an older one, where every process of the account
//! would be in reach: the host that runs the chats, the other chats, the supervisor itself. There
//! the filter hands the supervisor every call that sends a signal
//! ([`super::filter::SIGNAL_CALLS`]), and it answers as the kernel would have:
//!
//! - **A process inside the sandbox** is signalled, by the supervisor, through a descriptor that
//!   holds that very process (a pidfd), never by its number.
//! - **A group, or every process**, comes to the processes inside the sandbox alone.
//! - **A process outside** is refused (`EPERM`), and is not told: no person allows it.
//! - **The caller's own process** is the kernel's to signal ([`Judged::Own`]): its number is held
//!   by the call that waits, and what is judged is in the call itself, not in memory.
//!
//! What no safe call sends is refused for any process but the caller's own: a signal to one
//! thread, one with a value, and a real-time one. A program signals its own threads by its
//! process and theirs (`tgkill`), which goes on; `tkill`, which names a thread by its number
//! alone, goes on only for the calling thread, since any other's number may be another process's
//! by the time the kernel reads it.

use std::os::fd::{AsRawFd, OwnedFd};

use nix::errno::Errno;
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use super::walk::{self, Chat, World};

/// The most parents a process inside is looked for beneath.
const MOST_DEEP: usize = 256;

/// How often a judging is made again where a process ended under it.
const TRIES: usize = 8;

/// The highest signal there is.
const LAST_SIGNAL: i32 = 64;

/// A signal to a process outside the sandbox, as Landlock answers it.
const REFUSED: Errno = Errno::EPERM;

/// Whether the supervisor judges the signals of a chat held at Landlock `version`.
pub(super) fn judged_here(version: i32) -> bool {
    version < crate::MIN_ABI
}

/// What a call that sends a signal comes to.
pub(super) enum Judged {
    /// It names the caller's own process alone: the kernel's, as it was made.
    Own,
    /// It asks only whether a process inside is there (signal 0), and one is.
    There,
    /// It is sent to processes inside the sandbox.
    Send(Sending),
}

/// A signal judged, and each process it goes to, held.
pub(super) struct Sending {
    to: Vec<Held>,
    signal: Signal,
    /// The many it was sent to, where it named more than one process.
    many: Option<Many>,
}

/// The processes a signal that names no single one goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Many {
    /// Those of one process group.
    Group(i32),
    /// All, but the caller's own process, this one.
    AllBut(i32),
}

/// A process held by a descriptor (a pidfd), so its number cannot come to mean another.
pub(super) struct Held {
    pid: i32,
    fd: OwnedFd,
}

impl Held {
    pub(super) fn open(pid: i32) -> Result<Held, Errno> {
        // `-1` is what the descriptor of a process ended and reaped says it holds.
        let named = (pid > 0).then(|| Pid::from_raw(pid)).flatten();
        let fd = pidfd_open(named.ok_or(Errno::ESRCH)?, PidfdFlags::empty()).map_err(errno)?;
        Ok(Held { pid, fd })
    }

    /// Whether its number is still its own: it runs, or has ended and is not reaped.
    pub(super) fn still(&self) -> bool {
        pid_of("self", self.fd.as_raw_fd()) == Some(self.pid)
    }
}

pub(super) fn errno(why: rustix::io::Errno) -> Errno {
    Errno::from_raw(why.raw_os_error())
}

/// The process the pidfd `fd` of process `of` holds: `-1` where it has ended and been reaped, and
/// `None` where `fd` is no pidfd.
fn pid_of(of: &str, fd: i32) -> Option<i32> {
    std::fs::read_to_string(format!("/proc/{of}/fdinfo/{fd}"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Pid:"))?
        .trim()
        .parse()
        .ok()
}

/// The process group of process `pid`.
fn group_of(pid: i32) -> Option<i32> {
    group_in(&std::fs::read(format!("/proc/{pid}/stat")).ok()?)
}

/// The process group `stat` gives. Bytes, not text, as [`walk::number_in`]'s.
fn group_in(stat: &[u8]) -> Option<i32> {
    let stat = String::from_utf8_lossy(stat);
    // After the name, which may hold anything, and its closing bracket: state, parent, group.
    let (_, after) = stat.rsplit_once(')')?;
    after.split_whitespace().nth(2)?.parse().ok()
}

/// **Whether `process` is inside the sandbox**: below `supervisor`, and not it.
///
/// Each process on the way up is held before the one below it is asked again for its parent, and
/// all are still there at the end. So every number read was one process throughout, and none
/// outside is taken for one inside whose number it had, or has come to have. Where one ended
/// meanwhile it is asked again, and refused if that never settles.
pub(super) fn inside(supervisor: i32, process: &Held) -> bool {
    (0..TRIES)
        .find_map(|_| inside_now(supervisor, process))
        .unwrap_or(false)
}

/// [`inside`], asked once: `None` where a process on the way ended under it.
fn inside_now(supervisor: i32, process: &Held) -> Option<bool> {
    if process.pid == supervisor {
        return Some(false);
    }
    let mut above: Vec<Held> = Vec::new();
    for _ in 0..MOST_DEEP {
        let at = above.last().unwrap_or(process).pid;
        let up = walk::parent(at)?;
        if up == supervisor {
            let settled = process.still() && above.iter().all(Held::still);
            return settled.then_some(true);
        }
        if up <= 1 {
            return Some(false);
        }
        let held = Held::open(up).ok()?;
        if walk::parent(at) != Some(up) {
            return None;
        }
        above.push(held);
    }
    Some(false)
}

/// Every process there is, by its number.
fn everyone() -> Vec<i32> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

impl Many {
    fn names(self, pid: i32) -> bool {
        match self {
            Self::Group(group) => group_of(pid) == Some(group),
            Self::AllBut(caller) => pid != caller && pid > 1,
        }
    }

    /// The processes inside the sandbox this names, each held, but for those `already` held; and
    /// whether it names any at all. An error where one there could not be held, as when no
    /// descriptor is left: never a signal said to be sent to a process it missed.
    fn found(self, supervisor: i32, already: &[Held]) -> Result<(Vec<Held>, bool), Errno> {
        let mut any = false;
        let mut inside_it = Vec::new();
        for pid in everyone() {
            if !self.names(pid) {
                continue;
            }
            any = true;
            if already.iter().any(|held| held.pid == pid && held.still()) {
                continue;
            }
            // Named again now it is held: the process held is the one of the group.
            let held = match Held::open(pid) {
                Ok(held) => held,
                Err(why @ (Errno::EMFILE | Errno::ENFILE | Errno::ENOMEM)) => return Err(why),
                // It ended meanwhile.
                Err(_) => continue,
            };
            if self.names(pid) && inside(supervisor, &held) {
                inside_it.push(held);
            }
        }
        Ok((inside_it, any))
    }
}

/// The signal `raw` names: `None` for 0, which sends none. A real-time one is refused, as no safe
/// call sends it.
fn signal(raw: i32) -> Result<Option<Signal>, Errno> {
    match raw {
        0 => Ok(None),
        1..=LAST_SIGNAL => Signal::from_named_raw(raw).map(Some).ok_or(REFUSED),
        _ => Err(Errno::EINVAL),
    }
}

/// A signal `raw` to the one process `held`.
fn to_one(world: &World, held: Held, raw: i32) -> Result<Judged, Errno> {
    if !inside(world.supervisor, &held) {
        return Err(REFUSED);
    }
    Ok(match signal(raw)? {
        None => Judged::There,
        Some(signal) => Judged::Send(Sending {
            to: vec![held],
            signal,
            many: None,
        }),
    })
}

fn to_many(world: &World, many: Many, raw: i32) -> Result<Judged, Errno> {
    let (to, any) = many.found(world.supervisor, &[])?;
    if to.is_empty() {
        return Err(if any { REFUSED } else { Errno::ESRCH });
    }
    Ok(match signal(raw)? {
        None => Judged::There,
        Some(signal) => Judged::Send(Sending {
            to,
            signal,
            many: Some(many),
        }),
    })
}

/// **The call `nr` of the chat process `chat`, judged**: one of [`super::filter::SIGNAL_CALLS`],
/// or the `fcntl` that names who a descriptor's signals go to.
pub(super) fn judge(chat: &Chat<'_>, nr: i64, args: &[u64; 6]) -> Result<Judged, Errno> {
    let int = |at: usize| args[at] as i32;
    let own = chat.tgid;
    // A process that may not be signalled this way: refused where it is there.
    let not_this_way = |pid: i32| {
        Err(match walk::tgid(pid) {
            Some(_) => REFUSED,
            None => Errno::ESRCH,
        })
    };
    match nr {
        libc::SYS_kill => {
            let raw = int(1);
            if !(0..=LAST_SIGNAL).contains(&raw) {
                return Err(Errno::EINVAL);
            }
            match int(0) {
                pid if pid == own => Ok(Judged::Own),
                // A thread's number reaches its process. One whose files are not to be read
                // (`hidepid`) is asked for by its own, and is outside where it is there.
                pid @ 1.. => {
                    let process = walk::tgid(pid).unwrap_or(pid);
                    to_one(chat.world, Held::open(process)?, raw)
                }
                0 => {
                    let group = group_of(own).ok_or(Errno::ESRCH)?;
                    to_many(chat.world, Many::Group(group), raw)
                }
                -1 => to_many(chat.world, Many::AllBut(own), raw),
                group => {
                    let group = group.checked_neg().ok_or(Errno::ESRCH)?;
                    to_many(chat.world, Many::Group(group), raw)
                }
            }
        }
        libc::SYS_tgkill | libc::SYS_rt_tgsigqueueinfo | libc::SYS_rt_sigqueueinfo => {
            match int(0) {
                pid if pid == own => Ok(Judged::Own),
                ..=0 => Err(Errno::EINVAL),
                pid => not_this_way(pid),
            }
        }
        libc::SYS_tkill => match int(0) {
            tid if tid == chat.tid => Ok(Judged::Own),
            ..=0 => Err(Errno::EINVAL),
            tid => not_this_way(tid),
        },
        libc::SYS_pidfd_send_signal => {
            // No flag is one an older kernel knows, and a value to go with it is not carried.
            if int(3) != 0 {
                return Err(Errno::EINVAL);
            }
            if args[2] != 0 {
                return Err(REFUSED);
            }
            let named = || pid_of(&chat.tid.to_string(), int(0)).ok_or(Errno::EBADF);
            let pid = named()?;
            let held = Held::open(pid)?;
            // The descriptor still holds the process of that number, so it is the one held here.
            if named()? != pid {
                return Err(Errno::ESRCH);
            }
            to_one(chat.world, held, int(1))
        }
        // `F_SETOWN`: the caller's own process, or nobody.
        libc::SYS_fcntl => match int(2) {
            pid if pid == own || pid == 0 => Ok(Judged::Own),
            _ => Err(REFUSED),
        },
        _ => Err(Errno::ENOSYS),
    }
}

impl Sending {
    /// Sends it to each process it was judged for. A process that ended since is sent nothing.
    ///
    /// The kernel signals a whole group at once. Here a process may be made while the others are
    /// ended, so what ends them all (`SIGKILL`) is sent again to those made since, until none is.
    /// No other signal is: what a program starts as it is told to end is not meant to hear it.
    pub(super) fn send(mut self, world: &World) {
        let mut sent = 0;
        for _ in 0..TRIES {
            for held in &self.to[sent..] {
                let _ = pidfd_send_signal(&held.fd, self.signal);
            }
            sent = self.to.len();
            let Some(many) = self.many.filter(|_| self.signal == Signal::KILL) else {
                return;
            };
            let since = match many.found(world.supervisor, &self.to) {
                Ok((since, _)) if !since.is_empty() => since,
                _ => return,
            };
            self.to.extend(since);
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
