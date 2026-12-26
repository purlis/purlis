// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A program another process started, held by a session of this one** (#10269): a session host
//! that restarts leaves its programs running, and the next one takes each over by its terminal's
//! descriptor, which the service manager kept, and its process.
//!
//! It is not this process's child, so nothing here can wait for it: its end is read from a pidfd,
//! which names that very process whatever its number is given to later, and how it ended is not
//! known ([`Exit::not_known`]). An exit code is never made up for it.

use std::io::{ErrorKind, Read};
use std::os::fd::{AsFd, OwnedFd, RawFd};
use std::sync::Arc;

use portable_pty::{Child, ChildKiller, ExitStatus};
use rustix::process::{Pid, PidfdFlags, PidfdGetfdFlags, Signal, pidfd_getfd, pidfd_open};

use super::{NOT_KNOWN, POLL};

/// **A program that still runs, which this process did not start.**
#[derive(Debug, Clone)]
pub struct StillRunning {
    process: u32,
    handle: Arc<OwnedFd>,
}

impl StillRunning {
    /// Process `process` as it is now, or why not: it has ended, among the reasons. Whether it is
    /// the program that was started, and not a later process of its number, is the caller's to
    /// know, asked once this holds it.
    pub fn of(process: u32) -> std::io::Result<Self> {
        let handle = pidfd_open(pid(process)?, PidfdFlags::empty())?;
        let running = Self {
            process,
            handle: Arc::new(handle),
        };
        if running.has_ended()? {
            return Err(std::io::Error::other("the program has ended"));
        }
        Ok(running)
    }

    /// Its process.
    pub fn process(&self) -> u32 {
        self.process
    }

    /// Whether it has ended, reaped or not: its pidfd is readable from then on.
    fn has_ended(&self) -> std::io::Result<bool> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut one = [PollFd::new(&*self.handle, PollFlags::IN)];
        loop {
            match poll(&mut one, Some(&Timespec::default())) {
                Ok(ready) => return Ok(ready > 0),
                Err(rustix::io::Errno::INTR) => {}
                Err(why) => return Err(why.into()),
            }
        }
    }
}

fn pid(process: u32) -> std::io::Result<Pid> {
    i32::try_from(process)
        .ok()
        .filter(|raw| *raw > 1)
        .and_then(Pid::from_raw)
        .ok_or_else(|| std::io::Error::other("no such process"))
}

impl Child for StillRunning {
    fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        Ok(self
            .has_ended()?
            .then(|| ExitStatus::with_signal(NOT_KNOWN)))
    }

    fn wait(&mut self) -> std::io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(POLL);
        }
    }

    fn process_id(&self) -> Option<u32> {
        Some(self.process)
    }
}

impl ChildKiller for StillRunning {
    fn kill(&mut self) -> std::io::Result<()> {
        Ok(rustix::process::pidfd_send_signal(
            &*self.handle,
            Signal::KILL,
        )?)
    }

    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
        Box::new(self.clone())
    }
}

/// **Whether `leader`'s number is a program's that runs now.** Asked once the program that led
/// the group has ended: the number is not given to another process while anything is left in the
/// group, so a process that runs under it is a stranger's, and so is any group of that number.
pub(super) fn is_a_strangers_now(leader: Pid) -> bool {
    u32::try_from(leader.as_raw_nonzero().get())
        .is_ok_and(|process| StillRunning::of(process).is_ok())
}

/// This process's descriptor `raw` as one more of its own, closed as a program starts.
pub fn own_handle_of(raw: RawFd) -> std::io::Result<OwnedFd> {
    let this = pidfd_open(rustix::process::getpid(), PidfdFlags::empty())?;
    Ok(pidfd_getfd(this, raw, PidfdGetfdFlags::empty())?)
}

/// What a terminal's program writes. Its end reads as the output's end, as it does for a
/// terminal opened here.
pub(super) struct Output(pub(super) std::fs::File);

impl Read for Output {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        match self.0.read(into) {
            Err(why) if why.raw_os_error() == Some(libc::EIO) => Ok(0),
            Err(why) if why.kind() == ErrorKind::WouldBlock => {
                // The host before this one never reads it so, but nothing here may spin on it.
                std::thread::sleep(POLL);
                Err(ErrorKind::Interrupted.into())
            }
            read => read,
        }
    }
}

/// The terminal whose master is `master`, sized as `size`.
pub(super) fn resize(master: impl AsFd, size: portable_pty::PtySize) -> std::io::Result<()> {
    Ok(rustix::termios::tcsetwinsize(
        master,
        rustix::termios::Winsize {
            ws_row: size.rows,
            ws_col: size.cols,
            ws_xpixel: size.pixel_width,
            ws_ypixel: size.pixel_height,
        },
    )?)
}

/// Whether the terminal's line discipline is in canonical mode.
pub(super) fn edits_lines(master: impl AsFd) -> Option<bool> {
    let modes = rustix::termios::tcgetattr(master).ok()?;
    Some(
        modes
            .local_modes
            .contains(rustix::termios::LocalModes::ICANON),
    )
}

/// The size of the terminal `master` is the end of.
pub fn size_of(master: impl AsFd) -> std::io::Result<super::Size> {
    let size = rustix::termios::tcgetwinsize(master)?;
    Ok(super::Size {
        columns: size.ws_col,
        rows: size.ws_row,
    }
    .at_least_min())
}
