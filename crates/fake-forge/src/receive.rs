// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A push as the fake forge's model reads it: the ref commands of a `git-receive-pack` request,
//! the report-status it answers a refused push with in Rust (as the listener's `gitsay.rs` does,
//! with no pre-receive hook), and the branch tips it diffs into ref events after git took a push
//! (spec-verified-forge §3.3).

use std::collections::BTreeMap;
use std::time::Duration;

/// A branch a push made, moved or deleted, at the fake's clock's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefEvent {
    pub at: Duration,
    /// The branch's name, without `refs/heads/`.
    pub branch: String,
    pub change: Change,
}

/// What happened to a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Created { tip: String },
    Moved { from: String, to: String },
    Deleted { was: String },
}

/// One ref command of a push: `old new name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    pub(crate) name: String,
}

/// The ref commands of a receive-pack request body, and whether its client asked for a
/// side-band; `None` where the command list does not read.
pub(crate) fn commands(body: &[u8]) -> Option<(Vec<Command>, bool)> {
    let mut at = 0;
    let mut commands = Vec::new();
    let mut side_band = false;
    loop {
        let len =
            usize::from_str_radix(std::str::from_utf8(body.get(at..at + 4)?).ok()?, 16).ok()?;
        if len == 0 {
            return Some((commands, side_band));
        }
        if len < 4 {
            return None;
        }
        let line = body.get(at + 4..at + len)?;
        at += len;
        let mut parts = line.splitn(2, |b| *b == 0);
        let command = std::str::from_utf8(parts.next()?).ok()?.trim_end();
        if let Some(caps) = parts.next() {
            side_band |= String::from_utf8_lossy(caps)
                .split_ascii_whitespace()
                .any(|c| c == "side-band" || c == "side-band-64k");
        }
        let name = command.splitn(3, ' ').nth(2)?;
        commands.push(Command {
            name: name.to_owned(),
        });
    }
}

/// Whether `branch` is one `rule` names: the name itself, or with a trailing `/*`, any branch
/// under the prefix.
pub(crate) fn names(rule: &str, branch: &str) -> bool {
    match rule.strip_suffix('*') {
        Some(prefix) => branch.starts_with(prefix),
        None => rule == branch,
    }
}

/// The report-status refusing every command of a push: each refused ref with its own reason, the
/// rest as a pre-receive hook leaves them, since the forge takes a push whole or not at all. In
/// the side-band the client asked for.
pub(crate) fn refused(
    commands: &[Command],
    reason_of: &dyn Fn(&str) -> Option<String>,
    side_band: bool,
) -> Vec<u8> {
    let mut report = Vec::new();
    pkt(&mut report, b"unpack ok\n");
    for command in commands {
        let reason = command
            .name
            .strip_prefix("refs/heads/")
            .and_then(reason_of)
            .unwrap_or_else(|| "pre-receive hook declined".to_owned());
        pkt(
            &mut report,
            format!("ng {} {reason}\n", command.name).as_bytes(),
        );
    }
    report.extend(b"0000");
    if !side_band {
        return report;
    }
    let mut wrapped = Vec::new();
    // Under side-band-64k a packet holds at most 65520 bytes, its band byte among them.
    for chunk in report.chunks(65_515) {
        let mut data = vec![1u8];
        data.extend(chunk);
        pkt(&mut wrapped, &data);
    }
    wrapped.extend(b"0000");
    wrapped
}

/// The ref events between two readings of the branch tips, at `at`.
pub(crate) fn events(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    at: Duration,
) -> Vec<RefEvent> {
    let mut events = Vec::new();
    for (branch, tip) in after {
        let change = match before.get(branch) {
            None => Change::Created { tip: tip.clone() },
            Some(from) if from != tip => Change::Moved {
                from: from.clone(),
                to: tip.clone(),
            },
            Some(_) => continue,
        };
        events.push(RefEvent {
            at,
            branch: branch.clone(),
            change,
        });
    }
    for (branch, was) in before {
        if !after.contains_key(branch) {
            events.push(RefEvent {
                at,
                branch: branch.clone(),
                change: Change::Deleted { was: was.clone() },
            });
        }
    }
    events
}

fn pkt(out: &mut Vec<u8>, data: &[u8]) {
    out.extend(format!("{:04x}", data.len() + 4).bytes());
    out.extend(data);
}
