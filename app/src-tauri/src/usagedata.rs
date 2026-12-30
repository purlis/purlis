// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Usage data in the app (#10706, spec #10702): the window's two commands over
//! `purlis_core::usagedata`, which holds the rules, and the thread that keeps and sends.
//!
//! **The window's alone.** Both commands are on `WINDOW_ONLY`: whether this machine sends Usage
//! data is the person's to say, never a chat's or a link's.
//!
//! **No build has a recipient yet**, so a yes is refused, no thread starts, and nothing is kept or
//! sent (`purlis_core::usagedata::this_build`).

use jiff::Timestamp;
use purlis_core::usagedata::{self, Build, Fact, Outcome, Sends, Teller, UsageData};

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
/// Steps of setting up go first, as they do on a real one: the first answered chat ends them. Each
/// is told once, with the first reason it had.
fn sample(build: &Build, now: Timestamp) -> std::io::Result<String> {
    let folder = tempfile::tempdir()?;
    let device = usagedata::open(folder.path(), Some(build.clone()), false)?;
    device.say_yes(&[], now).map_err(std::io::Error::other)?;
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

impl UsageDataStanding {
    /// What this machine holds, as a build that asks `question` shows it.
    fn of(held: usagedata::Standing, question: Option<UsageDataQuestion>) -> Self {
        Self {
            question,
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
        Ok(UsageDataStanding::of(held, asked))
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use purlis_core::usagedata::recording::Recording;
    use purlis_core::usagedata::{About, Channel, Device, Os, Terms};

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
    fn the_sample_is_the_recipients_own_body_of_every_kind_of_fact_once() {
        let build = build(TERMS);
        let asked = question(&build, Sends::NotAnswered, false, now()).expect("a question");
        assert_eq!(asked.terms.company, "Example Company");

        let body: serde_json::Value = serde_json::from_str(&asked.sample).expect("a body");
        let events: Vec<usagedata::Event> =
            serde_json::from_value(body["events"].clone()).expect("events");
        // A blocked step is one kind, whatever its reason.
        let kind = |fact: &Fact| {
            let mut said = serde_json::to_value(fact).expect("a fact");
            said.as_object_mut().expect("an object").remove("reason");
            said.to_string()
        };
        let mut shown: Vec<String> = events.iter().map(|one| kind(&one.fact)).collect();
        shown.sort();
        let mut every: Vec<String> = Fact::ALL.iter().map(kind).collect();
        every.sort();
        every.dedup();
        assert_eq!(shown, every);
        assert_eq!(build.recipient.request(&events).body, asked.sample);
        for one in &events {
            assert_eq!(one.day.to_string(), "2026-12-28");
            assert_eq!(one.about, build.about);
        }
    }

    #[test]
    fn no_build_has_a_recipient() {
        assert!(usagedata::this_build().is_none());
    }
}
