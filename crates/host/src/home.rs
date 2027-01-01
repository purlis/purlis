// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Which projects this host is the home of (#10618, ADR 0134): the binary's, built on the core,
//! as [`crate::Decide`] is, so this crate links none of it.
//!
//! **The binary decides whether a project may open, and the host holds what it says is open.** A
//! project this host is the home of is held with no window, and past any grace period.

use std::path::{Path, PathBuf};

use purlis_session_protocol::session::{AtHome, ProgramKind, RunSandbox};

/// What became of taking a project off the list ([`Homes::leave`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// The project's root: as it was kept, where it was on the list, else as its folder says now.
    pub root: PathBuf,
    /// Whether it was on the list, and is off it now; or why the list stays as it was.
    pub was: Result<bool, String>,
}

/// **A chat this host starts as its project's home**, by its names alone: what is kept of it, so a
/// window that comes later can take it back ([`Homes::starts`]).
#[derive(Clone, PartialEq, Eq)]
pub struct ChatAtHome {
    /// The id it runs under.
    pub id: String,
    pub number: u32,
    /// The run its start began.
    pub run: Option<String>,
    pub kind: ProgramKind,
    pub harness: Option<String>,
    pub profile: Option<String>,
    pub workspace: Option<String>,
    pub persona: Option<String>,
    pub cwd: Option<PathBuf>,
    /// The conversation it goes on with, where its start named one.
    pub conversation: Option<String>,
    /// How its program is sandboxed, as it was composed.
    pub sandbox: RunSandbox,
    /// Whether whoever started it chose no sandbox.
    pub without_sandbox: bool,
}

/// Which chat it is: where it runs and as whom is nobody's to read in a log.
impl std::fmt::Debug for ChatAtHome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatAtHome")
            .field("id", &self.id)
            .field("number", &self.number)
            .field("sandbox", &self.sandbox)
            .finish_non_exhaustive()
    }
}

/// **A chat its home brings back** as it starts again: by its names, under the id and the number it
/// had.
#[derive(Clone, PartialEq, Eq)]
pub struct ComesBack {
    pub id: String,
    pub number: u32,
    pub workspace: Option<String>,
    pub persona: Option<String>,
    pub profile: String,
    /// The conversation it goes on with, where one is known.
    pub conversation: Option<String>,
    /// Whether it ran in the sandbox: it starts in it again, or not at all.
    pub sandboxed: bool,
}

/// Which chat it is: where it runs and as whom is nobody's to read in a log.
impl std::fmt::Debug for ComesBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComesBack")
            .field("id", &self.id)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// What keeps the projects a host is the home of, and says whether each may open.
pub trait Homes: Send + Sync + 'static {
    /// Whether this host is the one home on this machine, which it is from the first time this
    /// says so until it ends. False while a host of another version is, whose chats' hooks are
    /// heard at the very sockets this one would take; or why it can be none.
    fn is_the_home(&self) -> Result<bool, String>;
    /// Whether this machine is a desktop's runner now, whose projects are that desktop's: a host
    /// paired while it runs is the home of none from then on.
    fn is_a_runners(&self) -> Result<bool, String>;
    /// Whether `one`, which may open, is still the project it was judged as, at the folder it was
    /// approved at: asked as its hook channel is about to open. Reads its folder, so it blocks.
    fn still_there(&self, one: &AtHome) -> Result<(), String>;
    /// Each project this host is the home of, in the order they were kept, and whether it may
    /// open as it is on this disk now ([`purlis_session_protocol::session::HomeStands::Closed`]
    /// where it may not), or why they cannot be told.
    fn kept(&self) -> Result<Vec<AtHome>, String>;
    /// The project at `path`, kept from now on where it may open. One that must be approved
    /// first is neither kept nor opened, and says what is asked; `approving` is that ask's
    /// digest, sent back as the person's yes.
    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String>;
    /// The highest number ever dealt in the project at `path`, by a window or a home, or why it
    /// cannot be told, and then no chat starts in it. Reads the project's folder, so it blocks.
    fn dealt(&self, path: &Path) -> Result<u32, String>;
    /// Keeps `number` as dealt in the project at `path`, before the program it is for starts, or
    /// says why it could not, and then that one does not start. `chat` is the id that program runs
    /// under, where it has one yet: a number a closed chat had is that chat's alone. Writes a file,
    /// so it blocks.
    fn deals(&self, path: &Path, number: u32, chat: Option<&str>) -> Result<(), String>;
    /// Keeps `chat` as one about to start in the project at `path`, or says why it could not, and
    /// then it does not start. Writes a file, so it blocks, as the two below do.
    fn starts(&self, path: &Path, chat: &ChatAtHome) -> Result<(), String>;
    /// The program of run `run` of the chat `id`, kept as about to start, was started, as
    /// `process` where it is one of this machine's.
    fn began(
        &self,
        path: &Path,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) -> Result<(), String>;
    /// Run `run` of the chat `id` is the home's no more: its start failed, or it was closed. One
    /// kept in another run stays.
    fn is_over(&self, path: &Path, id: &str, run: Option<&str>) -> Result<(), String>;
    /// The start of run `run` of the chat `id`, kept as about to start, failed: one that ran before
    /// is kept as it was, and any other is the home's no more.
    fn did_not_start(&self, path: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
        self.is_over(path, id, run)
    }
    /// Chat `id` `started`, as its run `run`: until it [`Self::stopped`] it may be among those that
    /// [`Self::come_back`], and no other may. Or this home's start of it again failed: one that fails too
    /// often in a row is not among them. May write a file, so it blocks.
    fn start_went(
        &self,
        path: &Path,
        id: &str,
        run: Option<&str>,
        started: bool,
    ) -> Result<(), String> {
        let _ = (path, id, run, started);
        Ok(())
    }
    /// `left` is what the last host noted of a program it left running, which this one ends. A chat
    /// this home keeps in that run with no process ran as the one noted. One it does not keep is
    /// passed over. Writes a file, so it blocks.
    fn was_left(&self, left: &crate::Started) -> Result<(), String> {
        let _ = left;
        Ok(())
    }
    /// The chat `id` is being stopped or closed: by a person, a hibernation or the kill switch, and not
    /// by its host's own end. It is not among those that [`Self::come_back`] until it is started again,
    /// whoever started it. May write a file, so it blocks.
    fn stopped(&self, path: &Path, id: &str) -> Result<(), String> {
        let _ = (path, id);
        Ok(())
    }
    /// Every agent was stopped, or this host is the home of the project at `path` no more: none of its
    /// chats [`Self::come_back`] until it is started again at home, `but` these, which were. May write a
    /// file, so it blocks.
    fn none_runs(
        &self,
        path: &Path,
        but: &std::collections::HashSet<String>,
    ) -> Result<(), String> {
        let _ = (path, but);
        Ok(())
    }
    /// The chats of the project at `path` to start again as this host starts, in their order, or why
    /// they cannot be told, and then none is. `runs` are the programs that run here now. What is over
    /// goes from what is kept. Reads and writes the project's files, so it blocks.
    fn come_back(
        &self,
        path: &Path,
        runs: &std::collections::HashSet<String>,
    ) -> Result<Vec<ComesBack>, String> {
        let _ = (path, runs);
        Ok(Vec::new())
    }
    /// This host is the home of the project at `path`, or that `path` is in, no more.
    fn leave(&self, path: &Path) -> Left;
}
