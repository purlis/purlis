// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the window asks the event log's one writer to write** (#2003): one [`Entry`] for each
//! kind of write the window makes, applied by the [`Recorder`] that holds the log
//! ([`Recorder::apply`]).
//!
//! **One writer per device** (ADR 0066, ADR 0068): the window, or, with chats in the session
//! host, the host. While chats run in the host the window opens no log at all; what it decided
//! (the run a start begins, a person's grant, what the board made of a hook line) travels to the
//! host as an `Entry` and is written there, by the same code the window's own path runs. So the
//! two paths write the same events, and never both.
//!
//! An entry names a chat by its project and number, or by its ids where the window holds them,
//! never by anything a chat sent: the window composes each one from its own state, as it
//! composed the call it stands for.

use std::io;
use std::path::PathBuf;
use std::time::Instant;

use super::{Attributes, Began, Event, Followed, HeldTrust, Recorder, RunOf};

/// One write the window asks of the event log, as it travels to the log's writer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "entry", rename_all = "snake_case")]
pub enum Entry {
    /// A state hook's line, with what the board made of its conversation and, for a run a
    /// `/clear` begins, that run's id ([`Recorder::report_with`]).
    Report {
        plane: PathBuf,
        report: crate::hookwire::Report,
        followed: Followed,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        begun: Option<String>,
    },
    /// A tool hook's line ([`Recorder::tool`]), timed as the writer takes it.
    Tool {
        plane: PathBuf,
        call: crate::hookwire::ToolCall,
    },
    /// A commit purlis's git hook refused, of chat `chat` ([`Recorder::refused`]).
    Refused { plane: PathBuf, chat: u32 },
    /// The run a start begins ([`Recorder::begin`]), or, `held`, the run of a start the window
    /// may still put aside, whose `run.started` waits for its [`Entry::Begun`]
    /// ([`Recorder::begin_held`], #2250).
    Begin {
        plane: PathBuf,
        number: u32,
        chat: String,
        run: String,
        cause: Began,
        attributes: Attributes,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        held: bool,
        /// The trust event held with a `held` run, written just before its `run.started`
        /// (#2252).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trust: Option<Box<HeldTrust>>,
    },
    /// The start whose run was held goes on: its `run.started` is written now
    /// ([`Recorder::begun`]).
    Begun { plane: PathBuf, number: u32 },
    /// **Chat `number`'s run is replaced at once** (ADR 0076 §2, ADR 0067 as amended
    /// 2026-10-16, Q247): a restart for project settings, told just before the window closes
    /// it. Its run ends `completed` for `superseded` here, sub-agents and all, so the close
    /// that follows ends nothing more ([`Recorder::end_run_with`]).
    Superseded { plane: PathBuf, number: u32 },
    /// The start whose run was held was put aside: its run is never said, and what its program
    /// still sends is of no run ([`Recorder::taken_back`], #2252).
    TakenBack { plane: PathBuf, number: u32 },
    /// What a start decided about a chat's sandbox, under the run it begins
    /// ([`Recorder::trust`]): its kind and body as the window composed them.
    Trust {
        chat: String,
        run: String,
        kind: String,
        body: serde_json::Value,
    },
    /// A person's act the log audits (a sandbox or dispatch grant, a proposed change applied),
    /// under chat `number` where it came from one: its kind and body as the window composed
    /// them ([`Recorder::sandbox_grant`], [`Recorder::dispatch_grant`],
    /// [`Recorder::proposed_applied`]).
    Audited {
        plane: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        kind: String,
        body: serde_json::Value,
    },
    /// **A human edit** the operator made from the window (ADR 0084 §8), under chat `number` where
    /// a chat works in the folder ([`Recorder::human_edit`]).
    HumanEdit {
        plane: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        edit: crate::humanedit::HumanEdit,
    },
    /// A line the window wrote in the kill switch's journal ([`Recorder::kill_switch_wrote`]):
    /// or, on a runner, its desktop over its link, whose device id it names (#2051).
    KillSwitchWrote {
        line: crate::halt::Entry,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
    },
    /// The kill switch's journal, read again ([`Recorder::kill_switch_read`]).
    KillSwitchRead,
    /// **What a paired phone did, or had done to it** (#9758, ADR 0136 §6), as one of
    /// [`PHONE_KINDS`]: composed by the host from the keys the phone's link proved.
    Phone {
        kind: String,
        body: serde_json::Value,
    },
    /// Use skill…, or a prompt purlis filled in (#5186), typed a skill into chat `number`, unsent (SK-12): the run a prompt that
    /// shows it was sent opens ([`Recorder::skill_typed`]). Nothing is written until then.
    SkillTyped {
        plane: PathBuf,
        number: u32,
        typed: crate::skillspan::Typed,
    },
    /// A curation action or a trigger put a prompt in chat `number`, unsent (SK-20): the runs
    /// the turn it is sent in opens are theirs ([`Recorder::skill_prompted`]). Nothing is
    /// written until then.
    SkillPrompted {
        plane: PathBuf,
        number: u32,
        prompted: crate::skillspan::Prompted,
    },
    /// Chat `number`'s start asked a router extension which of its skills to hide (SK-15b): its
    /// routing record, under its run ([`Recorder::skill_routed`]).
    SkillRouted {
        plane: PathBuf,
        number: u32,
        record: crate::skills::router::Record,
    },
    /// What the window said of a browser (#2293): who drives it, that someone typed into it,
    /// or that it was handed to a chat, under chat `number` where it is a chat's
    /// ([`Recorder::browser`]).
    Browser {
        plane: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        said: super::browsing::Said,
    },
    /// A step of a question of task `number`'s ([`Recorder::question`], #4557): metadata alone.
    Question {
        plane: PathBuf,
        number: u32,
        step: super::questions::Step,
    },
    /// A step of a Secret ask of chat `number`'s, or of a chat's start where none
    /// ([`Recorder::secret_ask`], #5078): counts and closed words alone.
    SecretAsk {
        plane: PathBuf,
        number: Option<u32>,
        step: super::secretasks::Step,
    },
    /// A stop of chat `number`'s, or of no chat where none: a block, a hold, a loop pause or
    /// an answer to an ask ([`Recorder::stop`]).
    Stop {
        plane: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        stop: super::stops::Stop,
    },
}

impl Entry {
    /// The chat this entry is a hook line of, by its number, where it is one: whose hook spool
    /// the writer looks at next.
    pub fn hook_line_of(&self) -> Option<u32> {
        match self {
            Entry::Report { report, .. } => Some(report.chat),
            Entry::Tool { call, .. } => Some(call.chat),
            Entry::Refused { chat, .. } => Some(*chat),
            _ => None,
        }
    }
}

impl Recorder {
    /// **Writes `entry`**, as the call it stands for writes it, and answers the events written,
    /// in order. Not yet durable: the caller makes them so ([`Recorder::durable`]) outside the
    /// lock it holds this under, as a live hook line's writer does, so lines written at once
    /// share one `fsync`. The writes that audit a person's act are made durable here, as their
    /// own calls make them.
    pub fn apply(&mut self, entry: Entry) -> io::Result<Vec<Event>> {
        let one = |event: io::Result<Event>| event.map(|event| vec![event]);
        match entry {
            Entry::Report {
                plane,
                report,
                followed,
                begun,
            } => one(self.report_with(&plane, &report, followed, begun.as_deref())),
            Entry::Tool { plane, call } => self.tool_spooled(&plane, &call, Instant::now(), None),
            Entry::Refused { plane, chat } => one(self.refused(&plane, chat)),
            Entry::Begin {
                plane,
                number,
                chat,
                run,
                cause,
                attributes,
                held,
                trust,
            } => {
                held_trust(held, trust.as_deref())?;
                let run = RunOf {
                    chat: &chat,
                    run: &run,
                };
                if held {
                    self.begin_held(
                        &plane,
                        number,
                        run,
                        cause,
                        &attributes,
                        trust.map(|trust| *trust),
                    );
                    Ok(Vec::new())
                } else {
                    one(self.begin(&plane, number, run, cause, &attributes))
                }
            }
            Entry::Begun { plane, number } => Ok(self.begun(&plane, number)?.into_iter().collect()),
            Entry::Superseded { plane, number } => self.end_run_with(
                &plane,
                number,
                crate::state::run::RunState::Completed,
                crate::state::run::Cause::Superseded,
            ),
            Entry::TakenBack { plane, number } => {
                self.taken_back(&plane, number);
                Ok(Vec::new())
            }
            Entry::Trust {
                chat,
                run,
                kind,
                body,
            } => one(trust_kind(&kind).and_then(|()| {
                self.trust_said(
                    RunOf {
                        chat: &chat,
                        run: &run,
                    },
                    &kind,
                    body,
                )
            })),
            Entry::Audited {
                plane,
                number,
                kind,
                body,
            } => one(audited_kind(&kind).and_then(|()| self.audited(&plane, number, &kind, body))),
            Entry::HumanEdit {
                plane,
                number,
                edit,
            } => one(self.human_edit(&plane, number, &edit)),
            Entry::KillSwitchWrote { line, device } => {
                let config = self.config()?;
                self.kill_switch_wrote_by(line, device.as_deref(), &config)
            }
            Entry::KillSwitchRead => {
                let config = self.config()?;
                self.kill_switch_read(&config)
            }
            Entry::Phone { kind, body } => one(self.phone(&kind, body)),
            Entry::Browser {
                plane,
                number,
                said,
            } => one(self.browser(&plane, number, &said)),
            Entry::Question {
                plane,
                number,
                step,
            } => one(self.question(&plane, number, step)),
            Entry::SecretAsk {
                plane,
                number,
                step,
            } => one(self.secret_ask(&plane, number, step)),
            Entry::Stop {
                plane,
                number,
                stop,
            } => one(self.stop(&plane, number, &stop)),
            Entry::SkillTyped {
                plane,
                number,
                typed,
            } => {
                self.skill_typed(&plane, number, typed);
                Ok(Vec::new())
            }
            Entry::SkillPrompted {
                plane,
                number,
                prompted,
            } => {
                self.skill_prompted(&plane, number, prompted);
                Ok(Vec::new())
            }
            Entry::SkillRouted {
                plane,
                number,
                record,
            } => self
                .skill_routed(&plane, number, &record)
                .map(|event| event.into_iter().collect()),
        }
    }

    /// The machine store this recorder read its device id from, where it was opened from one
    /// ([`Recorder::open_in`]): where the kill switch's journal is.
    fn config(&self) -> io::Result<PathBuf> {
        self.config.clone().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "this event log was opened without the machine store the kill switch's journal \
                 is in",
            )
        })
    }
}

/// The kinds of event a paired phone has (#9758): it was paired (#9760), linked, was removed,
/// watched a chat's screen (#9918), followed its conversation (#10351), did something, or was refused before it did; its
/// new key was settled by the person or waited too long, or its old one was past its last day (ADR
/// 0136 as amended 2026-12-26); and that of a pairing that paired none.
pub(super) const PHONE_KINDS: [&str; 11] = [
    "phone.paired",
    "phone.linked",
    "phone.removed",
    "phone.watched",
    "phone.followed",
    "phone.acted",
    "phone.refused",
    "phone.key_settled",
    "phone.key_past_its_day",
    "phone.key_wait_over",
    "phone.not_paired",
];

/// What a trust or audited entry may be written as: one of the log's `trust.` kinds (a sandbox
/// decision, a person's grant or revoke, an applied change), never any other.
fn trust_kind(kind: &str) -> io::Result<()> {
    let trust = kind.strip_prefix(TRUST).is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_')
    });
    if trust {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{kind:?} is not a kind of trust event, so nothing was written"),
        ))
    }
}

/// What an audited entry may be written as: a [`trust_kind`], one of the three skill changes an
/// org's project audits (SK-11, [`crate::skills::source::policy`]), a chat's build outputs
/// cleared while disk was low ([`crate::outputscleared`]), a runner's own clearing
/// ([`crate::sweep::CLEARED_KIND`], #10748), an idle project's caches cleared
/// ([`crate::sweep::CACHES_CLEARED_KIND`], #10751), a branch folder it removed
/// ([`crate::sweep::FOLDER_GONE_KIND`], #10328), or a repo separated from the folder it was added
/// from, or left as it was (`crate::separate`, #11235), never any other.
fn audited_kind(kind: &str) -> io::Result<()> {
    use crate::skills::source::policy::{INSTALL_KIND, REMOVE_KIND, UPDATE_KIND};
    if [
        INSTALL_KIND,
        UPDATE_KIND,
        REMOVE_KIND,
        crate::outputscleared::KIND,
        crate::sweep::CLEARED_KIND,
        crate::sweep::CACHES_CLEARED_KIND,
        crate::sweep::FOLDER_GONE_KIND,
        #[cfg(unix)]
        crate::separate::SEPARATED_KIND,
        #[cfg(unix)]
        crate::separate::LEFT_KIND,
    ]
    .contains(&kind)
    {
        return Ok(());
    }
    trust_kind(kind)
}

/// What a [`Entry::Begin`] may hold with its run: only the sandbox coming back on, and only
/// with a run that is `held` (#2252).
fn held_trust(held: bool, trust: Option<&HeldTrust>) -> io::Result<()> {
    let Some(trust) = trust else {
        return Ok(());
    };
    let refused = |why: String| Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    if !held {
        return refused(
            "a trust event is held only with a run that is held, so nothing was written".into(),
        );
    }
    let back_on = crate::sandbox::Change::On.kind();
    if trust.kind() != back_on {
        return refused(format!(
            "{:?} is not held with a run, only {back_on:?} is, so nothing was written",
            trust.kind()
        ));
    }
    Ok(())
}

/// Where every trust event's kind begins (ADR 0075's registry).
const TRUST: &str = "trust.";

#[cfg(test)]
mod tests;
