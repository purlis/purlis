// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The background class** (R-635, I-4, design §3.5, §5.2): the one seam that starts a command
//! at the platform's lowest priority, so the measure's `du` and the sweep's deleting child never
//! run at normal priority, and no other code builds a wrapper of its own. **And the class below
//! the window** ([`below_the_window`], #8558), which a chat's build runs in: lower than the app,
//! not the lowest.
//!
//! - **macOS**: `/usr/sbin/taskpolicy -b <command>`, the background policy for CPU and I/O.
//!   `-b` calls `setpriority` on itself before it starts the command, and exits 70 where that
//!   is refused, having run nothing. The class below the window is `taskpolicy -c utility --
//!   <command>`: `-c` sets a QoS clamp in the attributes it spawns the command with, and
//!   `taskpolicy` spawns it in its own place (the command keeps its pid), so nothing is refused
//!   before the command runs and its exit is the command's own. A command `-c` cannot spawn
//!   (not there, not runnable) makes `taskpolicy` exit 66 with its own message.
//! - **Linux**: `ionice -t -c3 nice -n 19 <command>`, the idle I/O class at the lowest CPU
//!   priority. `-t` runs the command even where the I/O class cannot be set: without it `ionice`
//!   exits 1 and never starts the command, which would read as the command's own answer.
//! - **Windows**: the idle priority class, `IDLE_PRIORITY_CLASS` in the process's creation flags.
//!
//! **Best effort.** Where the wrapper cannot be started, or exits 70 (`EX_SOFTWARE`: `taskpolicy`
//! could not lower the command, a sandbox denying `setpriority` for one, and never started it),
//! the command runs plain and [`Ran::lowered`] says so, for the doctor's row (A4.2). Any other
//! exit code is the command's own answer.
//!
//! **A command whose own answer is 70 runs twice** on macOS and Linux: the exit code alone
//! cannot tell the wrapper's refusal from the command's. `du` never exits 70 and is idempotent;
//! a caller for which a second run matters (A4.1's deleting child) must exit with another code
//! or be safe to run again.
//!
//! Every start goes through [`crate::forklock::spawn`], so a counting scope sees it.

use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead};
use std::process::{Command, Stdio};

#[cfg(test)]
mod tests;

/// macOS's wrapper.
const TASKPOLICY: &str = "/usr/sbin/taskpolicy";

/// What a wrapper exits with when it could not lower the command, and so never ran it.
const COULD_NOT_LOWER: i32 = 70;

/// Windows' idle priority class, a process creation flag.
#[cfg(windows)]
const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;

/// The platform whose background class a command runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    /// This machine's. Another Unix is treated as Linux.
    pub fn this() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// **The class below the window** (#8558): `program` with `args`, started where the app that
/// answers the chats wins the CPU from it, and where it still runs at full speed on a machine
/// with nothing else to do. A chat's build runs in it ([`crate::buildslots::shim`]).
///
/// - **macOS**: `/usr/sbin/taskpolicy -c utility -- <program>`, the utility QoS clamp, which
///   every process the program starts inherits. `taskpolicy` spawns the program in its own place
///   with the clamp in its spawn attributes, so the program keeps the pid it was started with,
///   nothing is refused first, and **its exit is the program's own**: never
///   [`could_not_lower`]'s 70, which only `-b` exits with. A program it cannot spawn makes it exit
///   66 with its own message, so a caller hands it only a program it has found runnable. Not
///   the background class (`-b`): a chat's sandbox refuses the `setpriority` it calls, and
///   background work is held to the efficiency cores, which would make every build slower on an
///   idle machine as well.
/// - **Elsewhere**: `None`, and the program runs plain.
///
/// **Why a clamp and not slots alone:** a build is many short-lived compiler processes, and a
/// process that has just started competes at the window's own priority until it has used up
/// some CPU. Under a load of fresh 0.4 s processes on 12 cores, a 27 ms piece of the app's work
/// took 190 ms at the median, and 24 ms with the load clamped to utility (#8558).
///
/// **Never a chat's whole harness** (#9639): its hook clients would inherit the clamp, which no
/// descendant can lift, and a hook's round trip took two to eight times as long at p95 under
/// load (`docs/design/build-slots.md`, "Not the whole harness").
pub fn below_the_window(platform: Platform, program: &OsStr, args: &[OsString]) -> Option<Command> {
    match platform {
        Platform::MacOs => {
            let mut command = Command::new(TASKPOLICY);
            command
                .args(["-c", "utility", "--"])
                .arg(program)
                .args(args);
            Some(command)
        }
        Platform::Linux | Platform::Windows => None,
    }
}

/// Whether `code`, the exit code of a command the background class wrapped (`taskpolicy -b`,
/// `ionice`), is the wrapper's own refusal to lower it ([`COULD_NOT_LOWER`]), so the program
/// never ran and may be run plain. Never read of [`below_the_window`]'s, whose 70 is the
/// program's own.
pub fn could_not_lower(code: Option<i32>) -> bool {
    code == Some(COULD_NOT_LOWER)
}

/// **How a run went**: the command's exit code (`None` when a signal ended it), and whether it
/// ran in the background class or, the wrapper having failed, plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    pub code: Option<i32>,
    pub lowered: bool,
}

/// **Starts a command and hands its standard output to a reader**, then waits for it: its exit
/// code. The real one is [`Started`]; a test's records the command line.
pub trait Spawn: Send + Sync {
    fn run(
        &self,
        command: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Option<i32>>;
}

/// The real start: through [`crate::forklock::spawn`], nothing on its input, its errors
/// dropped, its output read as it comes.
#[derive(Debug, Default, Clone, Copy)]
pub struct Started;

impl Spawn for Started {
    fn run(
        &self,
        command: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Option<i32>> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = crate::forklock::spawn(command)?;
        if let Some(out) = child.stdout.take() {
            let mut out = io::BufReader::new(out);
            read(&mut out);
            // Whatever the reader left is drained, so the program never blocks on a full pipe.
            let _ = io::copy(&mut out, &mut io::sink());
        }
        Ok(child.wait()?.code())
    }
}

/// **The seam**: a platform and a start.
pub struct Background<'a> {
    platform: Platform,
    spawn: &'a dyn Spawn,
}

impl<'a> Background<'a> {
    /// The background class of `platform`, started by `spawn`.
    pub fn new(platform: Platform, spawn: &'a dyn Spawn) -> Background<'a> {
        Background { platform, spawn }
    }

    /// This machine's, started for real.
    pub fn here() -> Background<'static> {
        Background::new(Platform::this(), &Started)
    }

    /// `program` with `args`, wrapped in the background class.
    pub fn command(&self, program: &OsStr, args: &[OsString]) -> Command {
        let mut command = match self.platform {
            Platform::MacOs => {
                let mut command = Command::new(TASKPOLICY);
                command.arg("-b").arg(program);
                command
            }
            Platform::Linux => {
                let mut command = Command::new("ionice");
                command.args(["-t", "-c3", "nice", "-n", "19"]).arg(program);
                command
            }
            Platform::Windows => {
                #[cfg_attr(not(windows), allow(unused_mut, reason = "only Windows sets flags"))]
                let mut command = Command::new(program);
                #[cfg(windows)]
                std::os::windows::process::CommandExt::creation_flags(
                    &mut command,
                    IDLE_PRIORITY_CLASS,
                );
                command
            }
        };
        command.args(args);
        command
    }

    /// **Runs `program` with `args` in the background class**, handing its output to `read`:
    /// plain where the class could not be had, which [`Ran::lowered`] says.
    pub fn run(
        &self,
        program: &OsStr,
        args: &[OsString],
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Ran> {
        match self.spawn.run(&mut self.command(program, args), read) {
            Ok(Some(COULD_NOT_LOWER)) if self.platform != Platform::Windows => {}
            Ok(code) => {
                if matches!(code, Some(126 | 127)) {
                    // The wrapper ran and could not start what it was to run (`nice` or the
                    // command itself missing): the command printed nothing, so say why.
                    tracing::warn!(program = %program.to_string_lossy(), ?code, "the background class's wrapper could not start the command");
                }
                return Ok(Ran {
                    code,
                    lowered: true,
                });
            }
            Err(why) => {
                tracing::info!(%why, program = %program.to_string_lossy(), "the background class could not be had: running plain");
            }
        }
        let mut plain = Command::new(program);
        plain.args(args);
        let code = self.spawn.run(&mut plain, read)?;
        Ok(Ran {
            code,
            lowered: false,
        })
    }
}
