// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chats a project's home started** (#10618): what lets a window that opens the project
//! later take each back, and never end one it does not know.
//!
//! **A file of its own**, `<state>/app/chat-records/home.json`: the record of open chats
//! ([`crate::reopen`]) is the window's alone to write, and this one is the home's alone. Whoever
//! opens the project reads both, as one list ([`open_here`]).
//!
//! **It decides what starts, so no chat reads or writes it**: it is in the folder every sandboxed
//! chat is denied. It names what a chat was started by and holds no secret, no message and no
//! title.
//!
//! **An entry is written before its program starts** and says so ([`HomeChat::began`]): one a home
//! that died left behind before its program ran is a chat that never was, and is not brought back.
//!
//! **A file that cannot be read says nothing about which chats are open**: whoever asks is told
//! why, starts none by it and ends none for want of it.

use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::chatrecords;

/// The file, beside the closed chats' records.
pub const FILE_NAME: &str = "home.json";

const VERSION: u32 = 1;

/// The most of the file that is read, and the most that is written.
const MOST_BYTES: u64 = 1024 * 1024;

/// How a chat's program was started, for the sandbox: a later start is never held to less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sandboxed {
    /// In the sandbox.
    On,
    /// Without it, as the person who started it chose.
    Off,
    /// Without it, with nobody's choice: its project has none, or it is a shell.
    None,
}

/// A process of this machine, by its number, when it started and the boot it runs in: a number is
/// given again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Process {
    pub pid: u32,
    /// In the kernel's own word ([`crate::process::exact_start`]), where it said one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    /// Where the system names one ([`crate::process::this_boot`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot: Option<String>,
}

impl Process {
    /// Process `pid`, which runs now.
    pub fn running(pid: u32) -> Process {
        Process {
            pid,
            started: crate::process::exact_start(pid),
            boot: crate::process::this_boot(),
        }
    }

    /// Whether it ran in another boot than `boot`, this one: it runs no more.
    pub fn is_of_another_boot(&self, boot: Option<&str>) -> bool {
        self.boot
            .as_deref()
            .zip(boot)
            .is_some_and(|(its, now)| its != now)
    }

    /// Whether the process of this number, which `started` in the boot `boot`, is this one. Where
    /// either start is not known, or one boot alone is, it cannot be told.
    pub fn is_the_one(&self, started: Option<&str>, boot: Option<&str>) -> Option<bool> {
        if self.is_of_another_boot(boot) {
            return Some(false);
        }
        if self.boot.as_deref() != boot {
            return None;
        }
        Some(self.started.as_deref()? == started?)
    }

    /// [`Self::is_the_one`], of the process that has its number now.
    pub fn runs_now(&self) -> Option<bool> {
        self.is_the_one(
            crate::process::exact_start(self.pid).as_deref(),
            crate::process::this_boot().as_deref(),
        )
    }
}

/// **A chat the home started**, by its names alone.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HomeChat {
    /// Its ULID (ADR 0066): what it is matched by, in every record.
    pub id: String,
    /// Its number in its project.
    pub number: u32,
    /// The run its start began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Whether its program was started. `false` from before the start until the host has it.
    #[serde(default)]
    pub began: bool,
    /// Whether it is a shell, and no harness.
    #[serde(default)]
    pub shell: bool,
    /// The harness it runs, where its start named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    /// Where it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// How it was started for the sandbox. `None` where the entry does not say, or says what this
    /// build does not know: such a chat is still the home's, and is not started
    /// ([`Self::may_start`]).
    #[serde(default, deserialize_with = "known_or_none")]
    pub sandbox: Option<Sandboxed>,
    /// The process its program was started as, once it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<Process>,
    /// The process of the home that started it: until [`Self::process`] is written, its program is
    /// known only to be below that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<Process>,
    /// The conversation it is in, by its harness's own id, where the home knows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// Its entry as it last ran, while a start of it again is under way: what it is still where that
    /// start fails, or its home dies before the program runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Box<HomeChat>>,
    /// The mark of the home that started it ([`crate::homeprojects::mark_of`]), which this machine
    /// keeps outside the project. An entry with none, or with another's, came with the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_by: Option<String>,
}

/// Which chat it is and how far it got: where it runs and as whom is nobody's to read in a log.
impl std::fmt::Debug for HomeChat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HomeChat")
            .field("id", &self.id)
            .field("number", &self.number)
            .field("began", &self.began)
            .field("sandbox", &self.sandbox)
            .finish_non_exhaustive()
    }
}

fn known_or_none<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<Sandboxed>, D::Error> {
    use serde::Deserialize as _;
    let said = serde_json::Value::deserialize(value)?;
    Ok(serde_json::from_value(said).ok())
}

impl HomeChat {
    /// What is kept of `chat`, about to start.
    #[cfg(unix)]
    pub fn of(chat: &purlis_host::ChatAtHome) -> HomeChat {
        use purlis_session_protocol::session::{ProgramKind, RunSandbox};
        HomeChat {
            id: chat.id.clone(),
            number: chat.number,
            run: chat.run.clone(),
            began: false,
            shell: chat.kind == ProgramKind::Shell,
            harness: chat.harness.clone(),
            profile: chat.profile.clone(),
            workspace: chat.workspace.clone(),
            persona: chat.persona.clone(),
            cwd: chat.cwd.clone(),
            sandbox: Some(match (&chat.sandbox, chat.without_sandbox) {
                (RunSandbox::By(_), _) => Sandboxed::On,
                (RunSandbox::Off, true) => Sandboxed::Off,
                (RunSandbox::Off, false) => Sandboxed::None,
            }),
            process: None,
            home: Some(Process::running(std::process::id())),
            conversation: chat.conversation.clone(),
            was: None,
            kept_by: None,
        }
    }

    /// Whether it is known to run without the sandbox.
    pub fn runs_without_a_sandbox(&self) -> bool {
        matches!(self.sandbox, Some(Sandboxed::Off | Sandboxed::None))
    }

    /// Whether a program of it ever ran.
    pub fn ran(&self) -> bool {
        self.began || self.was.is_some()
    }

    /// The run its program last ran in.
    pub(crate) fn last_run(&self) -> Option<&str> {
        if self.began {
            self.run.as_deref()
        } else {
            self.was.as_ref()?.run.as_deref()
        }
    }

    /// Whether it ran in the sandbox, or may have: as it last ran too, where a start of it again was
    /// under way as its home died. None where one of them does not say.
    pub fn ran_sandboxed(&self) -> Option<bool> {
        let entries = || std::iter::once(self).chain(self.was.as_deref());
        let all_say = entries().all(|one| one.sandbox.is_some());
        all_say.then(|| !entries().all(HomeChat::runs_without_a_sandbox))
    }

    /// Whether a start of it may be under way in this very process.
    fn may_be_starting_here(&self) -> bool {
        self.home
            .as_ref()
            .is_none_or(|home| *home == Process::running(std::process::id()))
    }

    /// This chat as the window's record spells one, to be taken back as it runs: it is no start, so
    /// no choice is read from it.
    pub(crate) fn as_open(&self, root: &Path) -> crate::reopen::Chat {
        let declared = crate::profiles::current(root);
        let program = self
            .profile
            .as_deref()
            .and_then(|profile| declared.get(profile))
            .and_then(|profile| profile.command.first().cloned())
            .or_else(|| self.harness.clone())
            .unwrap_or_default();
        crate::reopen::Chat {
            program,
            cwd: self.cwd.clone(),
            name: format!("chat {}", self.number),
            profile: self.profile.clone(),
            persona: self.persona.clone(),
            number: Some(self.number),
            unsandboxed: self.sandbox == Some(Sandboxed::Off),
            no_sandbox: self.sandbox == Some(Sandboxed::None),
            identity: crate::reopen::Identity {
                id: Some(self.id.clone()),
                run: self.run.clone(),
                ..crate::reopen::Identity::default()
            },
            ..crate::reopen::Chat::default()
        }
    }

    /// Whether it may be started again by this entry, and how it was started for the sandbox; or
    /// why not. Whatever this answers, the start is decided as any new one is.
    pub fn may_start(&self) -> Result<Sandboxed, String> {
        if !self.ran() {
            return Err(format!("chat {} never started", self.number));
        }
        self.sandbox.ok_or_else(|| {
            format!(
                "whether chat {} ran in the sandbox is not known, so it is not started again",
                self.number
            )
        })
    }
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct OnDisk {
    v: u32,
    chats: Vec<HomeChat>,
    /// How many times in a row each chat, by its id, did not start as its home started.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    failed: BTreeMap<String, u32>,
    /// The run each chat that was stopped or closed ended in, by the chat's id: empty where the run is
    /// not known ([`is_stopped`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stopped: BTreeMap<String, String>,
}

impl OnDisk {
    fn empty() -> OnDisk {
        OnDisk {
            v: VERSION,
            chats: Vec::new(),
            failed: BTreeMap::new(),
            stopped: BTreeMap::new(),
        }
    }
}

/// How many starts of a chat in a row may fail before its home leaves it for a window.
pub const FAILS_AT_MOST: u32 = 3;

/// The file in the project at `root`.
pub fn path(root: &Path) -> PathBuf {
    chatrecords::path(root).with_file_name(FILE_NAME)
}

fn unsound(why: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_owned())
}

fn read_file(root: &Path) -> std::io::Result<OnDisk> {
    let file = path(root);
    // Most projects have none, and then nothing is read.
    if std::fs::symlink_metadata(&file).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(OnDisk::empty());
    }
    crate::fence::hold(crate::fence::Act::Read, root);
    let open = match crate::contain::open_no_link(root, &file) {
        Ok(open) => open,
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => return Ok(OnDisk::empty()),
        Err(why) => return Err(why),
    };
    crate::reopen::refuse_unusable_over(&file, &open.metadata()?, MOST_BYTES)?;
    let mut text = String::new();
    open.take(MOST_BYTES).read_to_string(&mut text)?;
    let kept = serde_json::from_str::<OnDisk>(&text)
        .ok()
        .filter(|kept| kept.v == VERSION)
        .ok_or_else(|| unsound("it is not a file this build of purlis wrote"))?;
    let mut ids = HashSet::new();
    let mut numbers = HashSet::new();
    let sound = kept.chats.iter().all(|chat| {
        crate::reopen::a_ulid(&chat.id).as_deref() == Some(chat.id.as_str())
            && chat.number > 0
            && ids.insert(chat.id.as_str())
            && numbers.insert(chat.number)
    });
    if !sound {
        return Err(unsound("a chat in it has no id or number of its own"));
    }
    Ok(kept)
}

/// **Every chat the home of the project at `root` started and has not let go of**, in the order
/// they were started; or why that cannot be told.
pub fn every(root: &Path) -> Result<Vec<HomeChat>, String> {
    read(root).map(|kept| kept.chats)
}

/// The chats, by id, whose last [`FAILS_AT_MOST`] starts by the home all failed, or why that cannot be
/// told.
pub fn given_up(root: &Path) -> Result<HashSet<String>, String> {
    let failed = read(root)?.failed;
    Ok(failed
        .into_iter()
        .filter(|(_, times)| *times >= FAILS_AT_MOST)
        .map(|(id, _)| id)
        .collect())
}

/// The chats of the project at `root` that were stopped or closed, each with the run that ended, or
/// why that cannot be told ([`is_stopped`]).
pub fn stops(root: &Path) -> Result<BTreeMap<String, String>, String> {
    read(root).map(|kept| kept.stopped)
}

/// **Whether chat `id` was stopped, by `stops`, and did not run again since**: by a person, a
/// hibernation or the kill switch, or as it was closed. `runs` are the runs the records know of it: a
/// later one than the one that was stopped is another start of it. One that ended by itself or with
/// its host was not stopped, as a machine that goes down ends every program before its host hears of
/// it.
pub fn is_stopped<'a>(
    stops: &BTreeMap<String, String>,
    id: &str,
    runs: impl IntoIterator<Item = Option<&'a str>>,
) -> bool {
    stops.get(id).is_some_and(|stopped| {
        let later = |run: &str| is_later(run, stopped);
        !runs.into_iter().flatten().any(later)
    })
}

/// Whether `run` began after `other`: where that cannot be told, it did not.
fn is_later(run: &str, other: &str) -> bool {
    let ids = crate::reopen::a_ulid(run).zip(crate::reopen::a_ulid(other));
    ids.is_some_and(|(run, other)| run > other)
}

/// Chat `id` was started in the project at `root`, as its run `run`, or its home's start of it failed:
/// what [`given_up`] counts. One that starts is stopped no more, unless that very run was. Nothing is
/// written where neither is kept of it.
pub fn start_went(root: &Path, id: &str, run: Option<&str>, started: bool) -> Result<(), String> {
    let is_another = |stopped: &String| run != Some(stopped.as_str());
    if started {
        let kept = read(root)?;
        if !kept.failed.contains_key(id) && !kept.stopped.get(id).is_some_and(is_another) {
            return Ok(());
        }
    }
    change_file(root, |kept| {
        if started {
            kept.failed.remove(id);
            if kept.stopped.get(id).is_some_and(is_another) {
                kept.stopped.remove(id);
            }
        } else {
            let times = kept.failed.entry(id.to_owned()).or_default();
            *times = times.saturating_add(1);
        }
        Ok(())
    })
}

fn read(root: &Path) -> Result<OnDisk, String> {
    read_file(root).map_err(|why| {
        format!(
            "which chats this project's home started could not be read ({}: {why})",
            path(root).display()
        )
    })
}

fn change(
    root: &Path,
    change: impl FnOnce(&mut Vec<HomeChat>) -> std::io::Result<()>,
) -> Result<(), String> {
    change_file(root, |kept| change(&mut kept.chats))
}

/// Changes the file whole under the folder's lock. One that cannot be read is never written over.
fn change_file(
    root: &Path,
    change: impl FnOnce(&mut OnDisk) -> std::io::Result<()>,
) -> Result<(), String> {
    let changed = || -> std::io::Result<()> {
        let _held = chatrecords::locked(root)?;
        let was = read_file(root)?;
        let mut kept = was.clone();
        change(&mut kept)?;
        if kept == was {
            return Ok(());
        }
        let text = serde_json::to_string(&kept).map_err(std::io::Error::other)? + "\n";
        if u64::try_from(text.len()).map_or(true, |bytes| bytes > MOST_BYTES) {
            return Err(std::io::Error::other(
                "it holds too many chats: close those you no longer need",
            ));
        }
        crate::rewrite::replace(
            root,
            &path(root),
            text.as_bytes(),
            crate::rewrite::Mode::Private,
        )
    };
    changed().map_err(|why| {
        format!(
            "the chats this project's home started could not be kept in {}: {why}",
            path(root).display()
        )
    })
}

/// **Keeps `chat` as one the home is about to start**: said to have begun only by [`began`]. One
/// started again under its id takes its earlier entry's place, and one whose number is another
/// chat's here is refused: a number is one chat's, and a file that said otherwise would not be read.
pub fn starting(root: &Path, chat: HomeChat) -> Result<(), String> {
    let chat = HomeChat {
        began: false,
        ..chat
    };
    change(root, |chats| {
        let is_anothers = |kept: &HomeChat| kept.number == chat.number && kept.id != chat.id;
        if chats.iter().any(is_anothers) {
            let why = format!("chat {} is another chat there", chat.number);
            return Err(std::io::Error::other(why));
        }
        match chats.iter_mut().find(|kept| kept.id == chat.id) {
            Some(kept) => {
                let was = if kept.began {
                    Some(Box::new(HomeChat {
                        was: None,
                        ..kept.clone()
                    }))
                } else {
                    kept.was.take()
                };
                let conversation = chat.conversation.clone().or(kept.conversation.take());
                *kept = HomeChat {
                    was,
                    conversation,
                    ..chat
                };
            }
            None => chats.push(chat),
        }
        Ok(())
    })
}

impl HomeChat {
    fn is_run(&self, id: &str, run: Option<&str>) -> bool {
        self.id == id && self.run.as_deref() == run
    }
}

/// The program of run `run` of the chat `id` was started, as process `pid` where it is one here. One
/// the home does not keep is passed over, and nothing is written for it.
pub fn began(root: &Path, id: &str, run: Option<&str>, pid: Option<u32>) -> Result<(), String> {
    if !every(root)?.iter().any(|kept| kept.is_run(id, run)) {
        return Ok(());
    }
    let process = pid.map(Process::running);
    change(root, |chats| {
        if let Some(kept) = chats.iter_mut().find(|kept| kept.is_run(id, run)) {
            kept.began = true;
            kept.process = process;
            kept.was = None;
        }
        Ok(())
    })
}

/// The start of run `run` of the chat `id` failed. A chat that ran before is still the home's, as it
/// was; one that never did is forgotten.
pub fn did_not_start(root: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
    change(root, |chats| {
        chats.retain_mut(|kept| {
            if !kept.is_run(id, run) {
                return true;
            }
            let Some(was) = kept.was.take() else {
                return false;
            };
            *kept = *was;
            true
        });
        Ok(())
    })
}

/// Run `run` of the chat `id` ran as `process`, as the host that started it noted. An entry that has a
/// process keeps its own, and one the home does not keep is passed over: nothing is written for either.
pub fn ran_as(root: &Path, id: &str, run: Option<&str>, process: Process) -> Result<(), String> {
    let its = |kept: &HomeChat| kept.is_run(id, run) && kept.process.is_none();
    if !every(root)?.iter().any(its) {
        return Ok(());
    }
    change(root, |chats| {
        if let Some(kept) = chats.iter_mut().find(|kept| its(kept)) {
            kept.began = true;
            kept.process = Some(process);
            kept.was = None;
        }
        Ok(())
    })
}

/// How many chats may be kept as stopped before those no record names are let go of.
const MOST_STOPPED: usize = 64;

/// **Run `run` of the chat `id` was stopped**, and not by its host's own end: kept whether the home
/// started that chat or a window did, so that its home does not start it again ([`is_stopped`]).
pub fn stopped(root: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
    change_file(root, |kept| {
        keep_stopped(root, kept, id, run);
        Ok(())
    })
}

/// **Run `run` of the chat `id` was closed**: it is the home's no more ([`forget`]), and is not
/// started again by the window's record, which may name it still.
pub fn closed(root: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
    change_file(root, |kept| {
        kept.chats.retain(|one| !one.is_run(id, run));
        keep_stopped(root, kept, id, run);
        Ok(())
    })
}

fn keep_stopped(root: &Path, kept: &mut OnDisk, id: &str, run: Option<&str>) {
    // One heard of late says nothing of the run after it.
    let run = run.unwrap_or_default();
    if kept.stopped.get(id).is_some_and(|its| is_later(its, run)) {
        return;
    }
    if kept.stopped.len() >= MOST_STOPPED
        && let Some(named) = named_by_either(root, &kept.chats)
    {
        kept.stopped.retain(|one, _| named.contains(one));
    }
    kept.stopped.insert(id.to_owned(), run.to_owned());
}

/// The ids of the chats that the window's record or `homes` names: none where that record cannot be
/// read, and may name any.
fn named_by_either(root: &Path, homes: &[HomeChat]) -> Option<HashSet<String>> {
    let record = crate::reopen::read_strictly(root).ok()?.unwrap_or_default();
    let windows = record.chats.into_iter().filter_map(|chat| chat.identity.id);
    Some(
        windows
            .chain(homes.iter().map(|home| home.id.clone()))
            .collect(),
    )
}

/// **Takes off what is over**, as the project's home starts: a chat closed since, and one whose
/// program never ran, unless it is among those that `runs` or is being started here now; and what is
/// kept of the stops and the failed starts of chats that neither record names.
pub fn settle(root: &Path, runs: &HashSet<String>) -> Result<(), String> {
    let OnDisk {
        chats: homes,
        failed,
        stopped,
        ..
    } = read(root)?;
    if !(failed.is_empty() && stopped.is_empty())
        && let Some(closed) = chatrecords::every_strictly(root)
    {
        let was_closed = |id: &String| closed.iter().any(|one| &one.id == id);
        change_file(root, |kept| {
            let named = named_by_either(root, &kept.chats);
            let is_named = |id: &String| named.as_ref().is_none_or(|named| named.contains(id));
            kept.failed.retain(|id, _| is_named(id) && !was_closed(id));
            // One closed before and opened again since is in the closed chats' record still.
            kept.stopped.retain(|id, _| is_named(id));
            Ok(())
        })?;
    }
    if homes.is_empty() {
        return Ok(());
    }
    let open: HashSet<String> = open_at_home(root)?
        .into_iter()
        .filter(|chat| chat.ran() || runs.contains(&chat.id) || chat.may_be_starting_here())
        .map(|chat| chat.id)
        .collect();
    let over: Vec<HomeChat> = homes
        .into_iter()
        .filter(|chat| !open.contains(&chat.id))
        .collect();
    if over.is_empty() {
        return Ok(());
    }
    change(root, |chats| {
        // One that changed since was started again meanwhile.
        chats.retain(|chat| !over.contains(chat));
        Ok(())
    })
}

/// Chat `number` is in `conversation` now, by its harness's own id. One the home does not keep is
/// passed over, and nothing is written for it.
pub fn is_in(root: &Path, number: u32, conversation: &str) -> Result<(), String> {
    if !every(root)?.iter().any(|kept| kept.number == number) {
        return Ok(());
    }
    change(root, |chats| {
        if let Some(kept) = chats.iter_mut().find(|kept| kept.number == number) {
            kept.conversation = Some(conversation.to_owned());
        }
        Ok(())
    })
}

/// Run `run` of the chat `id` is the home's no more: its start failed, or it was closed. An entry
/// of another run of that chat stays, and where the home keeps none nothing is written.
pub fn forget(root: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
    if !every(root)?.iter().any(|kept| kept.is_run(id, run)) {
        return Ok(());
    }
    change(root, |chats| {
        chats.retain(|kept| !kept.is_run(id, run));
        Ok(())
    })
}

/// **The chats of the home of the project at `root` that were not closed since**, or why that
/// cannot be told. One closed while no host was there to hear it is still in the home's file, and the
/// closed chats' record holds it under the number it has here: where that record cannot be read, any
/// of them may be closed.
pub fn open_at_home(root: &Path) -> Result<Vec<HomeChat>, String> {
    let mut chats = every(root)?;
    if chats.is_empty() {
        return Ok(chats);
    }
    let closed = chatrecords::every_strictly(root).ok_or_else(|| {
        format!(
            "which of the chats this project's home started were closed could not be read ({})",
            chatrecords::path(root).display()
        )
    })?;
    chats.retain(|chat| {
        !chatrecords::was_closed(&closed, &chat.id, chat.number, chat.run.as_deref())
    });
    Ok(chats)
}

/// **The home's chats that stand open beside a window's record**, by number: those whose program
/// began, or `runs` now whatever its entry says, that the window's record does not name (`named`)
/// and that no closed chat's record holds (`closed`). What the window names is the window's to put
/// back, so no chat is started twice.
pub fn open_here(
    chats: &[HomeChat],
    named: impl Fn(&str) -> bool,
    closed: impl Fn(&str) -> bool,
    runs: impl Fn(&str) -> bool,
) -> Vec<&HomeChat> {
    let mut open: Vec<&HomeChat> = chats
        .iter()
        .filter(|chat| (chat.ran() || runs(&chat.id)) && !named(&chat.id) && !closed(&chat.id))
        .collect();
    open.sort_by_key(|chat| chat.number);
    open
}

/// **Whether the window may end the program `id` it does not know** in the project at `root`: never
/// one the home's own file names, a start under way among them, unless it was closed since, and
/// none where either cannot be told ([`open_at_home`]).
pub fn may_end(root: &Path) -> Result<impl Fn(&str) -> bool + use<>, String> {
    let homes: HashSet<String> = open_at_home(root)?
        .into_iter()
        .map(|chat| chat.id)
        .collect();
    Ok(move |id: &str| !homes.contains(id))
}

/// **The chats of the project's home that the window takes back beside `record`**, last, by number:
/// those that run now (`runs`), which `record` names neither by id nor by number and that were not
/// closed since, nor `dropped` as this window opens the project. Nothing here is started.
pub fn to_take_back(
    root: &Path,
    record: &crate::reopen::Record,
    dropped: &[crate::reopen::Chat],
    runs: impl Fn(&crate::reopen::Chat) -> bool,
) -> Result<Vec<crate::reopen::Chat>, String> {
    let chats = open_at_home(root)?;
    let was_dropped = |id: &str| {
        let is = |chat: &crate::reopen::Chat| chat.identity.id.as_deref() == Some(id);
        dropped.iter().any(is)
    };
    let named = |id: &str| {
        let has = |chat: &crate::reopen::Chat| chat.identity.id.as_deref() == Some(id);
        record.chats.iter().any(has)
    };
    Ok(open_here(&chats, named, was_dropped, |_| true)
        .into_iter()
        .filter(|chat| {
            !record
                .chats
                .iter()
                .any(|one| one.number == Some(chat.number))
        })
        .map(|chat| chat.as_open(root))
        .filter(|chat| runs(chat))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "01K6W0RKER000000000000000A";
    const TWO: &str = "01K6W0RKER000000000000000B";

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join(crate::plane::MANIFEST), "").unwrap();
        (dir, root)
    }

    fn chat(id: &str, number: u32) -> HomeChat {
        HomeChat {
            id: id.into(),
            number,
            run: None,
            began: false,
            shell: false,
            harness: Some("claude".into()),
            profile: Some("work".into()),
            workspace: Some("alpha".into()),
            persona: None,
            cwd: Some("/work/alpha".into()),
            sandbox: Some(Sandboxed::On),
            process: None,
            home: None,
            conversation: None,
            was: None,
            kept_by: None,
        }
    }

    fn written(root: &Path, text: &str) {
        std::fs::create_dir_all(path(root).parent().unwrap()).unwrap();
        std::fs::write(path(root), text).unwrap();
    }

    #[test]
    fn a_chat_is_open_from_when_its_program_began_until_it_is_let_go_of() {
        let (_dir, root) = project();
        starting(&root, chat(TWO, 8)).unwrap();
        starting(&root, chat(ONE, 7)).unwrap();
        began(&root, TWO, None, None).unwrap();
        let with = |root: &Path, runs: fn(&str) -> bool| -> Vec<u32> {
            open_here(&every(root).unwrap(), |_| false, |_| false, runs)
                .iter()
                .map(|chat| chat.number)
                .collect()
        };
        let open = |root: &Path| with(root, |_| false);
        assert_eq!(
            open(&root),
            [8],
            "chat 7's home died before its program ran"
        );
        assert_eq!(with(&root, |id| id == ONE), [7, 8], "one that runs is open");
        began(&root, ONE, None, None).unwrap();
        assert_eq!(open(&root), [7, 8]);
        forget(&root, TWO, None).unwrap();
        assert_eq!(open(&root), [7]);
    }

    #[test]
    fn a_window_takes_back_what_runs_that_its_record_does_not_name_and_ends_none_of_the_homes() {
        const THREE: &str = "01K6W0RKER000000000000000C";
        let (_dir, root) = project();
        for (id, number) in [(ONE, 7), (TWO, 8), (THREE, 9)] {
            starting(&root, chat(id, number)).unwrap();
        }
        let record = crate::reopen::Record {
            chats: vec![crate::reopen::Chat {
                number: Some(7),
                identity: crate::reopen::Identity {
                    id: Some(ONE.into()),
                    ..crate::reopen::Identity::default()
                },
                ..crate::reopen::Chat::default()
            }],
            ..crate::reopen::Record::default()
        };
        let back = to_take_back(&root, &record, &[], |chat| chat.number != Some(9)).unwrap();
        assert_eq!(back.len(), 1, "one is the window's, and one does not run");
        assert_eq!(back[0].identity.id.as_deref(), Some(TWO));
        assert_eq!(back[0].profile.as_deref(), Some("work"));

        let may_end = may_end(&root).unwrap();
        assert!(!may_end(THREE) && may_end("01K6W0RKER000000000000000D"));

        written(&root, "not json");
        assert!(super::may_end(&root).is_err());
        assert!(to_take_back(&root, &record, &[], |_| true).is_err());
    }

    #[test]
    fn what_is_said_of_one_run_changes_no_other_run_of_its_chat() {
        let (_dir, root) = project();
        let next = HomeChat {
            run: Some("next".into()),
            ..chat(ONE, 7)
        };
        starting(&root, next).unwrap();

        began(&root, ONE, Some("first"), None).unwrap();
        forget(&root, ONE, Some("first")).unwrap();
        let kept = every(&root).unwrap();
        assert_eq!((kept.len(), kept[0].began), (1, false));

        began(&root, ONE, Some("next"), Some(std::process::id())).unwrap();
        let its = every(&root).unwrap()[0]
            .process
            .clone()
            .expect("its process");
        assert_eq!(its.pid, std::process::id());
        assert!(every(&root).unwrap()[0].began);
        forget(&root, ONE, Some("next")).unwrap();
        assert!(every(&root).unwrap().is_empty());
    }

    /// A home that brings a chat back after a restart, and cannot: the chat is not lost for it.
    #[test]
    fn a_chat_whose_next_start_fails_is_kept_as_it_was() {
        let (_dir, root) = project();
        let process = |pid: u32| Process {
            pid,
            started: Some("1".into()),
            boot: Some("this".into()),
        };
        // Another home starts it each time, in another place.
        let in_run = |run: &str| HomeChat {
            run: Some(run.into()),
            home: Some(process(if run == "first" { 20 } else { 21 })),
            sandbox: Some(if run == "first" {
                Sandboxed::On
            } else {
                Sandboxed::None
            }),
            kept_by: Some(run.into()),
            ..chat(ONE, 7)
        };
        starting(&root, in_run("first")).unwrap();
        ran_as(&root, ONE, Some("first"), process(30)).unwrap();
        is_in(&root, 7, "0198-talk").unwrap();
        let before = every(&root).unwrap();
        assert_eq!(before[0].process, Some(process(30)));

        starting(&root, in_run("second")).unwrap();
        let under_way = every(&root).unwrap();
        assert!(!under_way[0].began && under_way[0].may_start().is_ok());
        assert_eq!(under_way[0].conversation.as_deref(), Some("0198-talk"));
        // Its home died before that program ran, and tries again.
        starting(&root, in_run("third")).unwrap();
        did_not_start(&root, ONE, Some("second")).unwrap();
        assert!(!every(&root).unwrap()[0].began, "another run's failure");
        did_not_start(&root, ONE, Some("third")).unwrap();
        assert_eq!(every(&root).unwrap(), before);

        starting(&root, chat(TWO, 8)).unwrap();
        did_not_start(&root, TWO, None).unwrap();
        assert_eq!(every(&root).unwrap(), before, "chat 8 never ran");
    }

    /// A start that fails each time is not tried for ever, and one that comes up is counted anew.
    #[test]
    fn a_chat_is_given_up_once_three_starts_in_a_row_failed() {
        let (_dir, root) = project();
        let given = || given_up(&root).unwrap();
        for _ in 0..2 {
            start_went(&root, ONE, None, false).unwrap();
        }
        assert!(given().is_empty());
        start_went(&root, ONE, None, true).unwrap();
        for _ in 0..2 {
            start_went(&root, ONE, None, false).unwrap();
        }
        assert!(given().is_empty(), "one came up between them");
        start_went(&root, ONE, None, false).unwrap();
        start_went(&root, TWO, None, false).unwrap();
        assert_eq!(given(), HashSet::from([ONE.to_owned()]));
        // What is written of another chat keeps the count.
        starting(&root, chat(ONE, 7)).unwrap();
        starting(&root, chat(TWO, 8)).unwrap();
        began(&root, ONE, None, None).unwrap();
        stopped(&root, ONE, None).unwrap();
        settle(&root, &HashSet::new()).unwrap();
        assert_eq!(given(), HashSet::from([ONE.to_owned()]));
        let closed = chatrecords::ChatRecord {
            number: 7,
            id: ONE.into(),
            title: "chat".into(),
            started: "2026-12-30T00:00:00Z".into(),
            ended: "2026-12-30T01:00:00Z".into(),
            started_by: chatrecords::StartedBy::Person,
            place: "alpha".into(),
            earlier: Vec::new(),
            chat: None,
        };
        chatrecords::keep(&root, &closed).unwrap();
        settle(&root, &HashSet::new()).unwrap();
        assert!(given().is_empty(), "it was closed");
        // It may have been opened again since, and stopped then.
        assert!(is_stopped(&stops(&root).unwrap(), ONE, []));
    }

    /// The runs of a chat, in the order they began.
    const RUNS: [&str; 3] = [
        "01K6W0RKER0000000000000001",
        "01K6W0RKER0000000000000002",
        "01K6W0RKER0000000000000003",
    ];

    /// Whether a window started it, and no entry is the home's, or the home did.
    #[test]
    fn a_stopped_chat_is_stopped_until_it_runs_again() {
        let (_dir, root) = project();
        let [first, second, third] = RUNS;
        let is = |runs: &[&str]| {
            let runs = runs.iter().map(|run| Some(*run));
            is_stopped(&stops(&root).unwrap(), ONE, runs)
        };
        assert!(!is(&[first]));

        stopped(&root, ONE, Some(first)).unwrap();
        assert!(is(&[first]) && is(&[]), "no record need name its run");
        assert!(!is(&[first, second]), "it ran again");
        stopped(&root, ONE, Some(second)).unwrap();
        stopped(&root, ONE, Some(first)).unwrap();
        assert!(
            is(&[first, second]),
            "and the earlier one was heard of late"
        );

        start_went(&root, ONE, Some(second), true).unwrap();
        assert!(is(&[second]), "it was stopped as it started");
        start_went(&root, ONE, Some(third), false).unwrap();
        assert!(is(&[second]), "its next start failed");
        start_went(&root, ONE, Some(third), true).unwrap();
        assert!(!is(&[second]), "it was started again");

        stopped(&root, ONE, None).unwrap();
        assert!(is(&[third]), "a run that is not known is no earlier one");
    }

    #[test]
    fn a_closed_chat_is_the_homes_no_more_and_was_stopped() {
        let (_dir, root) = project();
        let in_run = HomeChat {
            run: Some(RUNS[0].into()),
            ..chat(ONE, 7)
        };
        starting(&root, in_run).unwrap();
        began(&root, ONE, Some(RUNS[0]), None).unwrap();
        closed(&root, ONE, Some(RUNS[0])).unwrap();
        assert!(every(&root).unwrap().is_empty());
        assert!(is_stopped(&stops(&root).unwrap(), ONE, [Some(RUNS[0])]));
    }

    /// What is kept of a chat's stop goes once neither record names the chat, and no sooner.
    #[test]
    fn the_stops_of_chats_no_record_names_go_as_a_home_starts() {
        let (_dir, root) = project();
        starting(&root, chat(ONE, 7)).unwrap();
        began(&root, ONE, None, None).unwrap();
        let open = crate::reopen::Chat {
            number: Some(8),
            identity: crate::reopen::Identity {
                id: Some(TWO.into()),
                ..crate::reopen::Identity::default()
            },
            ..crate::reopen::Chat::default()
        };
        let record = crate::reopen::Record {
            chats: vec![open],
            ..crate::reopen::Record::default()
        };
        crate::reopen::write(&root, &record).unwrap();
        let other = |at: usize| format!("01K6W0RKER000000000000{at:04}");
        for id in [ONE, TWO, &other(0)] {
            stopped(&root, id, Some(RUNS[0])).unwrap();
        }
        let kept = || stops(&root).unwrap().into_keys().collect::<Vec<_>>();
        assert_eq!(kept().len(), 3);
        settle(&root, &HashSet::new()).unwrap();
        assert_eq!(kept(), [ONE, TWO]);

        for at in 0..MOST_STOPPED {
            stopped(&root, &other(at), None).unwrap();
        }
        assert!(kept().len() <= MOST_STOPPED, "nor do they pile up");
        assert!(kept().contains(&ONE.to_owned()) && kept().contains(&TWO.to_owned()));
        assert!(kept().contains(&other(MOST_STOPPED - 1)));
    }

    #[test]
    fn as_a_home_starts_what_is_over_goes_and_what_may_come_back_stays() {
        const CLOSED: &str = "01K6W0RKER000000000000000C";
        const RUNS: &str = "01K6W0RKER000000000000000D";
        const HERE: &str = "01K6W0RKER000000000000000E";
        let (_dir, root) = project();
        // Of a home that is gone: this process, started at another time.
        let gone = Some(Process {
            pid: std::process::id(),
            started: Some("1".into()),
            boot: None,
        });
        let here = Some(Process::running(std::process::id()));
        for (id, number, home) in [
            (ONE, 1, gone.clone()),
            (TWO, 2, gone.clone()),
            (CLOSED, 3, gone.clone()),
            (RUNS, 4, gone),
            (HERE, 5, here),
        ] {
            let chat = HomeChat {
                home,
                ..chat(id, number)
            };
            starting(&root, chat).unwrap();
        }
        began(&root, ONE, None, None).unwrap();
        began(&root, CLOSED, None, None).unwrap();
        let closed = chatrecords::ChatRecord {
            number: 3,
            id: CLOSED.into(),
            title: "chat".into(),
            started: "2026-12-30T00:00:00Z".into(),
            ended: "2026-12-30T01:00:00Z".into(),
            started_by: chatrecords::StartedBy::Person,
            place: "alpha".into(),
            earlier: Vec::new(),
            chat: None,
        };
        chatrecords::keep(&root, &closed).unwrap();

        settle(&root, &HashSet::from([RUNS.to_owned()])).unwrap();

        let kept: Vec<_> = every(&root).unwrap().iter().map(|one| one.number).collect();
        assert_eq!(kept, [1, 4, 5]);

        std::fs::write(chatrecords::path(&root), "not json").unwrap();
        let before = std::fs::read_to_string(path(&root)).unwrap();
        assert!(settle(&root, &HashSet::new()).is_err());
        assert_eq!(std::fs::read_to_string(path(&root)).unwrap(), before);
    }

    #[test]
    fn a_chat_whose_number_is_anothers_is_not_kept_and_the_file_still_reads() {
        let (_dir, root) = project();
        starting(&root, chat(ONE, 7)).unwrap();

        let why = starting(&root, chat(TWO, 7)).unwrap_err();

        assert!(why.contains("chat 7 is another chat"), "{why}");
        let kept = every(&root).unwrap();
        assert_eq!((kept.len(), kept[0].id.as_str()), (1, ONE));
        starting(&root, chat(TWO, 8)).unwrap();
    }

    /// Closed in the window while no host was there to hear it: the home's file names it still.
    #[test]
    fn a_chat_that_was_closed_is_not_taken_back_and_may_end() {
        let (_dir, root) = project();
        starting(&root, chat(ONE, 7)).unwrap();
        starting(&root, chat(TWO, 8)).unwrap();
        let closed = |id: &str, number| chatrecords::ChatRecord {
            number,
            id: id.into(),
            title: "chat".into(),
            started: "2026-12-30T00:00:00Z".into(),
            ended: "2026-12-30T01:00:00Z".into(),
            started_by: chatrecords::StartedBy::Person,
            place: "alpha".into(),
            earlier: Vec::new(),
            chat: None,
        };
        // Chat 8's entry is of when it had another number: it was started again since.
        chatrecords::keep_all(&root, &[closed(ONE, 7), closed(TWO, 3)]).unwrap();

        let record = crate::reopen::Record::default();
        let back = to_take_back(&root, &record, &[], |_| true).unwrap();
        let back: Vec<_> = back.iter().map(|chat| chat.number).collect();
        assert_eq!(back, [Some(8)]);
        let may_end = may_end(&root).unwrap();
        assert!(may_end(ONE) && !may_end(TWO));
    }

    /// Any of them may be closed: none is taken back, none ends, and what is said names the file.
    #[test]
    fn where_the_closed_chats_cannot_be_read_none_is_taken_back_and_none_may_end() {
        let (_dir, root) = project();
        let closed = chatrecords::path(&root);
        std::fs::create_dir_all(closed.parent().unwrap()).unwrap();
        std::fs::write(&closed, "not json").unwrap();
        let record = crate::reopen::Record::default();
        assert!(
            to_take_back(&root, &record, &[], |_| true)
                .unwrap()
                .is_empty(),
            "the home started none, so nothing is in doubt"
        );
        starting(&root, chat(ONE, 7)).unwrap();

        let why = to_take_back(&root, &record, &[], |_| true).unwrap_err();
        assert!(why.contains("closed.json"), "{why}");
        let why = may_end(&root).err().expect("none may end");
        assert!(why.contains("closed.json"), "{why}");
    }

    #[test]
    fn a_chat_dropped_as_the_project_opens_is_not_taken_back() {
        let (_dir, root) = project();
        starting(&root, chat(ONE, 7)).unwrap();
        starting(&root, chat(TWO, 8)).unwrap();
        let dropped = [chat(ONE, 7).as_open(&root)];

        let record = crate::reopen::Record::default();
        let back = to_take_back(&root, &record, &dropped, |_| true).unwrap();

        let back: Vec<_> = back.iter().map(|chat| chat.number).collect();
        assert_eq!(back, [Some(8)]);
    }

    #[test]
    fn what_the_last_host_noted_of_a_chat_is_kept_where_its_entry_has_no_process() {
        let (_dir, root) = project();
        let next = HomeChat {
            run: Some("next".into()),
            ..chat(ONE, 7)
        };
        starting(&root, next).unwrap();
        let noted = |pid| Process {
            pid,
            started: Some("1000".into()),
            boot: Some("this".into()),
        };

        ran_as(&root, ONE, Some("first"), noted(30)).unwrap();
        ran_as(&root, TWO, Some("next"), noted(30)).unwrap();
        assert_eq!(every(&root).unwrap()[0].process, None, "another run's");

        ran_as(&root, ONE, Some("next"), noted(30)).unwrap();
        ran_as(&root, ONE, Some("next"), noted(31)).unwrap();
        let kept = every(&root).unwrap();
        assert_eq!(kept.len(), 1, "nothing is dropped or added");
        assert_eq!((kept[0].began, &kept[0].process), (true, &Some(noted(30))));
    }

    #[test]
    fn a_process_given_the_number_again_is_not_the_one_kept() {
        let kept = Process {
            pid: 30,
            started: Some("1000".into()),
            boot: Some("this".into()),
        };
        let this = Some("this");
        assert_eq!(kept.is_the_one(Some("1000"), this), Some(true));
        assert_eq!(kept.is_the_one(Some("1001"), this), Some(false));
        assert_eq!(kept.is_the_one(Some("1000"), Some("next")), Some(false));
        assert_eq!(kept.is_the_one(None, this), None);
        assert_eq!(kept.is_the_one(Some("1000"), None), None);
        let unknown = Process {
            started: None,
            ..kept
        };
        assert_eq!(unknown.is_the_one(Some("1000"), this), None);
        assert_eq!(unknown.is_the_one(None, Some("next")), Some(false));
        let own = Process::running(std::process::id());
        assert_eq!(own.runs_now(), Some(true));
    }

    #[cfg(unix)]
    #[test]
    fn a_chat_about_to_start_is_kept_with_the_process_of_its_home() {
        use purlis_session_protocol::session::{ProgramKind, RunSandbox};
        let starts = purlis_host::ChatAtHome {
            id: ONE.into(),
            number: 7,
            run: None,
            kind: ProgramKind::Harness,
            harness: None,
            profile: None,
            workspace: None,
            persona: None,
            cwd: None,
            sandbox: RunSandbox::Off,
            without_sandbox: false,
            conversation: None,
        };

        let kept = HomeChat::of(&starts);

        let own = std::process::id();
        assert_eq!(kept.home, Some(Process::running(own)));
        assert_eq!(kept.process, None);
    }

    #[test]
    fn a_chat_that_never_began_is_not_started_again() {
        let never = chat(ONE, 7);
        assert_eq!(never.may_start().unwrap_err(), "chat 7 never started");
    }

    #[test]
    fn a_chat_the_window_names_or_that_closed_is_not_the_homes_to_bring_back() {
        let chats: Vec<HomeChat> = [chat(ONE, 7), chat(TWO, 8)]
            .into_iter()
            .map(|chat| HomeChat {
                began: true,
                ..chat
            })
            .collect();
        let numbers =
            |open: Vec<&HomeChat>| -> Vec<u32> { open.iter().map(|chat| chat.number).collect() };
        assert_eq!(
            numbers(open_here(&chats, |id| id == ONE, |_| false, |_| true)),
            [8]
        );
        assert_eq!(
            numbers(open_here(&chats, |_| false, |id| id == TWO, |_| true)),
            [7]
        );
    }

    #[test]
    fn a_chat_whose_sandbox_is_missing_or_not_known_stays_the_homes_and_is_not_started() {
        for mark in ["", r#","sandbox":"some_day""#, r#","sandbox":null"#] {
            let (_dir, root) = project();
            written(
                &root,
                &format!(r#"{{"v":1,"chats":[{{"id":"{ONE}","number":7,"began":true{mark}}}]}}"#),
            );
            let chats = every(&root).unwrap();
            assert_eq!(chats.len(), 1, "{mark}");
            let why = chats[0].may_start().unwrap_err();
            assert!(why.contains("sandbox is not known"), "{mark}: {why}");
        }
    }

    #[test]
    fn a_file_that_does_not_read_is_refused_and_never_written_over() {
        let twice = format!(r#"{{"id":"{ONE}","number":7}}"#);
        for text in [
            "not json".to_owned(),
            r#"{"v":2,"chats":[]}"#.to_owned(),
            r#"{"v":1,"chats":[{"id":"../../x","number":7}]}"#.to_owned(),
            format!(r#"{{"v":1,"chats":[{twice},{twice}]}}"#),
        ] {
            let (_dir, root) = project();
            written(&root, &text);
            assert!(every(&root).is_err(), "{text}");
            assert!(starting(&root, chat(TWO, 8)).is_err(), "{text}");
            assert!(forget(&root, ONE, None).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(path(&root)).unwrap(), text);
        }
    }

    #[test]
    fn what_is_printed_of_a_chat_says_not_where_it_runs_or_as_whom() {
        let said = format!("{:?}", chat(ONE, 7));
        for word in ["alpha", "work", "claude"] {
            assert!(!said.contains(word), "{said}");
        }
        assert!(said.contains(ONE), "{said}");
    }
}
