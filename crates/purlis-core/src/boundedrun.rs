// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A command run with what it prints bounded** (#2056): the one way purlis runs `docker` and
//! `kubectl` for a pool. What the command prints is read up to a limit, and a command that prints
//! more is ended; what it says on standard error is kept up to a limit of its own, only to be
//! shown, and read to the end so the command never waits on it. A run may be given a time too
//! ([`run_within`]): one still running when it is up is ended, and said not to have finished;
//! nothing of such a run (writing its input, reading what it said) waits longer than its time.

use std::io::{Read, Write};
use std::process::{Command, ExitStatus, Stdio};

/// What a bounded run printed, said and ended with.
pub struct Ran {
    pub status: ExitStatus,
    /// Its standard output, at most the limit it was run with.
    pub printed: Vec<u8>,
    /// Its standard error, at most the limit it was run with.
    pub said: Vec<u8>,
}

/// Why a bounded run gave no answer.
#[derive(Debug)]
pub enum Unanswered {
    /// The command could not be started.
    NotStarted(std::io::Error),
    /// It printed more than the limit, so it was ended.
    PrintedTooMuch,
    /// It could not be waited for.
    NotFinished(std::io::Error),
}

/// Runs `command`, handing it `input` on its standard input (or none), and reads at most `most`
/// bytes of its standard output and `most_said` of its standard error.
pub fn run(
    command: &mut Command,
    input: Option<&str>,
    most: u64,
    most_said: u64,
) -> Result<Ran, Unanswered> {
    run_within(command, input, most, most_said, None)
}

/// How long what a run given a time said is waited on at least, once it has ended.
const SAID_AT_LEAST: std::time::Duration = std::time::Duration::from_millis(100);

/// How often a run given a time is looked at, to see whether it has ended.
const LOOKED_AT_EVERY: std::time::Duration = std::time::Duration::from_millis(20);

/// **When a run given a time is up** (#8553): once a span of real time has passed since it
/// started; or, in a test, once the test says so of the run, by its process id, so that a
/// stand-in started slowly by a loaded machine is never ended before it says it is waiting.
#[derive(Clone)]
pub enum Within {
    /// Once this much time has passed since the run started.
    After(std::time::Duration),
    /// Once `up` answers true of the run's process id; `said` is the time a refusal names.
    #[cfg(test)]
    When {
        said: std::time::Duration,
        up: std::sync::Arc<dyn Fn(u32) -> bool + Send + Sync>,
    },
}

impl Within {
    /// The time a refusal names: how long the run was given.
    #[must_use]
    pub fn said(&self) -> std::time::Duration {
        match self {
            Within::After(span) => *span,
            #[cfg(test)]
            Within::When { said, .. } => *said,
        }
    }

    /// Whether the time of the run with process id `pid`, which reaches `deadline` (its start
    /// and [`Within::said`]), is up.
    fn is_up(&self, pid: u32, deadline: std::time::Instant) -> bool {
        match self {
            Within::After(_) => {
                // Only a test's time reads the run's id.
                let _ = pid;
                std::time::Instant::now() >= deadline
            }
            #[cfg(test)]
            Within::When { up, .. } => up(pid),
        }
    }
}

impl From<std::time::Duration> for Within {
    fn from(span: std::time::Duration) -> Within {
        Within::After(span)
    }
}

impl std::fmt::Debug for Within {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Within::After(span) => f.debug_tuple("After").field(span).finish(),
            #[cfg(test)]
            Within::When { said, .. } => f.debug_struct("When").field("said", said).finish(),
        }
    }
}

impl PartialEq for Within {
    fn eq(&self, other: &Within) -> bool {
        match (self, other) {
            (Within::After(one), Within::After(other)) => one == other,
            #[cfg(test)]
            (Within::When { up: one, .. }, Within::When { up: other, .. }) => {
                std::sync::Arc::ptr_eq(one, other)
            }
            #[cfg(test)]
            _ => false,
        }
    }
}

impl Eq for Within {}

/// **Asked to end**: what a run looks at while it goes on, so a person's Stop ends it. Its clones
/// are the same asking, and it is never taken back.
#[derive(Debug, Clone, Default)]
pub struct Stop(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Stop {
    pub fn ask(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    #[must_use]
    pub fn asked(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// [`run_within`], **ended too once `stop` is asked**, and not started where it was asked before:
/// answered [`Unanswered::NotFinished`], its error of kind `Interrupted`.
pub fn run_stoppable(
    command: &mut Command,
    input: Option<&str>,
    most: u64,
    most_said: u64,
    within: Option<std::time::Duration>,
    stop: &Stop,
) -> Result<Ran, Unanswered> {
    if stop.asked() {
        return Err(stopped("it was stopped before it started"));
    }
    run_until_giving(
        command,
        input.map(str::as_bytes),
        most,
        most_said,
        within.map(Within::After).as_ref(),
        Some(stop),
    )
}

fn stopped(how: &str) -> Unanswered {
    Unanswered::NotFinished(std::io::Error::new(std::io::ErrorKind::Interrupted, how))
}

/// [`run`], and **ended once `within` is up** where it is given one: a command still running
/// then is killed and answered [`Unanswered::NotFinished`], its error of kind `TimedOut`. A
/// command that answers in time is read exactly as [`run`] reads it. On unix it leads a group of
/// its own, so what it started is ended with it.
pub fn run_within(
    command: &mut Command,
    input: Option<&str>,
    most: u64,
    most_said: u64,
    within: Option<std::time::Duration>,
) -> Result<Ran, Unanswered> {
    run_within_giving(command, input.map(str::as_bytes), most, most_said, within)
}

/// [`run_within`], with `input` as bytes: a file that is not text, such as a binary sent to
/// another machine (`runnerinstall`, #723).
pub fn run_within_giving(
    command: &mut Command,
    input: Option<&[u8]>,
    most: u64,
    most_said: u64,
    within: Option<std::time::Duration>,
) -> Result<Ran, Unanswered> {
    run_until_giving(
        command,
        input,
        most,
        most_said,
        within.map(Within::After).as_ref(),
        None,
    )
}

/// [`run_within`], **ended once `within` is up** however that is told ([`Within`]).
pub fn run_until(
    command: &mut Command,
    input: Option<&str>,
    most: u64,
    most_said: u64,
    within: Option<&Within>,
) -> Result<Ran, Unanswered> {
    run_until_giving(
        command,
        input.map(str::as_bytes),
        most,
        most_said,
        within,
        None,
    )
}

fn run_until_giving(
    command: &mut Command,
    input: Option<&[u8]>,
    most: u64,
    most_said: u64,
    within: Option<&Within>,
    stop: Option<&Stop>,
) -> Result<Ran, Unanswered> {
    // Looked at while it goes on, for its time or for a Stop.
    let watched = within.is_some() || stop.is_some();
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    if watched {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = crate::forklock::spawn(command).map_err(Unanswered::NotStarted)?;
    // Its input is written beside the reading, so a command that never reads it holds up
    // neither the reading nor the clock; the writing ends as the command does.
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        let input = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let said = child.stderr.take().map(|stderr| {
        let (kept_at, said) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut stderr = stderr;
            let _ = (&mut stderr).take(most_said).read_to_end(&mut kept);
            // What is past the limit is read and let go of, so the command never waits.
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            let _ = kept_at.send(kept);
        });
        said
    });
    let deadline = within.map(|within| std::time::Instant::now() + within.said());
    let mut printed = Vec::new();
    if watched {
        // Read beside the clock: a command still running when its time is up is ended, which
        // closes what it prints, and the reading ends with it.
        let mut reading = child.stdout.take().map(|stdout| {
            std::thread::spawn(move || {
                let mut printed = Vec::new();
                let _ = stdout.take(most + 1).read_to_end(&mut printed);
                printed
            })
        });
        loop {
            // What it printed, once all of it is read: past the limit, it is ended at once.
            if reading
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished)
            {
                printed = reading
                    .take()
                    .and_then(|reading| reading.join().ok())
                    .unwrap_or_default();
                if printed.len() as u64 > most {
                    break;
                }
            }
            if reading.is_none() {
                #[cfg(unix)]
                ended_its_group_if_it_ended(&child);
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => {}
                    // One that cannot be looked at is ended and reaped, not left behind.
                    Err(why) => {
                        ended_with_its_group(&mut child);
                        return Err(Unanswered::NotFinished(why));
                    }
                }
            }
            if stop.is_some_and(Stop::asked) {
                ended_with_its_group(&mut child);
                return Err(stopped(
                    "it was stopped before it finished, and what it was doing may be done",
                ));
            }
            if let (Some(within), Some(deadline)) = (within, deadline)
                && within.is_up(child.id(), deadline)
            {
                ended_with_its_group(&mut child);
                return Err(Unanswered::NotFinished(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "it did not answer within {} seconds, so it was ended",
                        within.said().as_secs().max(1)
                    ),
                )));
            }
            std::thread::sleep(LOOKED_AT_EVERY);
        }
    } else if let Some(stdout) = child.stdout.take() {
        let _ = stdout.take(most + 1).read_to_end(&mut printed);
    }
    if printed.len() as u64 > most {
        if watched {
            ended_with_its_group(&mut child);
        } else {
            let _ = child.kill();
            let _ = child.wait();
        }
        return Err(Unanswered::PrintedTooMuch);
    }
    let status = child.wait().map_err(Unanswered::NotFinished)?;
    // What it said, read to its end; where what it left running holds its errors open, waited
    // on no longer than its time, and then not shown.
    let said = said
        .and_then(|said| match deadline {
            // At least a moment, so the words of a command that ended right at its time are kept.
            Some(deadline) => said
                .recv_timeout(
                    deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .max(SAID_AT_LEAST),
                )
                .ok(),
            None => said.recv().ok(),
        })
        .unwrap_or_default();
    Ok(Ran {
        status,
        printed,
        said,
    })
}

/// What `child`, a run given a time that has ended by itself, left running in the group it led
/// ([`run_within`]) is ended: looked at unreaped, so its id is still its own.
#[cfg(unix)]
fn ended_its_group_if_it_ended(child: &std::process::Child) {
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
    let pid = Pid::from_child(child);
    let looked = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    if matches!(waitid(WaitId::Pid(pid), looked), Ok(Some(_))) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
}

/// `child`, a run given a time, ended and reaped, with the group it leads ([`run_within`]).
fn ended_with_its_group(child: &mut std::process::Child) {
    // The group first, while the unreaped child still holds its id.
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;
