// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch's start, told to the chat that asked as it moves** (#9928).
//!
//! A start on a pool can take minutes: the project held on the runner, its code sent, the
//! chat's program started there. Before this the chat that asked heard only the end, so it
//! waited blind. Now a watch reads the step under way for the start's Start
//! (`steps::now_for`), as the window's card does (`startstep`), and tells the chat each stage
//! as purlis's own word on its dispatch (`handback::Answered::Starting`):
//!
//! - **each step it reaches**, no closer than [`AT_LEAST_BETWEEN`] to the last note, so a link's
//!   checks that follow each other in milliseconds make one note, not ten;
//! - **a send of code at most every [`SENDS_SAID_EVERY`]**, with what has gone of how much, its
//!   rate, the time it needs yet, and when this try gives up within the pool's Longest code
//!   send, saying so where at that rate it will not end in time;
//! - **never more than [`MOST_NOTES`]** for one start.
//!
//! A later word takes the place of one the chat has not read (`handback::leave_at`), so a chat
//! with no turn meanwhile is handed the latest stage alone. **Nothing comes after the start's
//! last word** ([`ended`]): a note is left only under the lock that word takes first.
//!
//! **Read from what the steps keep in memory while each runs**: a step a runner makes on its own
//! machine is not among them, and nothing here parses what a harness or a runner says.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use purlis_session_protocol::steps::{self, Name, Now, StartId};

/// How often a watch reads the step under way.
pub(crate) const LOOKS_EVERY: Duration = Duration::from_secs(1);

/// The least time between two notes of one start: a new step waits this long after the last.
pub(crate) const AT_LEAST_BETWEEN: Duration = Duration::from_secs(5);

/// How often a send of code is told while it goes on.
pub(crate) const SENDS_SAID_EVERY: Duration = Duration::from_secs(30);

/// The most notes one start sends: a start that runs past them is told by its last word alone.
pub(crate) const MOST_NOTES: u32 = 60;

/// **What to tell of one start, and when** (#9928): fed each reading of its step, it answers the
/// note to leave now, if one is due.
pub(crate) struct Notes {
    pool: Option<String>,
    said_step: Option<&'static str>,
    said_at: Option<Instant>,
    count: u32,
    least: Duration,
    sends: Duration,
}

impl Notes {
    /// For a start on `pool`, where it names one.
    pub(crate) fn new(pool: Option<String>) -> Notes {
        Notes::with_gaps(pool, AT_LEAST_BETWEEN, SENDS_SAID_EVERY)
    }

    fn with_gaps(pool: Option<String>, least: Duration, sends: Duration) -> Notes {
        Notes {
            pool,
            said_step: None,
            said_at: None,
            count: 0,
            least,
            sends,
        }
    }

    /// The note due `at` this reading of the step under way, if one is.
    pub(crate) fn heard(&mut self, at: Instant, now: Option<Now>) -> Option<String> {
        let now = now?;
        if self.count >= MOST_NOTES {
            return None;
        }
        let since = self.said_at.map(|said| at.saturating_duration_since(said));
        let due = match since {
            None => true,
            Some(since) if self.said_step != Some(now.name) => since >= self.least,
            Some(since) => measured(&now).is_some() && since >= self.sends,
        };
        if !due {
            return None;
        }
        self.said_step = Some(now.name);
        self.said_at = Some(at);
        self.count += 1;
        Some(said(self.pool.as_deref(), &now))
    }

    /// The stage told last, in words: what a start that stops says it stopped at.
    fn said_last(&self, now: Option<&Now>) -> Option<String> {
        now.map(|now| said(self.pool.as_deref(), now))
    }
}

/// `now` in words: its stage, and for a send what has gone, its rate and its time.
fn said(pool: Option<&str>, now: &Now) -> String {
    let stage = stage_said(now.name, pool);
    let Some((moved, of)) = measured(now) else {
        return stage;
    };
    let mut said = format!("{stage}: {} of {} MiB", moved / MIB, of.div_ceil(MIB));
    let needs = now.needs_yet();
    if let (Some(rate), Some(needs)) = (now.per_second(), needs) {
        said.push_str(&format!(
            ", at {}, about {} to go",
            rate_said(rate),
            took_said(needs)
        ));
    }
    if let Some(left) = now.left {
        let late = needs.is_some_and(|needs| needs > left);
        said.push_str(&if late {
            format!(
                "; at this rate it will not end before it gives up in {} (the pool's {})",
                took_said(left),
                LONGEST_SEND
            )
        } else {
            format!(
                "; it gives up in {} if not done (the pool's {})",
                took_said(left),
                LONGEST_SEND
            )
        });
    }
    said
}

/// A MiB, in bytes.
const MIB: u64 = 1 << 20;

/// **What a send has moved of how much**, where it is large enough to say (#9928): two MiB or
/// more, as the card shows it, so a send over in a moment is its stage alone.
fn measured(now: &Now) -> Option<(u64, u64)> {
    now.moved.filter(|(_, of)| *of >= 2 * MIB)
}

/// The pool limit a send of code is held to, by its name in the window.
const LONGEST_SEND: &str = "Longest code send";

/// `rate` bytes a second, in words: MiB/s to a tenth from one MiB/s up, else KiB/s.
fn rate_said(rate: u64) -> String {
    const KIB: u64 = 1 << 10;
    const MIB: u64 = 1 << 20;
    if rate < MIB {
        return format!("{} KiB/s", rate / KIB);
    }
    let tenths = rate * 10 / MIB;
    format!("{}.{} MiB/s", tenths / 10, tenths % 10)
}

/// **A length of time in words**: seconds under a minute, minutes and seconds under an hour,
/// hours and minutes past it.
pub(crate) fn took_said(took: Duration) -> String {
    let secs = took.as_secs();
    match (secs / 3600, secs % 3600 / 60, secs % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// **Step `step` of a start in words, for the chat that asked** (#9928): the window's words for
/// it (`poolsetup/stepWords.ts`), begun lower-case as they are quoted after purlis's heading. A
/// step this build has no words for, from a newer runner, is said as it is.
pub(crate) fn stage_said(step: &str, pool: Option<&str>) -> String {
    let Some(name) = Name::ALL.into_iter().find(|name| name.as_str() == step) else {
        return step.to_owned();
    };
    let on = |what: &str| match pool {
        Some(pool) => format!("{what} pool {pool}"),
        None => format!("{what} the pool's runner"),
    };
    match name {
        Name::SshForwardOpen => on("opening the way to"),
        Name::EnginePinCheck => match pool {
            Some(pool) => format!("checking pool {pool} is the machine the person trusted"),
            None => "checking the pool is the machine the person trusted".to_owned(),
        },
        Name::ContainerCheck => on("checking the runner on"),
        Name::RunnerStart => on("starting the runner on"),
        Name::LinkDial => on("reaching"),
        Name::LinkCheck => on("checking the link to"),
        Name::LinkPrepare => on("getting the link ready to"),
        Name::LinkExecSpawn => on("starting the link on"),
        Name::LinkHandshake => match pool {
            Some(pool) => format!("greeting the runner on pool {pool}"),
            None => "greeting the pool's runner".to_owned(),
        },
        Name::FirstLink => on("linking to"),
        Name::ProfileReady => on("getting the profile ready for"),
        Name::HoldProject => on("holding the project on"),
        Name::CodeSend => on("sending the code to"),
        Name::StartProgramCall => on("starting the chat's program on"),
        Name::HarnessSpawn => on("starting the chat on"),
        Name::BrowserEnginePrepare => "getting the browser ready".to_owned(),
        Name::BrowserEngineDownload => "downloading the browser".to_owned(),
        Name::BrowserEngineStart => "starting the browser".to_owned(),
        Name::BrowserFirstPage => "opening the browser's first page".to_owned(),
        Name::ViewFirstFrame => "drawing the chat's first screen".to_owned(),
        Name::ProfileSignInStart => "starting the profile's sign-in".to_owned(),
        Name::ProfileSignInAddress => "getting the sign-in page".to_owned(),
        Name::ProfileSignInDone => "waiting for the sign-in to finish".to_owned(),
        Name::ImagePull => on("downloading the runner image to"),
        Name::LinkWait => match pool {
            Some(pool) => format!("waiting for pool {pool} to link again, to send the rest"),
            None => "waiting for the pool's runner to link again, to send the rest".to_owned(),
        },
        Name::CodeResend => on("sending the code again from the start to"),
        Name::WorktreeCut => "making its branch folder".to_owned(),
        Name::WorktreeTakeBack => "taking its branch folder back".to_owned(),
        Name::RunnerBusy => match pool {
            Some(pool) => format!("waiting its turn: pool {pool} is busy"),
            None => "waiting its turn: the pool's runner is busy".to_owned(),
        },
        Name::MakingRoom => on("making room on"),
        Name::CodeWait => on("waiting for another chat to send the code to"),
    }
}

/// **What the chat that asked is told of a start that stopped** (#9928): the stage it stopped
/// at, where one was seen, why, and, where a pool's limit stopped it, the one change that lets
/// it start, read from the limits the start was refused on (`poollimits::Refused`), never from
/// its words. With no stage and no limit, `why` as it is.
pub(crate) fn stopped_said(
    stage: Option<&str>,
    why: &str,
    refused: Option<&purlis_core::poollimits::Refused>,
) -> String {
    let fix = refused.and_then(|refused| {
        let changes: Vec<String> = refused
            .hits
            .iter()
            .filter_map(|hit| {
                let limit = hit.limit.limit();
                let to = limit.unit.said(hit.suggested?);
                Some(format!("raises {} to {to}", limit.plain))
            })
            .collect();
        (!changes.is_empty()).then(|| {
            format!(
                "the person {} on pool {}'s page in the window (Pools), then dispatch it again",
                changes.join(" and "),
                refused.pool
            )
        })
    });
    if stage.is_none() && fix.is_none() {
        return why.to_owned();
    }
    let why = why.trim_end_matches('.');
    match (stage, fix) {
        (None, None) => why.to_owned(),
        (Some(stage), None) => format!("it stopped while {stage}. Why: {why}."),
        (None, Some(fix)) => format!("{why}. To change: {fix}."),
        (Some(stage), Some(fix)) => {
            format!("it stopped while {stage}. Why: {why}. To change: {fix}.")
        }
    }
}

/// One start being told: its Start, its asking chat and task, the stage told last, and whether
/// its last word is told.
struct Told {
    start: StartId,
    key: (u32, String),
    stage: Option<String>,
    ended: bool,
}

impl Told {
    /// Whether this is the start a last word is told for: its own Start, where the word is told
    /// inside one, so two of one chat's tasks of one name are never taken for each other; else
    /// its chat and task.
    fn is(&self, start: Option<&StartId>, chat: u32, task: &str) -> bool {
        start.map_or(self.key.0 == chat && self.key.1 == task, |start| {
            self.start == *start
        })
    }
}

/// The starts being told now, each under one lock with its last word, so no stage is left after
/// it.
fn starts() -> std::sync::MutexGuard<'static, Vec<Told>> {
    static STARTS: Mutex<Vec<Told>> = Mutex::new(Vec::new());
    STARTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **The start of chat `chat`'s task `task` has its last word** (#9928): its watch tells no
/// more, from the moment this returns. Called as that word is told, whatever it is.
pub(crate) fn ended(start: Option<&StartId>, chat: u32, task: &str) {
    for one in starts().iter_mut() {
        if one.is(start, chat, task) {
            one.ended = true;
        }
    }
}

/// **The stage the start of chat `chat`'s task `task` was told at last**, while it is watched:
/// what its stop says it stopped at.
pub(crate) fn stage_of(start: Option<&StartId>, chat: u32, task: &str) -> Option<String> {
    starts()
        .iter()
        .rev()
        .find(|one| one.is(start, chat, task))
        .and_then(|one| one.stage.clone())
}

/// **A start being watched** until this is dropped: a thread reads its step each
/// [`LOOKS_EVERY`] and tells what [`Notes`] says is due.
pub(crate) struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    start: StartId,
}

impl Watch {
    /// Watches the Start `start` of chat `key.0`'s task `key.1`, on `pool` where it names one,
    /// telling each note through `tell`.
    pub(crate) fn begin(
        start: StartId,
        key: (u32, String),
        pool: Option<String>,
        tell: impl Fn(&str) + Send + 'static,
    ) -> Watch {
        Watch::watching(start, key, Notes::new(pool), LOOKS_EVERY, tell)
    }

    /// [`Self::begin`], looking every `every`, and that the least gap between notes too.
    #[cfg(test)]
    pub(crate) fn begin_every(
        start: StartId,
        key: (u32, String),
        pool: Option<String>,
        every: Duration,
        tell: impl Fn(&str) + Send + 'static,
    ) -> Watch {
        Watch::watching(
            start,
            key,
            Notes::with_gaps(pool, every, every),
            every,
            tell,
        )
    }

    fn watching(
        start: StartId,
        key: (u32, String),
        mut notes: Notes,
        every: Duration,
        tell: impl Fn(&str) + Send + 'static,
    ) -> Watch {
        starts().push(Told {
            start: start.clone(),
            key,
            stage: None,
            ended: false,
        });
        let stop = Arc::new(AtomicBool::new(false));
        let stops = Arc::clone(&stop);
        let mine = start.clone();
        let thread = std::thread::Builder::new()
            .name("purlis-start-notes".to_owned())
            .spawn(move || {
                while !stops.load(Ordering::Acquire) {
                    let now = steps::now_for(&mine);
                    let note = notes.heard(Instant::now(), now);
                    let stage = notes.said_last(now.as_ref());
                    {
                        let mut starts = starts();
                        let Some(one) = starts.iter_mut().rev().find(|one| one.start == mine)
                        else {
                            return;
                        };
                        if one.ended {
                            return;
                        }
                        if stage.is_some() {
                            one.stage = stage;
                        }
                        // Under the lock the last word takes first: never after it.
                        if let Some(note) = note {
                            tell(&note);
                        }
                    }
                    std::thread::park_timeout(every);
                }
            })
            .ok();
        Watch {
            stop,
            thread,
            start,
        }
    }
}

impl Watch {
    /// **Ends the watch**, answering whether its start had its last word ([`ended`]) while it
    /// was watched.
    pub(crate) fn finished(self) -> bool {
        starts()
            .iter()
            .rev()
            .find(|one| one.start == self.start)
            .is_some_and(|one| one.ended)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
        let mut starts = starts();
        if let Some(at) = starts.iter().rposition(|one| one.start == self.start) {
            starts.remove(at);
        }
    }
}

#[cfg(test)]
mod tests;
