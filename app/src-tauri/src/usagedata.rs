// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Usage data in the app (#10706, spec #10702): the window's commands over
//! `purlis_core::usagedata`, which holds the rules, and the thread that keeps and sends.
//!
//! **The window's alone.** Its commands are on `WINDOW_ONLY`: whether this machine sends Usage data,
//! and what the person looked at, is theirs to say, never a chat's or a link's.
//!
//! **What was used today** (#10711) is told by the functions at the end, each called where the thing
//! really happens. What only an agent did is told as used, and never as the person's act: it makes
//! no day active.
//!
//! **No build has a recipient yet**, so a yes is refused, no thread starts, and nothing is kept or
//! sent (`purlis_core::usagedata::this_build`).

use purlis_core::usagedata::{
    self, Fact, Feature, Milestone, Outcome, Sends, Teller, UsageData, Used, used,
};

use crate::chats::{AgentStarted, InUse};
use crate::planes::{Held, PlaneId, Planes};

/// Whether this machine keeps and sends Usage data, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageDataSends {
    Yes,
    /// This build has nobody to send it to.
    NoRecipient,
    /// Not answered, or an answer purlis cannot read.
    NotAnswered,
    SaidNo,
    /// A yes, and `DO_NOT_TRACK` is set.
    DoNotTrack,
    /// A yes to another company, recipient or notice: the person is to be asked again.
    OtherTerms,
}

impl From<Sends> for UsageDataSends {
    fn from(sends: Sends) -> Self {
        match sends {
            Sends::Yes => Self::Yes,
            Sends::NoRecipient => Self::NoRecipient,
            Sends::NotAnswered => Self::NotAnswered,
            Sends::SaidNo => Self::SaidNo,
            Sends::DoNotTrack => Self::DoNotTrack,
            Sends::OtherTerms => Self::OtherTerms,
        }
    }
}

/// The person's answer, and what it was an answer to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataAnswer {
    pub yes: bool,
    /// The UTC day it was given, `YYYY-MM-DD`.
    pub day: String,
    /// The company, the recipient and the notice's version, or none where this build had none.
    pub terms: Option<UsageDataTerms>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataTerms {
    pub company: String,
    pub recipient: String,
    pub notice: u32,
}

/// What a no deleted. A yes deletes nothing: an empty list, and no error.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataDeleted {
    /// Every ID, oldest first. Kept nowhere, so this is the one time they are told.
    pub ids: Vec<String>,
    /// Why the list of what was sent is still on the disk, or none where it is gone too.
    pub sent_list_left: Option<String>,
}

/// What came of a send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageDataOutcome {
    Taken,
    /// The service did not take it, and it is not sent again.
    Refused,
    /// No answer came: it may have arrived, and what it held is sent again on another day.
    NoAnswer,
}

impl From<Outcome> for UsageDataOutcome {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Taken => Self::Taken,
            Outcome::Refused => Self::Refused,
            Outcome::NoAnswer => Self::NoAnswer,
        }
    }
}

/// One send, with exactly the bytes that left.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataSent {
    /// When it left, UTC, RFC 3339.
    pub at: String,
    /// The service it was sent to.
    pub to: String,
    pub bytes: String,
    pub outcome: UsageDataOutcome,
}

/// Usage data as this machine holds it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataStanding {
    pub sends: UsageDataSends,
    /// None while unanswered, which purlis reads as no.
    pub answer: Option<UsageDataAnswer>,
    /// This machine's random ID, while there is one.
    pub id: Option<String>,
    /// The IDs it had before, for as long as what was sent under them can exist.
    pub previous_ids: Vec<String>,
    /// Exactly what the next send holds, while something waits.
    pub waiting: Option<String>,
    /// Every send, newest first.
    pub sent: Vec<UsageDataSent>,
}

impl From<usagedata::Standing> for UsageDataStanding {
    fn from(held: usagedata::Standing) -> Self {
        Self {
            sends: held.sends.into(),
            answer: held.answer.map(|said| UsageDataAnswer {
                yes: said.yes,
                day: said.day.to_string(),
                terms: said.terms.map(|terms| UsageDataTerms {
                    company: terms.company,
                    recipient: terms.recipient,
                    notice: terms.notice,
                }),
            }),
            id: held.id.map(|id| id.to_string()),
            previous_ids: held.previous_ids.iter().map(ToString::to_string).collect(),
            waiting: held.waiting,
            sent: held
                .sent
                .into_iter()
                .rev()
                .map(|one| UsageDataSent {
                    at: one.at.to_string(),
                    to: one.to,
                    bytes: one.bytes,
                    outcome: one.outcome.into(),
                })
                .collect(),
        }
    }
}

/// Usage data as this machine and this build hold it, and the config home it is in.
fn here() -> Result<(std::path::PathBuf, UsageData), String> {
    let root = purlis_core::machine::config_root().ok_or_else(|| {
        "This machine has no config home, so purlis cannot keep your answer about Usage data."
            .to_owned()
    })?;
    let build = usagedata::this_build().map(|sending| sending.build);
    let data = usagedata::open(&root, build, purlis_core::updates::opted_out_here())
        .map_err(|err| format!("purlis could not open Usage data on this machine: {err}"))?;
    Ok((root, data))
}

/// What this machine holds of Usage data: the answer, what waits, and every send with its exact
/// bytes. The window's alone. On a blocking thread.
#[tauri::command]
#[specta::specta]
pub async fn usage_data() -> Result<UsageDataStanding, String> {
    crate::answer("usage_data", "reading Usage data", || {
        let (_, data) = here()?;
        data.standing(jiff::Timestamp::now())
            .map(Into::into)
            .map_err(|err| format!("purlis could not read Usage data on this machine: {err}"))
    })
    .await
}

/// Keeps the person's answer about Usage data. A yes is refused by a build that has nobody to send
/// it to. A no deletes everything of Usage data but what stops a repeat, and answers every ID it
/// deleted: kept nowhere, so this is the one time the window can offer them for Delete my data. It
/// answers them also where the sent list would not go, and says so. The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn answer_usage_data(yes: bool) -> Result<UsageDataDeleted, String> {
    crate::answer(
        "answer_usage_data",
        "keeping your answer about Usage data",
        move || {
            let (root, data) = here()?;
            usagedata::answer(&data, &root, yes, jiff::Timestamp::now())
                .map(|deleted| UsageDataDeleted {
                    ids: deleted.ids.iter().map(ToString::to_string).collect(),
                    sent_list_left: deleted.sent_list_left.map(|err| {
                        let list = purlis_core::machine::dir(&root)
                            .join(usagedata::DIR)
                            .join(usagedata::SENT_FILE);
                        // Not that purlis tries again: a build with no recipient never looks.
                        format!(
                            "purlis could not delete the list of what this machine sent: {err}. \
                             Delete {} yourself.",
                            list.display()
                        )
                    }),
                })
                .map_err(|err| format!("purlis could not keep your answer about Usage data: {err}"))
        },
    )
    .await
}

/// Starts the thread that keeps and sends, where this build has a recipient, and answers what
/// tells it a fact. Elsewhere nothing starts, and what is told goes nowhere.
pub fn teller() -> Teller {
    let Some(sending) = usagedata::this_build() else {
        return usagedata::to_no_one();
    };
    let Some(root) = purlis_core::machine::config_root() else {
        return usagedata::to_no_one();
    };
    let do_not_track = purlis_core::updates::opted_out_here();
    match usagedata::open(&root, Some(sending.build), do_not_track) {
        Ok(data) => usagedata::follow(data, &root, sending.carrier, usagedata::LOOK_EVERY),
        Err(why) => {
            tracing::warn!("purlis: Usage data is not kept or sent: {why}");
            usagedata::to_no_one()
        }
    }
}

/// **A chat's own hook reported**: where that was its answer, the milestone is told, at once.
pub(crate) fn heard(
    tell: &Teller,
    report: &purlis_core::hookwire::Report,
    conversation: Option<&str>,
) {
    if let Some(fact) = usagedata::answered(report, conversation) {
        tell(fact);
    }
}

/// **An agent of a chat started**: the first chat, and today's use of a new one. One that purlis
/// put back is no new use: the person has not turned to it yet.
pub(crate) fn agent_started(tell: &Teller, started: &AgentStarted) {
    tell(Fact::milestone(Milestone::FirstChatStarted));
    if !started.is_new {
        return;
    }
    if started.by_the_person {
        tell(Fact::PersonActed);
    }
    if let Some(chat) = &started.chat {
        chat_used(tell, chat);
    }
}

/// A chat was used today: its agent, and itself, or the runner it is on. A task is counted as one,
/// where it is given, and never as a chat too.
fn chat_used(tell: &Teller, chat: &InUse) {
    tell(Fact::Used(Used::Agent(usagedata::agent(chat.harness))));
    if !chat.is_a_task {
        tell(used(Feature::Chats, &chat.id));
    }
    if chat.on_a_runner {
        tell(used(Feature::RemoteRunners, &chat.id));
    }
}

impl Held {
    /// **The person sent chat `session` a line**, from its pane or a phone. In their own shell it is
    /// their act, and no chat.
    pub(crate) fn person_used_chat(&self, session: u32) {
        let tell = self.usage_teller();
        tell(Fact::PersonActed);
        if let Some(chat) = self.chats().in_use(session) {
            chat_used(tell, &chat);
        }
    }

    /// **The person reached chat `session` from their phone**: a chat started, a message the chat
    /// took, or an ask answered there. Reading on the phone is not told, since a phone left on
    /// a screen reads by itself.
    pub(crate) fn a_phone_reached(&self, session: u32) {
        let tell = self.usage_teller();
        tell(Fact::PersonActed);
        if let Some(chat) = self.chats().in_use(session) {
            tell(used(Feature::Phone, &chat.id));
        }
    }

    /// The person answered an ask in the window.
    pub(crate) fn person_answered_an_ask(&self) {
        (self.usage_teller())(Fact::PersonActed);
    }

    /// Task `id`'s chat started.
    pub(crate) fn a_task_was_given(&self, id: &str) {
        let tell = self.usage_teller();
        tell(Fact::milestone(Milestone::FirstTaskDispatched));
        tell(used(Feature::Tasks, id));
    }

    /// Chat `session` did something in its browser `program`.
    pub(crate) fn a_chat_browsed(&self, session: u32, program: &str) {
        if self.chats().is_a_persons(session) {
            (self.usage_teller())(used(Feature::Browser, program));
        }
    }

    /// The person opened browser `program`, sent it somewhere or took it over.
    pub(crate) fn person_browsed(&self, program: &str) {
        let tell = self.usage_teller();
        tell(Fact::PersonActed);
        tell(used(Feature::Browser, program));
    }

    /// Run `run` of a skill opened in chat `session`.
    pub(crate) fn a_skill_ran(&self, session: u32, run: &str) {
        if self.chats().is_a_persons(session) {
            (self.usage_teller())(used(Feature::Skills, run));
        }
    }
}

/// **The person looks at changes**: a comparison's tab came in front of them.
/// `what` names the branch, for telling one from another today: a digest of it is all
/// that is kept, on this machine alone. The window tells it, since the tab also reads again by
/// itself as the branch moves. The window's alone.
#[tauri::command]
#[specta::specta]
pub fn changes_looked_at(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    what: String,
) -> Result<(), String> {
    looked_at(&*planes.held(&plane)?, &what);
    Ok(())
}

pub(crate) fn looked_at(held: &Held, what: &str) {
    let tell = held.usage_teller();
    tell(Fact::PersonActed);
    let what = format!("{}\0{what}", held.root().display());
    tell(used(Feature::ChangeReview, &what));
}
