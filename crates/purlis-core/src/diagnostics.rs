// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis report diagnostics`** (#7865 part 4, decided in #7189 T9): a file a person can read,
//! attach or delete, of what purlis knows about its remote starts and links. It holds:
//!
//! - the last seven days of `purlis::step` lines, read back from the app's log
//!   ([`crate::applog`]);
//! - each pool's standing ([`Standing`]), with the cause word of the last doctor check;
//! - the link attempts, the `link_dial` lines among those steps;
//! - the versions: purlis's, the session protocol's and the link protocol's, and the system's.
//!
//! **Written here and sent nowhere.** Nothing in this module or its command opens a connection.
//!
//! **No host, user, path or key.** A log line is free text, so none of it is copied: each field
//! is read and kept only where it is a word of the contract's fixed sets (a step's name, an
//! outcome, a cause), a number, a start's id, or a pool's own name, which has a pool name's
//! shape. A pool stands for its machine by that name, its alias, and never by its host. A line
//! whose step or outcome is no word of the contract is not kept at all. A standing is kept only
//! through [`Standing::checked`].

use std::io::BufRead;
use std::path::Path;

use purlis_session_protocol::steps::{Cause, Name, OUTCOMES, StartId, TARGET};
use serde::{Deserialize, Serialize};

use crate::poolstatus::Standing;

/// How far back the step lines go, in days: as long as the app keeps its log.
pub const DAYS: i64 = crate::applog::DAYS_KEPT as i64;

/// **One step line of the log, read back**: only its fields that are words of the contract's
/// sets, numbers or ids.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepLine {
    /// When the line was written, as the log stamped it (RFC 3339, UTC).
    pub at: String,
    /// The step's name ([`Name::ALL`]).
    pub step: String,
    /// How it ended ([`OUTCOMES`]).
    pub outcome: String,
    /// How long it took, in milliseconds.
    pub ms: u64,
    /// The pool it was for, by its own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool: Option<String>,
    /// The step it ran inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Why it was not done ([`Cause::ALL`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    /// Which try it was, for a link's dial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    /// The Start it was for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// **The versions the file was written by.**
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Versions {
    /// purlis's own.
    pub purlis: String,
    /// The session protocol's, between a window and its hosts.
    pub session_protocol: String,
    /// The link protocol's, between a window and its runners.
    pub link_protocol: String,
    /// The system it ran on (`macos`, `linux`, `windows`).
    pub os: String,
    /// Its processor (`aarch64`, `x86_64`).
    pub arch: String,
}

/// **What `purlis report diagnostics` writes.**
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    /// When it was written.
    pub written_at: String,
    pub versions: Versions,
    /// Each pool's standing, as the window holds it.
    pub pools: Vec<Standing>,
    /// The link's tries, oldest first: the `link_dial` lines of [`Diagnostics::steps`].
    pub link_attempts: Vec<StepLine>,
    /// The last [`DAYS`] days of step lines, oldest first.
    pub steps: Vec<StepLine>,
}

/// `name` as a step of the contract, or none.
fn a_step(name: &str) -> Option<&'static str> {
    Name::ALL
        .iter()
        .map(|known| known.as_str())
        .find(|known| *known == name)
}

/// **Line `line` of the log as a step line**, or none where it is no `purlis::step` line, or its
/// step, outcome, time or stamp is not one of the contract's.
#[must_use]
pub fn step_line(line: &str) -> Option<StepLine> {
    let (stamp, rest) = line.split_once(char::is_whitespace)?;
    let at: jiff::Timestamp = stamp.parse().ok()?;
    // The target follows the level and the spans it is inside, and nothing else: a step line
    // quoted in another target's line is not one. The fields come after it.
    let fields_from = target_position().find(rest)?.end();
    // Each field is found by the space before its key.
    let said = format!(" {}", &rest[fields_from..]);
    let said = said.as_str();
    let field = |key: &str| last_field(said, key);
    let step = a_step(&field("step")?)?;
    let outcome = field("outcome")?;
    let outcome = OUTCOMES.iter().find(|known| **known == outcome)?;
    let ms = field("ms").or_else(|| field("elapsed_ms"))?.parse().ok()?;
    Some(StepLine {
        at: at.to_string(),
        step: step.to_owned(),
        outcome: (*outcome).to_owned(),
        ms,
        pool: field("pool").filter(|pool| crate::runners::usable_pool_name(pool).is_ok()),
        parent: field("parent").and_then(|parent| a_step(&parent).map(str::to_owned)),
        cause: field("cause").and_then(|cause| {
            Cause::ALL
                .iter()
                .map(|known| known.as_str())
                .find(|known| *known == cause)
                .map(str::to_owned)
        }),
        attempt: field("attempt").and_then(|attempt| attempt.parse().ok()),
        start: field("start")
            .and_then(|start| StartId::parse(&start))
            .map(|start| start.as_str().to_owned()),
    })
}

/// Where a line's target is: after its level, and the spans it is inside (`step{step="…"}:`).
fn target_position() -> &'static regex::Regex {
    static AT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    AT.get_or_init(|| {
        regex::Regex::new(&format!(
            r#"^\s*(?:TRACE|DEBUG|INFO|WARN|ERROR)\s+(?:[a-z_]+\{{[^{{}}]*\}}:)*\s*{}: "#,
            regex::escape(TARGET)
        ))
        .expect("a pattern")
    })
}

/// The last value `key=` has among `said`'s fields, unquoted: tracing writes a string field
/// quoted and a number bare.
fn last_field(said: &str, key: &str) -> Option<String> {
    let marker = format!(" {key}=");
    let at = said.rfind(&marker)? + marker.len();
    let value = &said[at..];
    match value.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map(|(inside, _)| inside.to_owned()),
        None => value.split_whitespace().next().map(str::to_owned),
    }
}

/// **The step lines of the last [`DAYS`] days**, from every day's file in log folder `dir`
/// (`charter.<date>.log`), oldest first. A file that cannot be read gives none.
#[must_use]
pub fn step_lines(dir: &Path, now: jiff::Timestamp) -> Vec<StepLine> {
    let since = now - jiff::SignedDuration::from_hours(24 * DAYS);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut lines: Vec<(jiff::Timestamp, StepLine)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let a_days_log = name
            .strip_prefix(crate::applog::FILE_PREFIX)
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.strip_suffix(".log"))
            .is_some_and(|day| day.parse::<jiff::civil::Date>().is_ok());
        if !a_days_log {
            continue;
        }
        let Ok(file) = std::fs::File::open(entry.path()) else {
            continue;
        };
        let mut reader = std::io::BufReader::new(file);
        let mut raw = Vec::new();
        while reader
            .read_until(b'\n', &mut raw)
            .is_ok_and(|read| read > 0)
        {
            if let Some(line) = step_line(String::from_utf8_lossy(&raw).trim_end())
                && let Ok(at) = line.at.parse::<jiff::Timestamp>()
                && at >= since
                && at <= now
            {
                lines.push((at, line));
            }
            raw.clear();
        }
    }
    lines.sort_by_key(|(at, _)| *at);
    lines.into_iter().map(|(_, line)| line).collect()
}

impl Diagnostics {
    /// **The diagnostics at `now`**: the step lines of log folder `dir`, where there is one, and
    /// `pools`, each kept only checked.
    #[must_use]
    pub fn gather(dir: Option<&Path>, pools: Vec<Standing>, now: jiff::Timestamp) -> Self {
        let steps = dir.map(|dir| step_lines(dir, now)).unwrap_or_default();
        let link_attempts = steps
            .iter()
            .filter(|line| line.step == Name::LinkDial.as_str())
            .cloned()
            .collect();
        Diagnostics {
            written_at: now.to_string(),
            versions: Versions {
                purlis: env!("CARGO_PKG_VERSION").to_owned(),
                session_protocol: major_minor(purlis_session_protocol::session::VERSION),
                link_protocol: major_minor(purlis_session_protocol::hostlink::VERSION),
                os: std::env::consts::OS.to_owned(),
                arch: std::env::consts::ARCH.to_owned(),
            },
            pools: pools.into_iter().filter_map(Standing::checked).collect(),
            link_attempts,
            steps,
        }
    }
}

fn major_minor(version: purlis_session_protocol::version::Version) -> String {
    format!("{}.{}", version.major, version.minor)
}

/// **The file's name for one written at `now`**: `purlis-diagnostics-<UTC moment>.json`.
#[must_use]
pub fn file_name(now: jiff::Timestamp) -> String {
    format!("purlis-diagnostics-{}.json", now.strftime("%Y%m%dT%H%M%SZ"))
}

#[cfg(test)]
mod tests;
