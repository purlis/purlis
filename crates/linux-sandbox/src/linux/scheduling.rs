// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a chat's processes are scheduled** (#10423): their priority, policy, CPUs and disk
//! priority. The kernel lets a program change these for every process of its user, and no Landlock
//! holds it, so a chat could leave what runs it with hardly any time.
//!
//! What a program does to itself it names by 0, and the filter lets it go on. What names a group or
//! a user is refused there. The filter hands over the rest, a call that names one process or thread
//! by its number ([`super::filter::SCHEDULING_CALLS`]), and it is answered so:
//!
//! - **The calling thread, or its process's first thread**, is the kernel's to change
//!   ([`Judged::Own`]): both numbers are held by the call that waits.
//! - **Any other thread of a process inside the sandbox** is given its priority or its CPUs by the
//!   supervisor, right after it is judged. The kernel never goes on with such a call: a caller that
//!   is hardly scheduled itself could leave time for the thread to end and a process outside to get
//!   its number.
//! - **Its policy and its disk priority** are refused (`EPERM`), as no safe call sets them for the
//!   supervisor to make: the same reason [`super::signal`] refuses `tkill`. A thread sets its own.
//! - **What is outside the sandbox** is refused (`EPERM`), and is not told: no person allows it.

use nix::errno::Errno;
use rustix::process::{Pid, setpriority_process};
use rustix::thread::{CpuSet, sched_setaffinity};

use super::signal::{Held, errno, inside};
use super::walk::{self, Chat};

/// What is outside the sandbox, or not to be changed by the supervisor.
const REFUSED: Errno = Errno::EPERM;

/// The most of a CPU mask that is read: every CPU a [`CpuSet`] has room for.
const MASK: usize = CpuSet::MAX_CPU / 8;

/// What a call that changes a process's scheduling comes to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Judged {
    /// It names the caller: the kernel's, as it was made.
    Own,
    /// It named another inside the sandbox, and the supervisor has made the change.
    Made,
}

/// How many bytes of the mask at its third argument a `sched_setaffinity` asks to be read.
pub(super) fn mask_len(args: &[u64; 6]) -> usize {
    usize::try_from(args[1] as u32).map_or(MASK, |len| len.min(MASK))
}

/// The CPUs `mask` names, least significant bit first, as the kernel lays one out on the
/// little-endian machines purlis runs on.
fn cpus(mask: &[u8]) -> CpuSet {
    let mut set = CpuSet::new();
    for cpu in 0..(mask.len() * 8).min(CpuSet::MAX_CPU) {
        if mask[cpu / 8] & (1 << (cpu % 8)) != 0 {
            set.set(cpu);
        }
    }
    set
}

/// **The call `nr` of the chat's thread `chat`, judged**, and made where it names another inside:
/// one of [`super::filter::SCHEDULING_CALLS`] that names one process or thread by its number.
/// `mask` is what a `sched_setaffinity` read ([`mask_len`]), and empty for any other.
pub(super) fn judge(
    chat: &Chat<'_>,
    nr: i64,
    args: &[u64; 6],
    mask: &[u8],
) -> Result<Judged, Errno> {
    let int = |at: usize| args[at] as i32;
    let by_kind = matches!(nr, libc::SYS_setpriority | libc::SYS_ioprio_set);
    let who = int(usize::from(by_kind));
    if who == chat.tid || who == chat.tgid {
        return Ok(Judged::Own);
    }
    if who <= 0 {
        return Err(if by_kind { Errno::ESRCH } else { Errno::EINVAL });
    }
    let named = Pid::from_raw(who).ok_or(Errno::ESRCH)?;
    // One whose files are not to be read (`hidepid`) is asked for by its own number, and is outside
    // where it is there.
    let process = walk::tgid(who).unwrap_or(who);
    let held = Held::open(process)?;
    if !inside(chat.world.supervisor, &held) {
        return Err(REFUSED);
    }
    // Asked again now the process is held: the number is still a thread's of it.
    if walk::tgid(who) != Some(process) || !held.still() {
        return Err(Errno::ESRCH);
    }
    match nr {
        libc::SYS_setpriority => setpriority_process(Some(named), int(2)),
        libc::SYS_sched_setaffinity => sched_setaffinity(Some(named), &cpus(mask)),
        _ => return Err(REFUSED),
    }
    .map_err(errno)?;
    Ok(Judged::Made)
}

#[cfg(test)]
mod tests;
