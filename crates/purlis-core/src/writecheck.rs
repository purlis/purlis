// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A secret-shaped value, caught as it is written** (ADR 0141): what a chat is told after an
//! edit of a file the project's save takes, and what purlis's own memory and todo tools do before
//! they write.
//!
//! One question, the save's own ([`crate::planegit::written`]): the same rules, and the same
//! allowlist, so this is the first word on a value and never a different one. An edit is only
//! ever warned of: it is made already, and the save holds the file back. A tool purlis answers
//! has written nothing yet, so it refuses a definite finding, and warns on a guess.
//!
//! It runs as the project's `guards.credential` family does: enforced it speaks, logged it leaves
//! one line in the chat's enforcement log, off it does nothing. No message holds the value.
//!
//! **Nothing here reads after a shell command.** The standing finds what one wrote.

use std::path::Path;

use crate::enforcement::{self, Family, Mode};
use crate::planegit::{Written, to_be_written};
use crate::secretshape::{Certainty, Sighting};
use crate::shown;

/// What a chat does about a finding, whatever it was in.
pub const WHAT_TO_DO: &str = "Take the value out, store it in a vault instead (`purlis persona \
     secret set <key>` / `purlis vault`), and have it revoked if it is live. If it is no secret, \
     tell the person, who decides that; a chat can't.";

/// Whether the policy of the project at `root` asks for the check at all.
pub fn is_on(root: &Path) -> bool {
    enforcement::mode(root, Family::GuardsCredential) != Mode::Off
}

/// Whether a finding of `rule` is spoken of here, for `chat` in the project at `root`; one the
/// policy only logs is logged.
fn spoken(root: &Path, chat: Option<&str>, rule: &str) -> bool {
    match enforcement::mode(root, Family::GuardsCredential) {
        Mode::Enforce => true,
        Mode::Log => {
            let chat = chat.unwrap_or(enforcement::UNKNOWN_CHAT);
            enforcement::record(root, chat, Family::GuardsCredential, rule, None);
            false
        }
        Mode::Off => false,
    }
}

/// The finding of `found` the scan is surest of, the first of those: the one that is named.
fn surest(found: &[Sighting]) -> Option<&Sighting> {
    found
        .iter()
        .find(|one| one.certainty == Certainty::Definite)
        .or_else(|| found.first())
}

/// Where and what `one` of `found` is, for a sentence: its line, or none for one read through its
/// escapes, its kind, and how many more there are. Never its value.
fn said_of(one: &Sighting, found: &[Sighting]) -> String {
    let line = one
        .line
        .map(|line| format!(", line {line},"))
        .unwrap_or_default();
    let more = match found.len() - 1 {
        0 => String::new(),
        n => format!(", and {n} more like it"),
    };
    format!("{line} looks like it holds a secret ({}{more})", one.kind)
}

/// What the chat is told of `found`, what its edit added to the file at `path`, or `None` where
/// nothing is said.
pub fn of_an_edit(
    root: &Path,
    chat: Option<&str>,
    path: &str,
    found: &[Sighting],
) -> Option<String> {
    let one = surest(found)?;
    spoken(root, chat, one.rule).then(|| {
        format!(
            "⚠ SECURITY: {}{}. The project's save shares this file with the team, so it holds the \
             file back while the value is there. {WHAT_TO_DO}",
            shown::readable(path, shown::DISPLAY_LIMIT),
            said_of(one, found),
        )
    })
}

/// The rule that finds `kind`, for a finding that names its kind alone.
pub fn rule_of(kind: &str) -> &'static str {
    crate::secretshape::leak_rules()
        .iter()
        .find(|(_, one)| *one == kind)
        .map_or("credential-assignment", |(id, _)| *id)
}

/// [`of_an_edit`] for a memory or ref purlis could not read where it is, from what the tool said
/// it wrote: named by its file name and `kind` alone, which `rule` found.
pub fn of_a_memory_unread(
    root: &Path,
    chat: Option<&str>,
    name: &str,
    rule: &'static str,
    kind: &str,
) -> Option<String> {
    spoken(root, chat, rule).then(|| {
        format!(
            "⚠ SECURITY: the memory/ref you just wrote ({}) looks like it holds a secret \
             ({kind}). Memory and refs are committed and shared. {WHAT_TO_DO}",
            shown::readable(name, shown::DISPLAY_LIMIT),
        )
    })
}

/// **Before one of purlis's own tools writes `text`** into a new file of `folder` in the project
/// at `root`: `Err` says why nothing is written, for a definite finding; `Ok(Some(_))` is a
/// warning to give with the tool's answer, for a guess.
pub fn before_a_tool_writes(
    root: &Path,
    chat: Option<&str>,
    folder: &str,
    text: &str,
) -> Result<Option<String>, String> {
    let Written::Holds { found, .. } = to_be_written(root, &format!("{folder}/new.md"), text)
    else {
        return Ok(None);
    };
    let Some(one) = surest(&found).filter(|one| spoken(root, chat, one.rule)) else {
        return Ok(None);
    };
    let said = format!("this text{}", said_of(one, &found));
    if one.certainty == Certainty::Definite {
        return Err(format!("nothing was written: {said}. {WHAT_TO_DO}"));
    }
    Ok(Some(format!(
        "⚠ SECURITY: it was written, and {said}, so the project's save holds it back. {WHAT_TO_DO}"
    )))
}

/// `answer`, with the warning [`before_a_tool_writes`] gave after it.
pub fn with(answer: String, warned: Option<String>) -> String {
    match warned {
        Some(warned) => format!("{answer}\n{warned}"),
        None => answer,
    }
}
