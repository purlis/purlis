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
//!   its number. The supervisor's own call leaves a short one ([`judge`]).
//! - **Its policy and its disk priority** are refused (`EPERM`), as no safe call sets them for the
//!   supervisor to make: the same reason [`super::signal`] refuses `tkill`. A thread sets its own.
//! - **A number from a process namespace of the caller's own**, but for itself, is refused (`EPERM`):
//!   the supervisor knows its processes by others.
//! - **A session's priority** (`/proc/<pid>/autogroup`) is never written: the supervisor is in it.
//! - **What is outside the sandbox** is refused (`EPERM`), and is not told: no person allows it.

use nix::errno::Errno;
use nix::sched::{CpuSet, sched_setaffinity};
use rustix::process::{Pid, setpriority_process};

use super::filter::one_process;
use super::signal::{Held, errno, inside};
use super::walk::{self, Chat};

/// What is outside the sandbox, or not to be changed by the supervisor.
const REFUSED: Errno = Errno::EPERM;

/// The most of a CPU mask that is read: every CPU a [`CpuSet`] has room for.
const MASK: usize = CpuSet::count() / 8;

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
fn cpus(mask: &[u8]) -> Result<CpuSet, Errno> {
    let mut set = CpuSet::new();
    for cpu in 0..mask.len() * 8 {
        if mask[cpu / 8] & (1 << (cpu % 8)) != 0 {
            set.set(cpu)?;
        }
    }
    Ok(set)
}

/// The calling thread's number and its process's, as the caller itself knows them, and whether they
/// are the supervisor's numbers for them too: in a process namespace of its own (a browser engine's)
/// they are not, and neither is any other number it names.
struct Caller {
    tid: i32,
    tgid: i32,
    same_numbers: bool,
}

/// The [`Caller`] whose status is `status`: each line gives its number in every namespace it is in,
/// its own the last.
fn caller_in(status: &[u8]) -> Option<Caller> {
    let numbers = |field| -> Option<Vec<i32>> {
        let line = walk::field_in(status, field)?;
        line.split_whitespace().map(|it| it.parse().ok()).collect()
    };
    let (tid, tgid) = (numbers("NSpid:")?, numbers("NStgid:")?);
    Some(Caller {
        tid: *tid.last()?,
        tgid: *tgid.last()?,
        same_numbers: tid.len() == 1,
    })
}

/// **The call `nr` of the chat's thread `chat`, judged**, and made where it names another inside:
/// one of [`super::filter::SCHEDULING_CALLS`] that names one process or thread by its number.
/// `mask` is what a `sched_setaffinity` read ([`mask_len`]), and empty for any other.
///
/// **A window is left** between the last look at the number and the call, which takes nothing else to
/// name a process by. A chat may end and reap the process in it, and the next one outside to start may
/// get its number, and the change with it. It is not undone after: what that process had is not known
/// by then, and a priority is raised again only with a privilege the supervisor has not.
pub(super) fn judge(
    chat: &Chat<'_>,
    nr: i64,
    args: &[u64; 6],
    mask: &[u8],
) -> Result<Judged, Errno> {
    let int = |at: usize| args[at] as i32;
    let who = int(usize::from(one_process(nr).is_some()));
    let status = std::fs::read(format!("/proc/{}/status", chat.tid)).map_err(|_| REFUSED)?;
    let caller = caller_in(&status).ok_or(REFUSED)?;
    if who == caller.tid || who == caller.tgid {
        return Ok(Judged::Own);
    }
    if who <= 0 {
        // As the kernel answers each.
        return Err(match nr {
            libc::SYS_sched_setscheduler | libc::SYS_sched_setparam | libc::SYS_sched_setattr => {
                Errno::EINVAL
            }
            _ => Errno::ESRCH,
        });
    }
    if !caller.same_numbers {
        return Err(REFUSED);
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
        libc::SYS_setpriority => setpriority_process(Some(named), int(2)).map_err(errno)?,
        libc::SYS_sched_setaffinity => {
            sched_setaffinity(nix::unistd::Pid::from_raw(who), &cpus(mask)?)?;
        }
        _ => return Err(REFUSED),
    }
    Ok(Judged::Made)
}

#[cfg(test)]
mod tests;
