// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What may be said, and nothing else** (ADR 0083, amended 2026-12-27): the closed list of
//! facts, and the fields each event carries. An event or a field that is not in that record needs
//! a change to it first.
//!
//! No type here holds free text. The one field read from text, purlis's version, is kept as its
//! numbers ([`Version`]), so nothing else fits in it.
//!
//! **To add a fact**, add it to [`Fact`] (or a [`Milestone`]), name what makes it once per device
//! in [`Fact::once`], and add its bytes to `tests/fixtures/bodies.jsonl`: the tests fail until
//! each is done.

use std::fmt;
use std::str::FromStr;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The event format's version, which every event says.
pub const FORMAT: u32 = 1;

/// One thing that happened. No variant holds free text, so a path or a name cannot be passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Fact {
    /// Something that happens for the first time once.
    Milestone { milestone: Milestone },
}

/// The first times that are told, each once per device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Milestone {
    /// A chat's own agent ended a turn: it answered.
    FirstChatAnswered,
}

impl Fact {
    /// Every fact there is, for whoever holds the list to the approved one.
    pub const ALL: &'static [Fact] = &[Fact::milestone(Milestone::FirstChatAnswered)];

    pub const fn milestone(milestone: Milestone) -> Fact {
        Fact::Milestone { milestone }
    }

    /// What this fact is noted as where it is told once per device: a word of its own, that no
    /// other fact has.
    pub(crate) fn once(self) -> Option<&'static str> {
        match self {
            Fact::Milestone { milestone } => Some(match milestone {
                Milestone::FirstChatAnswered => "first_chat_answered",
            }),
        }
    }
}

/// What every event says of the purlis it left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub version: Version,
    pub channel: Channel,
    pub os: Os,
    /// The OS's main version alone (`26`, never `26.1.2`), or null where it is not known.
    pub os_version: Option<u16>,
    pub device: Device,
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

/// One event, as it waits and as it leaves: made whole when its fact is recorded, so a retry says
/// the same thing under the same [`Event::event_id`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Random, and the same each time this event is sent, so a second arrival can be dropped.
    pub event_id: Uuid,
    #[serde(flatten)]
    pub fact: Fact,
    /// The UTC day it happened. Never the time.
    pub day: Date,
    /// This device's random ID.
    pub id: Uuid,
    /// [`FORMAT`], as it was when this was recorded.
    pub format: u32,
    #[serde(flatten)]
    pub about: About,
}
