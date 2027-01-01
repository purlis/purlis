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
//! **What telling one use costs its caller** (#11042) is a digest and a send on a channel nobody
//! waits on: a median of 1.3 to 3.5 µs, and a 99th percentile of 4 to 62 µs. Measured once, on
//! 2027-01-01, as the time of `teller(used(..))` on the teller of `usagedata::follow` with a yes
//! given and a recording recipient: 5 rounds of 10,000 calls, in an unoptimised test build on an
//! Apple M4 Pro, macOS 26.2, at a load average near 78. Looking up which chat it was is not in it.
//!
//! **Where the person got stuck** (#10805) is told by the window, as a screen and a kind from closed
//! lists: a word that is on neither reads as neither, so its command never runs.
//!
//! **Only a release build that was given a key has a recipient**
//! (`purlis_core::usagedata::this_build`, #10712). In any other a yes is refused and nothing is kept
//! or sent: it only ends what another build watches.

use jiff::Timestamp;
use purlis_core::usagedata::{
    self, Agent, Build, Fact, Feature, Milestone, Outcome, Screen, Sends, Stuck, Teller, UsageData,
    Used, used,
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
    /// Whether `DO_NOT_TRACK` is set, whatever was answered: after a no, `sends` says only the no
    /// (#11057).
    pub do_not_track: bool,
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
    /// What there is to ask, or none in a build with nobody to send to, or where no sample could
    /// be made to show with it.
    pub question: Option<UsageDataQuestion>,
}

/// What this build asks the person about Usage data, and what it would send.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UsageDataQuestion {
    /// Whether the person is to be asked now: not answered, or a yes to other terms. Never while
    /// `DO_NOT_TRACK` is set, which wins over any answer.
    pub asks: bool,
    /// What a yes is a yes to.
    pub terms: UsageDataTerms,
    /// What a send holds, byte for byte, with made-up values: made by the code that makes a real
    /// one, for every kind of fact there is.
    pub sample: String,
}

/// What `build` asks about Usage data, where it stands at `sends`.
fn question(
    build: &Build,
    sends: Sends,
    do_not_track: bool,
    now: Timestamp,
) -> std::io::Result<UsageDataQuestion> {
    let terms = build.recipient.terms();
    Ok(UsageDataQuestion {
        asks: !do_not_track && matches!(sends, Sends::NotAnswered | Sends::OtherTerms),
        terms: UsageDataTerms {
            company: terms.company.to_owned(),
            recipient: terms.recipient.to_owned(),
            notice: terms.notice,
        },
        sample: sample(build, now)?,
    })
}

/// **The bytes `build` would send**, made as a real send's are: a device of its own, in a folder
/// that goes again at once, says yes and records all that one device can say. Its IDs are drawn for
/// this and for nothing else, and nothing carries it.
///
/// The day before has its summary, as a real one has: used, and then over.
///
/// Steps of setting up go first, as they do on a real one: the first answered chat ends them. Each
/// is told once, with the first reason it had.
fn sample(build: &Build, now: Timestamp) -> std::io::Result<String> {
    let folder = tempfile::tempdir()?;
    let device = usagedata::open(folder.path(), Some(build.clone()), false)?;
    let day_before = now - jiff::SignedDuration::from_hours(24);
    device
        .say_yes(&[], day_before)
        .map_err(std::io::Error::other)?;
    for fact in a_day_of_use() {
        device.record(fact, day_before)?;
    }
    device.record(Fact::PersonActed, now)?;
    let (setting_up, after): (Vec<Fact>, Vec<Fact>) = Fact::ALL
        .iter()
        .partition(|fact| matches!(fact, Fact::SetupBlocked(_)));
    for fact in setting_up.into_iter().chain(after) {
        device.record(fact, now)?;
    }
    device
        .standing(now)?
        .waiting
        .ok_or_else(|| std::io::Error::other("nothing was recorded"))
}

/// A made-up day whose summary shows every range, and every way of getting stuck.
fn a_day_of_use() -> Vec<Fact> {
    let agents = [Agent::ClaudeCode, Agent::Codex].map(|agent| Fact::Used(Used::Agent(agent)));
    let features = [
        (Feature::Chats, 3),
        (Feature::Tasks, 1),
        (Feature::Skills, 6),
        (Feature::ChangeReview, 2),
        (Feature::Phone, 1),
    ];
    let things = features
        .into_iter()
        .flat_map(|(feature, count)| (0..count).map(move |id| used(feature, &id.to_string())));
    let stuck = [
        (Screen::Setup, Stuck::Refused),
        (Screen::Setup, Stuck::Refused),
        (Screen::StartChat, Stuck::LeftUnfinished),
        (Screen::Settings, Stuck::PressedAgain),
    ]
    .map(|(screen, stuck)| Fact::Stuck(screen, stuck));
    std::iter::once(Fact::PersonActed)
        .chain(agents)
        .chain(things)
        .chain(stuck)
        .collect()
}

impl UsageDataStanding {
    /// What this machine holds, as a build that asks `question` shows it.
    fn of(
        held: usagedata::Standing,
        do_not_track: bool,
        question: Option<UsageDataQuestion>,
    ) -> Self {
        Self {
            question,
            do_not_track,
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

/// Usage data as this machine and this build hold it.
struct Here {
    root: std::path::PathBuf,
    build: Option<Build>,
    do_not_track: bool,
    data: UsageData,
}

fn here() -> Result<Here, String> {
    let root = purlis_core::machine::config_root().ok_or_else(|| {
        "This machine has no config home, so purlis cannot keep your answer about Usage data."
            .to_owned()
    })?;
    let build = usagedata::this_build().map(|sending| sending.build);
    let do_not_track = purlis_core::updates::opted_out_here();
    let data = usagedata::open(&root, build.clone(), do_not_track)
        .map_err(|err| format!("purlis could not open Usage data on this machine: {err}"))?;
    Ok(Here {
        root,
        build,
        do_not_track,
        data,
    })
}

/// What this machine holds of Usage data: the answer, what waits, and every send with its exact
/// bytes; and what there is to ask, with a sample. The window's alone. On a blocking thread.
#[tauri::command]
#[specta::specta]
pub async fn usage_data() -> Result<UsageDataStanding, String> {
    crate::answer("usage_data", "reading Usage data", || {
        let here = here()?;
        let now = Timestamp::now();
        let held = here
            .data
            .standing(now)
            .map_err(|err| format!("purlis could not read Usage data on this machine: {err}"))?;
        // A sample that cannot be made hides the question, never what this machine holds.
        let asked = here.build.as_ref().and_then(|build| {
            question(build, held.sends, here.do_not_track, now)
                .inspect_err(|why| {
                    tracing::warn!(
                        "purlis: Usage data is not asked about, for want of a sample: {why}"
                    );
                })
                .ok()
        });
        Ok(UsageDataStanding::of(held, here.do_not_track, asked))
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
            let here = here()?;
            usagedata::answer(&here.data, &here.root, yes, Timestamp::now())
                .map(|deleted| UsageDataDeleted {
                    ids: deleted.ids.iter().map(ToString::to_string).collect(),
                    sent_list_left: deleted.sent_list_left.map(|err| {
                        let list = purlis_core::machine::dir(&here.root)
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
/// tells it a fact. Elsewhere nothing is kept, and the build that has one next learns that this one
/// ran (#10957).
pub fn teller() -> Teller {
    let Some(root) = purlis_core::machine::config_root() else {
        return usagedata::to_no_one();
    };
    let Some(sending) = usagedata::this_build() else {
        return usagedata::not_followed(&root);
    };
    let do_not_track = purlis_core::updates::opted_out_here();
    match usagedata::open(&root, Some(sending.build), do_not_track) {
        Ok(data) => usagedata::follow(data, &root, sending.carrier, usagedata::LOOK_EVERY),
        Err(why) => {
            tracing::warn!("purlis: Usage data is not kept or sent: {why}");
            usagedata::not_followed(&root)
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

/// A screen of purlis's own, as the window names it to [`got_stuck`]: `usagedata::Screen`'s own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageDataScreen {
    Setup,
    StartChat,
    DispatchTask,
    PairPhone,
    ChangeReview,
    Settings,
}

impl From<UsageDataScreen> for Screen {
    fn from(screen: UsageDataScreen) -> Self {
        match screen {
            UsageDataScreen::Setup => Self::Setup,
            UsageDataScreen::StartChat => Self::StartChat,
            UsageDataScreen::DispatchTask => Self::DispatchTask,
            UsageDataScreen::PairPhone => Self::PairPhone,
            UsageDataScreen::ChangeReview => Self::ChangeReview,
            UsageDataScreen::Settings => Self::Settings,
        }
    }
}

/// How the person got stuck, as the window names it to [`got_stuck`]: `usagedata::Stuck`'s own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum UsageDataStuck {
    LeftUnfinished,
    PressedAgain,
    Refused,
}

impl From<UsageDataStuck> for Stuck {
    fn from(stuck: UsageDataStuck) -> Self {
        match stuck {
            UsageDataStuck::LeftUnfinished => Self::LeftUnfinished,
            UsageDataStuck::PressedAgain => Self::PressedAgain,
            UsageDataStuck::Refused => Self::Refused,
        }
    }
}

/// **The person got stuck** on `screen`, in the way `stuck` says (#10805). The window says no more
/// than those two words: not which control, what was typed or what was refused. The window's alone.
#[tauri::command]
#[specta::specta]
pub fn got_stuck(planes: tauri::State<'_, Planes>, screen: UsageDataScreen, stuck: UsageDataStuck) {
    planes.tell_got_stuck(screen.into(), stuck.into());
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use purlis_core::usagedata::recording::Recording;
    use purlis_core::usagedata::{About, Channel, Device, Happened, Os, Terms};

    use super::*;

    const TERMS: Terms = Terms {
        company: "Example Company",
        recipient: "a recording",
        notice: 1,
    };

    fn build(terms: Terms) -> Build {
        Build {
            recipient: Arc::new(Recording::new(terms)),
            about: About {
                version: "0.5.2".parse().expect("a version"),
                channel: Channel::Stable,
                os: Os::Macos,
                os_version: Some(26),
                device: Device::Computer,
                internal: false,
            },
        }
    }

    fn now() -> Timestamp {
        "2026-12-28T09:30:00Z".parse().expect("a time")
    }

    /// Whether a machine whose files are under `home` is asked, by a build under `terms`.
    fn asked(home: &Path, terms: Terms, do_not_track: bool) -> bool {
        let build = build(terms);
        let data = usagedata::open(home, Some(build.clone()), do_not_track).expect("it opens");
        let sends = data.standing(now()).expect("it reads").sends;
        question(&build, sends, do_not_track, now())
            .expect("a question")
            .asks
    }

    #[test]
    fn a_person_is_asked_once_for_the_same_terms() {
        for yes in [true, false] {
            let home = tempfile::tempdir().expect("a folder");
            assert!(asked(home.path(), TERMS, false), "nobody has answered");
            let data = usagedata::open(home.path(), Some(build(TERMS)), false).expect("it opens");
            usagedata::answer(&data, home.path(), yes, now()).expect("it is kept");
            assert!(!asked(home.path(), TERMS, false), "answered {yes}");
        }
    }

    #[test]
    fn a_yes_to_another_company_recipient_or_notice_is_asked_again() {
        let home = tempfile::tempdir().expect("a folder");
        let data = usagedata::open(home.path(), Some(build(TERMS)), false).expect("it opens");
        usagedata::answer(&data, home.path(), true, now()).expect("it is kept");
        for changed in [
            Terms {
                company: "Another Company",
                ..TERMS
            },
            Terms {
                recipient: "another recording",
                ..TERMS
            },
            Terms { notice: 2, ..TERMS },
        ] {
            assert!(asked(home.path(), changed, false), "{changed:?}");
        }
    }

    #[test]
    fn nobody_is_asked_while_do_not_track_is_set_and_they_are_once_it_is_not() {
        let home = tempfile::tempdir().expect("a folder");
        assert!(!asked(home.path(), TERMS, true));
        assert!(asked(home.path(), TERMS, false));
    }

    #[test]
    fn the_window_is_told_of_do_not_track_whatever_was_answered() {
        for set in [true, false] {
            for answer in [None, Some(true), Some(false)] {
                let home = tempfile::tempdir().expect("a folder");
                let data = usagedata::open(home.path(), Some(build(TERMS)), set).expect("it opens");
                if let Some(yes) = answer {
                    usagedata::answer(&data, home.path(), yes, now()).expect("it is kept");
                }
                let held = data.standing(now()).expect("it reads");
                let shown = UsageDataStanding::of(held, set, None);
                assert_eq!(shown.do_not_track, set, "{answer:?}");
            }
        }
    }

    #[test]
    fn the_sample_is_the_recipients_own_body_of_every_kind_of_fact_once() {
        let build = build(TERMS);
        let asked = question(&build, Sends::NotAnswered, false, now()).expect("a question");
        assert_eq!(asked.terms.company, "Example Company");

        let body: serde_json::Value = serde_json::from_str(&asked.sample).expect("a body");
        let events: Vec<usagedata::Event> =
            serde_json::from_value(body["events"].clone()).expect("events");
        // A blocked step is one kind, whatever its reason, and so is a day's summary.
        let kind = |happened: &Happened| match happened {
            Happened::Milestone { milestone } => format!("{milestone:?}"),
            Happened::SetupBlocked(blocked) => {
                let said = serde_json::to_value(blocked).expect("a step");
                said["step"].as_str().expect("its name").to_owned()
            }
            Happened::DailySummary(_) => "daily summary".to_owned(),
        };
        let mut shown: Vec<String> = events.iter().map(|one| kind(&one.happened)).collect();
        shown.sort();
        let told = Fact::ALL.iter().map(|fact| match *fact {
            Fact::Milestone { milestone } => Happened::Milestone { milestone },
            Fact::SetupBlocked(blocked) => Happened::SetupBlocked(blocked),
            Fact::PersonActed | Fact::Used(_) | Fact::Stuck(..) => {
                panic!("{fact:?} is counted, and no event")
            }
        });
        let mut every: Vec<String> = told.map(|happened| kind(&happened)).collect();
        every.push("daily summary".to_owned());
        every.sort();
        every.dedup();
        assert_eq!(shown, every);
        assert_eq!(build.recipient.request(&events).body, asked.sample);
        for one in &events {
            // The summary is of a day that is over.
            let is_a_summary = matches!(one.happened, Happened::DailySummary(_));
            let day = if is_a_summary {
                "2026-12-27"
            } else {
                "2026-12-28"
            };
            assert_eq!(one.day.to_string(), day);
            assert_eq!(one.about, build.about);
        }
    }

    #[test]
    fn the_samples_summary_shows_a_day_in_every_range() {
        let asked = question(&build(TERMS), Sends::NotAnswered, false, now()).expect("a question");
        for said in [
            r#""event":"daily_summary","claude_code":true,"codex":true,"opencode":false"#,
            r#""chats":"2-5","tasks":"1","browser":"0","skills":"6+""#,
            // Where the person got stuck, and no screen on which they did not (#10805).
            r#""phone":"1","setup_refused":"2-5","start_chat_left_unfinished":"1","settings_pressed_again":"1","day""#,
        ] {
            assert!(asked.sample.contains(said), "{said} in {}", asked.sample);
        }
    }

    #[test]
    fn the_window_names_every_screen_and_kind_and_no_other() {
        for screen in Screen::ALL {
            let word = serde_json::to_value(screen).expect("a word");
            let read: UsageDataScreen = serde_json::from_value(word).expect("the window's");
            assert_eq!(Screen::from(read), screen);
        }
        for stuck in [Stuck::LeftUnfinished, Stuck::PressedAgain, Stuck::Refused] {
            let word = serde_json::to_value(stuck).expect("a word");
            let read: UsageDataStuck = serde_json::from_value(word).expect("the window's");
            assert_eq!(Stuck::from(read), stuck);
        }
        for other in ["vault", "sandbox", "permissions", "What was typed"] {
            assert!(serde_json::from_value::<UsageDataScreen>(other.into()).is_err());
            assert!(serde_json::from_value::<UsageDataStuck>(other.into()).is_err());
        }
    }

    #[test]
    fn a_tests_build_has_no_recipient() {
        assert!(usagedata::this_build().is_none());
    }
}

/// TEMPORARY (#11042): takes each call out in turn and shows its test fail. Removed next commit.
#[cfg(all(test, unix))]
mod proof {
    #[test]
    fn take_each_call_out_in_turn() {
        const ASK: &str = "planes::tests::what_is_used_from_elsewhere::an_ask_answered_in_the_window_is_the_persons_act";
        const CARRY: &str = "planes::tests::what_is_used_from_elsewhere::an_ask_answered_on_a_phone_is_the_persons_use_of_it_and_a_refused_answer_tells_nothing";
        const DELIVER: &str = "handoff::tests::turn_record::a_message_from_a_phone_the_chat_took_is_the_persons_use_of_it_and_a_refused_one_tells_nothing";
        const BROWSER: &str = "browsers::hosted::tests::a_browser_the_person_opens_or_sends_somewhere_is_their_use_of_it";
        let mut table = String::new();
        for (cut, test) in [
            ("none", ASK),
            ("none", CARRY),
            ("none", DELIVER),
            ("none", BROWSER),
            ("ask", ASK),
            ("carry", CARRY),
            ("deliver-reached", DELIVER),
            ("deliver-used", DELIVER),
            ("open", BROWSER),
            ("go", BROWSER),
        ] {
            let run = std::process::Command::new(std::env::current_exe().expect("the test binary"))
                .args(["--exact", test, "--nocapture", "--test-threads=1"])
                .env("CUT", cut)
                .output()
                .expect("it runs");
            let said = String::from_utf8_lossy(&run.stdout).into_owned()
                + &String::from_utf8_lossy(&run.stderr);
            let result = said
                .lines()
                .rfind(|line| line.starts_with("test result:"))
                .unwrap_or("no result line");
            table += &format!("\nCUT={cut} {test}\n  {result}\n");
            if let Some(at) = said.find("panicked at") {
                for line in said[at..].lines().take(12) {
                    table += &format!("  | {line}\n");
                }
            }
        }
        panic!("PROOF TABLE{table}");
    }
}
