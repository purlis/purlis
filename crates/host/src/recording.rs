// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The event log, and what is kept as a chat's program ends, written in the session host
//! (#2003): the binary's, built on the core, as [`crate::Compose`] is, so this crate links none
//! of it.
//!
//! **The host is the event log's one writer while chats run in it** (ADR 0066, ADR 0068). What
//! the window decides (the run a start begins, a person's grant, a kill switch line) reaches the
//! host as `record` ([`Record::record`]) and is written there; what a held project's hooks say
//! is recorded by the binary's hook channel ([`crate::Hear`]), on the thread that heard it. A
//! skill change the person makes at their terminal on an org's project (1.82, SK-11a) is the
//! one write a `terminal` link asks for ([`Record::audit_skill_change`]): it hands the host the
//! change, never an entry, and the binary composes the entry.
//!
//! **A program's end is kept here, window or no window** ([`Record::ended`]). The host is the
//! first to know a program ended and why: whether it ended by itself, or by the host's own
//! act (the kill switch, a quit, a stop, a close). It tells the binary at once, which records
//! the end of the chat's run in the log, drains what its hooks spooled, and, where no window
//! holds the project to decide it, ends the dispatch the chat worked as one that went without
//! its report.

use std::path::Path;

use purlis_session_protocol::session::{Exit, Pushed};

use crate::hostrecord::Started;

/// The host's own act that ended a program, where one did: the highest of them where several
/// did, in this order (ADR 0076 §2, D-1084-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stopped {
    /// **The lowest of them** (#7630, ADR 0076 as amended 2026-11-25): a hibernation ended it
    /// and dropped its engine, and any other act racing it wins, so a close, a stop, a quit or
    /// the kill switch is never read as a hibernation. Its end writes no `run.ended`: the run
    /// is `hibernated`, and the wake run's start supersedes it.
    Hibernated,
    /// A close forgot it, and ended it.
    Closed,
    /// A stop ended it, and kept it.
    Operator,
    /// A stop that the project's home carried out, which could not tell the chat that asked (#2226).
    Untold,
    /// The host ended every program as it stopped: the window quit.
    Quit,
    /// The kill switch.
    Killed,
}

/// A program the host ran has ended.
pub struct Ended<'a> {
    /// Where the project it ran in is on this machine.
    pub project_path: &'a Path,
    /// Its number in the project.
    pub number: u32,
    /// How it ended.
    pub exit: Exit,
    /// The host's own act that ended it, or `None` for a program that ended by itself.
    pub stopped: Option<Stopped>,
    /// Whether a window held the project as it ended, and so decides what its end moves.
    pub watched: bool,
}

/// Writes the event log, and keeps what a program's end leaves: the binary's (#2003).
pub trait Record: Send + Sync + 'static {
    /// Writes `entry`, one write the window decided, in the event log, durably: or why it is
    /// not, in a sentence.
    fn record(&self, entry: serde_json::Value) -> Result<(), String>;

    /// A program the host ran has ended ([`Ended`]): called once, as it ends, off the host's
    /// runtime.
    fn ended(&self, ended: &Ended<'_>);

    /// **A program the last host ran was left running when that host ended without ending it**
    /// (#2007): it was killed outright, or crashed. Its program is gone with that host's
    /// terminal, or has just been ended ([`crate::Run::end_what_was_left`]), and what its end
    /// leaves is kept here, as a crash's (ADR 0076: `host-crash`). Called once for each, before
    /// this host serves anyone, in the order they started. Nothing, for a binary that keeps no
    /// event log.
    fn left_by_its_last_host(&self, left: &Started) {
        let _ = left;
    }

    /// **Where this machine's event log ends now** (1.41, #3393): its device and the `seq` of
    /// its last line, 0 for none; or why there is no log to say it of.
    fn log_end(&self) -> Result<(String, u64), String> {
        Err(NO_LOG.into())
    }

    /// **Audits a skill change the person made at their terminal** (1.82, SK-11a, #6030): writes
    /// `change`, in the project at `project_path` (the folder itself, every link resolved), in
    /// the event log durably, saying the terminal made it, or says why not in a sentence. The
    /// binary composes the entry, and refuses a project with no controls to audit. Called off the
    /// host's runtime.
    fn audit_skill_change(
        &self,
        project_path: &Path,
        change: &purlis_session_protocol::session::SkillChangeAudit,
    ) -> Result<(), String> {
        let _ = (project_path, change);
        Err(NO_SKILL_AUDIT.into())
    }

    /// **Writes what a paired phone did in the event log** (#9758), durably, or says why not. Called
    /// off the host's runtime.
    fn phone(&self, event: &PhoneEvent<'_>) -> Result<(), String> {
        let _ = event;
        Err(NO_LOG.into())
    }

    /// **A reader of this machine's event log from `after`** (1.41, #3393): each of its lines
    /// after that `seq`, then each as it is written, as the session protocol pushes them. Called
    /// off the host's runtime.
    fn read_log(&self, after: u64) -> Result<Box<dyn ReadsLog>, String> {
        let _ = after;
        Err(NO_LOG.into())
    }
}

/// **What a paired phone did, or had done to it** (#9758, ADR 0136 §6): each names the phone by the
/// device id its keys proved, but for a pairing that paired none. The person is the home's owner, whose phone it is.
#[derive(Debug, Clone, Copy)]
pub enum PhoneEvent<'a> {
    /// It was taken out of the paired phones, by `by`.
    Removed { device: &'a str, by: RemovedBy },
    /// It was paired: the person typed the number it showed.
    Paired { device: &'a str },
    /// It linked, and may read what it is shown.
    Linked { device: &'a str },
    /// It began to watch the screen of the chat `chat`, in the run `run` (ADR 0139 §2). What it
    /// saw is nowhere.
    Watched {
        device: &'a str,
        chat: &'a str,
        run: &'a str,
    },
    /// It began to follow the conversation of the chat `chat`, in the run `run` (#10351). What it
    /// was sent is nowhere.
    Followed {
        device: &'a str,
        chat: &'a str,
        run: &'a str,
    },
    /// It asked for the action `action` of the kind `act`, which came to `outcome`: told once for
    /// each action, as it is first decided.
    Did {
        device: &'a str,
        action: &'a str,
        act: &'a str,
        /// The id of what it names, where the host knew it.
        on: Option<&'a str>,
        /// It started a chat this host cannot name, as one on a pool's runner is not.
        unnamed: bool,
        /// What an answer chose, as the host holds its ask, or that it was a stop.
        choice: Option<Choice>,
        outcome: &'a purlis_session_protocol::asks::AskOutcome,
        /// How many refusals of this phone before this one were not written.
        unwritten: u32,
    },
    /// An action it sent was refused before it was worked on. Nothing it said is here.
    Refused {
        device: &'a str,
        why: NotWorkedOn,
        /// How many refusals of this phone before this one were not written.
        unwritten: u32,
    },
    /// The person settled the new key it gave (ADR 0136 as amended 2026-12-26): `used`, it approves
    /// with that key from now on, and otherwise the key was dropped.
    KeySettled { device: &'a str, used: bool },
    /// Its old key's last day is over, and the key was deleted.
    KeyPastItsDay { device: &'a str },
    /// The new key it gave waited too long for the person, and was dropped.
    KeyWaitOver { device: &'a str },
    /// A pairing ended with no phone paired, after `tried` connections did not know its code.
    NotPaired { why: NotPaired, tried: u32 },
}

/// Who removed a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovedBy {
    Window,
    Terminal,
    ThePhone,
    /// It paired again, and its new record took this one's place.
    PairedAgain,
}

impl RemovedBy {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Terminal => "terminal",
            Self::ThePhone => "phone",
            Self::PairedAgain => "paired_again",
        }
    }
}

/// What an action of a phone chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Allow,
    Deny,
    Stop,
}

impl Choice {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Stop => "stop",
        }
    }
}

/// Why an action of a phone was refused before it was worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWorkedOn {
    /// It is no action this host knows.
    Unreadable,
    /// Its id is none.
    NoId,
    /// It names another phone than the one whose link it came on.
    AnotherPhone,
    /// It names another store of outcomes than this host's.
    AnotherStore,
    /// Its phone is paired no more.
    NotPaired,
    /// Its signature is not its phone's for it.
    Signature,
    /// This host holds no key its phone approves with.
    NoKey,
    /// It is not signed by the approval key this host holds.
    RetiredKey,
    /// It is signed by an old key past its last day.
    KeyPastItsDay,
}

impl NotWorkedOn {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::NoId => "no_id",
            Self::AnotherPhone => "another_phone",
            Self::AnotherStore => "another_store",
            Self::NotPaired => "not_paired",
            Self::Signature => "signature",
            Self::NoKey => "no_approval_key",
            Self::RetiredKey => "retired_key",
            Self::KeyPastItsDay => "key_past_its_day",
        }
    }
}

/// Why a pairing paired no phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotPaired {
    /// A connection did not know the code, which goes on: told once for each code.
    CodeNotKnown,
    CodeExpired,
    NotConfirmed,
    WrongNumber,
    PhoneLeft,
    Refused,
}

impl NotPaired {
    pub const fn word(self) -> &'static str {
        match self {
            Self::CodeNotKnown => "code_not_known",
            Self::CodeExpired => "code_expired",
            Self::NotConfirmed => "not_confirmed",
            Self::WrongNumber => "wrong_number",
            Self::PhoneLeft => "phone_left",
            Self::Refused => "refused",
        }
    }
}

/// What a host whose binary keeps no event log says when it is asked for its log.
const NO_LOG: &str = "this session host keeps no event log";

/// What a host whose binary keeps no event log says to a terminal's skill change.
const NO_SKILL_AUDIT: &str = "this session host keeps no event log, so the skill change was not \
                              audited";

/// **One reader of the host's own event log, from its cursor** (1.41, #3393): the binary's.
pub trait ReadsLog: Send + 'static {
    /// What was written since the last read, in order, each line once: each as
    /// [`Pushed::Event`], and a gap as [`Pushed::Missed`]. Never blocks on what is not written
    /// yet: nothing new is an empty answer.
    fn read(&mut self) -> Result<Vec<Pushed>, String>;
}

/// A host whose binary keeps no event log: every `record` is refused with a sentence, and a
/// program's end is kept nowhere.
pub struct RecordsNothing;

impl Record for RecordsNothing {
    fn record(&self, _entry: serde_json::Value) -> Result<(), String> {
        Err("this session host keeps no event log, so nothing was recorded".into())
    }

    fn ended(&self, _ended: &Ended<'_>) {}
}
