// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clearing a folder's build outputs** (D4.1, #8206, design §3.1, §5.1; `docs/disk.md`):
//! [`clear`] is the one function that ever clears one. It takes named build outputs out of one
//! branch folder and keeps the folder, its files, its branch and its claim.
//!
//! **What it never touches**, each checked by `clear` itself, whoever asks:
//!
//! - **anything that is not a build output now**: git's list of ignored folders is read again
//!   ([`crate::measure::build_outputs`]), so a tracked, changed or untracked file is never in
//!   one, whatever the caller listed;
//! - **a folder a chat is using** ([`unused`]): a chat in a turn there, one whose last turn
//!   ended less than [`Limits::unused_after`] ago, a build, or a chat purlis cannot tell of;
//! - **anything outside the folder**, or reached through a link, or on another device, or that
//!   another folder links into, or the harness's own `.claude/.cc-writes`.
//!
//! **How a path goes** (R-240): its mark says `clearing`; each output's identity is written in a
//! `clearing_entry` line, then it is renamed by directory handle into the trash; `cleared`
//! follows the last rename; one Removed line says it; and the deleting child deletes what the
//! lines name, by identity. **The mark only rolls forward** (R-150): [`settle`] is what recovery
//! does for a run that stopped, from the mark alone, and it renames nothing.
//!
//! **Every doubt keeps the output** (fail closed): what cannot be read is in use.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use purlis_same_user::{EntryKind, HeldDirectory, Stat};

use jiff::Timestamp;

use crate::dispatchplace::OpenChats;
use crate::eventlog::Event;
use crate::eventlog::finishes::{self, TurnNow};
use crate::finished::held::{self, Holder};
use crate::measure::{Kind, sizes::Sizes};
use crate::piececlaim;
use crate::reposmodel::Pressure;
use crate::worktree::{self, Located, confine, git};

use super::removed::Clocks;
use super::{
    BranchFate, ClearedBecause, ClearingLine, FailWhy, Folder, LastCommit, Limits, Mark, PlaceRoot,
    Records, RemovedLine, RemovedWhy, Step, StepKind, TrashPath, Trigger, said, trash,
};

pub mod disk;
pub mod run;

/// **An open chat, as a clearing asks who works in a folder** (R-237): which chat stands where,
/// which [`OpenChats::stand_at`] does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenChat {
    /// Its stable id; `None` where it has none, so nothing says when its last turn ended.
    pub id: Option<String>,
    /// Its working directory.
    pub at: PathBuf,
    /// Whether it holds a build slot, or waits for one.
    pub builds: bool,
    /// **Since when it is idle at the least**, where it has been open for longer than the event log
    /// is kept: what says so where the log holds no finish of it any more.
    pub idle_since: Option<Timestamp>,
}

/// Who is open now: the host's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenNow {
    pub open: OpenChats,
    pub chats: Vec<OpenChat>,
}

/// **The yes to purlis clearing by itself.** On a person's computer it is the one B1.2 (#8194)
/// will write in `sweep-consent.json` ([`Consent::read`]). Nothing writes one yet, so there
/// [`may_clear`] is given none. A runner needs none ([`Consent::of_a_runner`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Consent {}

impl Consent {
    /// **The yes kept in the app state `state`, given on this machine** (R-189): a mark of version
    /// 1 that says when it was answered and names `device`, this machine's id. Anything else is
    /// no yes: none there, one that cannot be read, a newer version's, or another device's.
    pub fn read(state: &Path, device: Option<&str>) -> Option<Self> {
        #[derive(serde::Deserialize)]
        struct Mark {
            v: u64,
            answered: String,
            device: String,
        }
        let mark: Option<Mark> = super::small::read(state, super::small::Small::SweepConsent);
        mark.filter(|mark| {
            mark.v == 1
                && mark.answered.parse::<Timestamp>().is_ok()
                && Some(mark.device.as_str()) == device
        })
        .map(|_| Self {})
    }

    /// **A runner needs no yes** (D-DISK-5): clearing build outputs loses no work, and a runner has
    /// no list to say yes on.
    pub fn of_a_runner() -> Self {
        Self {}
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Consent {
    /// The yes, for a test that gives none on the disk.
    pub fn of_a_test() -> Self {
        Self {}
    }
}

/// **What a clearing is asked with.**
pub struct Clearing<'a> {
    /// The one folder whose outputs these are.
    pub folder: &'a Folder,
    pub because: ClearedBecause,
    /// Whether its commits reached its base: under pressure, what decides [`takes`].
    pub reached_base: bool,
    /// The folder's branch, `""` where it is on none.
    pub branch: &'a str,
    pub base: &'a str,
    /// The owning task's or chat's title, where one exists.
    pub title: Option<&'a str>,
    pub last_commit: &'a LastCommit,
    pub trigger: Trigger,
    /// **What other folders' links resolve to** (R-543, C60): an output holding one, or inside
    /// one, stays.
    pub keep: &'a [PathBuf],
    /// Who is open, asked after everything slow has been read.
    pub who: &'a dyn Fn() -> OpenNow,
    /// The event log's events, read only where a chat is there.
    pub events: &'a dyn Fn() -> io::Result<Vec<Event>>,
    pub clocks: Clocks,
    /// What is mounted in an output (design §3.5, R-140), read for this clearing: a bind mount
    /// is on the folder's own device, so only the mount table tells of it.
    pub mounts: &'a dyn super::mounts::Mounts,
    pub records: &'a dyn Records,
    pub limits: &'a Limits,
    pub trash: &'a TrashPath<'a>,
    /// The last measured sizes, what the Removed line's bytes are read from (C56).
    pub sizes: Option<&'a Sizes>,
    pub isolation: &'a git::Isolated,
    /// Told of a clearing that took something, with its bytes as last measured: the folder is
    /// measured again ([`crate::measure::worker::Worker::cleared`]).
    pub heard: &'a dyn Fn(&Folder, u64),
}

/// **What `clear` cleared of build outputs, and what it refused** (R-052).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleared {
    /// The outputs that went.
    pub entries: Vec<PathBuf>,
    /// Their sizes as last measured, one not measured counted as nothing.
    pub bytes: u64,
    /// Each path that stays, and why.
    pub refused: Vec<(PathBuf, NotCleared)>,
}

/// **Why a build output stays.**
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotCleared {
    #[error("it is not inside the folder")]
    Outside,
    #[error("it is reached through a link")]
    Link,
    #[error("it is the harness's own folder")]
    Harness,
    #[error("it is not a build output now")]
    NotAnOutput,
    #[error("low disk space clears only target/ in a folder whose commits are not on its base")]
    NotThisKind,
    #[error("another folder links into it")]
    LinkedInto,
    #[error("another disk is mounted there")]
    OnAnotherDevice,
    /// It reaches neither trash place (R-637, J-8).
    #[error("{}", said::OUTPUTS_ON_ANOTHER_DISK)]
    OtherDisk,
    #[error("it is in use: {0}")]
    InUse(InUse),
    #[error("its folder is being removed")]
    BeingRemoved,
    /// Something it is judged by could not be read, or its record may not be written.
    #[error("{0}")]
    Unread(String),
    #[error("{}", .0.short())]
    Failed(FailWhy),
}

/// **Why build outputs are in use** ([`unused`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InUse {
    #[error("{0}")]
    NotKnown(String),
    #[error("a chat is working in the folder")]
    InTurn,
    #[error("a chat there has not finished a turn yet")]
    NoTurnYet,
    #[error("a chat there finished less than an hour ago")]
    EndedLately,
    #[error("a build is running there")]
    Building,
    #[error("it changed less than an hour ago")]
    Changed,
    #[error("this computer's clock moved")]
    ClockMoved,
}

/// **A folder no chat has worked in for [`Limits::unused_after`]** (R-237).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unused {
    pub folder: Folder,
    /// The latest finish of the open chats there; `None` where none is.
    pub since: Option<Timestamp>,
}

/// **Whether purlis may clear by itself** (R-006, D17.5): the only door to [`clear`] from the
/// sweeper. Before the first yes, only at [`Pressure::Floor`]. The person's own clearing is the
/// person's act.
pub fn may_clear(consent: Option<&Consent>, pressure: &Pressure, because: ClearedBecause) -> bool {
    match (because, consent) {
        (ClearedBecause::You, _) => true,
        (_, None) => *pressure == Pressure::Floor,
        (ClearedBecause::Pressure, Some(_)) => pressure.is_on(),
        (ClearedBecause::ReachedBase | ClearedBecause::ChatEnded, Some(_)) => true,
    }
}

/// **Which kinds a clearing may take** (R-009, D3.3): under pressure, a folder whose commits have
/// not reached its base loses `target/` only; every other clearing takes every kind but the
/// harness's.
pub fn takes(because: ClearedBecause, reached_base: bool, kind: Kind) -> bool {
    match because {
        ClearedBecause::Pressure if !reached_base => kind == Kind::Target,
        ClearedBecause::Pressure
        | ClearedBecause::ReachedBase
        | ClearedBecause::ChatEnded
        | ClearedBecause::You => kind.clears(),
    }
}

/// **Whether no chat has worked in `folder` for `limits.unused_after`** (R-010, R-237): no open
/// chat stands in it or holds it by its claim, or each that does ended its last turn that long
/// ago or more, as the event log's finishes say ([`finishes::turn_now`]). What is not known is
/// in use, and so is every folder while the clocks disagree (design §3.6).
pub fn unused(
    plane: &Path,
    folder: &Folder,
    who: &OpenNow,
    events: &dyn Fn() -> io::Result<Vec<Event>>,
    clocks: Clocks,
    limits: &Limits,
    now: Timestamp,
) -> Result<Unused, InUse> {
    if clocks != Clocks::Agree {
        return Err(InUse::ClockMoved);
    }
    let not_known = |why: &str| InUse::NotKnown(why.to_owned());
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    let mut there: Vec<&str> = Vec::new();
    // The claim first: it answers for who is open not being known at all.
    let by_claim = match held::held(plane, &at, None, &who.open, None) {
        Some(Holder::NotKnown { why, .. }) => return Err(InUse::NotKnown(why)),
        Some(Holder::Chat { .. }) => Some(
            piececlaim::holder_id(plane, &at)
                .ok_or_else(|| not_known("its claim could not be read again"))?,
        ),
        None => None,
    };
    there.extend(by_claim.as_deref());
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let root = real(
        &worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
            .map_err(|why| InUse::NotKnown(why.to_string()))?,
    );
    let inside: Vec<(PathBuf, &OpenChat)> = who
        .chats
        .iter()
        .map(|chat| (real(&chat.at), chat))
        .filter(|(at, _)| at.starts_with(&root))
        .collect();
    // Each place the host counts a chat at is one of the chats named: another is nobody known.
    for cwd in who.open.stand_at.iter().map(|cwd| real(cwd)) {
        if cwd.starts_with(&root) && !inside.iter().any(|(at, _)| *at == cwd) {
            return Err(not_known("purlis cannot tell which chat stands in it"));
        }
    }
    for (_, chat) in &inside {
        match &chat.id {
            Some(id) => there.push(id),
            None => return Err(not_known("a chat with no id stands in it")),
        }
    }
    let is_there = |chat: &OpenChat| chat.id.as_deref().is_some_and(|id| there.contains(&id));
    if who.chats.iter().any(|chat| chat.builds && is_there(chat)) {
        return Err(InUse::Building);
    }
    let mut since = None;
    if !there.is_empty() {
        let events = events()
            .map_err(|why| InUse::NotKnown(format!("the event log could not be read: {why}")))?;
        for chat in there {
            let ended = match finishes::turn_now(&events, chat) {
                TurnNow::Running => return Err(InUse::InTurn),
                TurnNow::NoFinish => who
                    .chats
                    .iter()
                    .find(|open| open.id.as_deref() == Some(chat))
                    .and_then(|open| open.idle_since)
                    .ok_or(InUse::NoTurnYet)?,
                TurnNow::Ended(at) => at
                    .and_then(|ms| i64::try_from(ms).ok())
                    .and_then(|ms| Timestamp::from_millisecond(ms).ok())
                    .ok_or_else(|| not_known("a chat's last finish says no time"))?,
            };
            if i128::from(ended.as_millisecond()) > before(now, limits.unused_after) / 1_000_000 {
                return Err(InUse::EndedLately);
            }
            since = since.max(Some(ended));
        }
    }
    Ok(Unused {
        folder: folder.clone(),
        since,
    })
}

/// **Whether a commit was made on `branch` of `folder` here**, as its reflog says. A branch just
/// cut is in its base whole too, but its work is all uncommitted: it did not reach the base. One
/// git keeps no reflog of, or that could not be read, says none.
pub(super) fn committed_on(
    plane: &Path,
    folder: &Folder,
    branch: &str,
    isolation: &git::Isolated,
) -> bool {
    let Ok(clone) = worktree::clone_folder(plane, &folder.ws, &folder.repo) else {
        return false;
    };
    let named = format!("refs/heads/{branch}");
    crate::gitbroker::in_a_checked_folder_for(
        plane,
        (&folder.ws, &folder.repo, &folder.piece),
        isolation,
        crate::gitbroker::Reaches::Local,
        || {
            git::run(
                &clone,
                &["log", "--walk-reflogs", "--format=%gs", &named, "--"],
                git::READ,
            )
            .is_ok_and(|said| said.out.lines().any(|line| line.starts_with("commit")))
        },
    )
    .unwrap_or(false)
}

/// `after` before `now`, in nanoseconds since the epoch: what changed later than this is used.
fn before(now: Timestamp, after: Duration) -> i128 {
    now.as_nanosecond()
        .saturating_sub(i128::try_from(after.as_nanos()).unwrap_or(i128::MAX))
}

/// **Clears the build outputs `paths` of one folder** (see the module). What went and what stays
/// are both in the answer; the deletion itself is the deleting child's, or this process's where
/// `asked.trash` has no queue.
pub fn clear(plane: &Path, asked: &Clearing<'_>, paths: &[PathBuf], now: Timestamp) -> Cleared {
    let mut cleared = Cleared::default();
    let mut ready = Vec::new();
    match judged(plane, asked, paths, now, &mut cleared.refused) {
        Ok(outputs) => ready = outputs,
        Err(why) => cleared.refuse_all(paths, &why),
    }
    if ready.is_empty() {
        return cleared;
    }
    let all: Vec<PathBuf> = ready.iter().map(|output| output.path.clone()).collect();
    let records = asked.records;
    let mark = match super::mark_id_at(now) {
        Ok(id) => Mark {
            id,
            folder: asked.folder.clone(),
        },
        Err(why) => {
            cleared.refuse_all(&all, &NotCleared::Failed(FailWhy::of_io(&why)));
            return cleared;
        }
    };
    let held = match records.lock_mark(&mark) {
        Ok(Some(held)) => held,
        Ok(None) => {
            cleared.refuse_all(&all, &NotCleared::Failed(FailWhy::InUse));
            return cleared;
        }
        Err(why) => {
            cleared.refuse_all(&all, &NotCleared::Failed(FailWhy::of_io(&why)));
            return cleared;
        }
    };
    let line = ClearingLine {
        because: asked.because,
        branch: asked.branch.to_owned(),
        base: asked.base.to_owned(),
        title: asked.title.map(str::to_owned),
        last_commit: asked.last_commit.clone(),
        trigger: asked.trigger.spelled().to_owned(),
        trigger_request: asked.trigger.request(),
    };
    let begun = records.step(
        &mark,
        Step::Clearing {
            ts: now.to_string(),
            ws: asked.folder.ws.clone(),
            repo: asked.folder.repo.clone(),
            piece: asked.folder.piece.clone(),
            line: Some(Box::new(line.clone())),
        },
    );
    if let Err(why) = begun {
        cleared.refuse_all(&all, &NotCleared::Failed(FailWhy::of_io(&why)));
        return cleared;
    }
    let sizes = moved(plane, asked, &mark, &ready, &mut cleared);
    // Cargo's own locks were held over the renames, and go now.
    drop(ready);
    cleared.bytes = sizes.iter().flatten().sum();
    // Before its last lines, which recovery writes where they cannot be: the folder is smaller now.
    if !cleared.entries.is_empty() {
        (asked.heard)(asked.folder, cleared.bytes);
    }
    if let Err(why) = records.step(
        &mark,
        Step::Cleared {
            ts: now.to_string(),
            bytes: cleared.bytes,
        },
    ) {
        tracing::warn!("purlis: a clearing's end waits for the next recovery: {why}");
        return cleared;
    }
    if !cleared.entries.is_empty() {
        tracing::info!(
            folder = %asked.folder.piece,
            mark = %mark.id,
            because = ?asked.because,
            bytes = cleared.bytes,
            "purlis: build outputs cleared"
        );
        let said =
            removed_line(&mark, &line, now, whole(&sizes)).and_then(|line| records.removed(&line));
        if let Err(why) = said {
            // Not handed on: recovery writes its line first, from the mark.
            tracing::warn!("purlis: a clearing's Removed line waits for recovery: {why}");
            return cleared;
        }
    }
    drop(held);
    hand_on(records, asked.limits, asked.trash, &mark, now);
    cleared
}

impl Cleared {
    fn refuse_all(&mut self, paths: &[PathBuf], why: &NotCleared) {
        self.refused
            .extend(paths.iter().map(|path| (path.clone(), why.clone())));
    }
}

/// A build output that may go: where it is, what it is, and, for a `target/`, Cargo's own locks
/// in it, held until it has moved.
struct Output {
    path: PathBuf,
    /// Its path in the folder, `/` between its parts.
    below: String,
    kind: Kind,
    id: (u64, u64),
    _locks: Vec<File>,
}

/// **The ones of `paths` that may be cleared** (see the module), every other one in `refused`;
/// `Err` where none may be judged at all. The host is asked who is open after git has read the
/// folder, and each output's own times and locks are read after that, so what is slow never
/// stands between a check and the move it allows.
fn judged(
    plane: &Path,
    asked: &Clearing<'_>,
    paths: &[PathBuf],
    now: Timestamp,
    refused: &mut Vec<(PathBuf, NotCleared)>,
) -> Result<Vec<Output>, NotCleared> {
    may_record(asked)?;
    let folder = asked.folder;
    let root = worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
        .map_err(|why| NotCleared::Unread(why.to_string()))?;
    let listed = listed(plane, folder, asked.isolation).map_err(NotCleared::Unread)?;
    let real = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let mut outputs: Vec<Output> = Vec::new();
    for path in paths {
        if outputs.iter().any(|output| output.path == *path) {
            continue;
        }
        match output(plane, asked, (&root, &real), path, &listed) {
            Ok(output) => outputs.push(output),
            Err(why) => refused.push((path.clone(), why)),
        }
    }
    if outputs.is_empty() {
        return Ok(outputs);
    }
    crate::forklock::counting::note_a_host_call();
    let who = (asked.who)();
    if let Err(why) = unused(
        plane,
        folder,
        &who,
        asked.events,
        asked.clocks,
        asked.limits,
        now,
    ) {
        let why = NotCleared::InUse(why);
        refused.extend(outputs.into_iter().map(|output| (output.path, why.clone())));
        return Ok(Vec::new());
    }
    let changed_after = before(now, asked.limits.unused_after);
    let mut ready = Vec::new();
    for mut output in outputs {
        let quiet = again(plane, folder, &output)
            .and_then(|reached| quiet(&reached, output.kind, changed_after));
        match quiet {
            Ok(locks) => {
                output._locks = locks;
                ready.push(output);
            }
            Err(why) => refused.push((output.path, why)),
        }
    }
    Ok(ready)
}

/// The build outputs of `folder` as git lists them now.
pub(super) fn listed(
    plane: &Path,
    folder: &Folder,
    isolation: &git::Isolated,
) -> Result<Vec<(PathBuf, Kind)>, String> {
    crate::gitbroker::in_a_checked_folder_for(
        plane,
        (&folder.ws, &folder.repo, &folder.piece),
        isolation,
        crate::gitbroker::Reaches::Local,
        || crate::measure::build_outputs(plane, &folder.ws, &folder.repo, &folder.piece),
    )
    .map_err(|why| match why {
        crate::gitbroker::NotRun::Repo(why) => why,
        crate::gitbroker::NotRun::Folder(why) => why.to_string(),
    })?
}

/// Whether this folder's clearing may be recorded at all: a store that records, of a version
/// this build knows where purlis clears by itself (R-105), and no removal of the folder.
fn may_record(asked: &Clearing<'_>) -> Result<(), NotCleared> {
    let records = asked.records;
    let unread = |why: io::Error| {
        NotCleared::Unread(format!("purlis's record of removals cannot be read: {why}"))
    };
    if records.unrecorded().is_some() {
        return Err(NotCleared::Unread(
            "purlis keeps no record of removals here".to_owned(),
        ));
    }
    if asked.because != ClearedBecause::You && records.newer_version().map_err(unread)? {
        return Err(NotCleared::Unread(
            "a newer purlis keeps this project's record of removals".to_owned(),
        ));
    }
    if records.being_removed(asked.folder).map_err(unread)? {
        return Err(NotCleared::BeingRemoved);
    }
    Ok(())
}

/// **`path` as a build output of the folder at `root`** (`real` with its links resolved), judged
/// against `listed`, git's own list read now.
fn output(
    plane: &Path,
    asked: &Clearing<'_>,
    (root, real): (&Path, &Path),
    path: &Path,
    listed: &[(PathBuf, Kind)],
) -> Result<Output, NotCleared> {
    let below = path
        .strip_prefix(root)
        .ok()
        .filter(|below| {
            below.components().next().is_some()
                && below
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
        })
        .ok_or(NotCleared::Outside)?;
    if below
        .ancestors()
        .any(|at| at.ends_with(crate::measure::HARNESS))
    {
        return Err(NotCleared::Harness);
    }
    let text = below
        .to_str()
        .ok_or_else(|| NotCleared::Unread("its name is not one purlis spells".to_owned()))?;
    let reached = reach(plane, asked.folder, text)?;
    let kind = listed
        .iter()
        .find(|(listed, _)| listed == path)
        .map(|(_, kind)| *kind)
        .ok_or(NotCleared::NotAnOutput)?;
    if !takes(asked.because, asked.reached_base, kind) {
        return Err(NotCleared::NotThisKind);
    }
    if reached.stat.dev != reached.root_dev {
        return Err(NotCleared::OnAnotherDevice);
    }
    let at = real.join(below);
    match asked.mounts.below(&at) {
        Ok(None) => {}
        Ok(Some(_)) => return Err(NotCleared::OnAnotherDevice),
        Err(why) => {
            return Err(NotCleared::Unread(format!(
                "what is mounted in it could not be read: {why}"
            )));
        }
    }
    if asked
        .keep
        .iter()
        .any(|keep| keep.starts_with(&at) || at.starts_with(keep))
    {
        return Err(NotCleared::LinkedInto);
    }
    Ok(Output {
        path: path.to_path_buf(),
        below: text.to_owned(),
        kind,
        id: (reached.stat.dev, reached.stat.ino),
        _locks: Vec::new(),
    })
}

/// A folder of a branch folder, reached by a held walk from its workspace.
struct Reached {
    /// The folder it is in, held.
    above: HeldDirectory,
    name: String,
    stat: Stat,
    /// The branch folder's own device.
    root_dev: u64,
}

/// **The folder at `below` in branch folder `folder`**, every part opened through the one above
/// it and none through a link (R-240).
fn reach(plane: &Path, folder: &Folder, below: &str) -> Result<Reached, NotCleared> {
    let unread = |why: String| NotCleared::Unread(why);
    let root = worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
        .map_err(|why| unread(why.to_string()))?;
    let root = confine::within_workspace(plane, &folder.ws, &root)
        .map_err(|why| unread(why.to_string()))?;
    let anchor =
        confine::workspace_dir(plane, &folder.ws).map_err(|why| unread(why.to_string()))?;
    let from = root
        .strip_prefix(&anchor)
        .map_err(|_| NotCleared::Outside)?;
    let mut above =
        HeldDirectory::open_below(&anchor, from).map_err(|why| unread(why.to_string()))?;
    let (root_dev, _) = above.identity().map_err(|why| unread(why.to_string()))?;
    let mut parts = below.split('/').peekable();
    while let Some(name) = parts.next() {
        let stat = match above.stat(name) {
            Ok(stat) => stat,
            Err(why) if why.kind() == io::ErrorKind::NotFound => {
                return Err(NotCleared::NotAnOutput);
            }
            Err(why) => return Err(unread(why.to_string())),
        };
        match stat.kind {
            EntryKind::Folder => {}
            EntryKind::Link => return Err(NotCleared::Link),
            EntryKind::File | EntryKind::Other => return Err(NotCleared::NotAnOutput),
        }
        if parts.peek().is_none() {
            return Ok(Reached {
                above,
                name: name.to_owned(),
                stat,
                root_dev,
            });
        }
        above = above
            .open_dir(name)
            .map_err(|why| unread(why.to_string()))?;
    }
    Err(NotCleared::Outside)
}

/// `output` reached again, the same folder it was.
fn again(plane: &Path, folder: &Folder, output: &Output) -> Result<Reached, NotCleared> {
    let reached = reach(plane, folder, &output.below)?;
    if (reached.stat.dev, reached.stat.ino) == output.id {
        Ok(reached)
    } else {
        Err(NotCleared::Failed(FailWhy::NameTaken))
    }
}

/// **When the output `at` was last used** (R-010; nanoseconds since the epoch): the latest change
/// of it or of anything in it, as far below as [`changes_within`] says, one `stat` an entry. The
/// one look a computer's clearing, a runner's and [`clear`] itself judge by.
fn used_at(at: &Reached, kind: Kind) -> io::Result<i128> {
    let output = at.above.open_dir(&at.name)?;
    Ok(changed(&at.stat).max(latest_below(&output, changes_within(kind))?))
}

fn changed(stat: &Stat) -> i128 {
    stat.ctime_ns.max(stat.mtime_ns)
}

/// The latest change of anything at most `within` folders below `dir`.
fn latest_below(dir: &HeldDirectory, within: usize) -> io::Result<i128> {
    let mut latest = i128::MIN;
    for name in dir.names()? {
        let stat = dir.stat(&name)?;
        latest = latest.max(changed(&stat));
        if within > 1 && stat.kind == EntryKind::Folder {
            latest = latest.max(latest_below(&dir.open_dir(&name)?, within - 1)?);
        }
    }
    Ok(latest)
}

/// [`used_at`], of the output of `kind` at `path` in `folder`, which is at `root`.
pub(super) fn last_used(
    plane: &Path,
    folder: &Folder,
    root: &Path,
    (path, kind): (&Path, Kind),
) -> Result<i128, NotCleared> {
    let below = path
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .ok_or(NotCleared::Outside)?;
    used_at(&reach(plane, folder, below)?, kind).map_err(|why| NotCleared::Unread(why.to_string()))
}

/// **Whether nobody uses the output `at`**: it was not used ([`used_at`]) later than
/// `changed_after` (R-010; nanoseconds since the epoch), and, for a `target/`, no build holds
/// Cargo's locks in it, which are answered, held. What cannot be read is in use.
fn quiet(at: &Reached, kind: Kind, changed_after: i128) -> Result<Vec<File>, NotCleared> {
    let used = |why: InUse| NotCleared::InUse(why);
    let unread = |why: io::Error| used(InUse::NotKnown(format!("it could not be read: {why}")));
    if used_at(at, kind).map_err(unread)? > changed_after {
        return Err(used(InUse::Changed));
    }
    let output = at.above.open_dir(&at.name).map_err(unread)?;
    match kind {
        Kind::Target => cargo_locks(&output).map_err(|NotHad| used(InUse::Building)),
        Kind::NodeModules | Kind::Dist | Kind::Harness | Kind::Other => Ok(Vec::new()),
    }
}

/// **Whether no build holds Cargo's locks in the output of `kind` at `path`** in `folder`, which
/// is at `root`: each is taken and let go of at once. What cannot be read is in use.
pub(super) fn nobody_builds(
    plane: &Path,
    folder: &Folder,
    root: &Path,
    (path, kind): (&Path, Kind),
) -> Result<(), NotCleared> {
    let below = path
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .ok_or(NotCleared::Outside)?;
    quiet(&reach(plane, folder, below)?, kind, i128::MAX).map(drop)
}

/// **How many folders below an output what a build of its writes is looked for.** A build that
/// has built before writes in `target/debug/deps`, `.fingerprint` and `incremental`, and touches
/// neither `target/` nor `target/debug/`. Of another output only what is directly in it is read.
fn changes_within(kind: Kind) -> usize {
    match kind {
        Kind::Target => LOCKS_WITHIN,
        Kind::NodeModules | Kind::Dist | Kind::Harness | Kind::Other => 1,
    }
}

/// The names Cargo gives the locks a build holds in its build folder.
const CARGO_LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

/// A lock of Cargo's that another holds, or that could not be read or tried.
struct NotHad;

impl From<io::Error> for NotHad {
    fn from(_: io::Error) -> Self {
        Self
    }
}

/// How far below a `target/` Cargo keeps a lock: a profile's folder below a triple's, in a
/// tool's own build folder (`target/rust-analyzer/aarch64-apple-darwin/debug/`).
const LOCKS_WITHIN: usize = 3;

/// **Cargo's locks in `target`, each taken without waiting** (`docs/disk.md`): in `target/`, in
/// each profile's folder (`debug/`), and as far below as [`LOCKS_WITHIN`] says.
fn cargo_locks(target: &HeldDirectory) -> Result<Vec<File>, NotHad> {
    let mut had = Vec::new();
    locks_below(target, LOCKS_WITHIN, &mut had)?;
    Ok(had)
}

fn locks_below(dir: &HeldDirectory, within: usize, had: &mut Vec<File>) -> Result<(), NotHad> {
    had.extend(locks_in(dir)?);
    if within > 0 {
        for name in folders_in(dir)? {
            locks_below(&dir.open_dir(&name)?, within - 1, had)?;
        }
    }
    Ok(())
}

fn folders_in(dir: &HeldDirectory) -> io::Result<Vec<String>> {
    let mut folders = Vec::new();
    for name in dir.names()? {
        if dir.stat(&name)?.kind == EntryKind::Folder {
            folders.push(name);
        }
    }
    Ok(folders)
}

fn locks_in(dir: &HeldDirectory) -> Result<Vec<File>, NotHad> {
    let mut had = Vec::new();
    for name in CARGO_LOCKS {
        let file = match dir.open_file(name) {
            Ok(file) => file,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Err(NotHad),
        };
        match file.try_lock() {
            Ok(()) => had.push(file),
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => return Err(NotHad),
        }
    }
    Ok(had)
}

/// **Each of `ready` recorded, then renamed** (R-150, R-637): its size as last measured, one a
/// path that went. A rename that fails refuses its own output and the rest go on; a line that
/// cannot be written, the reserve spent, stops there. On another disk the sweep's clearing
/// leaves every output, and the person's records each to be deleted where it stands.
fn moved(
    plane: &Path,
    asked: &Clearing<'_>,
    mark: &Mark,
    ready: &[Output],
    cleared: &mut Cleared,
) -> Vec<Option<u64>> {
    let mut sizes = Vec::new();
    let mut other_disk = false;
    let mut stopped: Option<FailWhy> = None;
    for (n, output) in ready.iter().enumerate() {
        let bytes = asked
            .sizes
            .and_then(|sizes| sizes.output(asked.folder, &output.below));
        let record = |in_place: bool| {
            asked
                .records
                .step(
                    mark,
                    Step::ClearingEntry {
                        path: output.below.clone(),
                        dev: output.id.0,
                        ino: output.id.1,
                        bytes,
                        in_place,
                    },
                )
                .map_err(|why| FailWhy::of_io(&why))
        };
        let went = match &stopped {
            Some(why) => Err(NotCleared::Failed(why.clone())),
            None => again(plane, asked.folder, output).and_then(|reached| {
                let mut recorded = |in_place: bool| {
                    record(in_place).map_err(|why| {
                        stopped = Some(why.clone());
                        NotCleared::Failed(why)
                    })
                };
                if !other_disk {
                    recorded(false)?;
                    // Numbered: two outputs of one folder may share a name.
                    let to = format!("{n}-{}", reached.name);
                    let landed = trash::output_in(
                        &asked.trash.places,
                        mark.id,
                        &reached.above,
                        &reached.name,
                        &to,
                        output.id,
                        asked.trash.rename,
                    )
                    .map_err(|why| {
                        NotCleared::Failed(super::removing::moving::refused_why(&why))
                    })?;
                    match landed {
                        trash::OutputLanded::Trash => return Ok(()),
                        trash::OutputLanded::OtherDisk => other_disk = true,
                    }
                }
                match asked.because {
                    ClearedBecause::You => recorded(true),
                    ClearedBecause::Pressure
                    | ClearedBecause::ReachedBase
                    | ClearedBecause::ChatEnded => Err(NotCleared::OtherDisk),
                }
            }),
        };
        match went {
            Ok(()) => {
                sizes.push(bytes);
                cleared.entries.push(output.path.clone());
            }
            Err(why) => cleared.refused.push((output.path.clone(), why)),
        }
    }
    sizes
}

/// The sum of `sizes`, where every one was measured.
fn whole(sizes: &[Option<u64>]) -> Option<u64> {
    sizes
        .iter()
        .try_fold(0u64, |sum, size| Some(sum.saturating_add((*size)?)))
}

/// **A clearing's one Removed line** (R-241): its folder stays, so its branch is `kept`, and it
/// has no Restore ([`RemovedWhy::BuildOutputsCleared`]).
fn removed_line(
    mark: &Mark,
    line: &ClearingLine,
    now: Timestamp,
    bytes_freed: Option<u64>,
) -> io::Result<RemovedLine> {
    Ok(RemovedLine {
        v: 1,
        id: mark.id,
        ts: now.to_string(),
        repo: mark.folder.repo.clone(),
        title: line.title.clone(),
        branch_name: line.branch.clone(),
        piece: mark.folder.piece.clone(),
        base: line.base.clone(),
        last_commit: line.last_commit.clone(),
        checkout_bytes: 0,
        why: RemovedWhy::BuildOutputsCleared {
            because: line.because,
        },
        trigger: Trigger::read(&line.trigger, line.trigger_request).map_err(io::Error::other)?,
        branch: BranchFate::Kept,
        bytes_freed,
    })
}

/// **A `cleared` mark handed to the deleting child**, its lock let go of; with no queue, what
/// the child does is done here, under the mark's lock. Whether it was deleted here.
fn hand_on(
    records: &dyn Records,
    limits: &Limits,
    trash: &TrashPath<'_>,
    mark: &Mark,
    now: Timestamp,
) -> bool {
    if let Some(queue) = trash.queue {
        queue.later(mark.id);
        return false;
    }
    match records.lock_mark(mark) {
        Ok(Some(_held)) => matches!(
            super::removing::moving::by_the_child(records, limits, trash, mark, now),
            super::Ended::Deleted(_)
        ),
        _ => false,
    }
}

/// What a clearing's mark came to in recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Settled {
    /// Nothing of it was recovery's to write.
    Nothing,
    /// Its `cleared` or its Removed line was written.
    Written,
}

/// **Recovery of a clearing** (R-150, design §3.5), under its mark's lock: `cleared` written
/// where the run stopped before it, and its Removed line where something went and none says so.
/// It renames nothing: an output recorded and never renamed stays where it is. `None` where the
/// mark is not the deleting child's to finish either.
pub(super) fn settle(
    with: &super::Recovering<'_>,
    mark: &Mark,
    steps: &[Step],
    now: Timestamp,
) -> io::Result<Option<Settled>> {
    let last = steps
        .iter()
        .rev()
        .map(Step::kind)
        .find(|kind| *kind != StepKind::ForwardFailed);
    let ended = match last {
        Some(StepKind::Clearing | StepKind::ClearingEntry) => false,
        // `deleting` follows `cleared`: an in-place delete that stopped.
        Some(StepKind::Cleared | StepKind::Deleting) => true,
        _ => return Ok(None),
    };
    // With no trash path, what landed cannot be told: it waits for a recovery that has one.
    let Some(trash) = with.trash else {
        return Ok(None);
    };
    let sizes = landed(trash, mark, steps)?;
    let mut settled = Settled::Nothing;
    if !ended {
        with.records.step(
            mark,
            Step::Cleared {
                ts: now.to_string(),
                bytes: sizes.iter().flatten().sum(),
            },
        )?;
        settled = Settled::Written;
    }
    if !sizes.is_empty()
        && let Some(Step::Clearing {
            line: Some(line), ..
        }) = steps.first()
        && !with.records.has_removed(mark)?
    {
        with.records
            .removed(&removed_line(mark, line, now, whole(&sizes))?)?;
        settled = Settled::Written;
    }
    Ok(Some(settled))
}

/// Recovery's [`hand_on`] of a clearing it settled: whether anything came of the mark.
pub(super) fn finished(
    with: &super::Recovering<'_>,
    mark: &Mark,
    settled: Settled,
    now: Timestamp,
) -> bool {
    let deleted = with
        .trash
        .is_some_and(|trash| hand_on(with.records, with.limits, trash, mark, now));
    deleted || settled == Settled::Written
}

/// **The recorded outputs that went**, each by its size as recorded: found in the mark's trash
/// by their identity, or recorded to go where they stand.
fn landed(trash: &TrashPath<'_>, mark: &Mark, steps: &[Step]) -> io::Result<Vec<Option<u64>>> {
    let mut there = std::collections::BTreeSet::new();
    for root in [PlaceRoot::State, PlaceRoot::Project] {
        let place = super::Place {
            at: root,
            path: format!("{}/{}", trash::DIR, mark.id),
        };
        match trash::held_in(place.root_in(&trash.places), &mark.id.to_string()) {
            Ok(held) => {
                for name in held.names()? {
                    let stat = held.stat(&name)?;
                    there.insert((stat.dev, stat.ino));
                }
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => return Err(why),
        }
    }
    Ok(steps
        .iter()
        .filter_map(|step| match step {
            Step::ClearingEntry {
                dev,
                ino,
                bytes,
                in_place,
                ..
            } if *in_place || there.contains(&(*dev, *ino)) => Some(*bytes),
            _ => None,
        })
        .collect())
}

/// **An output the person cleared on another disk**, as the deleting child finds it.
pub(super) enum InPlace {
    /// Deleted where it stood, with the bytes it freed.
    Deleted(u64),
    /// Not there, or another folder is.
    Gone,
    /// Used, or no build output, since the clearing: it is left, and why.
    Used(String),
}

/// What an in-place delete of one output is asked with ([`away_in_place`]).
pub(super) struct StandsAt<'a> {
    pub plane: &'a Path,
    pub folder: &'a Folder,
    /// The output's path in the folder.
    pub below: &'a str,
    pub id: (u64, u64),
    /// When it was cleared.
    pub since: Timestamp,
    pub now: Timestamp,
    pub limits: &'a Limits,
    pub deleter: &'a dyn super::deleter::Deleter,
}

/// **One output the person cleared on another disk, deleted where it stands** (R-637): by its
/// identity, and **only as the clearing left it**, since it is still in the folder, where a chat
/// may have come. It is judged again here, by the process that deletes it:
///
/// - the clearing is less than [`Limits::unused_after`] old: past that, who works there now is a
///   question only a new clearing asks;
/// - git still lists it as a build output, so nothing in it was added to git since;
/// - nothing in it, however deep, changed since, and no build holds Cargo's locks;
/// - nothing is mounted in it.
///
/// `deleting` is called once all of that holds, and before the first unlink.
pub(super) fn away_in_place(
    at: &StandsAt<'_>,
    deleting: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<InPlace> {
    let folder = at.folder;
    let reached = match reach(at.plane, folder, at.below) {
        Ok(reached) => reached,
        Err(NotCleared::Unread(why)) => return Err(io::Error::other(why)),
        Err(_) => return Ok(InPlace::Gone),
    };
    if (reached.stat.dev, reached.stat.ino) != at.id {
        return Ok(InPlace::Gone);
    }
    let used = |why: &str| Ok(InPlace::Used(why.to_owned()));
    if before(at.now, at.limits.unused_after) > at.since.as_nanosecond() {
        return used("it was cleared too long ago");
    }
    let root = worktree::path_for(at.plane, &folder.ws, &folder.repo, &folder.piece)
        .map_err(io::Error::other)?;
    let listed = listed(at.plane, folder, &git::Isolated::default()).map_err(io::Error::other)?;
    let path = root.join(at.below);
    let Some((_, kind)) = listed.iter().find(|(listed, _)| *listed == path) else {
        return used("it is not a build output now");
    };
    mounted_in(at.deleter, &reached.above, &reached.name)?;
    let since = at.since.as_nanosecond();
    let output = reached.above.open_dir(&reached.name)?;
    if changed_below(&output, since, at.limits.manifest_depth)? {
        return used("something in it changed");
    }
    // Last, so its own locks are held while it goes.
    let _locks = match quiet(&reached, *kind, since) {
        Ok(locks) => locks,
        Err(why) => return used(&why.to_string()),
    };
    deleting()?;
    super::deleter::output_away_in_place(
        &reached.above,
        &reached.name,
        at.id,
        at.limits.manifest_depth,
    )
    .map(InPlace::Deleted)
}

/// `Err` where another disk or folder is mounted in the output `name` of `above`, or what is
/// mounted there cannot be read: a delete would empty it.
pub(super) fn mounted_in(
    deleter: &dyn super::deleter::Deleter,
    above: &HeldDirectory,
    name: &str,
) -> io::Result<()> {
    // The mount table spells the path with every link resolved.
    let at = std::fs::canonicalize(above.path())?.join(name);
    match deleter.mounted(&at)? {
        None => Ok(()),
        Some(at) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("another disk is mounted at {}", at.display()),
        )),
    }
}

/// Whether anything below `dir` changed later than `since` (nanoseconds since the epoch), no
/// link followed; past `depth` folders down it is not known.
fn changed_below(dir: &HeldDirectory, since: i128, depth: usize) -> io::Result<bool> {
    if depth == 0 {
        return Err(io::Error::other("it is nested too deep to read"));
    }
    for name in dir.names()? {
        let stat = dir.stat(&name)?;
        if stat.ctime_ns.max(stat.mtime_ns) > since
            || (stat.kind == EntryKind::Folder
                && changed_below(&dir.open_dir(&name)?, since, depth - 1)?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
