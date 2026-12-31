// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What each start this host was sent came to** (1.135, #10845): kept by the run it was to
//! begin, past the program's end and its close, so a window whose start's answer was lost can ask
//! whether it ran, and in which sandbox. `programs_of` cannot say it: a program closed since is
//! in no list, and one not there yet may still come.
//!
//! **A start this host never saw is closed off as it says so**: once it has answered that nothing
//! started, the same start, late on its way, is refused. It never says so once it has let go of any
//! start, since that may be the one asked of. The host before this one may have run a start this
//! one never saw, so every answer names this host ([`StartsSeen::host`]), and the window takes it
//! only from the host it asked before the start.

use std::collections::{HashMap, VecDeque};

use purlis_session_protocol::session::{RunSandbox, StartCameTo};

use super::OpenedBy;

/// How many starts are kept: far more than a host is sent between two restarts. Past it the
/// oldest go, and from then on a start this host does not know is `not_known`.
const MOST_KEPT: usize = 4096;

/// What one start came to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CameTo {
    /// Being composed: nothing runs yet.
    Starting,
    /// Its program was run in this sandbox, or was being run.
    Ran(RunSandbox),
    /// Refused before anything ran.
    Nothing,
    /// Never seen before a window was told that nothing started: refused if it comes.
    ClosedOff,
    /// Sent twice, with neither known to have started nothing: no one answer is true of it.
    Twice,
}

#[derive(Debug)]
struct Seen {
    project: String,
    opened_by: OpenedBy,
    came_to: CameTo,
}

/// **This host's name for itself**, made up anew as it starts from the system's random source. It
/// is held in this process's memory alone: never written to a file or a log, nor handed to a
/// program the host starts. A window's link is told it, and nothing else is.
struct ThisHost(String);

impl ThisHost {
    /// How many random bytes it is made of.
    const BYTES: usize = 32;

    /// A new one, or an empty one where the system gives no random bytes: no window takes a host
    /// with none for the one it asked before.
    fn anew() -> ThisHost {
        let mut bytes = [0u8; ThisHost::BYTES];
        let name = match getrandom::fill(&mut bytes) {
            Ok(()) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
            Err(why) => {
                tracing::warn!("purlis: this host could not name itself: {why}");
                String::new()
            }
        };
        ThisHost(name)
    }
}

/// Never the name itself, which a log must not hold.
impl std::fmt::Debug for ThisHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ThisHost(..)")
    }
}

/// Every start this host was sent, by its run, since the host started.
#[derive(Debug)]
pub(super) struct StartsSeen {
    host: ThisHost,
    seen: HashMap<String, Seen>,
    /// The runs in `seen`, the oldest first.
    order: VecDeque<String>,
    /// A start was let go of.
    let_go: bool,
}

impl Default for StartsSeen {
    fn default() -> Self {
        StartsSeen {
            host: ThisHost::anew(),
            seen: HashMap::new(),
            order: VecDeque::new(),
            let_go: false,
        }
    }
}

impl StartsSeen {
    /// This host's name for itself, another one each time it starts.
    pub(super) fn host(&self) -> &str {
        &self.host.0
    }

    fn keep(&mut self, run: &str, seen: Seen) {
        if self.seen.insert(run.to_owned(), seen).is_none() {
            self.order.push_back(run.to_owned());
        }
        while self.order.len() > MOST_KEPT {
            if let Some(oldest) = self.order.pop_front() {
                self.seen.remove(&oldest);
                self.let_go = true;
            }
        }
    }

    /// The start of `run` in `project` begins, for `opened_by`; or false where a window was told
    /// that it started nothing, so it must not.
    pub(super) fn begins(&mut self, run: &str, project: &str, opened_by: OpenedBy) -> bool {
        let came_to = match self.seen.get(run).map(|seen| &seen.came_to) {
            Some(CameTo::ClosedOff) => return false,
            None | Some(CameTo::Nothing) => CameTo::Starting,
            Some(CameTo::Starting | CameTo::Ran(_) | CameTo::Twice) => CameTo::Twice,
        };
        self.keep(
            run,
            Seen {
                project: project.to_owned(),
                opened_by,
                came_to,
            },
        );
        true
    }

    /// The program of `run` is about to be run in `sandbox`.
    pub(super) fn runs(&mut self, run: &str, sandbox: &RunSandbox) {
        if let Some(seen) = self.seen.get_mut(run)
            && seen.came_to == CameTo::Starting
        {
            seen.came_to = CameTo::Ran(sandbox.clone());
        }
    }

    /// The program of `run` could not be run at all.
    pub(super) fn did_not_run(&mut self, run: &str) {
        if let Some(seen) = self.seen.get_mut(run)
            && matches!(seen.came_to, CameTo::Starting | CameTo::Ran(_))
        {
            seen.came_to = CameTo::Nothing;
        }
    }

    /// The start of `run` is over: nothing ran, where it never came to run.
    pub(super) fn over(&mut self, run: &str) {
        if let Some(seen) = self.seen.get_mut(run)
            && seen.came_to == CameTo::Starting
        {
            seen.came_to = CameTo::Nothing;
        }
    }

    /// **What the start of `run` in `project` came to**, for the window `asked_for`. `held` is how
    /// a program of that run this host holds is sandboxed, where it holds one for that window: one
    /// it took back from the host before it was never sent here.
    pub(super) fn came_to(
        &mut self,
        run: &str,
        project: &str,
        asked_for: &OpenedBy,
        held: Option<RunSandbox>,
    ) -> StartCameTo {
        // A link that named no window can be answered of no window's start.
        if *asked_for == OpenedBy::Relayed(None) {
            return StartCameTo::NotKnown {};
        }
        match self.seen.get(run) {
            Some(seen) if seen.project != project || seen.opened_by != *asked_for => {
                StartCameTo::NotKnown {}
            }
            Some(seen) => match &seen.came_to {
                CameTo::Starting => StartCameTo::Starting {},
                CameTo::Ran(sandbox) => StartCameTo::Ran {
                    sandbox: sandbox.clone(),
                },
                CameTo::Nothing | CameTo::ClosedOff => self.closes_off(run, project, asked_for),
                CameTo::Twice => StartCameTo::NotKnown {},
            },
            None => {
                if let Some(sandbox) = held {
                    return StartCameTo::Ran { sandbox };
                }
                if self.let_go {
                    return StartCameTo::NotKnown {};
                }
                self.closes_off(run, project, asked_for)
            }
        }
    }

    /// Nothing started, and whatever of the start is still on its way starts nothing now.
    fn closes_off(&mut self, run: &str, project: &str, asked_for: &OpenedBy) -> StartCameTo {
        self.keep(
            run,
            Seen {
                project: project.to_owned(),
                opened_by: asked_for.clone(),
                came_to: CameTo::ClosedOff,
            },
        );
        StartCameTo::Nothing {}
    }
}

/// A start under way, over as it is dropped: however it fails, a start that ran nothing says so.
pub(super) struct StartSeen {
    hosting: super::Hosting,
    run: Option<String>,
}

impl StartSeen {
    /// The start of `run` in `project`, `asked` for over a link or, with none, this host's own as the
    /// project's home; or none where it must not begin.
    pub(super) fn begins(
        hosting: &super::Hosting,
        run: Option<&str>,
        project: &str,
        asked: Option<&purlis_session_protocol::session::Peer>,
    ) -> Option<StartSeen> {
        if let Some(run) = run {
            let mut state = hosting.state();
            let opened_by = asked.map_or(OpenedBy::ThisHost, |peer| super::opened_by(&state, peer));
            if !state.starts_seen.begins(run, project, opened_by) {
                return None;
            }
        }
        Some(StartSeen {
            hosting: hosting.clone(),
            run: run.map(str::to_owned),
        })
    }

    pub(super) fn runs(&self, sandbox: &RunSandbox) {
        if let Some(run) = &self.run {
            self.hosting.state().starts_seen.runs(run, sandbox);
        }
    }

    pub(super) fn did_not_run(&self) {
        if let Some(run) = &self.run {
            self.hosting.state().starts_seen.did_not_run(run);
        }
    }
}

impl Drop for StartSeen {
    fn drop(&mut self) {
        if let Some(run) = &self.run {
            self.hosting.state().starts_seen.over(run);
        }
    }
}

#[cfg(test)]
mod tests;
