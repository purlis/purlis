// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Usage data on the iPhone** (#10713, spec #10702; ADR 0083 as amended 2026-12-27 and
//! 2027-01-01): what the app hands `purlis-usage-data`, the crate that decides what is kept, what
//! is due and what the bytes are, here as on the computer.
//!
//! - **The phone answers and sends for itself.** Nothing here reaches the computer or is told by
//!   it: the answer, the ID, what waits and the sent list are files in a folder of the app's own,
//!   and it all works with no computer in reach.
//! - **It reaches nothing.** A due send is handed to Swift's [`UsageCarrier`], which carries it with
//!   the system's HTTP client.
//! - **It tells only what the phone sees** ([`Did`], from [`crate::client`]): what the person did
//!   here and the computer took. No milestone and no blocked setup step: the phone cannot know
//!   whether a first time came before, so at a yes all count as passed.
//! - **Only a device's release build that was given a key can send** ([`made_with`]). In any other
//!   there is nobody to send to, so it does not ask, and no yes is kept.

use std::sync::{Arc, Mutex, PoisonError};
use std::{io, path::PathBuf};

use purlis_usage_data::posthog::PostHog;
use purlis_usage_data::{
    About, Agent, Build, Carried, Carrier, Channel, Device, Fact, Feature, Host, Milestone, Os,
    Outcome, Request, Screen, Sends, Stuck, Terms, Thing, Timestamp, UsageData, Used,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// The key this build was given as it was compiled. `purlis-usage-data`'s build script refuses one
/// while the privacy notice is unfinished, for this app as for the computer's.
const KEY: Option<&str> = option_env!("PURLIS_USAGE_DATA_KEY");

/// Whether this library is an iPhone's own, in a release's profile: never a simulator's, a test's
/// or a debug build's.
const IS_A_DEVICES: bool = cfg!(all(
    target_os = "ios",
    not(target_abi = "sim"),
    not(debug_assertions),
    not(test)
));

/// **Carries one request to where it names**, with the system's HTTP client, and answers the status
/// it was answered with, or none where no answer came.
#[uniffi::export(with_foreign)]
pub trait UsageCarrier: Send + Sync {
    fn carry(&self, request: UsageRequest) -> Option<u16>;
}

/// What a send is, as it leaves.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UsageRequest {
    pub url: String,
    pub headers: Vec<UsageHeader>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UsageHeader {
    pub name: String,
    pub value: String,
}

/// **What the person did on this phone**, once the computer took it. What purlis shows by itself is
/// never one.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Did {
    /// Something that uses no chat, as the computer counts it too: an ask answered, a chat stopped, a
    /// mark made.
    Acted,
    /// Started the chat `chat`, or sent it a message. `agent` is its harness as the computer calls it, where it
    /// says; a task is no chat of the person's.
    UsedAChat {
        chat: String,
        agent: Option<String>,
        is_a_task: bool,
    },
}

impl std::fmt::Debug for Did {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Acted => "Acted",
            Self::UsedAChat { .. } => "UsedAChat",
        })
    }
}

/// Why an answer was not kept, or what is held not read, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum UsageDataError {
    #[error("{why}")]
    Failed { why: String },
}

impl UsageDataError {
    fn of(what: &str, why: impl std::fmt::Display) -> Self {
        Self::Failed {
            why: format!("purlis could not {what} on this iPhone: {why}"),
        }
    }
}

/// What a build given `key` sends to, and what its events say of it. `ships` is whether it is a
/// release for a device; `version` is the app's, and `os_version` iOS's main one.
fn made_with(
    key: Option<&str>,
    ships: bool,
    version: &str,
    os_version: Option<u16>,
) -> Option<Build> {
    if !ships {
        return None;
    }
    Some(Build {
        recipient: Arc::new(PostHog::with_key(key?)?),
        about: About {
            version: version.parse().ok()?,
            channel: Channel::Stable,
            os: Os::Ios,
            os_version,
            device: Device::Phone,
            internal: false,
        },
    })
}

/// 128 bits from the system.
fn random() -> io::Result<u128> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|why| io::Error::other(why.to_string()))?;
    Ok(u128::from_be_bytes(bytes))
}

/// **Usage data on this phone**, kept in a folder of its own.
#[derive(uniffi::Object)]
pub struct PhoneUsageData {
    build: Option<Build>,
    data: UsageData,
    /// The sample the question shows, made once: it is made on the disk.
    sample: Mutex<Option<String>>,
}

#[uniffi::export]
impl PhoneUsageData {
    /// Usage data as `folder` holds it, which is there and is this app's alone. `is_release` is
    /// whether the app itself was made to be released; the Rust it calls says so for itself too.
    #[uniffi::constructor]
    pub fn new(
        folder: String,
        version: String,
        os_version: Option<u16>,
        is_release: bool,
    ) -> Arc<Self> {
        let build = made_with(KEY, IS_A_DEVICES && is_release, &version, os_version);
        Arc::new(Self::with(folder.into(), build))
    }

    /// **What this phone holds of it**, in JSON, as the page reads it (`UsageDataStanding` in the
    /// window's `bindings.ts`): the answer, the IDs, what waits, each send with its exact bytes, and
    /// what there is to ask.
    pub fn standing(&self) -> Result<String, UsageDataError> {
        self.standing_at(Timestamp::now())
    }

    /// **Keeps the person's answer**, and answers what a no deleted, in JSON (`UsageDataDeleted`):
    /// every ID, which are kept nowhere, so it is the one time they are told.
    pub fn answer(&self, yes: bool) -> Result<String, UsageDataError> {
        self.answer_at(yes, Timestamp::now())
    }

    /// The person did `did`. Kept only under a standing yes, and nothing waits on whether it was.
    pub fn told(&self, did: Did) {
        self.told_at(did, Timestamp::now());
    }

    /// The person opened a comparison. `what` names the branch, for telling one from another today: a
    /// digest of it is all that is kept.
    pub fn looked_at_changes(&self, what: String) {
        let facts = [Fact::PersonActed, used(Feature::ChangeReview, &what)];
        self.record(&facts, Timestamp::now());
    }

    /// The person got stuck on `screen` in the way `stuck`, in the page's words. One that is on
    /// neither list is dropped.
    pub fn got_stuck(&self, screen: String, stuck: String) {
        if let Some(fact) = stuck_on(&screen, &stuck) {
            self.record(&[fact], Timestamp::now());
        }
    }

    /// **Sends what is due, if anything is**, by `carrier`. It blocks for as long as the carrier
    /// does and holds nothing, so an answer given meanwhile is kept at once. To be called as the app
    /// comes to the front, and every [`look_every_seconds`] while it is there.
    pub fn send_due(&self, carrier: Arc<dyn UsageCarrier>) {
        // What fails is tried again at the next look. Nothing of it is anything a person could do.
        let _ = self.send_due_at(&BySwift(carrier), Timestamp::now());
    }
}

/// How often to look for a due send while the app is in front.
#[uniffi::export]
pub fn look_every_seconds() -> u64 {
    purlis_usage_data::LOOK_EVERY.as_secs()
}

struct BySwift(Arc<dyn UsageCarrier>);

impl Carrier for BySwift {
    fn carry(&self, request: &Request) -> Carried {
        let headers = request.headers.iter().map(|(name, value)| UsageHeader {
            name: name.clone(),
            value: value.clone(),
        });
        let request = UsageRequest {
            url: request.url.clone(),
            headers: headers.collect(),
            body: request.body.clone(),
        };
        self.0
            .carry(request)
            .map_or(Carried::NoAnswer, Carried::Answered)
    }
}

/// `screen` and `stuck` as a fact, where each is a word of its list.
fn stuck_on(screen: &str, stuck: &str) -> Option<Fact> {
    let screen: Screen = serde_json::from_value(screen.into()).ok()?;
    let stuck: Stuck = serde_json::from_value(stuck.into()).ok()?;
    Some(Fact::Stuck(screen, stuck))
}

/// Which thing of `feature` has the id `id`: a number that only tells it from another here.
fn used(feature: Feature, id: &str) -> Fact {
    let digest: [u8; 32] = Sha256::digest(id.as_bytes()).into();
    let mut first = [0; 8];
    first.copy_from_slice(&digest[..8]);
    Fact::Used(Used::Feature(feature, Thing(u64::from_be_bytes(first))))
}

/// The agent the computer calls `title`. The name of one purlis does not ship is dropped here.
fn agent(title: &str) -> Fact {
    Fact::Used(Used::Agent(match title {
        "Claude Code" => Agent::ClaudeCode,
        "Codex" => Agent::Codex,
        "opencode" => Agent::Opencode,
        _ => Agent::Other,
    }))
}

/// What `did` is counted as: the person's act, and what it used.
fn facts(did: &Did) -> Vec<Fact> {
    let mut facts = vec![Fact::PersonActed];
    match did {
        Did::Acted => {}
        Did::UsedAChat {
            chat,
            agent: title,
            is_a_task,
        } => {
            facts.extend(title.as_deref().map(agent));
            if !is_a_task {
                facts.push(used(Feature::Chats, chat));
            }
        }
    }
    facts
}

/// The day a sample shows: made up, with every kind of thing a phone says.
fn a_day_of_use() -> Vec<Fact> {
    let mut day = vec![Fact::PersonActed, agent("Claude Code"), agent("Codex")];
    day.extend((0..3).map(|n| used(Feature::Chats, &n.to_string())));
    day.push(used(Feature::ChangeReview, "0"));
    day.push(Fact::Stuck(Screen::StartChat, Stuck::LeftUnfinished));
    day.push(Fact::Stuck(Screen::Settings, Stuck::PressedAgain));
    day
}

impl PhoneUsageData {
    pub(crate) fn with(folder: PathBuf, build: Option<Build>) -> Self {
        let data = UsageData::at(
            folder,
            Host {
                build: build.clone(),
                // A computer's variable: an app on a phone is started with none.
                do_not_track: false,
                random: Box::new(random),
            },
        );
        Self {
            build,
            data,
            sample: Mutex::new(None),
        }
    }

    pub(crate) fn standing_at(&self, now: Timestamp) -> Result<String, UsageDataError> {
        let failed = |why: &dyn std::fmt::Display| UsageDataError::of("read usage data", why);
        let held = self.data.standing(now).map_err(|why| failed(&why))?;
        // A sample that cannot be made hides the question, never what this phone holds.
        let question = self.build.as_ref().and_then(|build| {
            Some(Question {
                asks: matches!(held.sends, Sends::NotAnswered | Sends::OtherTerms),
                terms: build.recipient.terms().into(),
                sample: self.sample(build, now)?,
            })
        });
        let shown = Shown {
            sends: word(held.sends),
            do_not_track: false,
            answer: held.answer.map(|said| Answered {
                yes: said.yes,
                day: said.day.to_string(),
                terms: said.terms.map(|terms| TermsShown {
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
                .map(|one| SentShown {
                    at: one.at.to_string(),
                    to: one.to,
                    bytes: one.bytes,
                    outcome: one.outcome,
                })
                .collect(),
            question,
        };
        serde_json::to_string(&shown).map_err(|why| failed(&why))
    }

    pub(crate) fn answer_at(&self, yes: bool, now: Timestamp) -> Result<String, UsageDataError> {
        let failed = |why: &dyn std::fmt::Display| UsageDataError::of("keep your answer", why);
        let deleted = if yes {
            self.data
                .say_yes(&Milestone::ALL, now)
                .map_err(|why| failed(&why))?;
            DeletedShown::default()
        } else {
            let deleted = self.data.say_no(now).map_err(|why| failed(&why))?;
            DeletedShown {
                ids: deleted.ids.iter().map(ToString::to_string).collect(),
                sent_list_left: deleted.sent_list_left.map(|why| {
                    UsageDataError::of("delete the list of what was sent", why).to_string()
                }),
            }
        };
        serde_json::to_string(&deleted).map_err(|why| failed(&why))
    }

    pub(crate) fn told_at(&self, did: Did, now: Timestamp) {
        self.record(&facts(&did), now);
    }

    fn record(&self, facts: &[Fact], now: Timestamp) {
        for fact in facts {
            // One that cannot be kept is a number missing, and nothing a person could do.
            let _ = self.data.record(*fact, now);
        }
    }

    pub(crate) fn send_due_at(
        &self,
        carrier: &dyn Carrier,
        now: Timestamp,
    ) -> io::Result<Option<Outcome>> {
        self.data.send_due(carrier, now)
    }

    fn sample(&self, build: &Build, now: Timestamp) -> Option<String> {
        let mut made = self.sample.lock().unwrap_or_else(PoisonError::into_inner);
        if made.is_none() {
            *made =
                purlis_usage_data::sample(build, Box::new(random), &a_day_of_use(), &[], now).ok();
        }
        made.clone()
    }
}

/// How it stands, as the window's `UsageDataSends` has it.
fn word(sends: Sends) -> &'static str {
    match sends {
        Sends::Yes => "yes",
        Sends::NoRecipient => "no_recipient",
        Sends::NotAnswered => "not_answered",
        Sends::SaidNo => "said_no",
        Sends::DoNotTrack => "do_not_track",
        Sends::OtherTerms => "other_terms",
    }
}

#[derive(Serialize)]
struct Shown {
    sends: &'static str,
    do_not_track: bool,
    answer: Option<Answered>,
    id: Option<String>,
    previous_ids: Vec<String>,
    waiting: Option<String>,
    /// Newest first.
    sent: Vec<SentShown>,
    question: Option<Question>,
}

#[derive(Serialize)]
struct Answered {
    yes: bool,
    day: String,
    terms: Option<TermsShown>,
}

#[derive(Serialize)]
struct TermsShown {
    company: String,
    recipient: String,
    notice: u32,
}

impl From<Terms> for TermsShown {
    fn from(terms: Terms) -> Self {
        Self {
            company: terms.company.to_owned(),
            recipient: terms.recipient.to_owned(),
            notice: terms.notice,
        }
    }
}

#[derive(Serialize)]
struct SentShown {
    at: String,
    to: String,
    bytes: String,
    outcome: Outcome,
}

#[derive(Serialize)]
struct Question {
    asks: bool,
    terms: TermsShown,
    sample: String,
}

#[derive(Default, Serialize)]
struct DeletedShown {
    ids: Vec<String>,
    sent_list_left: Option<String>,
}

#[cfg(test)]
#[path = "usage_data_tests.rs"]
mod tests;
