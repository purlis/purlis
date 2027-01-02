// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What may be said, and nothing else** (ADR 0083, amended 2026-12-27): the closed list of
//! facts, and the fields each event carries. An event or a field that is not in that record needs
//! a change to it first.
//!
//! No type here holds free text. The one field read from text, purlis's version, is kept as its
//! numbers ([`Version`]), so nothing else fits in it.
//!
//! **To add a fact**, add it to [`Fact`] (or a [`Milestone`], or a reason to a step of
//! [`Blocked`]) and to [`Fact::ALL`], name what makes it once per device in [`Fact::once`], and
//! add its bytes to `tests/fixtures/bodies.jsonl`: the tests fail until each is done. A milestone goes
//! in [`Milestone::ALL`] too, or it is never told.
//!
//! **What is used is not an event of its own.** [`Fact::PersonActed`] and [`Fact::Used`] are counted
//! on the device ([`crate::counted`]), and leave as one [`DailySummary`] once their day is over. To
//! count another feature, add it to [`Feature`] and to [`DailySummary`], and to the approved fields
//! and bodies the tests hold.
//!
//! **Where the person got stuck is counted the same way** ([`Fact::Stuck`], #10805): on a [`Screen`]
//! from a closed list, never which control, what was typed or when. To add a screen, add it to
//! [`Screen`] and its fields to [`DailySummary`], after ADR 0083 has it. One about a vault, the
//! sandbox or a permission is never added.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The event format's version, which every event says.
pub const FORMAT: u32 = 1;

/// One thing that happened. No variant holds free text, so a path or a name cannot be passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    /// Something that happens for the first time once.
    Milestone { milestone: Milestone },
    /// A step of setting purlis up could not be done, and why. Told only until this device's first
    /// chat is answered: setting up is over then.
    SetupBlocked(Blocked),
    /// **The person did something in purlis**, which is what makes a day active. What an agent does
    /// by itself, and purlis being open, are not it.
    PersonActed,
    /// Something was used today, by the person or by an agent of theirs. By itself it makes no day
    /// active.
    Used(Used),
    /// The person got stuck on a screen of purlis's own, in this way. By itself it makes no day
    /// active.
    Stuck(Screen, Stuck),
}

/// What was used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Used {
    Agent(Agent),
    /// A main feature, on this one thing. A thing counts once a day, however often it is used.
    Feature(Feature, Thing),
}

/// An agent, as far as it is ever told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    ClaudeCode,
    Codex,
    Opencode,
    /// One purlis does not ship. Its name is dropped where it was started.
    Other,
}

/// A main feature, and what is counted of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    /// Chats, but not a task's.
    Chats,
    /// Tasks given to a chat.
    Tasks,
    /// Browsers a chat or the person drove.
    Browser,
    /// Runs of a skill.
    Skills,
    /// Branches whose changes the person looked at, a task's among them.
    ChangeReview,
    /// Chats that ran on a runner.
    RemoteRunners,
    /// Chats the person reached from a phone.
    Phone,
}

impl Feature {
    /// **Whether `device` sees it used.** A phone gives no task, and is told of no browser, skill or
    /// runner. Every chat it reaches is reached from a phone, so that says nothing there either.
    pub(crate) const fn is_seen_by(self, device: Device) -> bool {
        match device {
            Device::Computer => true,
            Device::Phone => matches!(self, Feature::Chats | Feature::ChangeReview),
        }
    }
}

/// **Which one it was**, as a number that says nothing: it only tells one thing from another on
/// this device, and never leaves it. The caller makes it from an id of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Thing(pub u64);

/// **A screen of purlis's own that a person can get stuck on**, as far as it is ever told. A screen
/// that is not here is counted nowhere. No screen about a vault, the sandbox or a permission is
/// ever here (ADR 0083, amended 2026-12-27).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    /// Setting purlis up: its welcome, its guided steps, signing in to a forge, and making or
    /// getting a project.
    Setup,
    StartChat,
    DispatchTask,
    PairPhone,
    /// What a branch or a task changed.
    ChangeReview,
    /// Settings, but no page of it about a vault, the sandbox or what chats may reach.
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 6] = [
        Screen::Setup,
        Screen::StartChat,
        Screen::DispatchTask,
        Screen::PairPhone,
        Screen::ChangeReview,
        Screen::Settings,
    ];

    /// Whether `stuck` can happen on it. Change review and Settings have nothing to finish: closing
    /// them is how they are used.
    pub(crate) const fn can_be(self, stuck: Stuck) -> bool {
        !matches!(
            (self, stuck),
            (
                Screen::ChangeReview | Screen::Settings,
                Stuck::LeftUnfinished
            )
        )
    }
}

/// How a person got stuck on a [`Screen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stuck {
    /// It was opened, and closed without being finished.
    LeftUnfinished,
    /// The same control was pressed several times in a few seconds.
    PressedAgain,
    /// An input or an action was refused.
    Refused,
}

/// **What an event says happened**: the fields of its own. The same words as [`Fact`]'s, and the
/// summary of a day, which nobody tells: it is made from what was counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Happened {
    Milestone { milestone: Milestone },
    SetupBlocked(Blocked),
    DailySummary(DailySummary),
}

/// What was used on one active day, and where the person got stuck. A way of getting stuck that did
/// not happen is not named. **Nor is a feature this kind of device does not see**
/// ([`Feature::is_seen_by`]): `0` says that none was used, which a phone cannot know of a browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailySummary {
    pub claude_code: bool,
    pub codex: bool,
    pub opencode: bool,
    /// An agent purlis does not ship.
    pub other_agent: bool,
    pub chats: Range,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tasks: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Range>,
    pub change_review: Range,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_runners: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_left_unfinished: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_refused: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_chat_left_unfinished: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_chat_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_chat_refused: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_task_left_unfinished: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_task_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_task_refused: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_phone_left_unfinished: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_phone_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_phone_refused: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_review_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_review_refused: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_pressed_again: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_refused: Option<Range>,
}

impl DailySummary {
    /// The summary of `agents`, of how many things each feature was used on, and of how often the
    /// person got `stuck`, as `device` sees them.
    pub(crate) fn of(
        device: Device,
        agents: &BTreeSet<Agent>,
        count: impl Fn(Feature) -> usize,
        stuck: impl Fn(Screen, Stuck) -> usize,
    ) -> DailySummary {
        let range = |feature| Range::of(count(feature));
        let seen = |feature: Feature| feature.is_seen_by(device).then(|| range(feature));
        let on = |screen, how| Some(Range::of(stuck(screen, how))).filter(|r| *r != Range::None);
        DailySummary {
            claude_code: agents.contains(&Agent::ClaudeCode),
            codex: agents.contains(&Agent::Codex),
            opencode: agents.contains(&Agent::Opencode),
            other_agent: agents.contains(&Agent::Other),
            chats: range(Feature::Chats),
            tasks: seen(Feature::Tasks),
            browser: seen(Feature::Browser),
            skills: seen(Feature::Skills),
            change_review: range(Feature::ChangeReview),
            remote_runners: seen(Feature::RemoteRunners),
            phone: seen(Feature::Phone),
            setup_left_unfinished: on(Screen::Setup, Stuck::LeftUnfinished),
            setup_pressed_again: on(Screen::Setup, Stuck::PressedAgain),
            setup_refused: on(Screen::Setup, Stuck::Refused),
            start_chat_left_unfinished: on(Screen::StartChat, Stuck::LeftUnfinished),
            start_chat_pressed_again: on(Screen::StartChat, Stuck::PressedAgain),
            start_chat_refused: on(Screen::StartChat, Stuck::Refused),
            dispatch_task_left_unfinished: on(Screen::DispatchTask, Stuck::LeftUnfinished),
            dispatch_task_pressed_again: on(Screen::DispatchTask, Stuck::PressedAgain),
            dispatch_task_refused: on(Screen::DispatchTask, Stuck::Refused),
            pair_phone_left_unfinished: on(Screen::PairPhone, Stuck::LeftUnfinished),
            pair_phone_pressed_again: on(Screen::PairPhone, Stuck::PressedAgain),
            pair_phone_refused: on(Screen::PairPhone, Stuck::Refused),
            change_review_pressed_again: on(Screen::ChangeReview, Stuck::PressedAgain),
            change_review_refused: on(Screen::ChangeReview, Stuck::Refused),
            settings_pressed_again: on(Screen::Settings, Stuck::PressedAgain),
            settings_refused: on(Screen::Settings, Stuck::Refused),
        }
    }
}

/// How many, and never exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "0")]
    None,
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2-5")]
    TwoToFive,
    #[serde(rename = "6+")]
    SixOrMore,
}

impl Range {
    /// From here on every count is the same range, so no more is kept on the device either.
    pub(crate) const MOST: usize = 6;

    fn of(count: usize) -> Range {
        match count {
            0 => Range::None,
            1 => Range::One,
            2..Range::MOST => Range::TwoToFive,
            _ => Range::SixOrMore,
        }
    }
}

/// The first times that are told, each once per device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Milestone {
    /// A project was opened.
    FirstProjectOpened,
    /// A chat's own agent was started.
    FirstChatStarted,
    /// A chat's own agent ended a turn: it answered.
    FirstChatAnswered,
    /// A chat that another chat, or the person from it, gave a task to was started.
    FirstTaskDispatched,
    /// A phone was paired with this computer.
    PhonePaired,
}

/// **A step of setting up that was blocked, and why**, each step once per device, with the first
/// reason it had. Each step has reasons of its own, so no other pair can be said. An error purlis
/// does not recognise is a step's `Other`: what it said is dropped where it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", content = "reason", rename_all = "snake_case")]
pub enum Blocked {
    /// Signing in to a forge.
    SignIn(SignInReason),
    /// Having a git that purlis can run.
    Git(GitReason),
    /// Creating a project on a forge.
    CreateProject(CreateProjectReason),
    /// Getting a project from a forge: its clone.
    GetProject(GetProjectReason),
    /// Making the project purlis keeps on this device, or taking a repo of the device into it.
    LocalProject(LocalProjectReason),
    /// Having an agent that purlis can start.
    Agent(AgentReason),
    /// Starting a chat.
    StartChat(StartChatReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInReason {
    /// The time to confirm it ran out.
    Expired,
    /// It was declined on the forge's page.
    Declined,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitReason {
    NotInstalled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreateProjectReason {
    /// The forge did not take purlis's sign-in.
    NotSignedIn,
    /// The account may not make a repo there.
    NoAccess,
    /// The forge could not be reached.
    Unreachable,
    /// The forge has a repo of that name.
    NameTaken,
    /// The folder it was to go into holds something, or cannot be made.
    FolderNotUsable,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GetProjectReason {
    /// The forge has no such project, or hides it from this sign-in.
    NotFound,
    /// The forge did not let the person in.
    NoAccess,
    /// The forge could not be reached.
    Unreachable,
    /// The folder it was to go into holds something, or cannot be made.
    FolderNotUsable,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalProjectReason {
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentReason {
    /// None of the agents purlis starts is installed.
    NotInstalled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartChatReason {
    /// The program its profile names is not on this device.
    AgentNotInstalled,
    /// Its agent says it is not signed in.
    AgentNotSignedIn,
    Other,
}

impl Milestone {
    /// Every milestone this build knows.
    pub const ALL: [Milestone; 5] = [
        Milestone::FirstProjectOpened,
        Milestone::FirstChatStarted,
        Milestone::FirstChatAnswered,
        Milestone::FirstTaskDispatched,
        Milestone::PhonePaired,
    ];

    /// What it is noted as where it was told or had passed, and where it is watched.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Milestone::FirstProjectOpened => "first_project_opened",
            Milestone::FirstChatStarted => "first_chat_started",
            Milestone::FirstChatAnswered => FIRST_CHAT_ANSWERED,
            Milestone::FirstTaskDispatched => "first_task_dispatched",
            Milestone::PhonePaired => "phone_paired",
        }
    }
}

impl Fact {
    /// Every fact that is an event of its own, for whoever holds the list to the approved one.
    pub const ALL: &'static [Fact] = &[
        Fact::milestone(Milestone::FirstProjectOpened),
        Fact::milestone(Milestone::FirstChatStarted),
        Fact::milestone(Milestone::FirstChatAnswered),
        Fact::milestone(Milestone::FirstTaskDispatched),
        Fact::milestone(Milestone::PhonePaired),
        Fact::SetupBlocked(Blocked::SignIn(SignInReason::Expired)),
        Fact::SetupBlocked(Blocked::SignIn(SignInReason::Declined)),
        Fact::SetupBlocked(Blocked::SignIn(SignInReason::Other)),
        Fact::SetupBlocked(Blocked::Git(GitReason::NotInstalled)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::NotSignedIn)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::NoAccess)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::Unreachable)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::NameTaken)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::FolderNotUsable)),
        Fact::SetupBlocked(Blocked::CreateProject(CreateProjectReason::Other)),
        Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::NotFound)),
        Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::NoAccess)),
        Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::Unreachable)),
        Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::FolderNotUsable)),
        Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::Other)),
        Fact::SetupBlocked(Blocked::LocalProject(LocalProjectReason::Other)),
        Fact::SetupBlocked(Blocked::Agent(AgentReason::NotInstalled)),
        Fact::SetupBlocked(Blocked::StartChat(StartChatReason::AgentNotInstalled)),
        Fact::SetupBlocked(Blocked::StartChat(StartChatReason::AgentNotSignedIn)),
        Fact::SetupBlocked(Blocked::StartChat(StartChatReason::Other)),
    ];

    pub const fn milestone(milestone: Milestone) -> Fact {
        Fact::Milestone { milestone }
    }

    /// Whether it is told only while the person sets purlis up.
    pub(crate) fn is_of_setting_up(self) -> bool {
        matches!(self, Fact::SetupBlocked(_))
    }

    /// What this fact is noted as where it is told once per device: a word of its own, that no
    /// other fact has. A blocked step's is the step's, whatever its reason. Other builds read
    /// these words in the file, so one that is out is never changed.
    pub(crate) fn once(self) -> Option<&'static str> {
        Some(match self {
            Fact::Milestone { milestone } => milestone.word(),
            Fact::SetupBlocked(blocked) => match blocked {
                Blocked::SignIn(_) => "setup_blocked_sign_in",
                Blocked::Git(_) => "setup_blocked_git",
                Blocked::CreateProject(_) => "setup_blocked_create_project",
                Blocked::GetProject(_) => "setup_blocked_get_project",
                Blocked::LocalProject(_) => "setup_blocked_local_project",
                Blocked::Agent(_) => "setup_blocked_agent",
                Blocked::StartChat(_) => "setup_blocked_start_chat",
            },
            Fact::PersonActed | Fact::Used(_) | Fact::Stuck(..) => return None,
        })
    }
}

/// [`Milestone::FirstChatAnswered`]'s word, which also says that setting up is over.
pub(crate) const FIRST_CHAT_ANSWERED: &str = "first_chat_answered";

/// What every event says of the purlis it left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub version: Version,
    pub channel: Channel,
    pub os: Os,
    /// The OS's main version alone (`26`, never `26.1.2`), or null where it is not known.
    pub os_version: Option<u16>,
    pub device: Device,
    /// Whether this is one of the purlis team's own devices, so that it can be left out of what is
    /// counted. Said only where it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub internal: bool,
}

/// The channel a release build was made for. A build of neither sends nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Stable,
    Dev,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Os {
    Macos,
    Linux,
    Windows,
    Ios,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    Computer,
    Phone,
}

/// A purlis version, `<major>.<minor>.<patch>` or a dev build's with `-dev.<run>`, held as its
/// numbers so that no other text can be passed as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    release: [u32; 3],
    dev: Option<u64>,
}

impl FromStr for Version {
    type Err = NotAVersion;

    fn from_str(said: &str) -> Result<Version, NotAVersion> {
        let (release, dev) = match said.split_once("-dev.") {
            Some((release, run)) => (release, Some(run.parse().map_err(|_| NotAVersion)?)),
            None => (said, None),
        };
        let mut numbers = release.split('.').map(str::parse::<u32>);
        let mut next = || numbers.next()?.ok();
        let (Some(major), Some(minor), Some(patch)) = (next(), next(), next()) else {
            return Err(NotAVersion);
        };
        if numbers.next().is_some() {
            return Err(NotAVersion);
        }
        Ok(Version {
            release: [major, minor, patch],
            dev,
        })
    }
}

impl TryFrom<String> for Version {
    type Error = NotAVersion;

    fn try_from(said: String) -> Result<Version, NotAVersion> {
        said.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> String {
        version.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.release;
        write!(f, "{major}.{minor}.{patch}")?;
        match self.dev {
            Some(run) => write!(f, "-dev.{run}"),
            None => Ok(()),
        }
    }
}

/// The text named no version purlis releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAVersion;

impl fmt::Display for NotAVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a purlis version")
    }
}

impl std::error::Error for NotAVersion {}

/// One event, as it waits and as it leaves: made whole when its fact is recorded, or its day is
/// over, so a retry says
/// the same thing under the same [`Event::event_id`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Random, and the same each time this event is sent, so a second arrival can be dropped.
    pub event_id: Uuid,
    #[serde(flatten)]
    pub happened: Happened,
    /// The UTC day it happened. Never the time.
    pub day: Date,
    /// This device's random ID.
    pub id: Uuid,
    /// [`FORMAT`], as it was when this was recorded.
    pub format: u32,
    #[serde(flatten)]
    pub about: About,
}
