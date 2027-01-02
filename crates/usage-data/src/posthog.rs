// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one real recipient: PostHog, in the EU** (#10712; ADR 0083 as amended 2026-12-27). It turns
//! events into one request of PostHog's batch format (posthog.com/docs/api/capture), and reaches
//! nothing: each app carries the request with its own HTTP client. Nothing else in this crate names
//! the service, so another one is another file like this.
//!
//! - **An event asks for no person profile and no location lookup** (`$process_person_profile`,
//!   `$geoip_disable`). Storing the IP address is turned off in the PostHog project.
//! - **The day is sent as its midnight, UTC, and as the day itself.** PostHog stamps an event that
//!   has no time with the moment it arrived, so every event of a day says the same made-up one. No
//!   `sent_at` is sent: PostHog would move the time by it.
//! - **A repeated event is told by its ID.** PostHog drops one with the same `uuid`, name, device and
//!   UTC day, and a retry says all four again (posthog.com/docs/data/events).
//! - **It answers 200 for what it took**, and 400 or 401 for what it did not (posthog.com/docs/api).
//!   Over its quota it answers 200 too, and that day's events are lost.

use serde::Serialize;
use uuid::Uuid;

use crate::fact::{About, Blocked, DailySummary, Event, Happened, Milestone};
use crate::recipient::{Recipient, Request, Terms};

/// Where PostHog's EU cloud takes a batch. Nothing outside this file can say another address.
pub const URL: &str = "https://eu.i.posthog.com/batch/";

/// **What a person says yes to**, as the question shows it. `notice` is raised with any change to
/// what `PRIVACY.md` says about the data, and everyone is asked again.
pub const TERMS: Terms = Terms {
    company: "EasyDMARC, Inc.",
    recipient: "PostHog in the EU",
    notice: 2,
};

/// How PostHog's project tokens start: these can send and cannot read. Its other keys, which can
/// read, start otherwise.
const TOKEN: &str = "phc_";

/// PostHog in the EU, for the project whose token a build was given.
pub struct PostHog {
    key: String,
}

impl PostHog {
    /// The recipient of a build that was given `key`, or none where that is no project token.
    pub fn with_key(key: &str) -> Option<PostHog> {
        let rest = key.strip_prefix(TOKEN)?;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
        (!rest.is_empty() && rest.chars().all(plain)).then(|| PostHog {
            key: key.to_owned(),
        })
    }
}

impl Recipient for PostHog {
    fn terms(&self) -> Terms {
        TERMS
    }

    fn request(&self, events: &[Event]) -> Request {
        let batch = Batch {
            api_key: &self.key,
            batch: events.iter().map(Item::of).collect(),
        };
        Request {
            url: URL.to_owned(),
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: serde_json::to_string(&batch)
                .expect("an event is plain data serde can always write"),
        }
    }
}

#[derive(Serialize)]
struct Batch<'a> {
    api_key: &'a str,
    batch: Vec<Item<'a>>,
}

/// One event, as PostHog names its parts.
#[derive(Serialize)]
struct Item<'a> {
    event: &'static str,
    distinct_id: Uuid,
    uuid: Uuid,
    timestamp: String,
    properties: Properties<'a>,
}

#[derive(Serialize)]
struct Properties<'a> {
    #[serde(flatten)]
    own: Own<'a>,
    day: String,
    format: u32,
    #[serde(flatten)]
    about: &'a About,
    #[serde(rename = "$process_person_profile")]
    process_person_profile: bool,
    #[serde(rename = "$geoip_disable")]
    geoip_disable: bool,
}

/// An event's own fields, without its name.
#[derive(Serialize)]
#[serde(untagged)]
enum Own<'a> {
    Milestone { milestone: &'a Milestone },
    SetupBlocked(&'a Blocked),
    DailySummary(&'a DailySummary),
}

impl Item<'_> {
    fn of(one: &Event) -> Item<'_> {
        let (event, own) = match &one.happened {
            Happened::Milestone { milestone } => ("milestone", Own::Milestone { milestone }),
            Happened::SetupBlocked(blocked) => ("setup_blocked", Own::SetupBlocked(blocked)),
            Happened::DailySummary(summary) => ("daily_summary", Own::DailySummary(summary)),
        };
        Item {
            event,
            distinct_id: one.id,
            uuid: one.event_id,
            timestamp: format!("{}T00:00:00Z", one.day),
            properties: Properties {
                own,
                day: one.day.to_string(),
                format: one.format,
                about: &one.about,
                process_person_profile: false,
                geoip_disable: true,
            },
        }
    }
}
